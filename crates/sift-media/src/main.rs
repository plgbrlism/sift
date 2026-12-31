use anyhow::{Result, bail};
use clap::Parser;
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sift_media_core::error::{ErrorCode, ErrorRecord, error_code};
use sift_media_core::history;
use sift_media_core::library::{Library, inspect_library};
use sift_media_core::library_scan::scan_library;
use sift_media_core::modes::create_plan_for_mode_name;
use sift_media_core::modes_one_by_one::OneByOneSession;

fn cache_dir_for(cli: &Cli) -> Result<PathBuf> {
    if let Some(path) = &cli.cache_dir {
        return Ok(path.clone());
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return Ok(PathBuf::from(xdg).join("sift"));
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        return Ok(PathBuf::from(home).join(".cache/sift"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA")
        && !local.is_empty()
    {
        return Ok(PathBuf::from(local).join("sift/cache"));
    }
    Ok(std::env::temp_dir().join("sift-cache"))
}
use sift_media_core::plan::{
    FileDateSource, Granularity, Layout, PlanAction, PlanFile, PlanStatus, load_plan_file,
    load_stored_plan, replace_plan, store_new_plan,
};
use sift_media_core::plan_apply::apply_plan;
use sift_media_core::plan_edit::{EditRequest, edit_plan};
use sift_media_core::undo_plan::prepare_undo;

const ENVELOPE_SCHEMA_VERSION: u32 = 1;
const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
const EXIT_OK: i32 = 0;
const EXIT_ERROR: i32 = 1;
const EXIT_USAGE: i32 = 2;
const EXIT_PARTIAL: i32 = 3;
const EXIT_CONFLICT: i32 = 4;

mod cli;
mod style;
use cli::*;

static OP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn new_cli_op_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = OP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("op-{}-{}-{}", std::process::id(), nanos, seq)
}

#[derive(Serialize)]
struct Envelope<T: Serialize> {
    schema_version: u32,
    cli_version: &'static str,
    command: String,
    operation_id: String,
    ok: bool,
    partial: bool,
    errors: Vec<ErrorRecord>,
    warnings: Vec<String>,
    data: T,
}

impl<T: Serialize> Envelope<T> {
    fn new(command: &str, data: T, errors: Vec<ErrorRecord>, warnings: Vec<String>) -> Self {
        let ok = errors.is_empty();
        Self {
            schema_version: ENVELOPE_SCHEMA_VERSION,
            cli_version: CLI_VERSION,
            command: command.into(),
            operation_id: new_cli_op_id(),
            ok,
            partial: !ok,
            errors,
            warnings,
            data,
        }
    }
}

fn apply_errors_from_data(data: &serde_json::Value) -> Vec<ErrorRecord> {
    let report = if data.get("operation_id").is_some() && data.get("state").is_some() {
        data
    } else if let Some(nested) = data.get("apply")
        && nested.get("operation_id").is_some()
        && nested.get("state").is_some()
    {
        nested
    } else {
        return Vec::new();
    };
    let failed = report.get("failed").and_then(|v| v.as_u64()).unwrap_or(0);
    let state = report.get("state").and_then(|v| v.as_str()).unwrap_or("");
    let item_failure = matches!(state, "partial" | "failed" | "stopped");
    if failed == 0 && !item_failure {
        return Vec::new();
    }
    let errors: Vec<ErrorRecord> = report
        .get("errors")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| serde_json::from_value(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default();
    if errors.is_empty() {
        vec![ErrorRecord::new(
            ErrorCode::Internal,
            "apply",
            "",
            format!("apply finished with state {state}"),
        )]
    } else {
        errors
    }
}

impl Envelope<serde_json::Value> {
    fn fatal(command: &str, code: ErrorCode, error: String) -> Self {
        Self {
            schema_version: ENVELOPE_SCHEMA_VERSION,
            cli_version: CLI_VERSION,
            command: command.into(),
            operation_id: new_cli_op_id(),
            ok: false,
            partial: false,
            errors: vec![ErrorRecord::new(code, "fatal", "", error)],
            warnings: Vec::new(),
            data: serde_json::Value::Null,
        }
    }
}

fn exit_code_for_error(code: ErrorCode) -> i32 {
    match code {
        ErrorCode::Conflict | ErrorCode::SourceChanged | ErrorCode::SourceMissing => EXIT_CONFLICT,
        ErrorCode::InvalidInput => EXIT_USAGE,
        _ => EXIT_ERROR,
    }
}

fn command_name(cli: &Cli) -> &'static str {
    match &cli.command {
        Command::Library { command } => match command {
            LibraryCommand::Init { .. } => "library init",
            LibraryCommand::Info => "library info",
            LibraryCommand::Validate => "library validate",
            LibraryCommand::SetTimeZone { .. } => "library set-time-zone",
        },
        Command::Plan { command } => match command {
            PlanCommand::Create { .. } => "plan create",
            PlanCommand::List => "plan list",
            PlanCommand::Show { .. } => "plan show",
            PlanCommand::Items { .. } => "plan items",
            PlanCommand::Edit { .. } => "plan edit",
            PlanCommand::Apply { .. } => "plan apply",
            PlanCommand::Discard { .. } => "plan discard",
        },
        Command::Scan => "scan",
        Command::History { .. } => "history",
        Command::Undo { .. } => "undo",
        Command::OneByOne { .. } => "one-by-one",
        Command::Dates { .. } => "dates",
        Command::Sort { .. } => "sort",
        Command::Run { .. } => "run",
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        if p.exists() {
            p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
        } else {
            std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
        }
    };
    norm(a) == norm(b)
}

fn selected_library(cli: &Cli, positional: Option<&Path>) -> Result<PathBuf> {
    let mut chosen: Option<PathBuf> = None;
    for candidate in [cli.library.as_deref(), cli.root.as_deref(), positional] {
        let Some(path) = candidate else { continue };
        if let Some(existing) = &chosen {
            if !same_path(existing, path) {
                bail!(sift_media_core::error::coded(
                    ErrorCode::InvalidInput,
                    format!(
                        "library root arguments differ: {} and {}",
                        existing.display(),
                        path.display()
                    )
                ));
            }
        } else {
            chosen = Some(path.to_path_buf());
        }
    }
    chosen.ok_or_else(|| {
        sift_media_core::error::coded(
            ErrorCode::InvalidInput,
            "select one library with --library DIR, SIFT_LIBRARY, or the positional root",
        )
    })
}

fn question_cli(cli: &Cli) -> Result<PathBuf> {
    if let (Some(a), Some(b)) = (&cli.library, &cli.root)
        && !same_path(a, b)
    {
        bail!(sift_media_core::error::coded(
            ErrorCode::InvalidInput,
            "--library and --root name different libraries"
        ));
    }
    cli.library
        .clone()
        .or_else(|| cli.root.clone())
        .ok_or_else(|| {
            sift_media_core::error::coded(
                ErrorCode::InvalidInput,
                "this command needs --library DIR or SIFT_LIBRARY",
            )
        })
}

fn granularity(value: CliGranularity) -> Option<Granularity> {
    match value {
        CliGranularity::Year => Some(Granularity::Year),
        CliGranularity::Month => Some(Granularity::Month),
        CliGranularity::Week => Some(Granularity::Week),
        CliGranularity::SmartDays => None,
    }
}

fn layout(value: CliLayout) -> Layout {
    match value {
        CliLayout::Flat => Layout::Flat,
        CliLayout::Preserve => Layout::Preserve,
    }
}

fn parse_day_names(values: &[String]) -> Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for value in values {
        let Some((date, name)) = value.split_once('=') else {
            bail!(sift_media_core::error::coded(
                ErrorCode::InvalidInput,
                format!("--day-name expects DATE=NAME, got {value}")
            ));
        };
        map.insert(date.to_string(), name.to_string());
    }
    Ok(map)
}

fn cli_date_source(value: CliDateSource) -> FileDateSource {
    match value {
        CliDateSource::Modified => FileDateSource::Modified,
        CliDateSource::Created => FileDateSource::Created,
    }
}

fn plan_create_mode(mode: &str, granularity: CliGranularity) -> Result<String> {
    match mode {
        "date" | "date.calendar" => {
            if matches!(granularity, CliGranularity::SmartDays) {
                if mode == "date.calendar" {
                    bail!(sift_media_core::error::coded(
                        ErrorCode::InvalidInput,
                        "date.calendar does not accept smart-days granularity"
                    ));
                }
                Ok("date.smart_days".into())
            } else {
                Ok("date.calendar".into())
            }
        }
        "date.smart_days" | "date-busy" => Ok("date.smart_days".into()),
        "events" | "location" | "camera" | "type" | "extension" => Ok(mode.into()),
        "any-files-date" => {
            if matches!(granularity, CliGranularity::SmartDays) {
                Ok("any_files.date_smart_days".into())
            } else {
                Ok("any_files.date_calendar".into())
            }
        }
        "any_files.date_calendar" | "any_files.date_smart_days" => Ok(mode.into()),
        _ => bail!(sift_media_core::error::coded(
            ErrorCode::InvalidInput,
            format!("unknown plan create mode: {mode}")
        )),
    }
}

fn create_plan_full(
    library: &Library,
    mode: &str,
    g: CliGranularity,
    l: CliLayout,
    day_name: &[String],
    gap_hours: u32,
    min_files: usize,
    date_source: CliDateSource,
) -> Result<PlanFile> {
    let names = if day_name.is_empty() {
        BTreeMap::new()
    } else {
        parse_day_names(day_name)?
    };
    let actual = plan_create_mode(mode, g)?;
    if matches!(
        actual.as_str(),
        "events" | "location" | "camera" | "type" | "extension"
    ) && !names.is_empty()
    {
        bail!(sift_media_core::error::coded(
            ErrorCode::InvalidInput,
            "day names are only for Busy days"
        ));
    }
    if actual.starts_with("any_files.") && !names.is_empty() {
        bail!(sift_media_core::error::coded(
            ErrorCode::InvalidInput,
            "Date, all files does not accept day names"
        ));
    }
    if actual == "date.calendar" && !names.is_empty() {
        bail!(sift_media_core::error::coded(
            ErrorCode::InvalidInput,
            "date.calendar does not accept day names"
        ));
    }
    if actual.starts_with("any_files.") && matches!(l, CliLayout::Preserve) {
        bail!(sift_media_core::error::coded(
            ErrorCode::InvalidInput,
            "Date, all files supports only flat layout"
        ));
    }
    create_plan_for_mode_name(
        library,
        &actual,
        granularity(g),
        layout(l),
        names,
        gap_hours,
        min_files,
        cli_date_source(date_source),
    )
}

fn create_plan(
    library: &Library,
    value: CliGranularity,
    layout_value: CliLayout,
    day_name_values: &[String],
) -> Result<PlanFile> {
    create_plan_full(
        library,
        "date",
        value,
        layout_value,
        day_name_values,
        6,
        10,
        CliDateSource::Modified,
    )
}

fn plan_summary(plan: &PlanFile, path: Option<&Path>) -> serde_json::Value {
    let mut counts = serde_json::Map::new();
    for action in [
        PlanAction::Move,
        PlanAction::Copy,
        PlanAction::Link,
        PlanAction::RemoveCopy,
        PlanAction::RemoveLink,
        PlanAction::Skip,
        PlanAction::Exclude,
        PlanAction::InPlace,
        PlanAction::Blocked,
    ] {
        let n = plan.items.iter().filter(|i| i.action == action).count();
        let key = match action {
            PlanAction::Move => "move",
            PlanAction::Copy => "copy",
            PlanAction::Link => "link",
            PlanAction::RemoveCopy => "remove_copy",
            PlanAction::RemoveLink => "remove_link",
            PlanAction::Skip => "skip",
            PlanAction::Exclude => "exclude",
            PlanAction::InPlace => "in_place",
            PlanAction::Blocked => "blocked",
        };
        counts.insert(key.into(), json!(n));
    }
    let mut value = json!({
        "plan_id": plan.plan_id,
        "kind": plan.kind,
        "mode": plan.mode.map(|m| m.as_str()),
        "digest": plan.digest,
        "base_revision": plan.base_revision,
        "library_id": plan.library_id,
        "status": plan.status,
        "groups": plan.groups.len(),
        "items": plan.items.len(),
        "actions": counts,
        "warnings": plan.warnings,
    });
    if let Some(path) = path {
        value["plan_path"] = json!(path.display().to_string());
    }
    value
}

fn now_plan_path(library: &Library, plan: &PlanFile) -> Result<PathBuf> {
    library.plan_path(&plan.plan_id)
}

fn display_plan(library: &Library, target: &str) -> Result<PlanFile> {
    let path = Path::new(target);
    if path.is_file() || target.ends_with(".json") {
        load_plan_file(path)
    } else {
        load_stored_plan(library, target)
    }
}

fn execute(cli: &Cli) -> Result<serde_json::Value> {
    match &cli.command {
        Command::Library { command } => match command {
            LibraryCommand::Init {
                dir,
                name,
                time_zone,
            } => {
                if let Some(global) = &cli.library
                    && !same_path(global, dir)
                {
                    bail!(sift_media_core::error::coded(
                        ErrorCode::InvalidInput,
                        "--library must match the init directory"
                    ));
                }
                let meta = Library::init(dir, name.as_deref(), time_zone)?;
                Ok(json!({ "library": meta, "root": dir.display().to_string() }))
            }
            LibraryCommand::Info => {
                let info = inspect_library(&question_cli(cli)?)?;
                Ok(serde_json::to_value(info)?)
            }
            LibraryCommand::Validate => {
                let lib = Library::open(&question_cli(cli)?)?;
                let revision = lib.read_revision()?;
                Ok(json!({
                    "valid": true,
                    "library_id": lib.meta().library_id,
                    "schema_version": lib.meta().schema_version,
                    "revision": revision,
                }))
            }
            LibraryCommand::SetTimeZone { zone } => {
                let mut lib = Library::open_for_write(&question_cli(cli)?)?;
                lib.update_time_zone(zone)?;
                Ok(json!({ "library": lib.meta(), "revision": lib.read_revision()? }))
            }
        },
        Command::Plan { command } => match command {
            PlanCommand::Create {
                mode,
                granularity: g,
                layout: l,
                day_name,
                gap_hours,
                min_files,
                date_source,
            } => {
                let lib = Library::open_for_write(&question_cli(cli)?)?;
                let plan = create_plan_full(
                    &lib,
                    mode,
                    *g,
                    *l,
                    day_name,
                    *gap_hours,
                    *min_files,
                    *date_source,
                )?;
                store_new_plan(&lib, &plan)?;
                let path = now_plan_path(&lib, &plan)?;
                Ok(plan_summary(&plan, Some(&path)))
            }
            PlanCommand::List => {
                let lib = Library::open(&question_cli(cli)?)?;
                let dir = lib.plans_dir();
                let mut plans = Vec::new();
                if dir.is_dir() {
                    let mut paths: Vec<_> = fs::read_dir(&dir)?
                        .filter_map(|e| e.ok())
                        .map(|e| e.path())
                        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
                        .collect();
                    paths.sort();
                    for path in paths {
                        let plan = load_plan_file(&path)?;
                        plans.push(plan_summary(&plan, Some(&path)));
                    }
                }
                Ok(json!({ "plans": plans }))
            }
            PlanCommand::Show { plan } => {
                let lib = Library::open(&question_cli(cli)?)?;
                let plan = display_plan(&lib, plan)?;
                let path = lib.plan_path(&plan.plan_id).ok();
                let mut summary = plan_summary(&plan, path.as_deref());
                summary["groups"] = json!(
                    plan.groups
                        .iter()
                        .take(50)
                        .map(|g| json!({
                            "group_id": g.group_id,
                            "label": g.label,
                            "destination": g.destination,
                            "item_count": g.item_count,
                            "editable": g.editable,
                            "mergeable": g.mergeable,
                        }))
                        .collect::<Vec<_>>()
                );
                summary["groups_truncated"] = json!(plan.groups.len() > 50);
                Ok(summary)
            }
            PlanCommand::Items {
                plan,
                group,
                limit,
                cursor,
            } => {
                let lib = Library::open(&question_cli(cli)?)?;
                let plan = display_plan(&lib, plan)?;
                let all: Vec<_> = plan
                    .items
                    .iter()
                    .filter(|i| {
                        group
                            .as_deref()
                            .is_none_or(|g| i.group_id.as_deref() == Some(g))
                    })
                    .collect();
                let total = all.len();
                let start = (*cursor).min(total);
                let end = start.saturating_add((*limit).min(500)).min(total);
                let items = all[start..end]
                    .iter()
                    .map(serde_json::to_value)
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                let next = (end < total).then_some(end);
                Ok(json!({
                    "plan_id": plan.plan_id,
                    "total": total,
                    "cursor": cursor,
                    "next_cursor": next,
                    "items": items,
                }))
            }
            PlanCommand::Edit {
                plan,
                exclude,
                include,
                skip_group,
                unskip_group,
                rename_group,
                merge_groups,
                name,
                split_group,
                day_name,
                clear_day_name,
            } => {
                let lib = Library::open_for_write(&question_cli(cli)?)?;
                if rename_group.len() % 2 != 0 {
                    bail!(sift_media_core::error::coded(
                        ErrorCode::InvalidInput,
                        "--rename-group needs GROUP_ID and NAME"
                    ));
                }
                let mut renames = Vec::new();
                for pair in rename_group.chunks(2) {
                    renames.push((pair[0].clone(), pair[1].clone()));
                }
                let mut merges = Vec::new();
                if !merge_groups.is_empty() {
                    let Some(name) = name else {
                        bail!(sift_media_core::error::coded(
                            ErrorCode::InvalidInput,
                            "--merge-groups needs --name"
                        ));
                    };
                    merges.push((merge_groups.clone(), name.clone()));
                }
                if day_name.len() % 2 != 0 {
                    bail!(sift_media_core::error::coded(
                        ErrorCode::InvalidInput,
                        "--day-name needs DATE and NAME"
                    ));
                }
                let mut day_edits: Vec<(String, Option<String>)> = Vec::new();
                for pair in day_name.chunks(2) {
                    day_edits.push((pair[0].clone(), Some(pair[1].clone())));
                }
                for date in clear_day_name {
                    day_edits.push((date.clone(), None));
                }
                let req = EditRequest {
                    exclude: exclude.clone(),
                    include: include.clone(),
                    skip_groups: skip_group.clone(),
                    unskip_groups: unskip_group.clone(),
                    rename_groups: renames,
                    merge_groups: merges,
                    split_groups: split_group.clone(),
                    day_names: day_edits,
                };
                let updated = edit_plan(&lib, plan, &req)?;
                let path = now_plan_path(&lib, &updated)?;
                Ok(plan_summary(&updated, Some(&path)))
            }
            PlanCommand::Apply { plan } => {
                let lib = Library::open_for_write(&question_cli(cli)?)?;
                let report = apply_plan(&lib, plan)?;
                Ok(serde_json::to_value(report)?)
            }
            PlanCommand::Discard { plan } => {
                let lib = Library::open_for_write(&question_cli(cli)?)?;
                let mut p = load_stored_plan(&lib, plan)?;
                if p.status != PlanStatus::Sealed {
                    bail!(sift_media_core::error::coded(
                        ErrorCode::Conflict,
                        format!(
                            "plan {} cannot be discarded from status {:?}",
                            p.plan_id, p.status
                        )
                    ));
                }
                p.status = PlanStatus::Discarded;
                replace_plan(&lib, &p)?;
                let path = now_plan_path(&lib, &p)?;
                Ok(plan_summary(&p, Some(&path)))
            }
        },
        Command::Scan => {
            let lib = Library::open_for_write(&question_cli(cli)?)?;
            let cache_dir = cache_dir_for(cli)?;
            Ok(serde_json::to_value(scan_library(&lib, &cache_dir)?)?)
        }
        Command::History { limit } => {
            let lib = Library::open(&question_cli(cli)?)?;
            let operations: Vec<_> = history::list(&lib)?
                .into_iter()
                .take((*limit).min(500))
                .collect();
            Ok(json!({ "operations": operations }))
        }
        Command::Undo { op, dry_run } => {
            let lib = Library::open_for_write(&question_cli(cli)?)?;
            let (original_op, plan) = prepare_undo(&lib, op.as_deref())?;
            if *dry_run {
                let summary = plan_summary(&plan, Some(&now_plan_path(&lib, &plan)?));
                return Ok(json!({ "plan": summary, "undo_of": original_op }));
            }
            let report = apply_plan(&lib, &plan.plan_id)?;
            Ok(json!({ "undo_of": original_op, "apply": report }))
        }
        Command::OneByOne {
            include_sorted,
            target,
        } => {
            use std::io::{IsTerminal, Write as _};
            if cli.no_input || !std::io::stdin().is_terminal() {
                bail!(sift_media_core::error::coded(
                    ErrorCode::InvalidInput,
                    "one-by-one is interactive and requires a terminal"
                ));
            }
            let mut parsed = Vec::new();
            for pair in target {
                let Some((name, path)) = pair.split_once('=') else {
                    bail!(sift_media_core::error::coded(
                        ErrorCode::InvalidInput,
                        format!("--target expects NAME=PATH, got {pair}")
                    ));
                };
                parsed.push((name.to_string(), path.to_string()));
            }
            let lib = Library::open_for_write(&question_cli(cli)?)?;
            let mut session = OneByOneSession::new(lib, *include_sorted, parsed)?;
            eprintln!(
                "One by one: {} file(s). Commands: next, back, target NAME, not-needed, undo, done, quit",
                session.len()
            );
            loop {
                let Some(rel) = session.current().cloned() else {
                    eprintln!("All looked at. Type done.");
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line)?;
                    let _ = session.done()?;
                    break;
                };
                eprintln!("[{}] {} ({} here)", session.index() + 1, rel, session.len());
                eprint!("> ");
                std::io::stderr().flush().ok();
                let mut line = String::new();
                if std::io::stdin().read_line(&mut line)? == 0 {
                    let _ = session.done()?;
                    break;
                }
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                if line == "next" {
                    if !session.next() {
                        eprintln!("That was the last file.");
                    }
                } else if line == "back" {
                    if !session.back() {
                        eprintln!("Already at first file.");
                    }
                } else if let Some(name) = line.strip_prefix("target ") {
                    match session.move_to(Some(name.trim()), false) {
                        Ok(o) if o.moved => eprintln!("Moved to {}", o.destination),
                        Ok(o) => eprintln!("Already there: {}", o.destination),
                        Err(e) => eprintln!("Move failed: {e}"),
                    }
                } else if line == "not-needed" {
                    match session.move_to(None, true) {
                        Ok(o) if o.moved => eprintln!("Moved to {}", o.destination),
                        Ok(o) => eprintln!("Already there: {}", o.destination),
                        Err(e) => eprintln!("Move failed: {e}"),
                    }
                } else if line == "undo" {
                    match session.undo_last() {
                        Ok(Some(p)) => eprintln!("Put back at {p}"),
                        Ok(None) => eprintln!("Nothing to undo."),
                        Err(e) => eprintln!("Undo failed: {e}"),
                    }
                } else if line == "done" || line == "quit" {
                    let _ = session.done()?;
                    break;
                } else {
                    eprintln!("Unknown command: {line}");
                }
            }
            let op = session.operation_id();
            Ok(json!({ "operation_id": op, "moved": session.live_count() }))
        }
        Command::Dates {
            granularity: g,
            layout: l,
            day_name,
            plan,
            apply,
        } => {
            let lib = Library::open_for_write(&question_cli(cli)?)?;
            if let Some(target) = plan {
                if *apply {
                    let report = apply_plan(&lib, target)?;
                    return Ok(serde_json::to_value(report)?);
                }
                let p = display_plan(&lib, target)?;
                return Ok(plan_summary(&p, now_plan_path(&lib, &p).ok().as_deref()));
            }
            let p = create_plan(&lib, *g, *l, day_name)?;
            store_new_plan(&lib, &p)?;
            let summary = plan_summary(&p, Some(&now_plan_path(&lib, &p)?));
            if *apply {
                let report = apply_plan(&lib, &p.plan_id)?;
                Ok(json!({ "plan": summary, "apply": report }))
            } else {
                Ok(summary)
            }
        }
        Command::Sort {
            root,
            granularity: g,
            layout: l,
            day_name,
            apply,
        }
        | Command::Run {
            root,
            granularity: g,
            layout: l,
            day_name,
            apply,
        } => {
            let path = selected_library(cli, root.as_deref())?;
            let lib = Library::open_for_write(&path)?;
            let p = create_plan(&lib, *g, *l, day_name)?;
            store_new_plan(&lib, &p)?;
            let summary = plan_summary(&p, Some(&now_plan_path(&lib, &p)?));
            if *apply {
                let report = apply_plan(&lib, &p.plan_id)?;
                Ok(json!({ "plan": summary, "apply": report }))
            } else {
                Ok(summary)
            }
        }
    }
}

