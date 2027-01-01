use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use anyhow::{Result, bail};

use crate::date_policy::DatePolicy;
use crate::dates;
use crate::error::{ErrorCode, coded};
use crate::library::Library;
use crate::naming;
use crate::paths::RelPath;
use crate::plan::{
    FileDateSource, Granularity, Layout, PathScope, PlanAction, PlanFile, PlanGroup, PlanIssue,
    PlanItem, PlanMode, PlanOptions, group_id, item_id, sorted_groups, sorted_items,
};
use crate::probe;
use crate::progress::Progress;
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
        return Ok("No Date".to_string());
    };
    let (y, m, _) = dates::parse_ymd(date).ok_or_else(|| {
        coded(
            ErrorCode::InvalidInput,
            format!("invalid capture date {date}"),
        )
    })?;
    let month = format!("{y:04}/{m:02}-{}", MONTHS[(m - 1) as usize]);
    match granularity {
        Granularity::Year => Ok(format!("{y:04}")),
        Granularity::Month => Ok(month),
        Granularity::Week => dates::week_of_month_parts(date)
            .map(|(_, _, w)| format!("{month}/week-{w}"))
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
    if comps
        .first()
        .is_some_and(|s| matches!(*s, "Undated" | "No Date"))
    {
        count = 1;
    } else if comps
        .first()
        .is_some_and(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        count = 1;
        let new_month = comps.get(count).is_some_and(|s| {
            s.len() >= 3
                && s.as_bytes()[..2].iter().all(u8::is_ascii_digit)
                && s.as_bytes()[2] == b'-'
        });
        if new_month {
            count += 1;
            if comps.get(count).is_some_and(|s| s.starts_with("week-")) {
                count += 1;
            }
        } else if comps.get(count).is_some_and(|s| {
            s.len() == 7
                && s[..4].bytes().all(|b| b.is_ascii_digit())
                && s.as_bytes()[4] == b'-'
                && s[5..].bytes().all(|b| b.is_ascii_digit())
        }) {
            count += 1;
            if comps.get(count).is_some_and(|s| s.starts_with("week-")) {
                count += 1;
            }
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
            editable: false,
            mergeable: false,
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
    granularity: Granularity,
    layout: Layout,
    time_zone: &str,
    date_source: Option<FileDateSource>,
) -> PlanOptions {
    PlanOptions {
        granularity: Some(granularity),
        layout: Some(layout),
        time_zone: Some(time_zone.to_string()),
        date_source,
    }
}

pub fn create_date_calendar_plan(
    library: &Library,
    granularity: Granularity,
    layout: Layout,
) -> Result<PlanFile> {
    create_date_calendar_plan_with_progress(library, granularity, layout, None)
}

fn create_date_calendar_plan_with_progress(
    library: &Library,
    granularity: Granularity,
    layout: Layout,
    progress: Option<&Progress>,
) -> Result<PlanFile> {
    let (files, issues) = source_scan::media_sources_with_progress(library, progress)?;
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
        let destination = RelPath::parse(&label)?;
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
                let tail = if let Some(under) = file.rel.as_str().strip_prefix("") {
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
        granularity,
        layout,
        &library.meta().time_zone,
        None,
    ))
}

pub fn create_any_files_date_plan(
    library: &Library,
    granularity: Granularity,
    date_source: FileDateSource,
) -> Result<PlanFile> {
    create_any_files_date_plan_with_progress(library, granularity, date_source, None)
}

fn create_any_files_date_plan_with_progress(
    library: &Library,
    granularity: Granularity,
    date_source: FileDateSource,
    progress: Option<&Progress>,
) -> Result<PlanFile> {
    let mode = PlanMode::AnyFilesDateCalendar;
    let (files, issues) = source_scan::all_sources_with_progress(library, progress)?;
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
    let mut grouped: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for f in entries {
        let label = date_label(f.date.as_deref(), granularity)?;
        grouped.entry(label).or_default().push(f);
    }
    for (label, files) in grouped {
        let dest = RelPath::parse(&label)?;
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
    b.finish(date_options(
        granularity,
        Layout::Flat,
        &library.meta().time_zone,
        Some(date_source),
    ))
}

pub fn create_plan_for_mode_name(
    library: &Library,
    mode: &str,
    granularity: Option<Granularity>,
    layout: Layout,
    date_source: FileDateSource,
) -> Result<PlanFile> {
    create_plan_for_mode_name_with_progress(library, mode, granularity, layout, date_source, None)
}

pub fn create_plan_for_mode_name_with_progress(
    library: &Library,
    mode: &str,
    granularity: Option<Granularity>,
    layout: Layout,
    date_source: FileDateSource,
    progress: Option<&Progress>,
) -> Result<PlanFile> {
    if let Some(progress) = progress {
        progress.check_cancel()?;
    }
    match mode {
        "date" | "date.calendar" => {
            let g = granularity.unwrap_or(Granularity::Week);
            create_date_calendar_plan_with_progress(library, g, layout, progress)
        }
        "any-files-date" | "any_files.date_calendar" => create_any_files_date_plan_with_progress(
            library,
            granularity.unwrap_or(Granularity::Week),
            date_source,
            progress,
        ),
        _ => bail!(coded(
            ErrorCode::InvalidInput,
            format!("unknown plan mode: {mode}")
        )),
    }
}
