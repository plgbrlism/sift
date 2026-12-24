use anyhow::{Context, Result};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

use crate::media::Kind;

pub struct Catalog {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct CachedFile {
    pub size: i64,
    pub mtime_ns: i64,
    pub hash: String,
}

#[derive(Debug, serde::Serialize)]
pub struct Stats {
    pub files: i64,
    pub images: i64,
    pub videos: i64,
    pub unique_hashes: i64,
}

pub struct NewFile<'a> {
    pub path: &'a str,
    pub hash: &'a str,
    pub size: i64,
    pub mtime_ns: i64,
    pub ext: &'a str,
    pub kind: Kind,
    pub identity: Option<&'a str>,
}

impl Catalog {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create catalog dir {}", parent.display()))?;
        }
        let conn =
            Connection::open(path).with_context(|| format!("open catalog {}", path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let cat = Self { conn };
        cat.migrate()?;
        Ok(cat)
    }

    fn migrate(&self) -> Result<()> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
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
                CREATE TABLE IF NOT EXISTS signatures (
                    hash   TEXT PRIMARY KEY,
                    dhash  INTEGER NOT NULL,
                    width  INTEGER NOT NULL,
                    height INTEGER NOT NULL,
                    luma   BLOB NOT NULL
                );
                CREATE TABLE IF NOT EXISTS embeddings (
                    model_id   TEXT NOT NULL,
                    hash       TEXT NOT NULL,
                    dim        INTEGER NOT NULL,
                    dtype      TEXT NOT NULL DEFAULT 'f16',
                    vector     BLOB NOT NULL,
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    PRIMARY KEY (model_id, hash)
                );
                CREATE TABLE IF NOT EXISTS classifications (
                    taxonomy_hash TEXT NOT NULL,
                    model_id      TEXT NOT NULL,
                    hash          TEXT NOT NULL,
                    category      TEXT NOT NULL,
                    score         REAL NOT NULL,
                    margin        REAL NOT NULL,
                    source        TEXT NOT NULL,
                    classified_at TEXT NOT NULL DEFAULT (datetime('now')),
                    PRIMARY KEY (taxonomy_hash, model_id, hash)
                );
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
                );
                CREATE TABLE IF NOT EXISTS frame_embeddings (
                    model_id  TEXT NOT NULL,
                    hash      TEXT NOT NULL,
                    frame_idx INTEGER NOT NULL,
                    ts_ms     INTEGER NOT NULL,
                    dim       INTEGER NOT NULL,
                    dtype     TEXT NOT NULL DEFAULT 'f16',
                    vector    BLOB NOT NULL,
                    PRIMARY KEY (model_id, hash, frame_idx)
                );
                PRAGMA user_version = 5;",
            )?;
        } else {
            if version < 2 {
                // v1 did not store decoded dimensions
                self.conn.execute_batch(
                    "DROP TABLE IF EXISTS signatures;
                     CREATE TABLE signatures (
                        hash   TEXT PRIMARY KEY,
                        dhash  INTEGER NOT NULL,
                        width  INTEGER NOT NULL,
                        height INTEGER NOT NULL,
                        luma   BLOB NOT NULL
                     );
                     PRAGMA user_version = 2;",
                )?;
            }
            if version < 3 {
                self.conn.execute_batch(
                    "CREATE TABLE IF NOT EXISTS roots (
                        id   TEXT PRIMARY KEY,
                        path TEXT NOT NULL UNIQUE
                     );
                     PRAGMA user_version = 3;",
                )?;
            }
            if version < 4 {
                self.conn.execute_batch(
                    "DROP TABLE IF EXISTS embeddings;
                     CREATE TABLE embeddings (
                        model_id   TEXT NOT NULL,
                        hash       TEXT NOT NULL,
                        dim        INTEGER NOT NULL,
                        dtype      TEXT NOT NULL DEFAULT 'f16',
                        vector     BLOB NOT NULL,
                        created_at TEXT NOT NULL DEFAULT (datetime('now')),
                        PRIMARY KEY (model_id, hash)
                     );
                     PRAGMA user_version = 4;",
                )?;
            }
            if version < 5 {
                self.conn.execute_batch(
                    "CREATE TABLE IF NOT EXISTS frame_embeddings (
                        model_id  TEXT NOT NULL,
                        hash      TEXT NOT NULL,
                        frame_idx INTEGER NOT NULL,
                        ts_ms     INTEGER NOT NULL,
                        dim       INTEGER NOT NULL,
                        dtype     TEXT NOT NULL DEFAULT 'f16',
                        vector    BLOB NOT NULL,
                        PRIMARY KEY (model_id, hash, frame_idx)
                     );
                     PRAGMA user_version = 5;",
                )?;
            }
        }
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
        let mut stmt = self
            .conn
            .prepare("SELECT id, path FROM roots ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn append_journal(
        &mut self,
        op: &str,
        src: &str,
        dst: &str,
        hash: Option<&str>,
        status: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO journal (op, src, dst, hash, status) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![op, src, dst, hash, status],
        )?;
        Ok(())
    }

    pub fn cached_files(&self) -> Result<std::collections::HashMap<String, CachedFile>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, size, mtime_ns, hash FROM files WHERE hash IS NOT NULL AND hash != ''",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                CachedFile {
                    size: r.get(1)?,
                    mtime_ns: r.get(2)?,
                    hash: r.get(3)?,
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
                "INSERT INTO files (path, hash, size, mtime_ns, ext, kind, identity, last_seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, datetime('now'))
                 ON CONFLICT(path) DO UPDATE SET
                    hash       = excluded.hash,
                    size       = excluded.size,
                    mtime_ns   = excluded.mtime_ns,
                    ext        = excluded.ext,
                    kind       = excluded.kind,
                    identity   = excluded.identity,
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
                    f.identity
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn touch_file(
        &mut self,
        path: &str,
        size: i64,
        mtime_ns: i64,
        identity: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO files (path, size, mtime_ns, ext, kind, identity, hash, last_seen)
             VALUES (?1, ?2, ?3, '', '', ?4, NULL, datetime('now'))
             ON CONFLICT(path) DO UPDATE SET
                size = excluded.size,
                mtime_ns = excluded.mtime_ns,
                identity = excluded.identity,
                last_seen = datetime('now')",
            params![path, size, mtime_ns, identity],
        )?;
        Ok(())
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
        Ok(Stats {
            files,
            images,
            videos,
            unique_hashes,
        })
    }

    pub fn dedup_rows(&self) -> Result<Vec<crate::dedup::Row>> {
        self.rows_where("kind = 'image' OR kind = 'video'")
    }

    pub fn image_rows(&self) -> Result<Vec<crate::dedup::Row>> {
        self.rows_where("kind = 'image'")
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
            if bytes.len() % 2 != 0 {
                anyhow::bail!("embedding for {hash} has odd byte length {}", bytes.len());
            }
            let vec: Vec<f32> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| half::f16::from_le_bytes(*b).to_f32())
                .collect();
            out.push((hash, vec));
        }
        Ok(out)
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

    #[cfg(test)]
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

pub fn default_catalog_path(out: &Path) -> PathBuf {
    out.join(".sift").join("catalog.sqlite")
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
