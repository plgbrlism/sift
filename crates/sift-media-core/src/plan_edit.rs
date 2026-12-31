use anyhow::{Result, bail};
use std::collections::{HashMap, HashSet};
use std::fs;

use crate::error::{ErrorCode, coded};
use crate::library::Library;
use crate::naming;
use crate::paths::RelPath;
use crate::plan::{
    PlanAction, PlanFile, PlanGroup, PlanItem, PlanStatus, group_id, replace_plan, sorted_groups,
};
use crate::plan_apply::resolve_plan;

#[derive(Debug, Default)]
pub struct EditRequest {
    pub exclude: Vec<String>,
    pub include: Vec<String>,
    pub skip_groups: Vec<String>,
    pub unskip_groups: Vec<String>,
    pub rename_groups: Vec<(String, String)>,
    pub merge_groups: Vec<(Vec<String>, String)>,
    pub split_groups: Vec<String>,
    pub day_names: Vec<(String, Option<String>)>,
}

fn find_item_mut<'a>(plan: &'a mut PlanFile, id: &str) -> Result<&'a mut PlanItem> {
    plan.items
        .iter_mut()
        .find(|i| i.item_id == id)
        .ok_or_else(|| coded(ErrorCode::NotFound, format!("plan item {id} not found")))
}

fn find_group_mut<'a>(plan: &'a mut PlanFile, id: &str) -> Result<&'a mut PlanGroup> {
    plan.groups
        .iter_mut()
        .find(|g| g.group_id == id)
        .ok_or_else(|| coded(ErrorCode::NotFound, format!("plan group {id} not found")))
}

fn destination_blocked(library: &Library, item: &PlanItem) -> Result<Option<(PlanAction, String)>> {
    let abs = library.to_absolute(&item.destination);
    match fs::symlink_metadata(&abs) {
        Ok(meta) if !meta.file_type().is_file() => {
            return Ok(Some((
                PlanAction::Blocked,
                format!("destination is not a regular file: {}", item.destination),
            )));
        }
        Ok(_) => {
            let actual = crate::scan::hash_file(&abs)
                .map(|h| format!("blake3:{h}"))
                .unwrap_or_default();
            if actual == item.content_hash {
                return Ok(Some((PlanAction::Skip, "already_present".to_string())));
            }
            return Ok(Some((
                PlanAction::Blocked,
                format!("destination occupied: {}", item.destination),
            )));
        }
        Err(_) => {}
    }
    Ok(None)
}

fn event_default_from_items(plan: &PlanFile, gid: &str) -> String {
    if let Some(item) = plan
        .items
        .iter()
        .filter(|i| i.group_id.as_deref() == Some(gid))
        .min_by(|a, b| {
            a.capture_datetime
                .cmp(&b.capture_datetime)
                .then_with(|| a.source.cmp(&b.source))
        })
    {
        if let Some(date) = item.capture_date.as_deref() {
            if let Some((y, m, d)) = crate::dates::parse_ymd(date) {
                return format!("Event {d:02}-{m:02}-{y:04}");
            }
        }
    }
    "Event".to_string()
}

