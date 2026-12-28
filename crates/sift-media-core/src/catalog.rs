use anyhow::{Context, Result};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

use crate::media::Kind;

pub type ClassificationRow = (String, String, f32, f32, String);

#[derive(Debug, Clone)]
pub struct VideoFrameSig {
    pub frame_idx: i64,
    pub ts_ms: i64,
    pub sig: crate::signature::Signature,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RootRecord {
    pub id: String,
    pub path: String,
    pub managed_dir: Option<String>,
}

#[derive(Debug, Clone)]
pub struct JournalEntry {
    pub id: i64,
    #[allow(dead_code)]
    pub op_id: String,
    pub op: String,
    pub src: String,
    pub dst: String,
    pub hash: String,
    pub meta: String,
    pub status: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub ts: String,
    pub ts_epoch: i64,
    pub op_id: String,
    pub op: String,
    pub kind: String,
    pub src: String,
    pub dst: String,
    pub hash: String,
    pub meta: String,
    pub status: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct OperationSummary {
    pub op_id: String,
    pub ts: String,
    pub ts_epoch: i64,
    pub op: String,
    pub kind: String,
    pub status: String,
    pub entries: usize,
    pub ok: usize,
    pub failed: usize,
    pub restored: usize,
    pub reversible: bool,
}

#[derive(Debug, Clone)]
pub struct JournalRecord {
    pub ts_epoch: i64,
    pub op_id: String,
    pub op: String,
    pub kind: String,
    pub src: String,
    pub dst: String,
    pub hash: String,
    pub meta: String,
    pub status: String,
}

pub struct Catalog {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct CachedFile {
    pub size: i64,
    pub mtime_ns: i64,
    pub hash: String,
    pub taken_at: Option<String>,
    pub taken_src: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Stats {
    pub files: i64,
    pub images: i64,
    pub videos: i64,
    pub unique_hashes: i64,
    pub media_hashes: i64,
    pub roots: i64,
    pub models: Vec<ModelStat>,
    pub classifications: Vec<ClassificationStat>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ModelStat {
    pub model_id: String,
    pub embeddings: i64,
    pub frames: i64,
    pub pending: i64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ClassificationStat {
    pub taxonomy_hash: String,
    pub model_id: String,
    pub count: i64,
    pub unknown: i64,
}

pub struct NewFile<'a> {
    pub path: &'a str,
    pub hash: &'a str,
    pub size: i64,
    pub mtime_ns: i64,
    pub ext: &'a str,
    pub kind: Kind,
    pub identity: Option<&'a str>,
    pub taken_at: Option<&'a str>,
    pub taken_src: &'a str,
}

#[derive(Debug, Clone)]
pub struct DatedFile {
    pub path: String,
    pub hash: String,
    pub kind: String,
    pub size: i64,
    pub taken_at: Option<String>,
    pub taken_src: String,
}

impl Catalog {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create catalog dir {}", parent.display()))?;
        }
        let conn =
            Connection::open(path).with_context(|| format!("open catalog {}", path.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        let cat = Self { conn };
        cat.migrate()?;
        Ok(cat)
    }

    fn has_column(&self, table: &str, column: &str) -> Result<bool> {
        let mut stmt = self.conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            if name == column {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn ensure_column(&self, table: &str, column: &str, decl: &str) -> Result<()> {
        if !self.has_column(table, column)? {
            self.conn
                .execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl};"))?;
        }
        Ok(())
    }

    /// Create a cache table at its current shape. Old shapes are dropped:
    /// their contents are regenerable from the source media.
    fn ensure_cache_table(&self, name: &str, ddl: &str, required: &[&str]) -> Result<()> {
        let exists: bool = self.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get::<_, i64>(0).map(|n| n > 0),
        )?;
        if exists {
            for column in required {
                if !self.has_column(name, column)? {
                    self.conn.execute_batch(&format!("DROP TABLE {name};"))?;
                    break;
                }
            }
        }
        self.conn.execute_batch(ddl)?;
        Ok(())
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS files (
                path       TEXT PRIMARY KEY,
                hash       TEXT,
                size       INTEGER NOT NULL,
                mtime_ns   INTEGER NOT NULL,
                ext        TEXT NOT NULL,
                kind       TEXT NOT NULL,
                identity   TEXT,
                first_seen TEXT NOT NULL DEFAULT (datetime('now')),
                last_seen  TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE INDEX IF NOT EXISTS idx_files_hash ON files(hash);
            CREATE INDEX IF NOT EXISTS idx_files_size ON files(size);
            CREATE TABLE IF NOT EXISTS journal (
                id     INTEGER PRIMARY KEY AUTOINCREMENT,
                ts     TEXT NOT NULL DEFAULT (datetime('now')),
                op     TEXT NOT NULL,
                src    TEXT,
                dst    TEXT,
                hash   TEXT,
                status TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS roots (
                id   TEXT PRIMARY KEY,
                path TEXT NOT NULL UNIQUE
            );",
        )?;
        self.ensure_column("roots", "managed_dir", "TEXT")?;
        self.ensure_column("files", "taken_at", "TEXT")?;
        self.ensure_column("files", "taken_src", "TEXT NOT NULL DEFAULT ''")?;
        self.ensure_column("journal", "op_id", "TEXT NOT NULL DEFAULT ''")?;
        self.ensure_column("journal", "meta", "TEXT NOT NULL DEFAULT ''")?;
        self.ensure_column("journal", "kind", "TEXT NOT NULL DEFAULT ''")?;
        self.ensure_column("journal", "ts_epoch", "INTEGER NOT NULL DEFAULT 0")?;
        self.conn.execute_batch(
            "UPDATE journal SET ts_epoch = COALESCE(CAST(strftime('%s', ts) AS INTEGER), 0)
             WHERE ts_epoch = 0;",
        )?;

        self.ensure_cache_table(
            "signatures",
            "CREATE TABLE IF NOT EXISTS signatures (
                hash   TEXT PRIMARY KEY,
                dhash  INTEGER NOT NULL,
                width  INTEGER NOT NULL,
                height INTEGER NOT NULL,
                luma   BLOB NOT NULL
            );",
            &["hash", "dhash", "width", "height", "luma"],
        )?;
        self.ensure_cache_table(
            "embeddings",
            "CREATE TABLE IF NOT EXISTS embeddings (
                model_id   TEXT NOT NULL,
                hash       TEXT NOT NULL,
                dim        INTEGER NOT NULL,
                dtype      TEXT NOT NULL DEFAULT 'f16',
                vector     BLOB NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                PRIMARY KEY (model_id, hash)
            );",
            &["model_id", "hash", "dim", "dtype", "vector"],
        )?;
        self.ensure_cache_table(
            "classifications",
            "CREATE TABLE IF NOT EXISTS classifications (
                taxonomy_hash TEXT NOT NULL,
                model_id      TEXT NOT NULL,
                hash          TEXT NOT NULL,
                category      TEXT NOT NULL,
                score         REAL NOT NULL,
                margin        REAL NOT NULL,
                source        TEXT NOT NULL,
                classified_at TEXT NOT NULL DEFAULT (datetime('now')),
                PRIMARY KEY (taxonomy_hash, model_id, hash)
            );",
            &["taxonomy_hash", "model_id", "hash", "category", "source"],
        )?;
        self.ensure_cache_table(
            "frame_embeddings",
            "CREATE TABLE IF NOT EXISTS frame_embeddings (
                model_id  TEXT NOT NULL,
                hash      TEXT NOT NULL,
                frame_idx INTEGER NOT NULL,
                ts_ms     INTEGER NOT NULL,
                dim       INTEGER NOT NULL,
                dtype     TEXT NOT NULL DEFAULT 'f16',
                vector    BLOB NOT NULL,
                PRIMARY KEY (model_id, hash, frame_idx)
            );",
            &["model_id", "hash", "frame_idx", "ts_ms", "vector"],
        )?;
        self.ensure_cache_table(
            "text_embeddings",
            "CREATE TABLE IF NOT EXISTS text_embeddings (
                model_id  TEXT NOT NULL,
                text_hash TEXT NOT NULL,
                dim       INTEGER NOT NULL,
                dtype     TEXT NOT NULL DEFAULT 'f16',
                vector    BLOB NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                PRIMARY KEY (model_id, text_hash)
            );",
            &["model_id", "text_hash", "vector"],
        )?;
        self.ensure_cache_table(
            "prototype_embeddings",
            "CREATE TABLE IF NOT EXISTS prototype_embeddings (
                model_id  TEXT NOT NULL,
                cache_key TEXT NOT NULL,
                dim       INTEGER NOT NULL,
                dtype     TEXT NOT NULL DEFAULT 'f16',
                vector    BLOB NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                PRIMARY KEY (model_id, cache_key)
            );",
            &["model_id", "cache_key", "vector"],
        )?;
        self.ensure_cache_table(
            "video_signatures",
            "CREATE TABLE IF NOT EXISTS video_signatures (
                hash      TEXT NOT NULL,
                frame_idx INTEGER NOT NULL,
                ts_ms     INTEGER NOT NULL,
                dhash     INTEGER NOT NULL,
                width     INTEGER NOT NULL,
                height    INTEGER NOT NULL,
                luma      BLOB NOT NULL,
                PRIMARY KEY (hash, frame_idx)
            );",
            &["hash", "frame_idx", "luma"],
        )?;
        Ok(())
    }

    pub fn add_roots(&mut self, roots: &[PathBuf]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare("INSERT OR IGNORE INTO roots (id, path) VALUES (?1, ?2)")?;
            for root in roots {
                let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
                let path = canon.to_string_lossy().into_owned();
                let id = root_id(&canon);
                stmt.execute(params![id, path])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn roots(&self) -> Result<Vec<(String, String)>> {
        Ok(self
            .root_records()?
            .into_iter()
            .map(|r| (r.id, r.path))
            .collect())
    }

    pub fn root_records(&self) -> Result<Vec<RootRecord>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, path, managed_dir FROM roots ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok(RootRecord {
                id: r.get(0)?,
                path: r.get(1)?,
                managed_dir: r.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn set_managed_dir(&mut self, root_id: &str, managed: &Path) -> Result<()> {
        self.conn.execute(
            "UPDATE roots SET managed_dir = ?1 WHERE id = ?2",
            params![managed.to_string_lossy(), root_id],
        )?;
        Ok(())
    }

    pub fn managed_dirs(&self) -> Result<Vec<PathBuf>> {
        let mut out = Vec::new();
        for rec in self.root_records()? {
            if let Some(dir) = rec.managed_dir
                && !dir.is_empty()
            {
                out.push(PathBuf::from(dir));
            }
        }
        Ok(out)
    }

    pub fn journal_has_dst_under(&self, dir: &Path) -> Result<bool> {
        let dir = crate::fsutil::resolve_existing(dir);
        let mut prefix = dir
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_string();
        prefix.push(std::path::MAIN_SEPARATOR);
        let escaped = prefix
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("{escaped}%");
        let hit: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM journal WHERE dst LIKE ?1 ESCAPE '\\'",
            [pattern],
            |r| r.get(0),
        )?;
        Ok(hit > 0)
    }

    pub fn insert_journal(
        &mut self,
        op_id: &str,
        op: &str,
        src: &str,
        dst: &str,
        hash: &str,
        status: &str,
    ) -> Result<i64> {
        self.insert_journal_meta(op_id, op, src, dst, hash, "", status)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_journal_meta(
        &mut self,
        op_id: &str,
        op: &str,
        src: &str,
        dst: &str,
        hash: &str,
        meta: &str,
        status: &str,
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO journal (op_id, op, src, dst, hash, meta, status, ts_epoch)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, CAST(strftime('%s','now') AS INTEGER))",
            params![op_id, op, src, dst, hash, meta, status],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn set_journal_status(&mut self, id: i64, status: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE journal SET status = ?1 WHERE id = ?2",
            params![status, id],
        )?;
        Ok(())
    }

    /// Finish an intent row, storing kind and completion timestamp for JSONL repair.
    pub fn finish_journal(&mut self, id: i64, kind: &str, status: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE journal SET status = ?1,
                kind = CASE WHEN ?2 != '' THEN ?2 ELSE kind END,
                ts_epoch = CAST(strftime('%s','now') AS INTEGER)
             WHERE id = ?3",
            params![status, kind, id],
        )?;
        Ok(())
    }

    /// Insert a batch of move intents in one transaction.
    pub fn insert_journal_intents(
        &mut self,
        rows: &[(&str, &str, &str, &str, &str, &str)],
    ) -> Result<Vec<i64>> {
        let tx = self.conn.transaction()?;
        let mut ids = Vec::with_capacity(rows.len());
        {
            let mut stmt = tx.prepare(
                "INSERT INTO journal (op_id, op, kind, src, dst, hash, status, ts_epoch)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'intent', CAST(strftime('%s','now') AS INTEGER))",
            )?;
            for (op_id, op, kind, src, dst, hash) in rows {
                stmt.execute(params![op_id, op, kind, src, dst, hash])?;
                ids.push(tx.last_insert_rowid());
            }
        }
        tx.commit()?;
        Ok(ids)
    }

    /// Commit move statuses and catalog path updates together.
    pub fn commit_moves(
        &mut self,
        statuses: &[(i64, &str)],
        path_updates: &[(String, String)],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "UPDATE journal SET status = ?1,
                    ts_epoch = CASE WHEN status = 'intent' AND ?1 IN ('ok', 'failed')
                                    THEN CAST(strftime('%s','now') AS INTEGER)
                                    ELSE ts_epoch END
                 WHERE id = ?2",
            )?;
            for (id, status) in statuses {
                stmt.execute(params![status, id])?;
            }
            let mut rename = tx.prepare("UPDATE files SET path = ?1 WHERE path = ?2")?;
            for (old, new) in path_updates {
                rename.execute(params![new, old])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn rename_file_path(&mut self, old: &str, new: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE files SET path = ?1 WHERE path = ?2",
            params![new, old],
        )?;
        Ok(())
    }

    pub fn mark_move_entries_restored(&mut self, dst: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE journal SET status = 'restored'
             WHERE status = 'ok' AND op LIKE 'move:%' AND dst = ?1",
            params![dst],
        )?;
        Ok(())
    }

    pub fn update_journal(
        &mut self,
        id: i64,
        dst: Option<&str>,
        meta: Option<&str>,
        kind: &str,
        status: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE journal SET dst = COALESCE(?1, dst), meta = COALESCE(?2, meta),
                kind = CASE WHEN ?3 != '' THEN ?3 ELSE kind END,
                status = ?4, ts_epoch = CAST(strftime('%s','now') AS INTEGER)
             WHERE id = ?5",
            params![dst, meta, kind, status, id],
        )?;
        Ok(())
    }

    /// Operation history for UI/service consumers, newest first.
    pub fn journal_history(&self) -> Result<Vec<HistoryEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, ts_epoch, op_id, op, COALESCE(kind, ''),
                    COALESCE(src, ''), COALESCE(dst, ''), COALESCE(hash, ''),
                    COALESCE(meta, ''), status
             FROM journal ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                ts: r.get(1)?,
                ts_epoch: r.get(2)?,
                op_id: r.get(3)?,
                op: r.get(4)?,
                kind: r.get(5)?,
                src: r.get(6)?,
                dst: r.get(7)?,
                hash: r.get(8)?,
                meta: r.get(9)?,
                status: r.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// User-action operations grouped by operation id, newest first.
    pub fn operation_summaries(&self) -> Result<Vec<OperationSummary>> {
        let rows = self.journal_history()?;
        let mut out: Vec<OperationSummary> = Vec::new();
        let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for row in rows {
            if row.status == "intent" || row.op == "undo" || row.op.starts_with("undo:") {
                continue;
            }
            let key = if row.op_id.is_empty() {
                format!("legacy-{}", row.id)
            } else {
                row.op_id.clone()
            };
            let restored = row.status == "restored";
            let ok = row.status == "ok";
            let failed = row.status == "failed";
            if let Some(&i) = index.get(&key) {
                let item = &mut out[i];
                item.entries += 1;
                item.ok += usize::from(ok);
                item.failed += usize::from(failed);
                item.restored += usize::from(restored);
                item.ts_epoch = item.ts_epoch.max(row.ts_epoch);
            } else {
                index.insert(key.clone(), out.len());
                out.push(OperationSummary {
                    op_id: key,
                    ts: row.ts.clone(),
                    ts_epoch: row.ts_epoch,
                    op: row.op.clone(),
                    kind: row.kind.clone(),
                    status: "ok".into(),
                    entries: 1,
                    ok: usize::from(ok),
                    failed: usize::from(failed),
                    restored: usize::from(restored),
                    reversible: false,
                });
            }
        }
        for item in &mut out {
            item.status = if item.entries > 0 && item.restored == item.entries {
                "restored".into()
            } else if item.failed > 0 && item.ok == 0 && item.restored == 0 {
                "failed".into()
            } else if item.failed > 0 || item.restored > 0 {
                "partial".into()
            } else {
                "ok".into()
            };
            let reversible_op = item.op.starts_with("move:")
                || item.op.starts_with("clean:")
                || item.op.starts_with("organize:")
                || item.op.starts_with("cluster:")
                || item.op.starts_with("quarantine:");
            item.reversible = reversible_op && item.status != "restored" && item.ok > 0;
        }
        out.sort_by_key(|item| std::cmp::Reverse(item.ts_epoch));
        Ok(out)
    }

    /// Finished journal rows ordered oldest first for rebuilding journal.jsonl.
    pub fn journal_records(&self) -> Result<Vec<JournalRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT ts_epoch, op_id, op, COALESCE(kind, ''), COALESCE(src, ''),
                    COALESCE(dst, ''), COALESCE(hash, ''), COALESCE(meta, ''), status
             FROM journal WHERE status != 'intent' ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(JournalRecord {
                ts_epoch: r.get(0)?,
                op_id: r.get(1)?,
                op: r.get(2)?,
                kind: r.get(3)?,
                src: r.get(4)?,
                dst: r.get(5)?,
                hash: r.get(6)?,
                meta: r.get(7)?,
                status: r.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn journal_entries(&self) -> Result<Vec<JournalEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, op_id, op, COALESCE(src, ''), COALESCE(dst, ''), COALESCE(hash, ''), COALESCE(meta, ''), status
             FROM journal WHERE status = 'ok' ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(JournalEntry {
                id: r.get(0)?,
                op_id: r.get(1)?,
                op: r.get(2)?,
                src: r.get(3)?,
                dst: r.get(4)?,
                hash: r.get(5)?,
                meta: r.get(6)?,
                status: r.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn journal_intents(&self) -> Result<Vec<JournalEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, op_id, op, COALESCE(src, ''), COALESCE(dst, ''), COALESCE(hash, ''), COALESCE(meta, ''), status
             FROM journal WHERE status = 'intent' ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(JournalEntry {
                id: r.get(0)?,
                op_id: r.get(1)?,
                op: r.get(2)?,
                src: r.get(3)?,
                dst: r.get(4)?,
                hash: r.get(5)?,
                meta: r.get(6)?,
                status: r.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// All journal rows (any status) with timestamp, oldest first, for audit export.
    pub fn journal_all(&self) -> Result<Vec<(String, JournalEntry)>> {
        let mut stmt = self.conn.prepare(
            "SELECT ts, id, op_id, op, COALESCE(src, ''), COALESCE(dst, ''), COALESCE(hash, ''), COALESCE(meta, ''), status
             FROM journal ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                JournalEntry {
                    id: r.get(1)?,
                    op_id: r.get(2)?,
                    op: r.get(3)?,
                    src: r.get(4)?,
                    dst: r.get(5)?,
                    hash: r.get(6)?,
                    meta: r.get(7)?,
                    status: r.get(8)?,
                },
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn cached_files(&self) -> Result<std::collections::HashMap<String, CachedFile>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, size, mtime_ns, hash, taken_at, taken_src FROM files
             WHERE hash IS NOT NULL AND hash != ''",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                CachedFile {
                    size: r.get(1)?,
                    mtime_ns: r.get(2)?,
                    hash: r.get(3)?,
                    taken_at: r.get(4)?,
                    taken_src: r.get(5)?,
                },
            ))
        })?;
        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (path, file) = row?;
            map.insert(path, file);
        }
        Ok(map)
    }

    pub fn upsert_files(&mut self, files: &[NewFile<'_>]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO files (path, hash, size, mtime_ns, ext, kind, identity, taken_at, taken_src, last_seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, datetime('now'))
                 ON CONFLICT(path) DO UPDATE SET
                    hash       = excluded.hash,
                    size       = excluded.size,
                    mtime_ns   = excluded.mtime_ns,
                    ext        = excluded.ext,
                    kind       = excluded.kind,
                    identity   = excluded.identity,
                    taken_at   = excluded.taken_at,
                    taken_src  = excluded.taken_src,
                    last_seen  = datetime('now')",
            )?;
            for f in files {
                stmt.execute(params![
                    f.path,
                    f.hash,
                    f.size,
                    f.mtime_ns,
                    f.ext,
                    f.kind.as_str(),
                    f.identity,
                    f.taken_at,
                    f.taken_src
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Delete catalog rows under a successfully scanned root that were not seen.
    /// Never touches rows under excluded output trees or outside `root`; journal/history untouched.
    pub fn prune_missing_under(
        &mut self,
        root: &Path,
        seen: &std::collections::HashSet<String>,
        exclude: &[PathBuf],
    ) -> Result<usize> {
        let root_text = root.to_string_lossy();
        let mut prefix = root_text.trim_end_matches(['/', '\\']).to_string();
        prefix.push(std::path::MAIN_SEPARATOR);
        let escaped = prefix
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("{escaped}%");
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM files WHERE path LIKE ?1 ESCAPE '\\'")?;
        let rows = stmt.query_map([pattern], |r| r.get::<_, String>(0))?;
        let mut remove = Vec::new();
        for row in rows {
            let path = row?;
            let p = Path::new(&path);
            if !p.starts_with(root) {
                continue;
            }
            if exclude.iter().any(|o| p.starts_with(o)) {
                continue;
            }
            if !seen.contains(&path) {
                remove.push(path);
            }
        }
        drop(stmt);
        if remove.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        {
            let mut del = tx.prepare("DELETE FROM files WHERE path = ?1")?;
            for path in &remove {
                del.execute(params![path])?;
            }
        }
        tx.commit()?;
        Ok(remove.len())
    }

    pub fn touch_file(
        &mut self,
        path: &str,
        size: i64,
        mtime_ns: i64,
        identity: Option<&str>,
        taken_at: Option<&str>,
        taken_src: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO files (path, size, mtime_ns, ext, kind, identity, hash, taken_at, taken_src, last_seen)
             VALUES (?1, ?2, ?3, '', '', ?4, NULL, ?5, ?6, datetime('now'))
             ON CONFLICT(path) DO UPDATE SET
                size = excluded.size,
                mtime_ns = excluded.mtime_ns,
                identity = excluded.identity,
                taken_at = excluded.taken_at,
                taken_src = excluded.taken_src,
                last_seen = datetime('now')",
            params![path, size, mtime_ns, identity, taken_at, taken_src],
        )?;
        Ok(())
    }

    pub fn dated_media(&self) -> Result<Vec<DatedFile>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, hash, kind, size, taken_at, taken_src FROM files
             WHERE hash IS NOT NULL AND hash != '' AND kind IN ('image', 'video')
             ORDER BY path",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(DatedFile {
                path: r.get(0)?,
                hash: r.get(1)?,
                kind: r.get(2)?,
                size: r.get(3)?,
                taken_at: r.get(4)?,
                taken_src: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn stats(&self) -> Result<Stats> {
        let files: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))?;
        let images: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM files WHERE kind = 'image'", [], |r| {
                    r.get(0)
                })?;
        let videos: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM files WHERE kind = 'video'", [], |r| {
                    r.get(0)
                })?;
        let unique_hashes: i64 = self.conn.query_row(
            "SELECT COUNT(DISTINCT hash) FROM files WHERE hash IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        let media_hashes: i64 = self.conn.query_row(
            "SELECT COUNT(DISTINCT hash) FROM files
             WHERE kind IN ('image', 'video') AND hash IS NOT NULL AND hash != ''",
            [],
            |r| r.get(0),
        )?;
        let roots: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM roots", [], |r| r.get(0))?;

        let mut model_ids = Vec::new();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT DISTINCT model_id FROM embeddings ORDER BY model_id")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for row in rows {
                model_ids.push(row?);
            }
        }
        let mut models = Vec::new();
        for model_id in model_ids {
            let embeddings: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM embeddings WHERE model_id = ?1",
                [&model_id],
                |r| r.get(0),
            )?;
            let frames: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM frame_embeddings WHERE model_id = ?1",
                [&model_id],
                |r| r.get(0),
            )?;
            let pending: i64 = self.conn.query_row(
                "SELECT COUNT(DISTINCT f.hash) FROM files f
                 LEFT JOIN embeddings e ON e.hash = f.hash AND e.model_id = ?1
                 WHERE f.kind IN ('image', 'video') AND f.hash IS NOT NULL AND f.hash != ''
                   AND e.hash IS NULL",
                [&model_id],
                |r| r.get(0),
            )?;
            models.push(ModelStat {
                model_id,
                embeddings,
                frames,
                pending,
            });
        }

        let mut class_keys = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT DISTINCT taxonomy_hash, model_id FROM classifications
                 ORDER BY taxonomy_hash, model_id",
            )?;
            let rows =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                class_keys.push(row?);
            }
        }
        let mut classifications = Vec::new();
        for (taxonomy_hash, model_id) in class_keys {
            let count: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM classifications WHERE taxonomy_hash = ?1 AND model_id = ?2",
                params![&taxonomy_hash, &model_id],
                |r| r.get(0),
            )?;
            let unknown: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM classifications
                 WHERE taxonomy_hash = ?1 AND model_id = ?2 AND category = 'unknown'",
                params![&taxonomy_hash, &model_id],
                |r| r.get(0),
            )?;
            classifications.push(ClassificationStat {
                taxonomy_hash,
                model_id,
                count,
                unknown,
            });
        }
        Ok(Stats {
            files,
            images,
            videos,
            unique_hashes,
            media_hashes,
            roots,
            models,
            classifications,
        })
    }

    pub fn dedup_rows(&self) -> Result<Vec<crate::dedup::Row>> {
        self.rows_where("kind = 'image' OR kind = 'video'")
    }

    pub fn image_rows(&self) -> Result<Vec<crate::dedup::Row>> {
        self.rows_where("kind = 'image'")
    }

    pub fn video_rows(&self) -> Result<Vec<crate::dedup::Row>> {
        self.rows_where("kind = 'video'")
    }

    fn rows_where(&self, filter: &str) -> Result<Vec<crate::dedup::Row>> {
        let sql = format!(
            "SELECT path, hash, size, mtime_ns FROM files WHERE hash IS NOT NULL AND hash != '' AND {filter} ORDER BY path"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| {
            Ok(crate::dedup::Row {
                path: r.get(0)?,
                hash: r.get(1)?,
                size: r.get(2)?,
                mtime_ns: r.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn load_signatures(
        &self,
    ) -> Result<std::collections::HashMap<String, crate::signature::Signature>> {
        let mut stmt = self
            .conn
            .prepare("SELECT hash, dhash, width, height, luma FROM signatures")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                crate::signature::Signature {
                    dhash: r.get::<_, i64>(1)? as u64,
                    width: r.get::<_, i64>(2)? as u32,
                    height: r.get::<_, i64>(3)? as u32,
                    luma: r.get::<_, Vec<u8>>(4)?,
                },
            ))
        })?;
        let mut out = std::collections::HashMap::new();
        for row in rows {
            let (hash, sig) = row?;
            out.insert(hash, sig);
        }
        Ok(out)
    }

    pub fn put_signatures(&mut self, items: &[(&str, &crate::signature::Signature)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO signatures (hash, dhash, width, height, luma)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(hash) DO UPDATE SET
                    dhash = excluded.dhash,
                    width = excluded.width,
                    height = excluded.height,
                    luma = excluded.luma",
            )?;
            for (hash, sig) in items {
                stmt.execute(params![
                    hash,
                    sig.dhash as i64,
                    sig.width as i64,
                    sig.height as i64,
                    sig.luma
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_video_signatures(
        &self,
    ) -> Result<std::collections::HashMap<String, Vec<VideoFrameSig>>> {
        let mut stmt = self.conn.prepare(
            "SELECT hash, frame_idx, ts_ms, dhash, width, height, luma
             FROM video_signatures ORDER BY hash, frame_idx",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                VideoFrameSig {
                    frame_idx: r.get(1)?,
                    ts_ms: r.get(2)?,
                    sig: crate::signature::Signature {
                        dhash: r.get::<_, i64>(3)? as u64,
                        width: r.get(4)?,
                        height: r.get(5)?,
                        luma: r.get(6)?,
                    },
                },
            ))
        })?;
        let mut out: std::collections::HashMap<String, Vec<VideoFrameSig>> =
            std::collections::HashMap::new();
        for row in rows {
            let (hash, sig) = row?;
            out.entry(hash).or_default().push(sig);
        }
        Ok(out)
    }

    pub fn put_video_signatures(&mut self, items: &[(&str, Vec<VideoFrameSig>)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut del = tx.prepare("DELETE FROM video_signatures WHERE hash = ?1")?;
            let mut ins = tx.prepare(
                "INSERT INTO video_signatures (hash, frame_idx, ts_ms, dhash, width, height, luma)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (hash, frames) in items {
                del.execute(params![hash])?;
                for f in frames {
                    ins.execute(params![
                        hash,
                        f.frame_idx,
                        f.ts_ms,
                        f.sig.dhash as i64,
                        f.sig.width,
                        f.sig.height,
                        f.sig.luma
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    #[cfg(test)]
    pub fn pending_images(&self, model_id: &str) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.hash, MIN(f.path) AS path
             FROM files f
             LEFT JOIN embeddings e ON e.hash = f.hash AND e.model_id = ?1
             WHERE f.kind = 'image' AND f.hash IS NOT NULL AND f.hash != '' AND e.hash IS NULL
             GROUP BY f.hash ORDER BY path",
        )?;
        let rows = stmt.query_map([model_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn pending_media(&self, model_id: &str) -> Result<Vec<(String, String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.hash, MIN(f.path) AS path, MIN(f.kind) AS kind
             FROM files f
             LEFT JOIN embeddings e ON e.hash = f.hash AND e.model_id = ?1
             WHERE f.kind IN ('image', 'video') AND f.hash IS NOT NULL AND f.hash != ''
               AND e.hash IS NULL
             GROUP BY f.hash ORDER BY path",
        )?;
        let rows = stmt.query_map([model_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn media_hash_count(&self) -> Result<i64> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(DISTINCT hash) FROM files WHERE kind IN ('image', 'video') AND hash IS NOT NULL AND hash != ''",
            [],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    pub fn put_frame_embeddings(
        &mut self,
        model_id: &str,
        hash: &str,
        frames: &[(i64, i64, Vec<f32>)],
    ) -> Result<()> {
        if frames.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            tx.execute(
                "DELETE FROM frame_embeddings WHERE model_id = ?1 AND hash = ?2",
                params![model_id, hash],
            )?;
            let mut stmt = tx.prepare(
                "INSERT INTO frame_embeddings (model_id, hash, frame_idx, ts_ms, dim, dtype, vector)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'f16', ?6)",
            )?;
            for (idx, ts_ms, vec) in frames {
                let bytes: Vec<u8> = vec
                    .iter()
                    .flat_map(|v| half::f16::from_f32(*v).to_le_bytes())
                    .collect();
                stmt.execute(params![model_id, hash, idx, ts_ms, vec.len() as i64, bytes])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn embedding_count(&self, model_id: &str) -> Result<i64> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM embeddings WHERE model_id = ?1",
            [model_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    pub fn load_embeddings_f16(&self, model_id: &str) -> Result<Vec<(String, Vec<half::f16>)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT hash, vector FROM embeddings WHERE model_id = ?1 ORDER BY hash")?;
        let rows = stmt.query_map([model_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (hash, bytes) = row?;
            if bytes.len() % 2 != 0 {
                anyhow::bail!("embedding {} has odd f16 byte length {}", hash, bytes.len());
            }
            let vec: Vec<half::f16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| half::f16::from_le_bytes(*c))
                .collect();
            out.push((hash, vec));
        }
        Ok(out)
    }

    pub fn load_embeddings(&self, model_id: &str) -> Result<Vec<(String, Vec<f32>)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT hash, vector FROM embeddings WHERE model_id = ?1 ORDER BY hash")?;
        let rows = stmt.query_map([model_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (hash, bytes) = row?;
            out.push((hash, decode_f16(&bytes)?));
        }
        Ok(out)
    }

    pub fn get_embedding(&self, model_id: &str, hash: &str) -> Result<Option<Vec<f32>>> {
        use rusqlite::OptionalExtension;
        let bytes: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT vector FROM embeddings WHERE model_id = ?1 AND hash = ?2",
                params![model_id, hash],
                |r| r.get(0),
            )
            .optional()?;
        match bytes {
            Some(b) => Ok(Some(decode_f16(&b)?)),
            None => Ok(None),
        }
    }

    pub fn load_frame_embeddings(
        &self,
        model_id: &str,
    ) -> Result<std::collections::HashMap<String, Vec<Vec<f32>>>> {
        let mut stmt = self.conn.prepare(
            "SELECT hash, vector FROM frame_embeddings WHERE model_id = ?1 ORDER BY hash, frame_idx",
        )?;
        let rows = stmt.query_map([model_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        let mut map: std::collections::HashMap<String, Vec<Vec<f32>>> =
            std::collections::HashMap::new();
        for row in rows {
            let (hash, bytes) = row?;
            map.entry(hash).or_default().push(decode_f16(&bytes)?);
        }
        Ok(map)
    }

    pub fn load_text_embeddings(
        &self,
        model_id: &str,
    ) -> Result<std::collections::HashMap<String, Vec<f32>>> {
        let mut stmt = self
            .conn
            .prepare("SELECT text_hash, vector FROM text_embeddings WHERE model_id = ?1")?;
        let rows = stmt.query_map([model_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (k, bytes) = row?;
            map.insert(k, decode_f16(&bytes)?);
        }
        Ok(map)
    }

    pub fn put_text_embeddings(
        &mut self,
        model_id: &str,
        items: &[(String, Vec<f32>)],
    ) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO text_embeddings (model_id, text_hash, dim, dtype, vector)
                 VALUES (?1, ?2, ?3, 'f16', ?4)",
            )?;
            for (text_hash, vec) in items {
                stmt.execute(params![
                    model_id,
                    text_hash,
                    vec.len() as i64,
                    encode_f16(vec)
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_prototype(&self, model_id: &str, cache_key: &str) -> Result<Option<Vec<f32>>> {
        use rusqlite::OptionalExtension;
        let bytes: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT vector FROM prototype_embeddings WHERE model_id = ?1 AND cache_key = ?2",
                params![model_id, cache_key],
                |r| r.get(0),
            )
            .optional()?;
        match bytes {
            Some(b) => Ok(Some(decode_f16(&b)?)),
            None => Ok(None),
        }
    }

    pub fn put_prototype(&mut self, model_id: &str, cache_key: &str, vec: &[f32]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO prototype_embeddings (model_id, cache_key, dim, dtype, vector)
             VALUES (?1, ?2, ?3, 'f16', ?4)",
            params![model_id, cache_key, vec.len() as i64, encode_f16(vec)],
        )?;
        Ok(())
    }

    pub fn pending_classifications(
        &self,
        taxonomy_hash: &str,
        model_id: &str,
    ) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.hash FROM embeddings e
             WHERE e.model_id = ?1
               AND NOT EXISTS (
                 SELECT 1 FROM classifications c
                 WHERE c.taxonomy_hash = ?2 AND c.model_id = ?1 AND c.hash = e.hash
               )
             ORDER BY e.hash",
        )?;
        let rows = stmt.query_map(params![model_id, taxonomy_hash], |r| r.get(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn put_classifications(
        &mut self,
        taxonomy_hash: &str,
        model_id: &str,
        items: &[ClassificationRow],
    ) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO classifications
                    (taxonomy_hash, model_id, hash, category, score, margin, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (hash, cat, score, margin, source) in items {
                stmt.execute(params![
                    taxonomy_hash,
                    model_id,
                    hash,
                    cat,
                    score,
                    margin,
                    source
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn classification_count(&self, taxonomy_hash: &str, model_id: &str) -> Result<i64> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM classifications WHERE taxonomy_hash = ?1 AND model_id = ?2",
            params![taxonomy_hash, model_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    pub fn paths_by_hash(&self) -> Result<std::collections::HashMap<String, Vec<String>>> {
        let mut stmt = self.conn.prepare(
            "SELECT hash, path FROM files
             WHERE kind IN ('image', 'video') AND hash IS NOT NULL AND hash != ''
             ORDER BY hash, path",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut map: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for row in rows {
            let (hash, path) = row?;
            map.entry(hash).or_default().push(path);
        }
        Ok(map)
    }

    pub fn put_embeddings(&mut self, model_id: &str, items: &[(String, Vec<f32>)]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO embeddings (model_id, hash, dim, dtype, vector)
                 VALUES (?1, ?2, ?3, 'f16', ?4)",
            )?;
            for (hash, vec) in items {
                let bytes: Vec<u8> = vec
                    .iter()
                    .flat_map(|v| half::f16::from_f32(*v).to_le_bytes())
                    .collect();
                stmt.execute(params![model_id, hash, vec.len() as i64, bytes])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    #[cfg(test)]
    pub fn raw_vector_len(&self, model_id: &str, hash: &str) -> Result<i64> {
        use rusqlite::OptionalExtension;
        let len = self
            .conn
            .query_row(
                "SELECT length(vector) FROM embeddings WHERE model_id = ?1 AND hash = ?2",
                params![model_id, hash],
                |r| r.get::<_, i64>(0),
            )
            .optional()?;
        Ok(len.unwrap_or(-1))
    }

    pub fn load_classifications(
        &self,
        taxonomy_hash: &str,
        model_id: &str,
    ) -> Result<Vec<ClassificationRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT hash, category, score, margin, source FROM classifications
             WHERE taxonomy_hash = ?1 AND model_id = ?2 ORDER BY hash",
        )?;
        let rows = stmt.query_map(params![taxonomy_hash, model_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn file_hash(&self, path: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .conn
            .query_row("SELECT hash FROM files WHERE path = ?1", [path], |r| {
                r.get(0)
            })
            .optional()?)
    }
}

pub fn default_catalog_path(data_dir: &Path) -> PathBuf {
    data_dir.join("catalog.sqlite")
}

fn encode_f16(vec: &[f32]) -> Vec<u8> {
    vec.iter()
        .flat_map(|v| half::f16::from_f32(*v).to_le_bytes())
        .collect()
}

fn decode_f16(bytes: &[u8]) -> Result<Vec<f32>> {
    if !bytes.len().is_multiple_of(2) {
        anyhow::bail!("embedding has odd byte length {}", bytes.len());
    }
    Ok(bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| half::f16::from_le_bytes(*b).to_f32())
        .collect())
}

fn root_id(root: &Path) -> String {
    let base = root
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| {
            s.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "root".into());
    let path = root.to_string_lossy();
    let digest = blake3::hash(path.as_bytes()).to_hex();
    format!("{base}-{}", &digest[..8])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn opens_legacy_catalog_and_upgrades_in_place() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "sift-catalog-migrate-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE files (
                    path       TEXT PRIMARY KEY,
                    hash       TEXT,
                    size       INTEGER NOT NULL,
                    mtime_ns   INTEGER NOT NULL,
                    ext        TEXT NOT NULL,
                    kind       TEXT NOT NULL,
                    identity   TEXT,
                    first_seen TEXT NOT NULL DEFAULT (datetime('now')),
                    last_seen  TEXT NOT NULL DEFAULT (datetime('now'))
                 );
                 CREATE TABLE journal (
                    id     INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts     TEXT NOT NULL DEFAULT (datetime('now')),
                    op     TEXT NOT NULL,
                    src    TEXT,
                    dst    TEXT,
                    hash   TEXT,
                    status TEXT NOT NULL
                 );
                 CREATE TABLE signatures (hash TEXT PRIMARY KEY, dhash INTEGER NOT NULL);",
            )
            .unwrap();
        }
        let mut cat = Catalog::open(&path).unwrap();
        cat.insert_journal_meta("op", "test:kind", "src", "dst", "h", "meta", "ok")
            .unwrap();
        let rows = cat.journal_all().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1.meta, "meta");
        assert_eq!(rows[0].1.status, "ok");
        cat.put_video_signatures(&[("h", vec![])]).unwrap();
        assert!(cat.load_video_signatures().unwrap().is_empty());
        assert!(cat.dated_media().unwrap().is_empty());
        // old cache table shape was rebuilt
        assert!(cat.load_signatures().unwrap().is_empty());
        drop(cat);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