fn emit_error(json_mode: bool, command: &str, err: &anyhow::Error) {
    let code = error_code(err);
    if json_mode {
        let env = Envelope::fatal(command, code, err.to_string());
        if let Ok(text) = serde_json::to_string_pretty(&env) {
            println!("{text}");
        }
    } else {
        style::error_record(&ErrorRecord::new(code, "command", "", err.to_string()));
    }
}

fn human_summary(data: &serde_json::Value) {
    let plan = data.get("plan").unwrap_or(data);
    if let Some(id) = plan.get("plan_id").and_then(|v| v.as_str()) {
        let items = plan.get("items").and_then(|v| v.as_u64()).unwrap_or(0);
        println!("Plan {id} sealed ({items} items).");
        if let Some(digest) = plan.get("digest").and_then(|v| v.as_str()) {
            println!("Digest: {digest}");
        }
        return;
    }
    if let Some(op) = data.get("operation_id").and_then(|v| v.as_str()) {
        let failed = data.get("failed").and_then(|v| v.as_u64()).unwrap_or(0);
        if failed == 0 {
            println!("Operation {op} finished.");
        } else {
            println!("Operation {op} finished with {failed} failed item(s).");
        }
        if let Some(state) = data.get("state").and_then(|v| v.as_str()) {
            println!("State: {state}");
        }
        return;
    }
    println!("{}", serde_json::to_string_pretty(data).unwrap_or_default());
}

