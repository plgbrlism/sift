use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionState {
    Keep,
    Remove,
    #[default]
    Undecided,
}

impl DecisionState {
    pub fn as_str(self) -> &'static str {
        match self {
            DecisionState::Keep => "keep",
            DecisionState::Remove => "remove",
            DecisionState::Undecided => "undecided",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyDecision {
    pub path: String,
    #[serde(default)]
    pub state: DecisionState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionGroup {
    pub id: String,
    pub kind: String,
    pub keeper: String,
    pub copies: Vec<String>,
    #[serde(default)]
    pub states: Vec<CopyDecision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewGroup {
    pub id: String,
    pub kind: String,
    pub keeper: FileRef,
    pub copies: Vec<FileRef>,
    pub review_only: bool,
    #[serde(default)]
    pub states: Vec<CopyDecision>,
}

pub const DECISIONS_VERSION: u32 = 4;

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

fn recovery_help(path: &Path) -> String {
    format!(
        "run `sift review keep|remove <GROUP_ID>` to back up {} and start fresh from the current plan",
        path.display()
    )
}

fn backup_invalid_decisions(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("review.decisions.json");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..1000u32 {
        let candidate = parent.join(format!(
            "{base}.bak.{nanos}-{}-{attempt}",
            std::process::id()
        ));
        if !candidate.exists() {
            fs::rename(path, &candidate).with_context(|| {
                format!(
                    "back up decisions {} -> {}",
                    path.display(),
                    candidate.display()
                )
            })?;
            return Ok(candidate);
        }
    }
    anyhow::bail!(
        "could not choose a unique backup path for {}",
        path.display()
    )
}

#[derive(Debug, Clone)]
pub struct Decisions {
    pub version: u32,
    pub states: HashMap<String, DecisionState>,
}

fn merge_state(map: &mut HashMap<String, DecisionState>, path: &str, state: DecisionState) {
    use DecisionState::*;
    let merged = match (map.get(path).copied().unwrap_or(Undecided), state) {
        (Keep, _) | (_, Keep) => Keep,
        (Remove, _) | (_, Remove) => Remove,
        _ => Undecided,
    };
    map.insert(path.to_string(), merged);
}

pub fn read_decisions(path: &Path, plan: &Plan) -> Result<Decisions> {
    let text =
        fs::read_to_string(path).with_context(|| format!("read decisions {}", path.display()))?;
    let decisions: DecisionsFile = serde_json::from_str(&text).map_err(|e| {
        coded(
            ErrorCode::SourceChanged,
            format!(
                "invalid decisions in {}: {e}; {}",
                path.display(),
                recovery_help(path)
            ),
        )
    })?;
    if decisions.version != DECISIONS_VERSION {
        return Err(coded(
            ErrorCode::SourceChanged,
            format!(
                "unsupported decisions version {} in {}; expected {}; {}",
                decisions.version,
                path.display(),
                DECISIONS_VERSION,
                recovery_help(path)
            ),
        ));
    }
    plan.validate_static()?;
    if decisions.plan_digest.is_empty() || decisions.plan_digest != plan.digest {
        return Err(coded(
            ErrorCode::SourceChanged,
            format!(
                "decisions in {} do not match the current dedup plan digest; {}",
                path.display(),
                recovery_help(path)
            ),
        ));
    }
    let by_id: HashMap<String, &Group> = plan.groups.iter().map(|g| (group_id(g), g)).collect();
    let mut states = HashMap::new();
    for d in &decisions.groups {
        let Some(current) = by_id.get(&d.id) else {
            return Err(coded(
                ErrorCode::SourceChanged,
                format!(
                    "decision group {} is not in the current dedup plan; {}",
                    d.id,
                    recovery_help(path)
                ),
            ));
        };
        let current_copies: Vec<String> = current.copies.iter().map(|c| c.path.clone()).collect();
        if current.kind != d.kind || current.keeper.path != d.keeper || current_copies != d.copies {
            return Err(coded(
                ErrorCode::SourceChanged,
                format!(
                    "decision group {} does not match the current dedup plan; {}",
                    d.id,
                    recovery_help(path)
                ),
            ));
        }
        for entry in &d.states {
            if entry.path == current.keeper.path || !current_copies.contains(&entry.path) {
                return Err(coded(
                    ErrorCode::InvalidInput,
                    format!(
                        "decision group {} has invalid state path {}",
                        d.id, entry.path
                    ),
                ));
            }
            merge_state(&mut states, &entry.path, entry.state);
        }
    }
    Ok(Decisions {
        version: decisions.version,
        states,
    })
}

pub fn load_decisions(path: &Path, plan: &Plan) -> Result<Option<Decisions>> {
    if path.is_file() {
        Ok(Some(read_decisions(path, plan)?))
    } else {
        Ok(None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyAction {
    Keep,
    Remove,
}

#[derive(Debug, Clone)]
pub struct ActionPolicy {
    keepers: HashSet<String>,
    exact_copies: HashSet<String>,
    non_exact_copies: HashSet<String>,
    states: HashMap<String, DecisionState>,
}

impl ActionPolicy {
    pub fn new(plan: &Plan, decisions: Option<&Decisions>) -> Self {
        let mut keepers = HashSet::new();
        let mut exact_copies = HashSet::new();
        let mut non_exact_copies = HashSet::new();
        for group in &plan.groups {
            keepers.insert(group.keeper.path.clone());
            for copy in &group.copies {
                if crate::dedup::can_auto_act(&group.kind) {
                    exact_copies.insert(copy.path.clone());
                } else {
                    non_exact_copies.insert(copy.path.clone());
                }
            }
        }
        Self {
            keepers,
            exact_copies,
            non_exact_copies,
            states: decisions.map(|d| d.states.clone()).unwrap_or_default(),
        }
    }

    pub fn is_protected_keeper(&self, path: &str) -> bool {
        self.keepers.contains(path)
    }

    pub fn action(&self, path: &str) -> CopyAction {
        if self.is_protected_keeper(path) {
            return CopyAction::Keep;
        }
        match self
            .states
            .get(path)
            .copied()
            .unwrap_or(DecisionState::Undecided)
        {
            DecisionState::Keep => CopyAction::Keep,
            DecisionState::Remove => CopyAction::Remove,
            DecisionState::Undecided => {
                if self.exact_copies.contains(path) {
                    CopyAction::Remove
                } else {
                    CopyAction::Keep
                }
            }
        }
    }

    pub fn should_remove(&self, path: &str) -> bool {
        self.action(path) == CopyAction::Remove
    }

    pub fn removable_paths(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        for path in self.exact_copies.iter().chain(self.non_exact_copies.iter()) {
            if self.should_remove(path) {
                out.insert(path.clone());
            }
        }
        out
    }
}

fn load_plan(plan_path: &Path) -> Result<Plan> {
    let text = fs::read_to_string(plan_path)
        .with_context(|| format!("read plan {}", plan_path.display()))?;
    let plan: Plan = serde_json::from_str(&text)
        .with_context(|| format!("parse plan {}", plan_path.display()))?;
    plan.validate_static()?;
    Ok(plan)
}

fn groups_from_decisions(plan: &Plan, decisions: Option<&Decisions>) -> Vec<ReviewGroup> {
    let mut groups = Vec::with_capacity(plan.groups.len());
    for group in &plan.groups {
        let id = group_id(group);
        let states = group
            .copies
            .iter()
            .map(|copy| CopyDecision {
                path: copy.path.clone(),
                state: decisions
                    .as_ref()
                    .and_then(|d| d.states.get(&copy.path).copied())
                    .unwrap_or(DecisionState::Undecided),
            })
            .collect();
        groups.push(ReviewGroup {
            id,
            kind: group.kind.clone(),
            keeper: group.keeper.clone(),
            copies: group.copies.clone(),
            review_only: group.review_only,
            states,
        });
    }
    groups
}

/// Load all duplicate groups with current per-copy decisions (strict).
pub fn load_review_groups(plan_path: &Path, decisions_path: &Path) -> Result<Vec<ReviewGroup>> {
    let plan = load_plan(plan_path)?;
    let decisions = load_decisions(decisions_path, &plan)?;
    Ok(groups_from_decisions(&plan, decisions.as_ref()))
}

/// Review listing: stale/old/corrupt decisions warn and show undecided without modifying the file.
pub fn load_review_groups_lenient(
    plan_path: &Path,
    decisions_path: &Path,
) -> Result<(Vec<ReviewGroup>, Vec<String>)> {
    let plan = load_plan(plan_path)?;
    let mut warnings = Vec::new();
    let decisions = if decisions_path.is_file() {
        match read_decisions(decisions_path, &plan) {
            Ok(d) => Some(d),
            Err(e) => {
                warnings.push(format!(
                    "ignoring {}: {e}; showing undecided states; {}",
                    decisions_path.display(),
                    recovery_help(decisions_path)
                ));
                None
            }
        }
    } else {
        None
    };
    Ok((groups_from_decisions(&plan, decisions.as_ref()), warnings))
}

/// Review update: stale/old/corrupt decisions are backed up, warned, and replaced by fresh undecided groups.
pub fn load_review_groups_for_update(
    plan_path: &Path,
    decisions_path: &Path,
) -> Result<(Vec<ReviewGroup>, Vec<String>)> {
    let plan = load_plan(plan_path)?;
    let mut warnings = Vec::new();
    let decisions = if decisions_path.is_file() {
        match read_decisions(decisions_path, &plan) {
            Ok(d) => Some(d),
            Err(e) => {
                let backup = backup_invalid_decisions(decisions_path)?;
                warnings.push(format!(
                    "review decisions were stale or invalid ({e}); backed up to {} and starting fresh from the current plan",
                    backup.display()
                ));
                None
            }
        }
    } else {
        None
    };
    Ok((groups_from_decisions(&plan, decisions.as_ref()), warnings))
}

/// Save per-copy review decisions atomically as schema version 4 bound to the plan digest.
pub fn save_review_decisions(path: &Path, groups: &[DecisionGroup], plan: &Plan) -> Result<()> {
    plan.validate_static()?;
    let mut clean = Vec::with_capacity(groups.len());
    for group in groups {
        let mut state_map: HashMap<&str, DecisionState> = HashMap::new();
        for entry in &group.states {
            if entry.path == group.keeper || !group.copies.contains(&entry.path) {
                return Err(coded(
                    ErrorCode::InvalidInput,
                    format!(
                        "decision group {} has invalid state path {}",
                        group.id, entry.path
                    ),
                ));
            }
            merge_state_map(&mut state_map, &entry.path, entry.state);
        }
        let states = group
            .copies
            .iter()
            .map(|path| CopyDecision {
                path: path.clone(),
                state: state_map
                    .get(path.as_str())
                    .copied()
                    .unwrap_or(DecisionState::Undecided),
            })
            .collect();
        clean.push(DecisionGroup {
            id: group.id.clone(),
            kind: group.kind.clone(),
            keeper: group.keeper.clone(),
            copies: group.copies.clone(),
            states,
        });
    }
    let file = DecisionsFile {
        version: DECISIONS_VERSION,
        plan_digest: plan.digest.clone(),
        groups: clean,
    };
    let body = format!("{}\n", serde_json::to_string_pretty(&file)?);
    fsutil::atomic_write(path, body.as_bytes())
}

fn merge_state_map<'a>(
    map: &mut HashMap<&'a str, DecisionState>,
    path: &'a str,
    state: DecisionState,
) {
    use DecisionState::*;
    let merged = match (map.get(path).copied().unwrap_or(Undecided), state) {
        (Keep, _) | (_, Keep) => Keep,
        (Remove, _) | (_, Remove) => Remove,
        _ => Undecided,
    };
    map.insert(path, merged);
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

    fn file(path: &str, hash: &str) -> FileRef {
        FileRef {
            path: path.into(),
            size: 3,
            mtime_ns: 0,
            hash: hash.into(),
        }
    }

    fn group(kind: &str, keeper: &str, copies: &[&str]) -> Group {
        Group {
            kind: kind.into(),
            hash: "x".into(),
            keeper: file(keeper, "hk"),
            copies: copies.iter().map(|p| file(p, "hc")).collect(),
            review_only: !crate::dedup::can_auto_act(kind),
        }
    }

    fn plan_with(groups: Vec<Group>, kinds: &[&str]) -> Plan {
        let mut plan = Plan {
            kinds: kinds.iter().map(|s| s.to_string()).collect(),
            groups,
            ..Default::default()
        };
        plan.seal(Vec::new());
        plan
    }

    fn plan() -> Plan {
        plan_with(
            vec![group("similar", "/p/a.jpg", &["/p/b.jpg"])],
            &["similar"],
        )
    }

    fn decisions_json(plan: &Plan, group: &Group, states: &[(&str, &str)]) -> serde_json::Value {
        serde_json::json!({
            "version": 4,
            "plan_digest": plan.digest,
            "groups": [{
                "id": group_id(group),
                "kind": group.kind,
                "keeper": group.keeper.path,
                "copies": group.copies.iter().map(|c| c.path.clone()).collect::<Vec<_>>(),
                "states": states.iter().map(|(path, state)| {
                    serde_json::json!({"path": path, "state": state})
                }).collect::<Vec<_>>()
            }]
        })
    }

    #[test]
    fn old_decisions_versions_are_rejected() {
        let dir = tmpdir("oldver");
        let plan = plan();
        let id = group_id(&plan.groups[0]);
        let path = dir.join("review.decisions.json");
        for version in [1, 2, 3] {
            let old = serde_json::json!({
                "version": version,
                "plan_digest": plan.digest,
                "groups": [{"id": id, "kind": "similar", "keeper": "/p/a.jpg", "copies": ["/p/b.jpg"]}]
            });
            fs::write(&path, serde_json::to_string(&old).unwrap()).unwrap();
            let err = read_decisions(&path, &plan).unwrap_err();
            let msg = format!("{err:#}");
            assert!(msg.contains("expected 4"), "{msg}");
            assert!(msg.contains("back up"), "{msg}");
            assert!(msg.contains("sift review"), "{msg}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shared_policy_defaults_and_explicit_states() {
        let plan = plan_with(
            vec![
                group("exact", "/p/kept.jpg", &["/p/exact-copy.jpg"]),
                group("similar", "/p/orig.jpg", &["/p/sim-copy.jpg"]),
            ],
            &["exact", "similar"],
        );
        let none = ActionPolicy::new(&plan, None);
        assert!(none.should_remove("/p/exact-copy.jpg"));
        assert!(!none.should_remove("/p/sim-copy.jpg"));
        assert!(!none.should_remove("/p/kept.jpg"));

        let mut states = HashMap::new();
        states.insert("/p/exact-copy.jpg".into(), DecisionState::Keep);
        states.insert("/p/sim-copy.jpg".into(), DecisionState::Remove);
        let d = Decisions { version: 4, states };
        let policy = ActionPolicy::new(&plan, Some(&d));
        assert!(!policy.should_remove("/p/exact-copy.jpg"));
        assert!(policy.should_remove("/p/sim-copy.jpg"));
    }

    #[test]
    fn keeper_protection_and_keep_precedence_across_groups() {
        let plan = plan_with(
            vec![
                group("similar", "/p/keeper.jpg", &["/p/shared.jpg"]),
                group("similar", "/p/other.jpg", &["/p/keeper.jpg"]),
                group("exact", "/p/x.jpg", &["/p/shared.jpg"]),
            ],
            &["similar", "exact"],
        );
        // Build via merge_state to model conflicting group states.
        let mut merged: HashMap<String, DecisionState> = HashMap::new();
        merge_state(&mut merged, "/p/keeper.jpg", DecisionState::Remove);
        merge_state(&mut merged, "/p/shared.jpg", DecisionState::Remove);
        merge_state(&mut merged, "/p/shared.jpg", DecisionState::Keep);
        assert_eq!(merged["/p/shared.jpg"], DecisionState::Keep);
        let d = Decisions {
            version: 4,
            states: merged,
        };
        let policy = ActionPolicy::new(&plan, Some(&d));
        assert!(policy.is_protected_keeper("/p/keeper.jpg"));
        assert!(!policy.should_remove("/p/keeper.jpg"));
        assert!(!policy.should_remove("/p/shared.jpg"));
    }

    #[test]
    fn exact_copy_shared_with_nonexact_follows_exact_default_unless_kept_or_keeper() {
        let plan = plan_with(
            vec![
                group("exact", "/p/exact-keeper.jpg", &["/p/shared.jpg"]),
                group("similar", "/p/sim-keeper.jpg", &["/p/shared.jpg"]),
            ],
            &["exact", "similar"],
        );
        let undecided = ActionPolicy::new(&plan, None);
        assert!(undecided.should_remove("/p/shared.jpg"));

        let mut states = HashMap::new();
        states.insert("/p/shared.jpg".into(), DecisionState::Keep);
        let kept = Decisions { version: 4, states };
        assert!(!ActionPolicy::new(&plan, Some(&kept)).should_remove("/p/shared.jpg"));

        let keeper_plan = plan_with(
            vec![
                group("exact", "/p/exact-keeper.jpg", &["/p/shared.jpg"]),
                group("similar", "/p/sim-keeper.jpg", &["/p/shared.jpg"]),
                group("similar", "/p/shared.jpg", &["/p/other.jpg"]),
            ],
            &["exact", "similar"],
        );
        assert!(!ActionPolicy::new(&keeper_plan, None).should_remove("/p/shared.jpg"));
    }

    #[test]
    fn conflicting_states_in_decisions_file_keep_wins() {
        let dir = tmpdir("conflict");
        let plan = plan_with(
            vec![
                group("similar", "/p/a.jpg", &["/p/shared.jpg"]),
                group("similar", "/p/c.jpg", &["/p/shared.jpg"]),
            ],
            &["similar"],
        );
        let path = dir.join("review.decisions.json");
        let json = serde_json::json!({
            "version": 4,
            "plan_digest": plan.digest,
            "groups": [
                {
                    "id": group_id(&plan.groups[0]),
                    "kind": "similar",
                    "keeper": "/p/a.jpg",
                    "copies": ["/p/shared.jpg"],
                    "states": [{"path": "/p/shared.jpg", "state": "keep"}]
                },
                {
                    "id": group_id(&plan.groups[1]),
                    "kind": "similar",
                    "keeper": "/p/c.jpg",
                    "copies": ["/p/shared.jpg"],
                    "states": [{"path": "/p/shared.jpg", "state": "remove"}]
                }
            ]
        });
        fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
        let d = read_decisions(&path, &plan).unwrap();
        assert_eq!(d.states.get("/p/shared.jpg"), Some(&DecisionState::Keep));
        assert!(!ActionPolicy::new(&plan, Some(&d)).should_remove("/p/shared.jpg"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_and_load_three_states_and_reject_invalid() {
        let dir = tmpdir("v4");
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
                states: vec![CopyDecision {
                    path: "/p/b.jpg".into(),
                    state: DecisionState::Undecided,
                }],
            }],
            &plan,
        )
        .unwrap();
        let d = read_decisions(&path, &plan).unwrap();
        assert_eq!(d.version, 4);
        assert_eq!(d.states.get("/p/b.jpg"), Some(&DecisionState::Undecided));
        let bad_path = dir.join("bad.json");
        let bad = decisions_json(&plan, &plan.groups[0], &[("/p/a.jpg", "remove")]);
        fs::write(&bad_path, serde_json::to_string(&bad).unwrap()).unwrap();
        assert!(read_decisions(&bad_path, &plan).is_err());

        let stale = serde_json::json!({
            "version": 4,
            "plan_digest": "other",
            "groups": []
        });
        fs::write(&bad_path, serde_json::to_string(&stale).unwrap()).unwrap();
        assert!(read_decisions(&bad_path, &plan).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_review_groups_reports_states_and_validates() {
        let dir = tmpdir("reviewgroups");
        let plan = plan();
        let plan_path = dir.join("dedup.plan.json");
        fs::write(&plan_path, serde_json::to_string(&plan).unwrap()).unwrap();
        let decisions_path = dir.join("review.decisions.json");
        let json = decisions_json(&plan, &plan.groups[0], &[("/p/b.jpg", "remove")]);
        fs::write(&decisions_path, serde_json::to_string(&json).unwrap()).unwrap();
        let groups = load_review_groups(&plan_path, &decisions_path).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].states[0].state, DecisionState::Remove);
        fs::remove_dir_all(&dir).unwrap();
    }
}