fn split_event(plan: &mut PlanFile, gid: &str) -> Result<()> {
    if plan.mode != Some(crate::plan::PlanMode::Events) {
        bail!(coded(ErrorCode::InvalidInput, "split is only for Events"));
    }
    let gi = plan
        .groups
        .iter()
        .position(|g| g.group_id == gid)
        .ok_or_else(|| coded(ErrorCode::NotFound, format!("plan group {gid} not found")))?;
    let mut rows: Vec<(String, usize)> = plan
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.group_id.as_deref() == Some(gid))
        .map(|(idx, i)| (i.capture_datetime.clone().unwrap_or_default(), idx))
        .collect();
    rows.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| plan.items[a.1].source.cmp(&plan.items[b.1].source))
    });
    if rows.len() < 2 {
        bail!(coded(
            ErrorCode::Conflict,
            "event needs at least two dated files to split"
        ));
    }
    let mut best_gap = 0i64;
    let mut cut = 0usize;
    for i in 0..rows.len() - 1 {
        let a = local_dt_secs(&rows[i].0);
        let b = local_dt_secs(&rows[i + 1].0);
        let Some(gap) = a.zip(b).map(|(x, y)| y - x) else {
            continue;
        };
        if gap > best_gap {
            best_gap = gap;
            cut = i + 1;
        }
    }
    if cut == 0 || best_gap <= 0 {
        bail!(coded(ErrorCode::Conflict, "event has no time gap to split"));
    }
    let right: Vec<usize> = rows[cut..].iter().map(|r| r.1).collect();
    let first_date = plan.items[right[0]]
        .capture_date
        .clone()
        .unwrap_or_default();
    let (y, m, d) = crate::dates::parse_ymd(&first_date)
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "split event has no valid date"))?;
    let base = format!("Event {d:02}-{m:02}-{y:04}");
    let mut name = base.clone();
    let mut n = 2;
    while plan
        .groups
        .iter()
        .any(|g| g.destination.folded() == format!("sift/events/{}", naming::fold(&name)))
    {
        name = format!("{base} ({n})");
        n += 1;
    }
    let dest = RelPath::parse(&format!("Sift/Events/{name}"))?;
    let gid2 = group_id(
        &plan.library_id,
        crate::plan::PlanMode::Events,
        &dest,
        &name,
    );
    for idx in right {
        plan.items[idx].group_id = Some(gid2.clone());
        plan.items[idx].destination = dest.join(plan.items[idx].destination.file_name())?;
    }
    plan.groups.push(PlanGroup {
        group_id: gid2,
        label: name,
        destination: dest,
        editable: true,
        mergeable: true,
        item_count: 0,
    });
    let _ = gi;
    Ok(())
}

fn local_dt_secs(dt: &str) -> Option<i64> {
    if dt.len() < 19 {
        return None;
    }
    let (y, m, d) = crate::dates::parse_ymd(&dt[..10])?;
    let h = dt[11..13].parse::<i64>().ok()?;
    let mi = dt[14..16].parse::<i64>().ok()?;
    let s = dt[17..19].parse::<i64>().ok()?;
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146097 + doe - 719468) * 86400 + h * 3600 + mi * 60 + s)
}

/// Revalidate item actions after an edit and refresh warning summaries.
fn revalidate(library: &Library, plan: &mut PlanFile) -> Result<()> {
    let mode = plan
        .mode
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "plan has no mode"))?;
    let mut reserved: HashMap<String, String> = HashMap::new();
    let mut warnings = Vec::new();
    for item in &mut plan.items {
        if matches!(item.action, PlanAction::Skip | PlanAction::Exclude) {
            continue;
        }
        let allowed = item.destination.as_str().starts_with(mode.tree_prefix());
        if !allowed {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!(
                    "edited destination is outside the mode tree: {}",
                    item.destination
                )
            ));
        }
        if item.source == item.destination {
            item.action = PlanAction::InPlace;
            continue;
        }
        if reserved.contains_key(&item.destination.folded()) {
            item.action = PlanAction::Blocked;
            let msg = format!("duplicate destination in plan: {}", item.destination);
            item.warnings = vec![msg.clone()];
            warnings.push(msg);
            continue;
        }
        reserved.insert(item.destination.folded(), item.source.as_str().to_string());
        match destination_blocked(library, item)? {
            Some((action, message)) => {
                item.action = action;
                if action == PlanAction::Blocked {
                    item.warnings = vec![message.clone()];
                    warnings.push(message);
                } else {
                    item.warnings.clear();
                }
            }
            None => {
                item.action = PlanAction::Move;
                item.warnings.clear();
            }
        }
    }
    warnings.sort();
    warnings.dedup();
    plan.warnings = warnings;
    Ok(())
}

fn recalc_group_counts(plan: &mut PlanFile) {
    for group in &mut plan.groups {
        group.item_count = plan
            .items
            .iter()
            .filter(|i| i.group_id.as_deref() == Some(group.group_id.as_str()))
            .count();
    }
}

pub fn preview_edit(library: &Library, target: &str, req: &EditRequest) -> Result<PlanFile> {
    edited_plan(library, target, req)
}