fn legacy_argument_error(raw: &[String]) -> Option<String> {
    let removed = ["--out", "--state-dir", "--data-dir", "--catalog"];
    for arg in raw.iter().take_while(|a| a.as_str() != "--") {
        for flag in removed {
            if arg == flag || arg.starts_with(&format!("{flag}=")) {
                return Some(format!(
                    "{flag} was removed; use one library with --library DIR and Sift/.sift state"
                ));
            }
        }
    }
    for var in ["SIFT_OUT", "SIFT_STATE_DIR", "SIFT_DATA_DIR"] {
        if std::env::var_os(var).is_some() {
            return Some(format!(
                "{var} was removed; use SIFT_LIBRARY with one library root"
            ));
        }
    }
    None
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let raw_json = raw_args.iter().any(|a| a == "--json");
    style::init(style::mode_from_args(&raw_args), raw_json);
    if let Some(message) = legacy_argument_error(&raw_args) {
        if raw_json {
            let env = Envelope::fatal("sift", ErrorCode::InvalidInput, message.clone());
            println!("{}", serde_json::to_string_pretty(&env).unwrap());
        } else {
            eprintln!("sift: {message}");
        }
        std::process::exit(EXIT_USAGE);
    }
    let cli = match Cli::try_parse_from(
        std::iter::once("sift".to_string()).chain(raw_args.iter().cloned()),
    ) {
        Ok(cli) => cli,
        Err(e) => {
            let code = e.exit_code();
            if raw_json && code != 0 {
                let env = Envelope::fatal("sift", ErrorCode::InvalidInput, e.render().to_string());
                if let Ok(text) = serde_json::to_string_pretty(&env) {
                    println!("{text}");
                }
                std::process::exit(EXIT_USAGE);
            }
            let _ = e.print();
            std::process::exit(code);
        }
    };
    let command = command_name(&cli);
    match execute(&cli) {
        Ok(data) => {
            let errors = apply_errors_from_data(&data);
            let partial = !errors.is_empty();
            let warnings = data
                .get("warnings")
                .and_then(|v| v.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let env = Envelope::new(command, data, errors, warnings);
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&env).unwrap());
            } else {
                human_summary(&env.data);
                for error in &env.errors {
                    style::error_record(error);
                }
            }
            std::process::exit(if partial { EXIT_PARTIAL } else { EXIT_OK });
        }
        Err(err) => {
            let code = error_code(&err);
            emit_error(cli.json, command, &err);
            std::process::exit(exit_code_for_error(code));
        }
    }
}
