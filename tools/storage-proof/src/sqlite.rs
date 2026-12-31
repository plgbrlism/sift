use crate::{Journal, PResult, blake3_hex, ctx, validate_journal};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::Instant;

pub fn remove_cache_files(path: &Path) -> PResult<()> {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let name = format!("{}{suffix}", path.display());
        let p = Path::new(&name);
        if p.exists() {
            fs::remove_file(p).map_err(|e| ctx(&format!("remove {}", p.display()), e))?;
        }
    }
    Ok(())
}

fn configure(conn: &Connection) -> PResult<String> {
    conn.execute_batch(
        "PRAGMA journal_mode=DELETE;
         PRAGMA synchronous=FULL;
         PRAGMA temp_store=MEMORY;
         PRAGMA busy_timeout=0;",
    )
    .map_err(|e| ctx("configure sqlite", e))?;
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(|e| ctx("read journal_mode", e))?;
    Ok(mode)
}

fn init_schema(conn: &Connection, library_id: &str, seq: u64) -> PResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta(
             key TEXT PRIMARY KEY,
             value TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS files(
             id INTEGER PRIMARY KEY,
             path TEXT NOT NULL,
             hash TEXT NOT NULL,
             size INTEGER NOT NULL,
             mtime_ns INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS files_hash ON files(hash);",
    )
    .map_err(|e| ctx("create cache schema", e))?;
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('schema_version', '1')
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [],
    )
    .map_err(|e| ctx("write schema_version", e))?;
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('library_id', ?1)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![library_id],
    )
    .map_err(|e| ctx("write library_id", e))?;
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('last_journal_seq', ?1)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![seq.to_string()],
    )
    .map_err(|e| ctx("write last_journal_seq", e))?;
    Ok(())
}

pub fn meta_value(path: &Path, key: &str) -> PResult<Option<String>> {
    let conn = Connection::open(path).map_err(|e| ctx("open sqlite cache", e))?;
    let value = conn
        .query_row("SELECT value FROM meta WHERE key=?1", params![key], |r| r.get(0))
        .ok();
    Ok(value)
}

pub fn cache_matches(path: &Path, library_id: &str, seq: u64) -> PResult<bool> {
    if !path.is_file() {
        return Ok(false);
    }
    let id = meta_value(path, "library_id")?;
    let last = meta_value(path, "last_journal_seq")?;
    let expected = seq.to_string();
    Ok(id.as_deref() == Some(library_id) && last.as_deref() == Some(expected.as_str()))
}

pub fn bench(path: &Path, rows: usize, library_id: &str) -> PResult<Value> {
    let started = Instant::now();
    remove_cache_files(path)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| ctx("create cache dir", e))?;
    }
    let mut conn = Connection::open(path).map_err(|e| ctx("open sqlite cache", e))?;
    let journal_mode = configure(&conn)?;
    init_schema(&conn, library_id, 0)?;
    let create_ms = started.elapsed().as_millis();

    let insert_started = Instant::now();
    {
        let tx = conn.transaction().map_err(|e| ctx("begin insert tx", e))?;
        tx.execute("DELETE FROM files", [])
            .map_err(|e| ctx("clear files", e))?;
        {
            let mut stmt = tx
                .prepare("INSERT INTO files(path, hash, size, mtime_ns) VALUES (?1, ?2, ?3, ?4)")
                .map_err(|e| ctx("prepare insert", e))?;
            for i in 0..rows {
                let path = format!("Sift/Dates/2026-12/fixture-{i:06}.jpg");
                let hash = blake3_hex(format!("fixture-{i}").as_bytes());
                stmt.execute(params![path, hash, (i as i64) * 1024, i as i64])
                    .map_err(|e| ctx("insert row", e))?;
            }
        }
        tx.commit().map_err(|e| ctx("commit rows", e))?;
    }
    let insert_ms = insert_started.elapsed().as_millis();

    let query_started = Instant::now();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .map_err(|e| ctx("count rows", e))?;
    for i in 0..100usize {
        let hash = blake3_hex(format!("fixture-{i}").as_bytes());
        let _: String = conn
            .query_row("SELECT path FROM files WHERE hash=?1 LIMIT 1", params![hash], |r| r.get(0))
            .map_err(|e| ctx("indexed lookup", e))?;
    }
    let query_ms = query_started.elapsed().as_millis();
    drop(conn);

    let reopen_started = Instant::now();
    let conn = Connection::open(path).map_err(|e| ctx("reopen sqlite cache", e))?;
    let journal_mode_after = configure(&conn)?;
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| ctx("integrity_check", e))?;
    let reopen_ms = reopen_started.elapsed().as_millis();
    let db_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    Ok(json!({
        "rows": rows,
        "count": count,
        "create_ms": create_ms,
        "insert_ms": insert_ms,
        "query_100_ms": query_ms,
        "reopen_integrity_ms": reopen_ms,
        "integrity": integrity,
        "journal_mode": journal_mode,
        "journal_mode_after_reopen": journal_mode_after,
        "db_bytes": db_bytes,
        "wal_file_present": Path::new(&format!("{}-wal", path.display())).exists(),
    }))
}

