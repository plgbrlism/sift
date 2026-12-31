use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::error::{ErrorCode, coded};
use crate::fsutil;
use crate::journal::{self, EntryRecord, OperationRecord};
use crate::library::{Library, now_rfc3339};
use crate::naming;
use crate::paths::{self, RelPath};
use crate::plan::{PathScope, item_id};
use crate::source_scan;

pub const NOT_NEEDED_REL: &str = "Sift/OneByOne/Not needed";
const NOT_NEEDED_NAME: &str = "Not needed";

#[derive(Debug, Clone)]
pub struct Target {
    pub name: String,
    pub path: PathBuf,
    pub scope: PathScope,
}

#[derive(Debug, Clone)]
struct LiveMove {
    original: String,
    current: String,
    current_scope: PathScope,
    item_id: String,
    hash: String,
}

fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let x: Vec<char> = a.to_lowercase().chars().collect();
    let y: Vec<char> = b.to_lowercase().chars().collect();
    let (mut i, mut j) = (0usize, 0usize);
    while i < x.len() && j < y.len() {
        if x[i].is_ascii_digit() && y[j].is_ascii_digit() {
            let si = i;
            let sj = j;
            while i < x.len() && x[i].is_ascii_digit() {
                i += 1;
            }
            while j < y.len() && y[j].is_ascii_digit() {
                j += 1;
            }
            let a_num: String = x[si..i].iter().collect();
            let b_num: String = y[sj..j].iter().collect();
            let an = a_num.trim_start_matches('0');
            let bn = b_num.trim_start_matches('0');
            let ord = an.len().cmp(&bn.len()).then_with(|| an.cmp(bn));
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        } else {
            if x[i] != y[j] {
                return x[i].cmp(&y[j]);
            }
            i += 1;
            j += 1;
        }
    }
    (x.len() - i).cmp(&(y.len() - j))
}

fn parse_targets(library: &Library, targets: &[(String, String)]) -> Result<Vec<Target>> {
    let mut out = Vec::new();
    for (name, value) in targets {
        let p = PathBuf::from(value);
        let (abs, scope) = if p.is_absolute() {
            (p, PathScope::External)
        } else {
            (library.root().join(&p), PathScope::Library)
        };
        if scope == PathScope::Library {
            let rel = crate::paths::relative_to(library.root(), &abs)?;
            if paths::is_protected(&rel) {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "target is in a protected folder"
                ));
            }
        } else if !abs.is_dir() {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("external target folder is missing: {}", abs.display())
            ));
        }
        out.push(Target {
            name: name.clone(),
            path: abs,
            scope,
        });
    }
    for slot in &library.meta().one_by_one_slots {
        let p = if slot.scope == PathScope::Library {
            library.root().join(&slot.path)
        } else {
            PathBuf::from(&slot.path)
        };
        out.push(Target {
            name: slot.name.clone(),
            path: p,
            scope: slot.scope,
        });
    }
    if out.len() > 10 && !targets.is_empty() {
        // Saved slots are capped; CLI extra targets are validated separately.
    }
    Ok(out)
}

fn folder_rel(library: &Library, target: &Target) -> Option<String> {
    if target.scope != PathScope::Library {
        return None;
    }
    crate::paths::relative_to(library.root(), &target.path)
        .ok()
        .map(|r| r.folded())
}

pub fn one_by_one_queue(
    library: &Library,
    include_sorted: bool,
    targets: &[(String, String)],
) -> Result<Vec<RelPath>> {
    let parsed = parse_targets(library, targets)?;
    let mut excluded: BTreeSet<String> = BTreeSet::new();
    excluded.insert(naming::fold(NOT_NEEDED_REL));
    for t in &parsed {
        if let Some(rel) = folder_rel(library, t) {
            excluded.insert(rel);
        }
    }
    let (files, _) = source_scan::all_sources(library, false)?;
    let mut queue: Vec<RelPath> = Vec::new();
    for f in files {
        let s = f.rel.as_str();
        if s.starts_with("Sift/") {
            if !include_sorted {
                continue;
            }
            let rest = s.strip_prefix("Sift/").unwrap_or("");
            let top = rest.split('/').next().unwrap_or("");
            if !matches!(
                top.to_ascii_lowercase().as_str(),
                "dates" | "events" | "locations" | "cameras" | "types" | "extensions" | "anyfiles"
            ) {
                continue;
            }
        }
        let folded = f.rel.folded();
        if excluded
            .iter()
            .any(|e| folded == *e || folded.starts_with(&format!("{e}/")))
        {
            continue;
        }
        queue.push(f.rel);
    }
    queue.sort_by(|a, b| {
        let ap = a
            .parent()
            .map(|p| p.as_str().to_string())
            .unwrap_or_default();
        let bp = b
            .parent()
            .map(|p| p.as_str().to_string())
            .unwrap_or_default();
        natural_cmp(&ap, &bp)
            .then_with(|| natural_cmp(a.file_name(), b.file_name()))
            .then_with(|| a.as_str().cmp(b.as_str()))
    });
    Ok(queue)
}

