use anyhow::Result;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

use crate::journal::{OperationRecord, read_entries, read_operations};
use crate::library::Library;
use crate::plan::{PlanAction, PlanFile, PlanKind, load_stored_plan};

#[derive(Debug, Clone, Serialize)]
pub struct HistoryOperation {
    pub op_id: String,
    pub kind: String,
    pub mode: Option<String>,
    pub plan_id: String,
    pub plan_digest: String,
    pub state: String,
    pub revision: u64,
    pub started: String,
    pub finished: Option<String>,
    pub counts: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryItem {
    pub item_id: String,
    pub source: String,
    pub destination: String,
    pub content_hash: String,
    pub size: u64,
    pub kind: String,
    pub capture_date: Option<String>,
    pub capture_source: Option<String>,
    pub action: PlanAction,
    pub status: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryDetail {
    pub operation: HistoryOperation,
    pub items: Vec<HistoryItem>,
}

fn plan_kind(kind: PlanKind) -> &'static str {
    match kind {
        PlanKind::Sort => "sort",
        PlanKind::Dedup => "dedup",
        PlanKind::Clean => "clean",
        PlanKind::Undo => "undo",
    }
}

fn summary(library: &Library, record: &OperationRecord) -> Result<HistoryOperation> {
    let plan = load_stored_plan(library, &record.plan_id)?;
    Ok(HistoryOperation {
        op_id: record.op_id.clone(),
        kind: plan_kind(plan.kind).to_string(),
        mode: plan.mode.map(|m| m.as_str().to_string()),
        plan_id: record.plan_id.clone(),
        plan_digest: record.plan_digest.clone(),
        state: record.state.clone(),
        revision: record.revision,
        started: record.started.clone(),
        finished: record.finished.clone(),
        counts: record.counts.clone(),
    })
}

fn latest_operations(library: &Library) -> Result<Vec<(u64, OperationRecord)>> {
    let records = read_operations(library)?;
    let mut latest: HashMap<String, (u64, OperationRecord)> = HashMap::new();
    for record in records {
        let seq = record.seq;
        let op = record.op_id.clone();
        let replace = latest.get(&op).is_none_or(|(max, _)| seq > *max);
        if replace {
            latest.insert(op, (seq, record));
        }
    }
    let mut out: Vec<_> = latest.into_values().collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(out)
}

pub fn list(library: &Library) -> Result<Vec<HistoryOperation>> {
    let mut out = Vec::new();
    for (_, record) in latest_operations(library)? {
        if record.plan_id.is_empty() || record.kind == "empty_trash" {
            continue;
        }
        out.push(summary(library, &record)?);
    }
    Ok(out)
}

pub fn detail(library: &Library, op_id: &str) -> Result<HistoryDetail> {
    let (_, record) = latest_operations(library)?
        .into_iter()
        .find(|(_, record)| record.op_id == op_id)
        .ok_or_else(|| {
            crate::error::coded(
                crate::error::ErrorCode::NotFound,
                format!("operation {op_id} not found"),
            )
        })?;
    let plan: PlanFile = load_stored_plan(library, &record.plan_id)?;
    let results: HashMap<String, (String, Option<String>)> = read_entries(library)?
        .into_iter()
        .filter(|entry| entry.op_id == op_id && entry.phase == "result")
        .map(|entry| {
            (
                entry.item_id,
                (
                    entry.status.unwrap_or_else(|| "unknown".to_string()),
                    entry.error,
                ),
            )
        })
        .collect();
    let items = plan
        .items
        .iter()
        .map(|item| {
            let (status, error) = results
                .get(&item.item_id)
                .cloned()
                .unwrap_or_else(|| ("pending".to_string(), None));
            HistoryItem {
                item_id: item.item_id.clone(),
                source: item.source.as_str().to_string(),
                destination: item.destination.as_str().to_string(),
                content_hash: item.content_hash.clone(),
                size: item.size,
                kind: item.kind.clone(),
                capture_date: item.capture_date.clone(),
                capture_source: item.capture_source.clone(),
                action: item.action,
                status,
                error,
            }
        })
        .collect();
    Ok(HistoryDetail {
        operation: summary(library, &record)?,
        items,
    })
}
