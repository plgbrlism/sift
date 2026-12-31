use anyhow::{Result, bail};
use std::collections::{HashMap, HashSet};
use std::fs;

use crate::error::{ErrorCode, coded};
use crate::library::Library;
use crate::paths::RelPath;
use crate::plan::{
    PlanAction, PlanFile, PlanGroup, PlanItem, PlanMode, PlanStatus, replace_plan, sorted_groups,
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
        let allowed = match mode {
            PlanMode::DateCalendar => item.destination.as_str().starts_with("Sift/Dates/"),
            PlanMode::DateSmartDays => item
                .destination
                .as_str()
                .starts_with("Sift/Dates/SmartDays/"),
        };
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
        let name = RelPath::parse(new_name)?;
        if name.as_str().contains('/') {
            bail!(coded(
                ErrorCode::InvalidInput,
                "group name must be one folder name"
            ));
        }
        let index = plan
            .groups
            .iter()
            .position(|g| g.group_id == *gid)
            .ok_or_else(|| coded(ErrorCode::NotFound, format!("plan group {gid} not found")))?;
        let old_dest = plan.groups[index].destination.clone();
        let new_dest = match old_dest.parent() {
            Some(parent) => parent.join(name.as_str())?,
            None => RelPath::parse(name.as_str())?,
        };
        plan.groups[index].label = name.as_str().to_string();
        plan.groups[index].destination = new_dest.clone();
        for item in &mut plan.items {
            if item.group_id.as_deref() == Some(gid.as_str()) {
                item.destination = new_dest.join(item.destination.file_name())?;
            }
        }
    }
    for (gids, new_name) in &req.merge_groups {
        let name = RelPath::parse(new_name)?;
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
        let new_dest = parent.join(name.as_str())?;
        let first_id = gids[0].clone();
        let merge_set: HashSet<&str> = gids.iter().map(String::as_str).collect();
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
        if let Some(group) = plan.groups.iter_mut().find(|g| g.group_id == first_id) {
            group.destination = new_dest;
            group.label = name.as_str().to_string();
        }
    }
    recalc_group_counts(&mut plan);
    revalidate(library, &mut plan)?;
    sorted_groups(&mut plan.groups);
    plan.seal()?;
    plan.validate_shape()?;
    Ok(plan)
}
