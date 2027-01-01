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
    /// Some(true) removes exact copies through the embedded clean body.
    /// Some(false) keeps them as ordinary sorting moves.
    pub remove_exact_duplicates: Option<bool>,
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
        let allowed = mode.allows_destination(item.destination.as_str());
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
    let cleanup_sources: HashSet<RelPath> = plan
        .clean
        .as_ref()
        .map(|clean| clean.items.iter().map(|item| item.source.clone()).collect())
        .unwrap_or_default();
    if let Some(remove) = req.remove_exact_duplicates {
        if plan.clean.is_none() {
            bail!(coded(
                ErrorCode::InvalidInput,
                "this plan has no exact-duplicate cleanup"
            ));
        }
        for item in &mut plan.items {
            if !cleanup_sources.contains(&item.source) {
                continue;
            }
            if remove {
                item.action = PlanAction::Exclude;
                item.reason = "duplicate.cleanup".to_string();
            } else if item.reason == "duplicate.cleanup" {
                item.action = if item.source == item.destination {
                    PlanAction::InPlace
                } else {
                    PlanAction::Move
                };
                item.reason = "duplicate.kept".to_string();
            }
        }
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
    // Cleanup-managed copies cannot be re-included while cleanup is active.
    if plan.exact_cleanup_active() {
        for item in &mut plan.items {
            if cleanup_sources.contains(&item.source) {
                item.action = PlanAction::Exclude;
                item.reason = "duplicate.cleanup".to_string();
            }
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
        let name = naming::clean_component(new_name);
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
                format!("group name already exists: {name}")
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

    recalc_group_counts(&mut plan);
    revalidate(library, &mut plan)?;
    sorted_groups(&mut plan.groups);
    plan.seal()?;
    plan.validate_shape()?;
    Ok(plan)
}