pub struct OneByOneSession {
    pub library: Library,
    queue: Vec<RelPath>,
    index: usize,
    live: Vec<LiveMove>,
    op_id: Option<String>,
    finished: bool,
    targets: Vec<Target>,
}

#[derive(Debug, Clone)]
pub struct MoveOutcome {
    pub moved: bool,
    pub destination: String,
    pub scope: PathScope,
}

impl OneByOneSession {
    pub fn new(
        library: Library,
        include_sorted: bool,
        targets: Vec<(String, String)>,
    ) -> Result<Self> {
        let queue = one_by_one_queue(&library, include_sorted, &targets)?;
        let parsed = parse_targets(&library, &targets)?;
        Ok(Self {
            library,
            queue,
            index: 0,
            live: Vec::new(),
            op_id: None,
            finished: false,
            targets: parsed,
        })
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }
    pub fn index(&self) -> usize {
        self.index
    }
    pub fn operation_id(&self) -> Option<String> {
        self.op_id.clone()
    }
    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    pub fn current(&self) -> Option<&RelPath> {
        self.queue.get(self.index)
    }

    pub fn next(&mut self) -> bool {
        if self.index + 1 < self.queue.len() {
            self.index += 1;
            true
        } else {
            self.index = self.queue.len();
            false
        }
    }

    pub fn back(&mut self) -> bool {
        if self.index > 0 {
            self.index -= 1;
            true
        } else {
            false
        }
    }

    fn ensure_operation(&mut self) -> Result<String> {
        if let Some(id) = &self.op_id {
            return Ok(id.clone());
        }
        let id = format!("op-{}", uuid::Uuid::new_v4().simple());
        let started = now_rfc3339()?;
        journal::append_operation(&self.library, |_| {
            Ok(OperationRecord {
                seq: 0,
                op_id: id.clone(),
                record: "start".into(),
                kind: "one_by_one".into(),
                mode: Some("one_by_one".into()),
                plan_id: String::new(),
                plan_digest: String::new(),
                state: "applying".into(),
                revision: self.library.read_revision()?,
                started: started.clone(),
                finished: None,
                counts: Default::default(),
                checksum: String::new(),
            })
        })?;
        self.op_id = Some(id.clone());
        Ok(id)
    }

    fn append_move_entry(
        &self,
        op: &str,
        item: &str,
        hash: &str,
        src: &str,
        src_scope: PathScope,
        dst: &str,
        dst_scope: PathScope,
        phase: &str,
        status: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        let scope = if src_scope == PathScope::External || dst_scope == PathScope::External {
            "external"
        } else {
            "library"
        };
        journal::append_entry(&self.library, |_| {
            Ok(EntryRecord {
                seq: 0,
                op_id: op.to_string(),
                kind: "move".into(),
                item_id: item.to_string(),
                phase: phase.into(),
                path_scope: scope.into(),
                src: Some(src.to_string()),
                dst: Some(dst.to_string()),
                hash: Some(hash.to_string()),
                status: status.map(str::to_string),
                error: error.map(str::to_string),
                ts: now_rfc3339()?,
                checksum: String::new(),
            })
        })?;
        Ok(())
    }

    fn resolve_target(&self, name: Option<&str>, not_needed: bool) -> Result<Target> {
        if not_needed {
            return Ok(Target {
                name: NOT_NEEDED_NAME.into(),
                path: self.library.root().join(NOT_NEEDED_REL),
                scope: PathScope::Library,
            });
        }
        let Some(name) = name else {
            bail!(coded(ErrorCode::InvalidInput, "target name is required"));
        };
        self.targets
            .iter()
            .find(|t| t.name == name)
            .cloned()
            .ok_or_else(|| coded(ErrorCode::InvalidInput, format!("unknown target {name}")))
    }

