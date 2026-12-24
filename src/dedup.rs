use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;

use crate::catalog::Catalog;

#[derive(Debug, Serialize)]
pub struct FileRef {
    pub path: String,
    pub size: i64,
    pub mtime_ns: i64,
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub kind: String,
    pub hash: String,
    pub keeper: FileRef,
    pub copies: Vec<FileRef>,
}

#[derive(Debug, Default, Serialize)]
pub struct Plan {
    pub kinds: Vec<String>,
    pub groups: Vec<Group>,
    pub files_in_groups: usize,
    pub copies: usize,
    pub bytes_reclaimable: i64,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub path: String,
    pub hash: String,
    pub size: i64,
    pub mtime_ns: i64,
}

// priority: larger size (resolution comes in batch 3), older mtime, smaller path
fn keeper_cmp(a: &Row, b: &Row) -> std::cmp::Ordering {
    b.size
        .cmp(&a.size)
        .then(a.mtime_ns.cmp(&b.mtime_ns))
        .then(a.path.cmp(&b.path))
}

pub fn plan_exact(rows: &[Row]) -> Plan {
    let mut by_hash: HashMap<&str, Vec<&Row>> = HashMap::new();
    for r in rows {
        if r.hash.is_empty() {
            continue;
        }
        by_hash.entry(&r.hash).or_default().push(r);
    }

    let mut groups = Vec::new();
    for (hash, mut files) in by_hash {
        if files.len() < 2 {
            continue;
        }
        files.sort_by(|a, b| keeper_cmp(a, b));
        let keeper = files[0];
        let copies: Vec<FileRef> = files[1..]
            .iter()
            .map(|r| FileRef {
                path: r.path.clone(),
                size: r.size,
                mtime_ns: r.mtime_ns,
            })
            .collect();
        groups.push(Group {
            kind: "exact".into(),
            hash: hash.into(),
            keeper: FileRef {
                path: keeper.path.clone(),
                size: keeper.size,
                mtime_ns: keeper.mtime_ns,
            },
            copies,
        });
    }
    groups.sort_by(|a, b| a.keeper.path.cmp(&b.keeper.path));

    let files_in_groups = groups.iter().map(|g| 1 + g.copies.len()).sum();
    let copies = groups.iter().map(|g| g.copies.len()).sum();
    let bytes_reclaimable = groups
        .iter()
        .flat_map(|g| g.copies.iter())
        .map(|c| c.size)
        .sum();

    Plan {
        kinds: vec!["exact".into()],
        groups,
        files_in_groups,
        copies,
        bytes_reclaimable,
    }
}

pub fn plan(cat: &Catalog, kinds: &[String]) -> Result<Plan> {
    if !kinds.is_empty() && kinds.iter().any(|k| k != "exact") {
        anyhow::bail!("batch 2 supports --kinds exact only");
    }
    if !kinds.is_empty() && !kinds.iter().any(|k| k == "exact") {
        return Ok(Plan::default());
    }
    let rows = cat.dedup_rows()?;
    Ok(plan_exact(&rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &str, hash: &str, size: i64, mtime: i64) -> Row {
        Row {
            path: path.into(),
            hash: hash.into(),
            size,
            mtime_ns: mtime,
        }
    }

    #[test]
    fn groups_exact_by_hash_with_keeper_order() {
        let rows = vec![
            row("/b.jpg", "h1", 10, 5),
            row("/a.jpg", "h1", 10, 5),
            row("/c.jpg", "h1", 20, 9),
            row("/d.jpg", "h1", 10, 1),
            row("/u.jpg", "h2", 7, 1),
        ];
        let p = plan_exact(&rows);
        assert_eq!(p.groups.len(), 1);
        assert_eq!(p.copies, 3);
        let g = &p.groups[0];
        assert_eq!(g.keeper.path, "/c.jpg");
        let copy_paths: Vec<&str> = g.copies.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(copy_paths, vec!["/d.jpg", "/a.jpg", "/b.jpg"]);
        assert_eq!(p.bytes_reclaimable, 30);
    }

    #[test]
    fn ignores_unique_and_empty_hashes() {
        let rows = vec![row("/a.jpg", "", 5, 1), row("/b.jpg", "", 5, 1)];
        let p = plan_exact(&rows);
        assert!(p.groups.is_empty());
        assert_eq!(p.files_in_groups, 0);
    }

    #[test]
    fn skips_unknown_kinds() {
        let rows = vec![row("/a.jpg", "h", 5, 1), row("/b.jpg", "h", 5, 2)];
        let p = super::plan_exact(&rows);
        assert_eq!(p.groups.len(), 1);
    }
}
