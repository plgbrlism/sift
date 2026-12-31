use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;

use anyhow::{Result, bail};

use crate::date_policy::DatePolicy;
use crate::dates;
use crate::error::{ErrorCode, coded};
use crate::library::Library;
use crate::media::Kind;
use crate::naming::{self, fold};
use crate::paths::RelPath;
use crate::places;
use crate::plan::{
    FileDateSource, Granularity, Layout, PathScope, PlanAction, PlanFile, PlanGroup, PlanIssue,
    PlanItem, PlanMode, PlanOptions, group_id, item_id, sorted_groups, sorted_items,
};
use crate::probe;
use crate::source_scan::{self, SourceFile};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn date_label(date: Option<&str>, granularity: Granularity) -> Result<String> {
    let Some(date) = date else {
        return Ok("Undated".to_string());
    };
    match granularity {
        Granularity::Year => Ok(date[..4].to_string()),
        Granularity::Month => Ok(date[..7].to_string()),
        Granularity::Week => dates::week_of_month_parts(date)
            .map(|(y, m, w)| format!("{y:04}-{m:02}/week-{w}"))
            .ok_or_else(|| {
                coded(
                    ErrorCode::InvalidInput,
                    format!("invalid capture date {date}"),
                )
            }),
    }
}

fn fix_strip(rel: &str, full: &RelPath) -> String {
    let mut offset = 0usize;
    let mut count = 0usize;
    let comps: Vec<&str> = rel.split('/').collect();
    if comps.first() == Some(&"Undated") {
        count = 1;
    } else if comps
        .first()
        .is_some_and(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        count = 1;
        if comps.get(count).is_some_and(|s| {
            s.len() == 7
                && s[..4].bytes().all(|b| b.is_ascii_digit())
                && s.as_bytes()[4] == b'-'
                && s[5..].bytes().all(|b| b.is_ascii_digit())
        }) {
            count += 1;
        }
        if comps.get(count).is_some_and(|s| s.starts_with("week-")) {
            count += 1;
        }
    }
    if count >= comps.len() {
        return full.as_str().to_string();
    }
    for part in &comps[..count] {
        offset += part.len() + 1;
    }
    full.as_str()[offset..].to_string()
}

struct Builder<'a> {
    library: &'a Library,
    mode: PlanMode,
    groups: Vec<PlanGroup>,
    items: Vec<PlanItem>,
    warnings: Vec<String>,
    issues: Vec<PlanIssue>,
    reserved: BTreeSet<String>,
}

impl<'a> Builder<'a> {
    fn new(library: &'a Library, mode: PlanMode, issues: Vec<PlanIssue>) -> Self {
        Self {
            library,
            mode,
            groups: Vec::new(),
            items: Vec::new(),
            warnings: Vec::new(),
            issues,
            reserved: BTreeSet::new(),
        }
    }

    fn push_base(
        &mut self,
        file: &SourceFile,
        group_id: Option<String>,
        destination: RelPath,
        action: PlanAction,
        reason: String,
        capture_datetime: Option<String>,
    ) {
        let library_id = &self.library.meta().library_id;
        self.items.push(PlanItem {
            item_id: item_id(library_id, &file.rel, &file.hash),
            source: file.rel.clone(),
            source_scope: PathScope::Library,
            kind: file.kind.clone(),
            content_hash: file.hash.clone(),
            size: file.size,
            mtime_ns: file.mtime_ns,
            capture_date: file.date.clone(),
            capture_source: file.date_source.clone(),
            capture_datetime,
            group_id,
            destination,
            destination_scope: PathScope::Library,
            source_external: None,
            destination_external: None,
            action,
            reason,
            warnings: Vec::new(),
        });
    }

    fn skip_item(&mut self, file: &SourceFile, reason: &str) {
        let dest = file.rel.clone();
        self.push_base(
            file,
            None,
            dest,
            PlanAction::Skip,
            reason.to_string(),
            file.datetime.clone(),
        );
    }

