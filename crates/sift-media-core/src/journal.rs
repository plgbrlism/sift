use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::canonical::blake3_digest;
use crate::error::{ErrorCode, coded};
use crate::library::Library;

const JOURNAL_DOMAIN: &str = "sift.journal.v1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EntryRecord {
    pub seq: u64,
    pub op_id: String,
    pub kind: String,
    pub phase: String,
    pub item_id: String,
    pub path_scope: String,
    pub src: Option<String>,
    pub dst: Option<String>,
    pub hash: Option<String>,
    pub status: Option<String>,
    pub error: Option<String>,
    pub ts: String,
    pub checksum: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OperationRecord {
    pub seq: u64,
    pub op_id: String,
    pub record: String,
    pub kind: String,
    pub mode: Option<String>,
    pub plan_id: String,
    pub plan_digest: String,
    pub state: String,
    pub revision: u64,
    pub started: String,
    pub finished: Option<String>,
    pub counts: BTreeMap<String, u64>,
    pub checksum: String,
}

fn checksum<T: Serialize>(value: &T) -> Result<String> {
    let mut value = serde_json::to_value(value)?;
    if let Value::Object(map) = &mut value {
        map.remove("checksum");
    }
    blake3_digest(JOURNAL_DOMAIN, &value)
}

fn verify_checksum<T: Serialize>(record: &T, stored: &str) -> Result<()> {
    if checksum(record)? != stored {
        bail!(coded(
            ErrorCode::InvalidInput,
            "journal record checksum mismatch; refusing to guess"
        ));
    }
    Ok(())
}

fn read_records<T: DeserializeOwned + Serialize + Seq>(path: &Path) -> Result<(Vec<T>, u64)> {
    if !path.exists() {
        return Ok((Vec::new(), 0));
    }
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let mut records = Vec::new();
    let mut offset = 0usize;
    let mut last_seq = 0u64;
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(rel_end) = bytes[pos..].iter().position(|b| *b == b'\n') else {
            // An unterminated tail is an interrupted append. It is not committed;
            // repair truncates it before the next append.
            break;
        };
        let end = pos + rel_end;
        let line = &bytes[pos..end];
        if line.is_empty() {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("journal {} contains an empty line", path.display())
            ));
        }
        let record = parse_record::<T>(line).with_context(|| {
            format!(
                "journal integrity error at line ending in byte {} of {}",
                end,
                path.display()
            )
        })?;
        let seq = seq_of(&record);
        if seq != last_seq + 1 {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!(
                    "journal {} has non-contiguous sequence {seq} after {last_seq}",
                    path.display()
                )
            ));
        }
        last_seq = seq;
        records.push(record);
        pos = end + 1;
        offset = pos;
    }
    Ok((records, offset as u64))
}

trait Seq {
    fn seq(&self) -> u64;
}
impl Seq for EntryRecord {
    fn seq(&self) -> u64 {
        self.seq
    }
}
impl Seq for OperationRecord {
    fn seq(&self) -> u64 {
        self.seq
    }
}

fn seq_of<T: Seq>(record: &T) -> u64 {
    record.seq()
}

fn parse_record<T: DeserializeOwned + Serialize + Seq>(line: &[u8]) -> Result<T> {
    let record: T = serde_json::from_slice(line).map_err(|e| anyhow::anyhow!("{e}"))?;
    // Serialize back into a value to locate checksum uniformly.
    let value = serde_json::to_value(&record)?;
    let stored = value
        .get("checksum")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("missing checksum"))?;
    verify_checksum(&record, stored)?;
    Ok(record)
}

fn repair_tail(path: &Path, valid_offset: u64) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let len = std::fs::metadata(path)?.len();
    if len == valid_offset {
        return Ok(());
    }
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    file.set_len(valid_offset)?;
    file.sync_all()?;
    if let Some(parent) = path.parent() {
        crate::fsutil::sync_dir(parent)?;
    }
    Ok(())
}

fn append<T: Serialize + DeserializeOwned, R: DeserializeOwned + Serialize + Seq>(
    path: &Path,
    mut make: impl FnMut(u64) -> Result<T>,
) -> Result<T> {
    crate::fsutil::create_dir_synced(path.parent().unwrap())?;
    let (records, valid_offset) = read_records::<R>(path)?;
    repair_tail(path, valid_offset)?;
    let next = records.last().map(seq_of).unwrap_or(0) + 1;
    let record = make(next)?;
    let mut value = serde_json::to_value(&record)?;
    if let Value::Object(map) = &mut value {
        map.insert("seq".into(), Value::from(next));
    }
    let checksum_value = checksum(&value)?;
    if let Value::Object(map) = &mut value {
        map.insert("checksum".into(), Value::String(checksum_value));
    }
    let bytes = serde_json::to_vec(&value)?;
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&bytes)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    crate::fsutil::sync_dir(path.parent().unwrap())?;
    let final_record: T = serde_json::from_value(value)?;
    let _ = records;
    Ok(final_record)
}

pub fn append_entry(
    library: &Library,
    make: impl FnMut(u64) -> Result<EntryRecord>,
) -> Result<EntryRecord> {
    let path = library.journal_dir().join("entries.jsonl");
    append::<EntryRecord, EntryRecord>(&path, make)
}

pub fn append_operation(
    library: &Library,
    make: impl FnMut(u64) -> Result<OperationRecord>,
) -> Result<OperationRecord> {
    let path = library.journal_dir().join("operations.jsonl");
    append::<OperationRecord, OperationRecord>(&path, make)
}

pub fn read_entries(library: &Library) -> Result<Vec<EntryRecord>> {
    Ok(read_records::<EntryRecord>(&library.journal_dir().join("entries.jsonl"))?.0)
}

pub fn read_operations(library: &Library) -> Result<Vec<OperationRecord>> {
    Ok(read_records::<OperationRecord>(&library.journal_dir().join("operations.jsonl"))?.0)
}

#[allow(dead_code)]
fn _assert_file_traits(_f: &mut File) -> Result<()> {
    _f.seek(SeekFrom::Start(0))?;
    let mut b = [0u8; 1];
    let _ = _f.read(&mut b)?;
    Ok(())
}
