use anyhow::Result;
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::date_plan::collect_sources;
use crate::library::Library;

#[derive(Debug, Clone, Serialize)]
pub struct ScanSummary {
    pub files: usize,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub revision: u64,
    pub revision_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    kind: String,
    size: i64,
    mtime_ns: i64,
    hash: String,
    capture_date: Option<String>,
    capture_source: Option<String>,
}

fn catalog_path(library: &Library, cache_dir: &Path) -> PathBuf {
    cache_dir
        .join(&library.meta().library_id)
        .join("catalog.sqlite")
}

fn journal_seq(library: &Library) -> Result<u64> {
    let entries = crate::journal::read_entries(library)?;
    let operations = crate::journal::read_operations(library)?;
    let last_entry = entries.last().map(|r| r.seq).unwrap_or(0);
    let last_operation = operations.last().map(|r| r.seq).unwrap_or(0);
    Ok(last_entry.max(last_operation))
}

fn remove_catalog_files(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(path.with_extension("sqlite-wal"));
    let _ = fs::remove_file(path.with_extension("sqlite-shm"));
}

fn open_fresh(path: &Path, library_id: &str, seq: u64) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    remove_catalog_files(path);
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode=DELETE;
         PRAGMA synchronous=FULL;
         CREATE TABLE IF NOT EXISTS catalog_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS catalog_files (
             path TEXT PRIMARY KEY,
             kind TEXT NOT NULL,
             size INTEGER NOT NULL,
             mtime_ns INTEGER NOT NULL,
             hash TEXT NOT NULL,
             capture_date TEXT,
             capture_source TEXT
         );",
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO catalog_meta(key, value) VALUES ('library_id', ?1)",
        params![library_id],
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO catalog_meta(key, value) VALUES ('journal_seq', ?1)",
        params![seq.to_string()],
    )?;
    Ok(conn)
}

fn load_catalog(
    path: &Path,
    library_id: &str,
    seq: u64,
) -> Result<Option<(Connection, BTreeMap<String, Row>)>> {
    if !path.is_file() {
        return Ok(None);
    }
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL;")?;
    let stored_id: String = match conn.query_row(
        "SELECT value FROM catalog_meta WHERE key = 'library_id'",
        [],
        |r| r.get(0),
    ) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    if stored_id != library_id {
        return Ok(None);
    }
    let stored_seq: String = match conn.query_row(
        "SELECT value FROM catalog_meta WHERE key = 'journal_seq'",
        [],
        |r| r.get(0),
    ) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    if stored_seq != seq.to_string() {
        return Ok(None);
    }
    let mut map = BTreeMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT path, kind, size, mtime_ns, hash, capture_date, capture_source FROM catalog_files",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Row {
                    kind: r.get(1)?,
                    size: r.get(2)?,
                    mtime_ns: r.get(3)?,
                    hash: r.get(4)?,
                    capture_date: r.get(5)?,
                    capture_source: r.get(6)?,
                },
            ))
        })?;
        for row in rows {
            let (path, row) = row?;
            map.insert(path, row);
        }
    }
    Ok(Some((conn, map)))
}

fn replace_catalog(conn: &mut Connection, rows: &BTreeMap<String, Row>) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM catalog_files", [])?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO catalog_files(path, kind, size, mtime_ns, hash, capture_date, capture_source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for (path, row) in rows {
            stmt.execute(params![
                path,
                row.kind,
                row.size,
                row.mtime_ns,
                row.hash,
                row.capture_date,
                row.capture_source,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Scan the library into the surface-local derived catalog cache. The cache is
/// never authoritative and never lives in the shared library tree.
pub fn scan_library(library: &Library, cache_dir: &Path) -> Result<ScanSummary> {
    let current = collect_sources(library)?;
    let mut new_rows = BTreeMap::new();
    for file in &current {
        new_rows.insert(
            file.rel.as_str().to_string(),
            Row {
                kind: file.kind.clone(),
                size: i64::try_from(file.size).unwrap_or(i64::MAX),
                mtime_ns: file.mtime_ns,
                hash: file.hash.clone(),
                capture_date: file.date.clone(),
                capture_source: file.date_source.clone(),
            },
        );
    }
    let seq = journal_seq(library)?;
    let path = catalog_path(library, cache_dir);
    let loaded = load_catalog(&path, &library.meta().library_id, seq).unwrap_or_default();
    let (mut conn, old_rows) = match loaded {
        Some((conn, rows)) => (conn, rows),
        None => (
            open_fresh(&path, &library.meta().library_id, seq)?,
            BTreeMap::new(),
        ),
    };
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut changed = 0usize;
    for (p, row) in &new_rows {
        match old_rows.get(p) {
            None => added += 1,
            Some(old) if old != row => changed += 1,
            Some(_) => {}
        }
    }
    for p in old_rows.keys() {
        if !new_rows.contains_key(p) {
            removed += 1;
        }
    }
    let catalog_changed = added + removed + changed > 0;
    let current_revision = library.read_revision()?;
    let revision = if catalog_changed {
        let next = current_revision + 1;
        // Advance revision first: a crash can only over-count, never under-count.
        library.write_revision(next)?;
        replace_catalog(&mut conn, &new_rows)?;
        next
    } else {
        if !new_rows.is_empty() || !old_rows.is_empty() {
            // Ensure a rebuilt matching catalog is persisted after cache damage.
            replace_catalog(&mut conn, &new_rows)?;
        }
        current_revision
    };
    Ok(ScanSummary {
        files: new_rows.len(),
        added,
        removed,
        changed,
        revision,
        revision_changed: catalog_changed,
    })
}