    fn add_group(
        &mut self,
        label: String,
        destination: RelPath,
        files: Vec<SourceFile>,
        reason: impl Fn(&SourceFile) -> String,
        capture_datetime: bool,
    ) -> Result<()> {
        let library_id = self.library.meta().library_id.clone();
        let gid = group_id(&library_id, self.mode, &destination, &label);
        let mut count = 0usize;
        for file in files {
            let base = destination.join(file.rel.file_name())?;
            let src_abs = self.library.to_absolute(&file.rel);
            let same = base == file.rel;
            let (mut action, mut dest, mut extra_warning) = (PlanAction::Move, base.clone(), None);
            if same {
                action = PlanAction::InPlace;
            } else {
                let allocated = naming::allocate_flat(
                    self.library.root(),
                    &base,
                    &library_id,
                    file.rel.as_str(),
                    &mut self.reserved,
                )?;
                dest = allocated;
                if self.library.to_absolute(&dest) == src_abs {
                    action = PlanAction::InPlace;
                }
            }
            if action == PlanAction::Move {
                // Detect a non-directory destination component.
                let abs = self.library.to_absolute(&dest);
                let mut cur = self.library.root().to_path_buf();
                let parts: Vec<&str> = dest.as_str().split('/').collect();
                for (i, part) in parts.iter().enumerate() {
                    cur.push(part);
                    if let Ok(m) = fs::symlink_metadata(&cur) {
                        if i + 1 == parts.len() {
                            if !m.file_type().is_file() {
                                action = PlanAction::Blocked;
                                extra_warning =
                                    Some(format!("destination is not a regular file: {dest}"));
                            }
                        } else if !m.file_type().is_dir() {
                            action = PlanAction::Blocked;
                            extra_warning = Some(format!(
                                "destination path component is not a folder: {dest}"
                            ));
                            break;
                        }
                    }
                }
                if action == PlanAction::Blocked {
                    let _ = abs;
                }
            }
            let iid = item_id(&library_id, &file.rel, &file.hash);
            self.items.push(PlanItem {
                item_id: iid,
                source: file.rel.clone(),
                source_scope: PathScope::Library,
                kind: file.kind.clone(),
                content_hash: file.hash.clone(),
                size: file.size,
                mtime_ns: file.mtime_ns,
                capture_date: file.date.clone(),
                capture_source: file.date_source.clone(),
                capture_datetime: if capture_datetime {
                    file.datetime.clone()
                } else {
                    None
                },
                group_id: Some(gid.clone()),
                destination: dest,
                destination_scope: PathScope::Library,
                source_external: None,
                destination_external: None,
                action,
                reason: reason(&file),
                warnings: extra_warning.into_iter().collect(),
            });
            if action == PlanAction::Blocked {
                if let Some(w) = self.items.last().and_then(|i| i.warnings.first()) {
                    self.warnings.push(w.clone());
                }
            }
            count += 1;
        }
        self.groups.push(PlanGroup {
            group_id: gid,
            label,
            destination,
            editable: self.mode == PlanMode::Events,
            mergeable: self.mode == PlanMode::Events,
            item_count: count,
        });
        Ok(())
    }

    fn finish(self, options: PlanOptions) -> Result<PlanFile> {
        let mut groups = self.groups;
        let mut items = self.items;
        let mut warnings = self.warnings;
        sorted_groups(&mut groups);
        sorted_items(&mut items);
        warnings.sort();
        warnings.dedup();
        PlanFile::new_sort_with_issues(
            &self.library.meta().library_id,
            self.library.read_revision()?,
            self.mode,
            options,
            groups,
            items,
            warnings,
            self.issues,
        )
    }
}

fn date_options(
    granularity: Option<Granularity>,
    layout: Layout,
    time_zone: &str,
    day_names: BTreeMap<String, String>,
    date_source: Option<FileDateSource>,
) -> PlanOptions {
    PlanOptions {
        granularity,
        layout: Some(layout),
        time_zone: Some(time_zone.to_string()),
        day_names,
        gap_hours: None,
        min_files: None,
        date_source,
    }
}

