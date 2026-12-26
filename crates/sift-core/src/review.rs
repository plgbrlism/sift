use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::dedup::{FileRef, Group, Plan};
use crate::error::{ErrorCode, coded};
use crate::fsutil;

pub fn group_id(group: &Group) -> String {
    let mut h = blake3::Hasher::new();
    h.update(group.kind.as_bytes());
    h.update(b"\n");
    h.update(group.keeper.path.as_bytes());
    h.update(b"\n");
    for c in &group.copies {
        h.update(c.path.as_bytes());
        h.update(b"\n");
    }
    let hex = h.finalize().to_hex();
    format!("g-{}", &hex[..12])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionGroup {
    pub id: String,
    pub kind: String,
    pub keeper: String,
    pub copies: Vec<String>,
    #[serde(default)]
    pub decision: String,
    #[serde(default)]
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewGroup {
    pub id: String,
    pub kind: String,
    pub keeper: FileRef,
    pub copies: Vec<FileRef>,
    pub review_only: bool,
    pub remove: Vec<String>,
}

pub const DECISIONS_VERSION: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionsFile {
    #[serde(default = "decisions_version")]
    pub version: u32,
    #[serde(default)]
    pub plan_digest: String,
    pub groups: Vec<DecisionGroup>,
}

fn decisions_version() -> u32 {
    DECISIONS_VERSION
}

#[derive(Debug, Clone)]
pub struct Decisions {
    pub version: u32,
    pub approved: HashSet<String>,
}

pub fn read_decisions(path: &Path, plan: &Plan) -> Result<Decisions> {
    let text =
        fs::read_to_string(path).with_context(|| format!("read decisions {}", path.display()))?;
    let decisions: DecisionsFile = serde_json::from_str(&text)
        .with_context(|| format!("parse decisions {}", path.display()))?;
    if decisions.version != DECISIONS_VERSION {
        return Err(coded(
            ErrorCode::SourceChanged,
            format!(
                "unsupported decisions version {} in {}; expected {}; regenerate review decisions",
                decisions.version,
                path.display(),
                DECISIONS_VERSION
            ),
        ));
    }
    plan.validate_static()?;
    if decisions.plan_digest.is_empty() || decisions.plan_digest != plan.digest {
        return Err(coded(
            ErrorCode::SourceChanged,
            format!(
                "decisions in {} do not match the current dedup plan digest; regenerate review decisions",
                path.display()
            ),
        ));
    }
    let by_id: HashMap<String, &Group> = plan.groups.iter().map(|g| (group_id(g), g)).collect();
    let mut approved = HashSet::new();
    for d in &decisions.groups {
        let Some(current) = by_id.get(&d.id) else {
            return Err(coded(
                ErrorCode::SourceChanged,
                format!(
                    "decision group {} is not in the current dedup plan; regenerate review decisions",
                    d.id
                ),
            ));
        };
        let current_copies: Vec<String> = current.copies.iter().map(|c| c.path.clone()).collect();
        if current.kind != d.kind || current.keeper.path != d.keeper || current_copies != d.copies {
            return Err(coded(
                ErrorCode::SourceChanged,
                format!(
                    "decision group {} does not match the current dedup plan; regenerate review decisions",
                    d.id
                ),
            ));
        }
        for copy in &d.remove {
            if copy == &d.keeper || !current_copies.contains(copy) {
                return Err(coded(
                    ErrorCode::InvalidInput,
                    format!("decision group {} has invalid remove path", d.id),
                ));
            }
            approved.insert(copy.clone());
        }
        match d.decision.as_str() {
            "" | "reject" => {}
            "approve" => {
                approved.extend(current_copies.iter().cloned());
            }
            other => {
                return Err(coded(
                    ErrorCode::InvalidInput,
                    format!(
                        "unknown decision {other:?} for group {} (expected approve or reject)",
                        d.id
                    ),
                ));
            }
        }
    }
    Ok(Decisions {
        version: decisions.version,
        approved,
    })
}

/// Load approved copy paths from a decisions file, validating against the current plan.
pub fn approved_copies(path: &Path, plan: &Plan) -> Result<HashSet<String>> {
    Ok(read_decisions(path, plan)?.approved)
}

/// Load all duplicate groups with current per-copy decisions.
pub fn load_review_groups(plan_path: &Path, decisions_path: &Path) -> Result<Vec<ReviewGroup>> {
    let text = fs::read_to_string(plan_path)
        .with_context(|| format!("read plan {}", plan_path.display()))?;
    let plan: Plan = serde_json::from_str(&text)
        .with_context(|| format!("parse plan {}", plan_path.display()))?;
    let decisions = if decisions_path.is_file() {
        Some(read_decisions(decisions_path, &plan)?)
    } else {
        None
    };
    let mut groups = Vec::with_capacity(plan.groups.len());
    for group in &plan.groups {
        let id = group_id(group);
        let remove = decisions
            .as_ref()
            .map(|d| {
                let copies: Vec<String> = group.copies.iter().map(|c| c.path.clone()).collect();
                if d.version >= 2 {
                    copies
                        .into_iter()
                        .filter(|path| d.approved.contains(path))
                        .collect()
                } else {
                    copies
                        .into_iter()
                        .filter(|path| d.approved.contains(path))
                        .collect()
                }
            })
            .unwrap_or_default();
        groups.push(ReviewGroup {
            id,
            kind: group.kind.clone(),
            keeper: group.keeper.clone(),
            copies: group.copies.clone(),
            review_only: group.review_only,
            remove,
        });
    }
    Ok(groups)
}

/// Save per-copy review decisions atomically as schema version 3 bound to the plan digest.
pub fn save_review_decisions(path: &Path, groups: &[DecisionGroup], plan: &Plan) -> Result<()> {
    plan.validate_static()?;
    let mut clean = Vec::with_capacity(groups.len());
    for group in groups {
        let mut remove = Vec::new();
        for path in &group.remove {
            if *path != group.keeper && group.copies.contains(path) && !remove.contains(path) {
                remove.push(path.clone());
            }
        }
        clean.push(DecisionGroup {
            id: group.id.clone(),
            kind: group.kind.clone(),
            keeper: group.keeper.clone(),
            copies: group.copies.clone(),
            decision: String::new(),
            remove,
        });
    }
    let file = DecisionsFile {
        version: DECISIONS_VERSION,
        plan_digest: plan.digest.clone(),
        groups: clean,
    };
    let body = format!(
        "{}
",
        serde_json::to_string_pretty(&file)?
    );
    fsutil::atomic_write(path, body.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dedup::{FileRef, Group};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-review-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn group(a: &str, b: &str) -> Group {
        Group {
            kind: "similar".into(),
            hash: "x".into(),
            keeper: FileRef {
                path: a.into(),
                size: 3,
                mtime_ns: 0,
                hash: "ha".into(),
            },
            copies: vec![FileRef {
                path: b.into(),
                size: 3,
                mtime_ns: 0,
                hash: "hb".into(),
            }],
            review_only: true,
        }
    }

    fn plan() -> Plan {
        let mut plan = Plan {
            kinds: vec!["similar".into()],
            groups: vec![group("/p/a.jpg", "/p/b.jpg")],
            ..Default::default()
        };
        plan.seal(Vec::new());
        plan
    }

    #[test]
    fn approved_copies_validates_plan_and_decisions() {
        let dir = tmpdir("decisions");
        let plan = plan();
        let id = group_id(&plan.groups[0]);
        let digest = &plan.digest;
        let decisions = serde_json::json!({
            "version": 3,
            "plan_digest": digest,
            "groups": [{
                "id": id,
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "approve"
            }]
        });
        let path = dir.join("review.decisions.json");
        fs::write(&path, serde_json::to_string(&decisions).unwrap()).unwrap();
        let approved = approved_copies(&path, &plan).unwrap();
        assert!(approved.contains("/p/b.jpg"));
        assert_eq!(approved.len(), 1);

        let rejected = serde_json::json!({
            "version": 3,
            "plan_digest": digest,
            "groups": [{
                "id": id,
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "reject"
            }]
        });
        fs::write(&path, serde_json::to_string(&rejected).unwrap()).unwrap();
        assert!(approved_copies(&path, &plan).unwrap().is_empty());

        let stale = serde_json::json!({
            "version": 3,
            "plan_digest": digest,
            "groups": [{
                "id": "g-000000000000",
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "approve"
            }]
        });
        fs::write(&path, serde_json::to_string(&stale).unwrap()).unwrap();
        assert!(approved_copies(&path, &plan).is_err());

        let bad = serde_json::json!({
            "version": 3,
            "plan_digest": digest,
            "groups": [{
                "id": id,
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "maybe"
            }]
        });
        fs::write(&path, serde_json::to_string(&bad).unwrap()).unwrap();
        assert!(approved_copies(&path, &plan).is_err());

        let wrong_digest = serde_json::json!({
            "version": 3,
            "plan_digest": "other-plan",
            "groups": [{
                "id": id,
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "approve"
            }]
        });
        fs::write(&path, serde_json::to_string(&wrong_digest).unwrap()).unwrap();
        assert!(approved_copies(&path, &plan).is_err());

        let old_version = serde_json::json!({
            "version": 2,
            "plan_digest": digest,
            "groups": [{
                "id": id,
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "approve"
            }]
        });
        fs::write(&path, serde_json::to_string(&old_version).unwrap()).unwrap();
        assert!(approved_copies(&path, &plan).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn per_copy_decisions_save_and_validate() {
        let dir = tmpdir("v3");
        let plan = plan();
        let id = group_id(&plan.groups[0]);
        let path = dir.join("review.decisions.json");
        save_review_decisions(
            &path,
            &[DecisionGroup {
                id: id.clone(),
                kind: "similar".into(),
                keeper: "/p/a.jpg".into(),
                copies: vec!["/p/b.jpg".into()],
                decision: String::new(),
                remove: vec!["/p/b.jpg".into()],
            }],
            &plan,
        )
        .unwrap();
        let approved = approved_copies(&path, &plan).unwrap();
        assert!(approved.contains("/p/b.jpg"));
        save_review_decisions(
            &path,
            &[DecisionGroup {
                id,
                kind: "similar".into(),
                keeper: "/p/a.jpg".into(),
                copies: vec!["/p/b.jpg".into()],
                decision: String::new(),
                remove: vec![],
            }],
            &plan,
        )
        .unwrap();
        assert!(approved_copies(&path, &plan).unwrap().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }
}