pub fn check(path: &Path) -> PResult<Value> {
    if !path.is_file() {
        return Err(format!("cache missing: {}", path.display()));
    }
    let conn = Connection::open(path).map_err(|e| ctx("open sqlite cache", e))?;
    let journal_mode = configure(&conn)?;
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| ctx("integrity_check", e))?;
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .map_err(|e| ctx("count rows", e))?;
    let library_id = meta_value(path, "library_id")?;
    let last_seq = meta_value(path, "last_journal_seq")?;
    Ok(json!({
        "integrity": integrity,
        "journal_mode": journal_mode,
        "rows": count,
        "library_id": library_id,
        "last_journal_seq": last_seq,
        "wal_file_present": Path::new(&format!("{}-wal", path.display())).exists(),
        "journal_file_present": Path::new(&format!("{}-journal", path.display())).exists(),
    }))
}

pub fn crash_inside(path: &Path, rows: usize) -> PResult<()> {
    let mut conn = Connection::open(path).map_err(|e| ctx("open sqlite cache", e))?;
    configure(&conn)?;
    init_schema(&conn, "crash-library", 0)?;
    {
        let tx = conn.transaction().map_err(|e| ctx("begin crash setup", e))?;
        tx.execute("DELETE FROM files", [])
            .map_err(|e| ctx("clear crash files", e))?;
        {
            let mut stmt = tx
                .prepare("INSERT INTO files(path, hash, size, mtime_ns) VALUES (?1, ?2, ?3, ?4)")
                .map_err(|e| ctx("prepare crash insert", e))?;
            for i in 0..rows {
                stmt.execute(params![
                    format!("Sift/Dates/crash-{i}.jpg"),
                    format!("hash-{i}"),
                    i as i64,
                    i as i64
                ])
                .map_err(|e| ctx("crash setup insert", e))?;
            }
        }
        tx.commit().map_err(|e| ctx("commit crash setup", e))?;
    }
    let tx = conn.transaction().map_err(|e| ctx("begin crash tx", e))?;
    {
        let mut stmt = tx
            .prepare("INSERT INTO files(path, hash, size, mtime_ns) VALUES (?1, ?2, ?3, ?4)")
            .map_err(|e| ctx("prepare crash tx insert", e))?;
        for i in 0..rows.max(1000) {
            stmt.execute(params![
                format!("Sift/Dates/uncommitted-{i}.jpg"),
                format!("uncommitted-{i}"),
                i as i64,
                i as i64
            ])
            .map_err(|e| ctx("crash tx insert", e))?;
        }
    }
    unsafe { libc::_exit(77) }
}

pub fn rebuild_from_journal(path: &Path, journal_path: &Path, library_id: &str) -> PResult<Value> {
    remove_cache_files(path)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| ctx("create cache dir", e))?;
    }
    let validation = validate_journal(journal_path)?;
    let mut conn = Connection::open(path).map_err(|e| ctx("open rebuilt cache", e))?;
    configure(&conn)?;
    init_schema(&conn, library_id, validation.last_seq)?;
    {
        let tx = conn.transaction().map_err(|e| ctx("begin rebuild", e))?;
        let mut stmt = tx
            .prepare("INSERT INTO files(path, hash, size, mtime_ns) VALUES (?1, ?2, ?3, ?4)")
            .map_err(|e| ctx("prepare rebuild", e))?;
        for rec in &validation.records {
            let p = rec.payload["dst"]
                .as_str()
                .or_else(|| rec.payload["src"].as_str())
                .unwrap_or("unknown");
            let h = rec.payload["hash"].as_str().unwrap_or("no-hash");
            stmt.execute(params![p, h, 0i64, 0i64])
                .map_err(|e| ctx("rebuild insert", e))?;
        }
        drop(stmt);
        tx.commit().map_err(|e| ctx("commit rebuild", e))?;
    }
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .map_err(|e| ctx("rebuild count", e))?;
    Ok(json!({
        "rebuilt": true,
        "rows": rows,
        "last_journal_seq": validation.last_seq,
        "journal_mode": configure(&conn)?,
    }))
}

pub fn append_after_rebuild_test(
    cache_path: &Path,
    journal_path: &Path,
    library_id: &str,
) -> PResult<Value> {
    let rebuilt = rebuild_from_journal(cache_path, journal_path, library_id)?;
    let lock_path = journal_path
        .parent()
        .unwrap_or(Path::new("."))
        .join("lock");
    let _lock = crate::FileLock::acquire(&lock_path)?;
    let mut journal = Journal::open(journal_path)?;
    journal.append(
        "op-after-rebuild",
        "intent",
        Some("i-after".into()),
        json!({"op": "synthetic_after_rebuild"}),
    )?;
    let seq = journal.last_seq();
    let conn = Connection::open(cache_path).map_err(|e| ctx("open rebuilt cache", e))?;
    conn.execute(
        "UPDATE meta SET value=?1 WHERE key='last_journal_seq'",
        params![seq.to_string()],
    )
    .map_err(|e| ctx("update cache seq", e))?;
    let matches = cache_matches(cache_path, library_id, seq)?;
    Ok(json!({"rebuilt": rebuilt, "cache_matches_after_seq_update": matches, "seq": seq}))
}