pub fn create_date_calendar_plan(
    library: &Library,
    granularity: Granularity,
    layout: Layout,
) -> Result<PlanFile> {
    let (files, issues) = source_scan::media_sources(library, false)?;
    let mut b = Builder::new(library, PlanMode::DateCalendar, issues);
    let root_label = library
        .root()
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Library")
        .to_string();
    let library_id = library.meta().library_id.clone();
    let mut grouped: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for f in files {
        let label = date_label(f.date.as_deref(), granularity)?;
        grouped.entry(label).or_default().push(f);
    }
    for (label, group_files) in grouped {
        let destination = RelPath::parse(&format!("Sift/Dates/{label}"))?;
        let gid = group_id(&library_id, PlanMode::DateCalendar, &destination, &label);
        let mut count = 0usize;
        for file in group_files {
            let reason = match file.date_source.as_deref() {
                Some(s) => format!("date.{}", s.to_ascii_lowercase()),
                None => "date.undated".into(),
            };
            if layout == Layout::Flat {
                let base = destination.join(file.rel.file_name())?;
                let (action, dest) = if base == file.rel {
                    (PlanAction::InPlace, base)
                } else {
                    let d = naming::allocate_flat(
                        library.root(),
                        &base,
                        &library_id,
                        file.rel.as_str(),
                        &mut b.reserved,
                    )?;
                    (PlanAction::Move, d)
                };
                let iid = item_id(&library_id, &file.rel, &file.hash);
                b.items.push(PlanItem {
                    item_id: iid,
                    source: file.rel.clone(),
                    source_scope: PathScope::Library,
                    kind: file.kind.clone(),
                    content_hash: file.hash.clone(),
                    size: file.size,
                    mtime_ns: file.mtime_ns,
                    capture_date: file.date.clone(),
                    capture_source: file.date_source.clone(),
                    capture_datetime: file.datetime.clone(),
                    group_id: Some(gid.clone()),
                    destination: dest,
                    destination_scope: PathScope::Library,
                    source_external: None,
                    destination_external: None,
                    action,
                    reason,
                    warnings: Vec::new(),
                });
            } else {
                let tail = if let Some(under) = file.rel.as_str().strip_prefix("Sift/Dates/") {
                    let stripped = fix_strip(under, &file.rel);
                    if stripped.starts_with(&format!("{root_label}/")) {
                        stripped
                    } else {
                        format!("{root_label}/{stripped}")
                    }
                } else {
                    format!("{root_label}/{}", file.rel.as_str())
                };
                let dest = destination.join(&tail)?;
                let abs = library.to_absolute(&dest);
                let (action, reason2) = if dest == file.rel {
                    (PlanAction::InPlace, reason)
                } else if fs::symlink_metadata(&abs).is_ok() {
                    let same = fs::read(&abs)
                        .ok()
                        .map(|bytes| format!("blake3:{}", blake3::hash(&bytes).to_hex()))
                        .is_some_and(|h| h == file.hash);
                    if same {
                        (PlanAction::Skip, "already_present".into())
                    } else {
                        b.warnings.push(format!("destination occupied: {dest}"));
                        (PlanAction::Blocked, reason)
                    }
                } else {
                    (PlanAction::Move, reason)
                };
                let iid = item_id(&library_id, &file.rel, &file.hash);
                b.items.push(PlanItem {
                    item_id: iid,
                    source: file.rel.clone(),
                    source_scope: PathScope::Library,
                    kind: file.kind.clone(),
                    content_hash: file.hash.clone(),
                    size: file.size,
                    mtime_ns: file.mtime_ns,
                    capture_date: file.date.clone(),
                    capture_source: file.date_source.clone(),
                    capture_datetime: file.datetime.clone(),
                    group_id: Some(gid.clone()),
                    destination: dest,
                    destination_scope: PathScope::Library,
                    source_external: None,
                    destination_external: None,
                    action,
                    reason: reason2,
                    warnings: Vec::new(),
                });
            }
            count += 1;
        }
        b.groups.push(PlanGroup {
            group_id: gid,
            label,
            destination,
            editable: false,
            mergeable: false,
            item_count: count,
        });
    }
    b.finish(date_options(
        Some(granularity),
        layout,
        &library.meta().time_zone,
        BTreeMap::new(),
        None,
    ))
}