    fn ensure_inside_folder(&self, folder: &Path, allow_not_needed: bool) -> Result<()> {
        let rel = crate::paths::relative_to(self.library.root(), folder)?;
        if paths::is_protected(&rel) && !(allow_not_needed && rel.as_str() == NOT_NEEDED_REL) {
            bail!(coded(ErrorCode::InvalidInput, "target folder is protected"));
        }
        paths::ensure_no_symlink(self.library.root(), &rel)?;
        let mut cur = self.library.root().to_path_buf();
        for part in rel.as_str().split('/') {
            cur.push(part);
            match fs::symlink_metadata(&cur) {
                Ok(m) if m.file_type().is_dir() => {}
                Ok(_) => bail!(coded(
                    ErrorCode::Conflict,
                    format!("target path component is not a folder: {rel}")
                )),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    fsutil::create_dir_synced(&cur)?;
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    fn move_one(
        &mut self,
        src_abs: &Path,
        dst_abs: &Path,
        src_scope: PathScope,
        dst_scope: PathScope,
        item: &str,
        hash: &str,
        src_display: &str,
        dst_display: &str,
    ) -> Result<()> {
        let op = self.ensure_operation()?;
        self.append_move_entry(
            &op,
            item,
            hash,
            src_display,
            src_scope,
            dst_display,
            dst_scope,
            "intent",
            None,
            None,
        )?;
        match fsutil::move_no_replace(src_abs, dst_abs) {
            Ok(()) => {
                let after = crate::scan::hash_file(dst_abs)
                    .map(|h| format!("blake3:{h}"))
                    .unwrap_or_default();
                if after != hash {
                    let _ = fsutil::move_no_replace(dst_abs, src_abs);
                    let msg = format!("destination hash mismatch: {dst_display}");
                    self.append_move_entry(
                        &op,
                        item,
                        hash,
                        src_display,
                        src_scope,
                        dst_display,
                        dst_scope,
                        "result",
                        Some("failed"),
                        Some(&msg),
                    )?;
                    bail!(coded(ErrorCode::Conflict, msg));
                }
                self.append_move_entry(
                    &op,
                    item,
                    hash,
                    src_display,
                    src_scope,
                    dst_display,
                    dst_scope,
                    "result",
                    Some("ok"),
                    None,
                )?;
                let rev = self.library.read_revision()? + 1;
                self.library.write_revision(rev)?;
                Ok(())
            }
            Err(e) => {
                let msg = e.to_string();
                self.append_move_entry(
                    &op,
                    item,
                    hash,
                    src_display,
                    src_scope,
                    dst_display,
                    dst_scope,
                    "result",
                    Some("failed"),
                    Some(&msg),
                )?;
                Err(e)
            }
        }
    }

    pub fn move_to(&mut self, name: Option<&str>, not_needed: bool) -> Result<MoveOutcome> {
        if self.finished {
            bail!(coded(ErrorCode::Conflict, "session is finished"));
        }
        let rel = self
            .queue
            .get(self.index)
            .cloned()
            .ok_or_else(|| coded(ErrorCode::NotFound, "no current file"))?;
        let src_abs = self.library.to_absolute(&rel);
        let meta = fs::symlink_metadata(&src_abs)?;
        if !meta.file_type().is_file() {
            bail!(coded(
                ErrorCode::Conflict,
                format!("source is missing or not a file: {rel}")
            ));
        }
        let target = self.resolve_target(name, not_needed)?;
        let target_abs = target.path.clone();
        if target.scope == PathScope::Library {
            self.ensure_inside_folder(&target_abs, not_needed)?;
            let folder_rel = crate::paths::relative_to(self.library.root(), &target_abs)?;
            let base = folder_rel.join(rel.file_name())?;
            if base == rel {
                return Ok(MoveOutcome {
                    moved: false,
                    destination: base.as_str().to_string(),
                    scope: PathScope::Library,
                });
            }
            let hash = format!("blake3:{}", crate::scan::hash_file(&src_abs)?);
            let item = item_id(&self.library.meta().library_id, &rel, &hash);
            let mut reserved = BTreeSet::new();
            let dest = naming::allocate_flat(
                self.library.root(),
                &base,
                &self.library.meta().library_id,
                rel.as_str(),
                &mut reserved,
            )?;
            let dst_abs = self.library.to_absolute(&dest);
            self.move_one(
                &src_abs,
                &dst_abs,
                PathScope::Library,
                PathScope::Library,
                &item,
                &hash,
                rel.as_str(),
                dest.as_str(),
            )?;
            self.live.push(LiveMove {
                original: rel.as_str().to_string(),
                current: dest.as_str().to_string(),
                current_scope: PathScope::Library,
                item_id: item,
                hash,
            });
            self.queue.remove(self.index);
            Ok(MoveOutcome {
                moved: true,
                destination: dest.as_str().to_string(),
                scope: PathScope::Library,
            })
        } else {
            if !target_abs.is_dir() {
                bail!(coded(
                    ErrorCode::NotFound,
                    format!(
                        "external target folder is missing: {}",
                        target_abs.display()
                    )
                ));
            }
            let hash = format!("blake3:{}", crate::scan::hash_file(&src_abs)?);
            let item = item_id(&self.library.meta().library_id, &rel, &hash);
            let name = rel.file_name();
            let mut dest = target_abs.join(name);
            let mut attempt = 0usize;
            while naming::path_collides(&dest) {
                attempt += 1;
                let candidate = naming::suffixed_name(
                    name,
                    &self.library.meta().library_id,
                    rel.as_str(),
                    attempt,
                );
                dest = target_abs.join(candidate);
            }
            self.move_one(
                &src_abs,
                &dest,
                PathScope::Library,
                PathScope::External,
                &item,
                &hash,
                rel.as_str(),
                &dest.to_string_lossy(),
            )?;
            self.live.push(LiveMove {
                original: rel.as_str().to_string(),
                current: dest.to_string_lossy().to_string(),
                current_scope: PathScope::External,
                item_id: item,
                hash,
            });
            self.queue.remove(self.index);
            Ok(MoveOutcome {
                moved: true,
                destination: dest.to_string_lossy().to_string(),
                scope: PathScope::External,
            })
        }
    }

    pub fn undo_last(&mut self) -> Result<Option<String>> {
        if self.finished {
            bail!(coded(ErrorCode::Conflict, "session is finished"));
        }
        let Some(last) = self.live.pop() else {
            return Ok(None);
        };
        let src_abs = if last.current_scope == PathScope::External {
            PathBuf::from(&last.current)
        } else {
            self.library.to_absolute(&RelPath::parse(&last.current)?)
        };
        if !src_abs.is_file() {
            self.live.push(last);
            bail!(coded(
                ErrorCode::Conflict,
                "moved file is missing; cannot undo last move"
            ));
        }
        let base = RelPath::parse(&last.original)?;
        self.ensure_inside_folder(
            &self.library.root().join(
                base.parent()
                    .map(|p| p.as_str().to_string())
                    .unwrap_or_default(),
            ),
            false,
        )?;
        let mut reserved = BTreeSet::new();
        let dest = naming::allocate_flat(
            self.library.root(),
            &base,
            &self.library.meta().library_id,
            &last.item_id,
            &mut reserved,
        )?;
        let dst_abs = self.library.to_absolute(&dest);
        let op = self.ensure_operation()?;
        self.append_move_entry(
            &op,
            &last.item_id,
            &last.hash,
            &last.current,
            last.current_scope,
            dest.as_str(),
            PathScope::Library,
            "intent",
            None,
            None,
        )?;
        fsutil::move_no_replace(&src_abs, &dst_abs)?;
        self.append_move_entry(
            &op,
            &last.item_id,
            &last.hash,
            &last.current,
            last.current_scope,
            dest.as_str(),
            PathScope::Library,
            "result",
            Some("ok"),
            None,
        )?;
        let rev = self.library.read_revision()? + 1;
        self.library.write_revision(rev)?;
        // The restored file is the current one again.
        self.queue
            .insert(self.index.min(self.queue.len()), dest.clone());
        Ok(Some(dest.as_str().to_string()))
    }

    pub fn done(&mut self) -> Result<Option<String>> {
        if self.finished {
            return Ok(self.op_id.clone());
        }
        self.finished = true;
        let Some(op) = self.op_id.clone() else {
            return Ok(None);
        };
        let rev = self.library.read_revision()?;
        let started = journal::read_operations(&self.library)?
            .into_iter()
            .find(|r| r.op_id == op && r.record == "start")
            .map(|r| r.started)
            .unwrap_or_else(|| now_rfc3339().unwrap_or_default());
        let mut counts = std::collections::BTreeMap::new();
        counts.insert("moved".into(), self.live.len() as u64);
        journal::append_operation(&self.library, |_| {
            Ok(OperationRecord {
                seq: 0,
                op_id: op.clone(),
                record: "finish".into(),
                kind: "one_by_one".into(),
                mode: Some("one_by_one".into()),
                plan_id: String::new(),
                plan_digest: String::new(),
                state: "applied".into(),
                revision: rev,
                started: started.clone(),
                finished: Some(now_rfc3339()?),
                counts: counts.clone(),
                checksum: String::new(),
            })
        })?;
        Ok(Some(op))
    }
}