pub fn edit_plan(library: &Library, target: &str, req: &EditRequest) -> Result<PlanFile> {
    let plan = edited_plan(library, target, req)?;
    replace_plan(library, &plan)?;
    Ok(plan)
}

fn edited_plan(library: &Library, target: &str, req: &EditRequest) -> Result<PlanFile> {
    let mut plan = resolve_plan(library, target)?;
    if plan.status != PlanStatus::Sealed {
        bail!(coded(
            ErrorCode::Conflict,
            format!("plan {} is not sealed; it cannot be edited", plan.plan_id)
        ));
    }
    let current = library.read_revision()?;
    if current != plan.base_revision {
        bail!(coded(
            ErrorCode::SourceChanged,
            "plan is stale; refresh it before editing"
        ));
    }
    for id in &req.exclude {
        find_item_mut(&mut plan, id)?.action = PlanAction::Exclude;
    }
    for id in &req.include {
        let item = find_item_mut(&mut plan, id)?;
        if item.action == PlanAction::Exclude {
            item.action = if item.source == item.destination {
                PlanAction::InPlace
            } else {
                PlanAction::Move
            };
        }
    }
    for gid in &req.skip_groups {
        find_group_mut(&mut plan, gid)?;
        for item in &mut plan.items {
            if item.group_id.as_deref() == Some(gid.as_str()) && item.action != PlanAction::Exclude
            {
                item.action = PlanAction::Skip;
                item.warnings.clear();
            }
        }
    }
    for gid in &req.unskip_groups {
        find_group_mut(&mut plan, gid)?;
        for item in &mut plan.items {
            if item.group_id.as_deref() == Some(gid.as_str()) && item.action == PlanAction::Skip {
                item.action = PlanAction::Move;
            }
        }
    }
    for (gid, new_name) in &req.rename_groups {
        let idx = plan
            .groups
            .iter()
            .position(|g| g.group_id == *gid)
            .ok_or_else(|| coded(ErrorCode::NotFound, format!("plan group {gid} not found")))?;
        let default = event_default_from_items(&plan, gid);
        let cleaned = naming::clean_component(new_name);
        let name = if plan.mode == Some(crate::plan::PlanMode::Events) {
            naming::escape_event_name(new_name, &default)
        } else {
            cleaned
        };
        let parent = plan.groups[idx]
            .destination
            .parent()
            .ok_or_else(|| coded(ErrorCode::InvalidInput, "group has no parent"))?;
        let new_dest = parent.join(&name)?;
        if plan
            .groups
            .iter()
            .enumerate()
            .any(|(i, g)| i != idx && g.destination.folded() == new_dest.folded())
        {
            bail!(coded(
                ErrorCode::Conflict,
                format!("event name already exists: {name}")
            ));
        }
        let old_gid = plan.groups[idx].group_id.clone();
        let new_gid = group_id(&plan.library_id, plan.mode.unwrap(), &new_dest, &name);
        plan.groups[idx].group_id = new_gid.clone();
        plan.groups[idx].label = name;
        plan.groups[idx].destination = new_dest.clone();
        for item in &mut plan.items {
            if item.group_id.as_deref() == Some(old_gid.as_str()) {
                item.group_id = Some(new_gid.clone());
                item.destination = new_dest.join(item.destination.file_name())?;
            }
        }
    }
    for gid in &req.split_groups {
        split_event(&mut plan, gid)?;
    }
    for (gids, new_name) in &req.merge_groups {
        for gid in gids {
            let g = plan
                .groups
                .iter()
                .find(|g| g.group_id == *gid)
                .ok_or_else(|| coded(ErrorCode::NotFound, format!("plan group {gid} not found")))?;
            if !g.mergeable {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "this group cannot be merged"
                ));
            }
        }
        let name = naming::escape_event_name(new_name, "Event");
        if name.as_str().contains('/') {
            bail!(coded(
                ErrorCode::InvalidInput,
                "group name must be one folder name"
            ));
        }
        if gids.len() < 2 {
            bail!(coded(
                ErrorCode::InvalidInput,
                "merge needs at least two group ids"
            ));
        }
        let first = plan
            .groups
            .iter()
            .find(|g| g.group_id == gids[0])
            .ok_or_else(|| {
                coded(
                    ErrorCode::NotFound,
                    format!("plan group {} not found", gids[0]),
                )
            })?;
        let parent = first
            .destination
            .parent()
            .ok_or_else(|| coded(ErrorCode::InvalidInput, "cannot merge root-level groups"))?;
        let new_dest = parent.join(&name)?;
        let merge_set: HashSet<&str> = gids.iter().map(String::as_str).collect();
        if plan.groups.iter().any(|g| {
            !merge_set.contains(g.group_id.as_str()) && g.destination.folded() == new_dest.folded()
        }) {
            bail!(coded(
                ErrorCode::Conflict,
                format!("event name already exists: {name}")
            ));
        }
        let first_id = gids[0].clone();
        for item in &mut plan.items {
            if let Some(gid) = item.group_id.as_deref()
                && merge_set.contains(gid)
            {
                let fname = item.destination.file_name().to_string();
                item.group_id = Some(first_id.clone());
                item.destination = new_dest.join(&fname)?;
            }
        }
        plan.groups
            .retain(|g| g.group_id == first_id || !merge_set.contains(g.group_id.as_str()));
        let new_gid = group_id(&plan.library_id, plan.mode.unwrap(), &new_dest, &name);
        let first_ref = first_id.clone();
        if let Some(group) = plan.groups.iter_mut().find(|g| g.group_id == first_ref) {
            group.group_id = new_gid.clone();
            group.destination = new_dest;
            group.label = name;
            for item in &mut plan.items {
                if item.group_id.as_deref() == Some(first_ref.as_str()) {
                    item.group_id = Some(new_gid.clone());
                }
            }
        }
    }
    if !req.day_names.is_empty() {
        if plan.mode != Some(crate::plan::PlanMode::DateSmartDays) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "day names are only for Busy days"
            ));
        }
        for (date, value) in &req.day_names {
            let Some((y, m, d)) = crate::dates::parse_ymd(date) else {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!("invalid day-name date: {date}")
                ));
            };
            match value {
                Some(name) if !name.trim().is_empty() => {
                    plan.options
                        .as_mut()
                        .unwrap()
                        .day_names
                        .insert(date.clone(), name.clone());
                }
                _ => {
                    plan.options.as_mut().unwrap().day_names.remove(date);
                }
            }
            let prefix = format!("{d:02}-{m:02}-{y:04}");
            let mut updates = Vec::new();
            for (gi, g) in plan.groups.iter().enumerate() {
                let has_date = plan.items.iter().any(|i| {
                    i.group_id.as_deref() == Some(g.group_id.as_str())
                        && i.capture_date.as_deref() == Some(date.as_str())
                });
                if !has_date {
                    continue;
                }
                let folder = g.destination.file_name();
                let is_day = folder == prefix || folder.starts_with(&format!("{prefix} "));
                if !is_day {
                    continue;
                }
                let abs = library.to_absolute(&g.destination);
                if fs::symlink_metadata(&abs).is_ok() {
                    continue;
                }
                let parent = g.destination.parent().unwrap();
                let folder_name = match value {
                    Some(name) if !name.trim().is_empty() => naming::fit_with_prefix(&prefix, name),
                    _ => prefix.clone(),
                };
                let dest = parent.join(&folder_name)?;
                updates.push((gi, folder_name, dest));
            }
            for (gi, label, dest) in updates {
                let old_gid = plan.groups[gi].group_id.clone();
                let new_gid = group_id(
                    &library.meta().library_id,
                    crate::plan::PlanMode::DateSmartDays,
                    &dest,
                    &label,
                );
                plan.groups[gi].group_id = new_gid.clone();
                plan.groups[gi].label = label;
                plan.groups[gi].destination = dest.clone();
                for item in &mut plan.items {
                    if item.group_id.as_deref() == Some(old_gid.as_str()) {
                        item.group_id = Some(new_gid.clone());
                        item.destination = dest.join(item.destination.file_name())?;
                    }
                }
            }
        }
    }

    recalc_group_counts(&mut plan);
    revalidate(library, &mut plan)?;
    sorted_groups(&mut plan.groups);
    plan.seal()?;
    plan.validate_shape()?;
    Ok(plan)
}