fn existing_day_folder(
    library: &Library,
    month_rel: &RelPath,
    prefix: &str,
) -> Option<(String, RelPath)> {
    let dir = library.to_absolute(month_rel);
    let mut names: Vec<String> = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| {
            let n = fold(name);
            let p = fold(prefix);
            n == p || n.starts_with(&format!("{p} "))
        })
        .collect();
    names.sort_by(|a, b| fold(a).cmp(&fold(b)).then_with(|| a.cmp(b)));
    names.into_iter().next().map(|n| {
        let dest = month_rel.join(&n).ok();
        (n, dest.unwrap_or_else(|| month_rel.clone()))
    })
}

pub fn create_busy_days_plan(
    library: &Library,
    layout: Layout,
    day_names: BTreeMap<String, String>,
) -> Result<PlanFile> {
    if layout != Layout::Flat {
        bail!(coded(
            ErrorCode::InvalidInput,
            "Busy days supports only flat layout in 1.0"
        ));
    }
    reconstruct_smart_days(
        library,
        PlanMode::DateSmartDays,
        "Sift/Dates/SmartDays",
        None,
        day_names,
        None,
    )
}

fn reconstruct_smart_days(
    library: &Library,
    mode: PlanMode,
    root_rel: &str,
    granularity: Option<Granularity>,
    day_names: BTreeMap<String, String>,
    date_source: Option<FileDateSource>,
) -> Result<PlanFile> {
    let (files, issues) = if mode == PlanMode::AnyFilesDateSmartDays {
        source_scan::all_sources(library, false)?
    } else {
        source_scan::media_sources(library, false)?
    };
    let mut b = Builder::new(library, mode, issues);
    let mut by_date: BTreeMap<Option<String>, Vec<SourceFile>> = BTreeMap::new();
    for f in files {
        by_date.entry(f.date.clone()).or_default().push(f);
    }
    let mut destinations: BTreeMap<String, (String, RelPath, Vec<SourceFile>)> = BTreeMap::new();
    let mut used_day_names: BTreeMap<String, String> = BTreeMap::new();
    let allow_names = mode == PlanMode::DateSmartDays;
    for (date, group_files) in by_date {
        let Some(date) = date else {
            let dest = RelPath::parse(&format!("{root_rel}/No Date"))?;
            destinations
                .entry(dest.as_str().to_string())
                .or_insert_with(|| ("No Date".into(), dest, Vec::new()))
                .2
                .extend(group_files);
            continue;
        };
        let (year, month, day) = dates::parse_ymd(&date).ok_or_else(|| {
            coded(
                ErrorCode::InvalidInput,
                format!("invalid capture date {date}"),
            )
        })?;
        let month_folder = format!("{year:04}/{:02}-{}", month, MONTHS[(month - 1) as usize]);
        let month_rel = RelPath::parse(&format!("{root_rel}/{month_folder}"))?;
        let prefix = format!("{day:02}-{month:02}-{year:04}");
        let existing = existing_day_folder(library, &month_rel, &prefix);
        let photos = group_files.iter().filter(|f| f.kind == "image").count();
        let (dest, label) = if let Some((name, dest)) = existing {
            (dest, name)
        } else if group_files.len() >= 3 {
            let folder_name = if allow_names && photos >= 11 {
                if let Some(raw) = day_names.get(&date) {
                    if !raw.trim().is_empty() {
                        used_day_names.insert(date.clone(), raw.clone());
                        naming::fit_with_prefix(&prefix, raw)
                    } else {
                        prefix.clone()
                    }
                } else {
                    prefix.clone()
                }
            } else {
                prefix.clone()
            };
            (month_rel.join(&folder_name)?, folder_name)
        } else {
            (month_rel.clone(), month_folder)
        };
        destinations
            .entry(dest.as_str().to_string())
            .or_insert_with(|| (label, dest, Vec::new()))
            .2
            .extend(group_files);
    }
    for (date, name) in &day_names {
        if dates::parse_ymd(date).is_none() {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("invalid --day-name date: {date}")
            ));
        }
        if allow_names && !used_day_names.contains_key(date) && !name.trim().is_empty() {
            b.warnings
                .push(format!("day-name ignored for non-busy date {date}"));
        }
    }
    for (_k, (label, destination, group_files)) in destinations {
        b.add_group(
            label,
            destination,
            group_files,
            |f| match f.date_source.as_deref() {
                Some(s) => format!("date.{}", s.to_ascii_lowercase()),
                None => "date.undated".into(),
            },
            true,
        )?;
    }
    let options = PlanOptions {
        granularity: if mode.is_smart_days() {
            None
        } else {
            granularity
        },
        layout: Some(Layout::Flat),
        time_zone: Some(library.meta().time_zone.clone()),
        day_names,
        gap_hours: None,
        min_files: None,
        date_source,
    };
    b.finish(options)
}

pub fn create_events_plan(library: &Library, gap_hours: u32, min_files: usize) -> Result<PlanFile> {
    if !(1..=168).contains(&gap_hours) {
        bail!(coded(ErrorCode::InvalidInput, "gap-hours must be 1 to 168"));
    }
    if !(2..=1000).contains(&min_files) {
        bail!(coded(
            ErrorCode::InvalidInput,
            "min-files must be 2 to 1000"
        ));
    }
    let (files, issues) = source_scan::media_sources(library, false)?;
    let mut b = Builder::new(library, PlanMode::Events, issues);
    let mut dated: Vec<(String, SourceFile)> = Vec::new();
    for f in files {
        if let Some(dt) = f.datetime.clone() {
            dated.push((dt, f));
        } else {
            b.skip_item(&f, "events.no_time");
        }
    }
    dated.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.rel.cmp(&b.1.rel)));
    let mut runs: Vec<Vec<(String, SourceFile)>> = Vec::new();
    for pair in dated {
        if let Some(last) = runs.last_mut() {
            let prev = last.last().unwrap().0.as_str();
            if local_secs(&pair.0)
                .zip(local_secs(prev))
                .is_some_and(|(a, b)| a - b <= gap_hours as i64 * 3600)
            {
                last.push(pair);
                continue;
            }
        }
        runs.push(vec![pair]);
    }
    let mut events: Vec<Vec<(String, SourceFile)>> = Vec::new();
    for run in runs {
        if run.len() >= min_files {
            events.push(run);
        } else {
            for (_, f) in run {
                b.skip_item(&f, "events.short_run");
            }
        }
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut occupied: BTreeSet<String> = BTreeSet::new();
    for run in events {
        let date = &run[0].0[..10];
        let (y, m, d) = dates::parse_ymd(date).unwrap();
        let base = format!("Event {d:02}-{m:02}-{y:04}");
        let n = {
            let e = seen.entry(base.clone()).or_insert(0);
            *e += 1;
            *e
        };
        let default_name = if n == 1 {
            base.clone()
        } else {
            format!("{base} ({n})")
        };
        let label = naming::escape_event_name(&default_name, &default_name);
        let dest = RelPath::parse(&format!("Sift/Events/{label}"))?;
        if !occupied.insert(fold(&label)) {
            bail!(coded(ErrorCode::InvalidInput, "event names collide"));
        }
        let group_files: Vec<SourceFile> = run.into_iter().map(|(_, f)| f).collect();
        b.add_group(label, dest, group_files, |_| "events.gap".into(), true)?;
    }
    b.finish(PlanOptions {
        granularity: None,
        layout: None,
        time_zone: Some(library.meta().time_zone.clone()),
        day_names: BTreeMap::new(),
        gap_hours: Some(gap_hours),
        min_files: Some(min_files),
        date_source: None,
    })
}

fn local_secs(dt: &str) -> Option<i64> {
    if dt.len() < 19 {
        return None;
    }
    let (y, m, d) = dates::parse_ymd(&dt[..10])?;
    let h = dt[11..13].parse::<i64>().ok()?;
    let mi = dt[14..16].parse::<i64>().ok()?;
    let s = dt[17..19].parse::<i64>().ok()?;
    let days = days_from_civil(y, m, d);
    Some(days * 86400 + h * 3600 + mi * 60 + s)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn create_location_plan(library: &Library) -> Result<PlanFile> {
    let (files, issues) = source_scan::media_sources(library, true)?;
    let cities = places::cities()?;
    let mut b = Builder::new(library, PlanMode::Location, issues);
    let mut grouped: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for f in files {
        let Some((lat, lon)) = f.facts.gps else {
            b.skip_item(&f, "location.none");
            continue;
        };
        let Some((country, city)) = cities.place_of(lat, lon) else {
            b.skip_item(&f, "location.none");
            continue;
        };
        let c = naming::fit_component(&country);
        if !c.chars().any(char::is_alphanumeric) {
            b.skip_item(&f, "location.none");
            continue;
        }
        let city_clean = if city.trim().is_empty() {
            String::new()
        } else {
            naming::fit_component(&city)
        };
        let folder = if city_clean.chars().any(char::is_alphanumeric) {
            format!("{c}/{city_clean}")
        } else {
            c
        };
        grouped.entry(folder).or_default().push(f);
    }
    let library_id = library.meta().library_id.clone();
    for (folder, files) in grouped {
        let label = folder.clone();
        let dest = RelPath::parse(&format!("Sift/Locations/{folder}"))?;
        let _ = (&library_id, &dest);
        b.add_group(label, dest, files, |_| "location.city".into(), false)?;
    }
    b.finish(PlanOptions {
        granularity: None,
        layout: None,
        time_zone: None,
        day_names: BTreeMap::new(),
        gap_hours: None,
        min_files: None,
        date_source: None,
    })
}

fn camera_folder(make: Option<&str>, model: Option<&str>) -> String {
    let mk = make.unwrap_or("").trim().to_string();
    let md = model.unwrap_or("").trim().to_string();
    let name = if !mk.is_empty() && fold(&md).starts_with(&fold(&mk)) {
        md
    } else {
        let parts: Vec<&str> = [mk.as_str(), md.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        parts.join(" ")
    };
    if !name.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    naming::fit_component(&name)
}

pub fn create_camera_plan(library: &Library) -> Result<PlanFile> {
    let (files, issues) = source_scan::media_sources(library, true)?;
    let mut b = Builder::new(library, PlanMode::Camera, issues);
    let mut grouped: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for f in files {
        let folder = camera_folder(f.facts.make.as_deref(), f.facts.model.as_deref());
        if folder.is_empty() {
            b.skip_item(&f, "camera.none");
        } else {
            grouped.entry(folder).or_default().push(f);
        }
    }
    for (folder, files) in grouped {
        let dest = RelPath::parse(&format!("Sift/Cameras/{folder}"))?;
        b.add_group(
            folder.clone(),
            dest,
            files,
            |_| "camera.make_model".into(),
            false,
        )?;
    }
    b.finish(PlanOptions {
        granularity: None,
        layout: None,
        time_zone: None,
        day_names: BTreeMap::new(),
        gap_hours: None,
        min_files: None,
        date_source: None,
    })
}

fn is_whatsapp(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.starts_with("whatsapp") {
        return true;
    }
    let prefixes = ["img-", "vid-", "aud-", "ptt-", "stk-", "doc-"];
    let Some(rest) = prefixes.iter().find_map(|p| lower.strip_prefix(p)) else {
        return false;
    };
    let bytes = rest.as_bytes();
    if bytes.len() < 8 + 3 {
        return false;
    }
    if !bytes[..8].iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if &bytes[8..11] != b"-wa" {
        return false;
    }
    bytes.get(11).is_some_and(|b| b.is_ascii_digit())
}

pub fn create_type_plan(library: &Library) -> Result<PlanFile> {
    let (files, issues) = source_scan::media_sources(library, true)?;
    let mut b = Builder::new(library, PlanMode::Type, issues);
    let mut grouped: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for f in files {
        let name = f.rel.file_name().to_string();
        let lower = name.to_lowercase();
        let kind = if is_whatsapp(&name) {
            "WhatsApp"
        } else if (f.media_kind == Some(Kind::Image)
            && lower.replace([' ', '_', '-'], "").contains("screenshot"))
            || (f.media_kind == Some(Kind::Image)
                && name.to_ascii_lowercase().ends_with(".png")
                && f.facts.make.is_none()
                && f.facts.model.is_none()
                && probe::png_readable(&library.to_absolute(&f.rel)))
        {
            "Screenshots"
        } else if f.media_kind == Some(Kind::Video) {
            "Videos"
        } else if f.media_kind == Some(Kind::Image)
            && (f.facts.make.is_some() || f.facts.model.is_some())
        {
            "Camera Photos"
        } else {
            "Other"
        };
        grouped.entry(kind.to_string()).or_default().push(f);
    }
    for (folder, files) in grouped {
        let dest = RelPath::parse(&format!("Sift/Types/{folder}"))?;
        b.add_group(folder.clone(), dest, files, |_| "type.source".into(), false)?;
    }
    b.finish(PlanOptions {
        granularity: None,
        layout: None,
        time_zone: None,
        day_names: BTreeMap::new(),
        gap_hours: None,
        min_files: None,
        date_source: None,
    })
}

fn extension_folder(name: &str) -> String {
    let Some(dot) = name.rfind('.') else {
        return "No extension".into();
    };
    if dot == 0 {
        return "No extension".into();
    }
    let suffix = &name[dot + 1..];
    if suffix.len() >= 1
        && suffix.len() <= 10
        && suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-'))
    {
        suffix.to_ascii_uppercase()
    } else {
        "No extension".into()
    }
}

pub fn create_extension_plan(library: &Library) -> Result<PlanFile> {
    let (files, issues) = source_scan::all_sources(library, false)?;
    let mut b = Builder::new(library, PlanMode::Extension, issues);
    let mut grouped: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for f in files {
        let folder = extension_folder(f.rel.file_name());
        grouped.entry(folder).or_default().push(f);
    }
    for (folder, files) in grouped {
        let dest = RelPath::parse(&format!("Sift/Extensions/{folder}"))?;
        b.add_group(
            folder.clone(),
            dest,
            files,
            |_| "extension.suffix".into(),
            false,
        )?;
    }
    b.finish(PlanOptions {
        granularity: None,
        layout: None,
        time_zone: None,
        day_names: BTreeMap::new(),
        gap_hours: None,
        min_files: None,
        date_source: None,
    })
}

pub fn create_any_files_date_plan(
    library: &Library,
    granularity: Option<Granularity>,
    date_source: FileDateSource,
) -> Result<PlanFile> {
    let mode = if granularity.is_some() {
        PlanMode::AnyFilesDateCalendar
    } else {
        PlanMode::AnyFilesDateSmartDays
    };
    let (files, issues) = source_scan::all_sources(library, false)?;
    let policy = DatePolicy::new(&library.meta().time_zone, None)?;
    let mut b = Builder::new(library, mode, issues);
    let mut no_created = 0usize;
    let mut media_fallback = 0usize;
    let mut entries: Vec<SourceFile> = Vec::new();
    for mut f in files {
        if f.media_kind.is_some() && f.date.is_some() {
            entries.push(f);
            continue;
        }
        let (value, fell_back) =
            probe::file_time_date(&policy, &library.to_absolute(&f.rel), date_source);
        if fell_back {
            no_created += 1;
        }
        if let Some((date, dt)) = value {
            if f.media_kind.is_some() {
                media_fallback += 1;
            }
            f.date = Some(date);
            f.date_source = Some("file_time".into());
            f.datetime = Some(dt);
        } else {
            f.date = None;
            f.date_source = None;
            f.datetime = None;
        }
        entries.push(f);
    }
    if no_created > 0 {
        b.warnings.push(format!(
            "{no_created} files had no created date: modified date used"
        ));
    }
    if media_fallback > 0 {
        b.warnings.push(format!(
            "{media_fallback} photos and videos had no taken date: file date used"
        ));
    }
    if mode == PlanMode::AnyFilesDateCalendar {
        let granularity = granularity.unwrap();
        let mut grouped: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
        for f in entries {
            let label = date_label(f.date.as_deref(), granularity)?;
            grouped.entry(label).or_default().push(f);
        }
        for (label, files) in grouped {
            let dest = RelPath::parse(&format!("Sift/AnyFiles/{label}"))?;
            b.add_group(
                label,
                dest,
                files,
                |f| match f.date_source.as_deref() {
                    Some(s) => format!("date.{}", s.to_ascii_lowercase()),
                    None => "date.undated".into(),
                },
                true,
            )?;
        }
        b.finish(PlanOptions {
            granularity: Some(granularity),
            layout: Some(Layout::Flat),
            time_zone: Some(library.meta().time_zone.clone()),
            day_names: BTreeMap::new(),
            gap_hours: None,
            min_files: None,
            date_source: Some(date_source),
        })
    } else {
        let mut by_date: BTreeMap<Option<String>, Vec<SourceFile>> = BTreeMap::new();
        for f in entries {
            by_date.entry(f.date.clone()).or_default().push(f);
        }
        let mut destinations: BTreeMap<String, (String, RelPath, Vec<SourceFile>)> =
            BTreeMap::new();
        for (date, group_files) in by_date {
            let Some(date) = date else {
                let dest = RelPath::parse("Sift/AnyFiles/SmartDays/No Date")?;
                destinations
                    .entry(dest.as_str().to_string())
                    .or_insert_with(|| ("No Date".into(), dest, Vec::new()))
                    .2
                    .extend(group_files);
                continue;
            };
            let (y, m, d) = dates::parse_ymd(&date).unwrap();
            let month_folder = format!("{y:04}/{m:02}-{}", MONTHS[(m - 1) as usize]);
            let month_rel = RelPath::parse(&format!("Sift/AnyFiles/SmartDays/{month_folder}"))?;
            let prefix = format!("{d:02}-{m:02}-{y:04}");
            let existing = existing_day_folder(library, &month_rel, &prefix);
            let (dest, label) = if let Some((name, dest)) = existing {
                (dest, name)
            } else if group_files.len() >= 3 {
                (month_rel.join(&prefix)?, prefix)
            } else {
                (month_rel.clone(), month_folder)
            };
            destinations
                .entry(dest.as_str().to_string())
                .or_insert_with(|| (label, dest, Vec::new()))
                .2
                .extend(group_files);
        }
        for (_k, (label, dest, files)) in destinations {
            b.add_group(
                label,
                dest,
                files,
                |f| match f.date_source.as_deref() {
                    Some(s) => format!("date.{}", s.to_ascii_lowercase()),
                    None => "date.undated".into(),
                },
                true,
            )?;
        }
        b.finish(PlanOptions {
            granularity: None,
            layout: Some(Layout::Flat),
            time_zone: Some(library.meta().time_zone.clone()),
            day_names: BTreeMap::new(),
            gap_hours: None,
            min_files: None,
            date_source: Some(date_source),
        })
    }
}

pub fn create_plan_for_mode_name(
    library: &Library,
    mode: &str,
    granularity: Option<Granularity>,
    layout: Layout,
    day_names: BTreeMap<String, String>,
    gap_hours: u32,
    min_files: usize,
    date_source: FileDateSource,
) -> Result<PlanFile> {
    match mode {
        "date" | "date.calendar" => {
            let g = granularity.unwrap_or(Granularity::Week);
            create_date_calendar_plan(library, g, layout)
        }
        "date.smart_days" | "date-busy" => create_busy_days_plan(library, layout, day_names),
        "events" => create_events_plan(library, gap_hours, min_files),
        "location" => create_location_plan(library),
        "camera" => create_camera_plan(library),
        "type" => create_type_plan(library),
        "extension" => create_extension_plan(library),
        "any-files-date" | "any_files.date_calendar" => create_any_files_date_plan(
            library,
            Some(granularity.unwrap_or(Granularity::Week)),
            date_source,
        ),
        "any_files.date_smart_days" => create_any_files_date_plan(library, None, date_source),
        _ => bail!(coded(
            ErrorCode::InvalidInput,
            format!("unknown plan mode: {mode}")
        )),
    }
}

pub use crate::modes_one_by_one::*;
