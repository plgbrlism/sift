use anyhow::{Context, Result};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::{File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

use crate::catalog::{Catalog, NewFile};
use crate::error::{ErrorCode, ErrorRecord, coded, error_code};
use crate::fsutil;
use crate::media::{self, Kind};
use crate::progress::Progress;

pub type ScanError = ErrorRecord;

#[derive(Debug, Default, Serialize)]
pub struct ScanReport {
    pub roots: Vec<String>,
    pub files_found: usize,
    pub images: usize,
    pub videos: usize,
    pub skipped_unsupported: usize,
    pub hashed: usize,
    pub reused: usize,
    pub hardlinked: usize,
    pub unique_hashes: usize,
    pub dated: usize,
    pub pruned: usize,
}

struct Entry {
    path: String,
    size: i64,
    mtime_ns: i64,
    ext: String,
    kind: Kind,
    identity: Option<String>,
}

struct RootScan {
    path: String,
    complete: bool,
}

fn walk_roots(
    roots: &[PathBuf],
    excludes: &[PathBuf],
    progress: &Progress,
) -> (Vec<Entry>, usize, Vec<ScanError>, Vec<RootScan>) {
    let mut entries = Vec::new();
    let mut skipped = 0usize;
    let mut errors = Vec::new();
    let mut scans = Vec::new();
    let excludes: Vec<PathBuf> = excludes
        .iter()
        .map(|p| fsutil::resolve_existing(p))
        .collect();
    for root in roots {
        if progress.is_cancelled() {
            break;
        }
        if !root.is_dir() {
            errors.push(ScanError::new(
                ErrorCode::SourceMissing,
                "offline_root",
                root.display().to_string(),
                "scan root unavailable (offline or unmounted); reconnect and rescan",
            ));
            let path = fsutil::resolve_existing(root)
                .to_string_lossy()
                .into_owned();
            scans.push(RootScan {
                path,
                complete: false,
            });
            continue;
        }
        let scan_root = root
            .canonicalize()
            .unwrap_or_else(|_| fsutil::resolve_existing(root));
        let mut complete = true;
        let exclude_filter = excludes.clone();
        let iter: Box<dyn Iterator<Item = walkdir::Result<walkdir::DirEntry>>> =
            if exclude_filter.is_empty() {
                Box::new(WalkDir::new(&scan_root).follow_links(false).into_iter())
            } else {
                Box::new(
                    WalkDir::new(&scan_root)
                        .follow_links(false)
                        .into_iter()
                        .filter_entry(move |e| {
                            !exclude_filter.iter().any(|ex| e.path().starts_with(ex))
                        }),
                )
            };
        for item in iter {
            if progress.is_cancelled() {
                complete = false;
                break;
            }
            let entry = match item {
                Ok(e) => e,
                Err(e) => {
                    complete = false;
                    let code = e
                        .io_error()
                        .map(ErrorCode::from_io)
                        .unwrap_or(ErrorCode::Io);
                    errors.push(ScanError::new(
                        code,
                        "walk",
                        e.path()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default(),
                        e.to_string(),
                    ));
                    continue;
                }
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let Some((ext, kind)) = media::classify_path(path) else {
                skipped += 1;
                continue;
            };
            match entry.metadata() {
                Ok(meta) => match entry_info(path, &meta, ext, kind) {
                    Ok(e) => entries.push(e),
                    Err(e) => {
                        complete = false;
                        errors.push(ScanError::new(
                            error_code(&e),
                            "metadata",
                            path.display().to_string(),
                            e.to_string(),
                        ));
                    }
                },
                Err(e) => {
                    complete = false;
                    errors.push(ScanError::new(
                        e.io_error()
                            .map(ErrorCode::from_io)
                            .unwrap_or(ErrorCode::Io),
                        "metadata",
                        path.display().to_string(),
                        e.to_string(),
                    ));
                }
            }
        }
        if progress.is_cancelled() {
            complete = false;
        }
        scans.push(RootScan {
            path: scan_root.to_string_lossy().into_owned(),
            complete,
        });
    }
    (entries, skipped, errors, scans)
}

fn mtime_ns(meta: &Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn entry_info(path: &Path, meta: &Metadata, ext: String, kind: Kind) -> Result<Entry> {
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    Ok(Entry {
        path: abs.to_string_lossy().into_owned(),
        size: meta.len().min(i64::MAX as u64) as i64,
        mtime_ns: mtime_ns(meta),
        ext,
        kind,
        identity: file_identity(path, meta),
    })
}

#[cfg(unix)]
fn file_identity(_path: &Path, meta: &Metadata) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    Some(format!("{}:{}", meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn file_identity(path: &Path, _meta: &Metadata) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let file = std::fs::File::open(path).ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
    if ok == 0 {
        return None;
    }
    Some(format!(
        "{:08x}:{:08x}{:08x}",
        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
    ))
}

#[cfg(not(any(unix, windows)))]
fn file_identity(_path: &Path, _meta: &Metadata) -> Option<String> {
    None
}

pub fn hash_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

#[cfg(test)]
pub fn scan(
    cat: &mut Catalog,
    roots: &[PathBuf],
    jobs: Option<usize>,
    progress: &Progress,
) -> Result<(ScanReport, Vec<ScanError>)> {
    scan_impl(cat, roots, &[], jobs, progress)
}

/// Scan while skipping the output directory, even if it sits under a root.
pub fn scan_with_out(
    cat: &mut Catalog,
    roots: &[PathBuf],
    out: &Path,
    jobs: Option<usize>,
    progress: &Progress,
) -> Result<(ScanReport, Vec<ScanError>)> {
    scan_impl(cat, roots, &[out.to_path_buf()], jobs, progress)
}

/// Scan while skipping any number of sift-managed output directories.
pub fn scan_with_excludes(
    cat: &mut Catalog,
    roots: &[PathBuf],
    excludes: &[PathBuf],
    jobs: Option<usize>,
    progress: &Progress,
) -> Result<(ScanReport, Vec<ScanError>)> {
    scan_impl(cat, roots, excludes, jobs, progress)
}

fn scan_impl(
    cat: &mut Catalog,
    roots: &[PathBuf],
    excludes: &[PathBuf],
    _jobs: Option<usize>,
    progress: &Progress,
) -> Result<(ScanReport, Vec<ScanError>)> {
    progress.check_cancel()?;
    cat.add_roots(roots)?;
    progress.set_phase("walk", 0, "files");
    let excludes_canon: Vec<PathBuf> = excludes
        .iter()
        .map(|p| fsutil::resolve_existing(p))
        .collect();
    let (entries, skipped, mut errors, scans) = walk_roots(roots, excludes, progress);
    progress.check_cancel()?;
    let cached = cat.cached_files()?;
    let mut report = ScanReport {
        roots: roots.iter().map(|r| r.display().to_string()).collect(),
        files_found: entries.len(),
        skipped_unsupported: skipped,
        ..Default::default()
    };

    let mut dates: Vec<(Option<String>, String)> = vec![(None, String::new()); entries.len()];
    let mut need_dates = Vec::new();
    let mut date_cached = vec![false; entries.len()];
    for (i, e) in entries.iter().enumerate() {
        if let Some(c) = cached.get(&e.path)
            && c.size == e.size
            && c.mtime_ns == e.mtime_ns
            && !c.taken_src.is_empty()
        {
            dates[i] = (c.taken_at.clone(), c.taken_src.clone());
            date_cached[i] = true;
        } else {
            need_dates.push(i);
        }
    }
    for (i, (date, _)) in dates.iter().enumerate() {
        if date_cached[i] && date.is_some() {
            report.dated += 1;
        }
    }
    if !need_dates.is_empty() {
        progress.check_cancel()?;
        progress.set_phase("dates", need_dates.len() as u64, "files");
        let extracted: Vec<(usize, (Option<String>, &'static str))> = need_dates
            .par_iter()
            .map(|&i| {
                let e = &entries[i];
                let out = if progress.is_cancelled() {
                    (None, "")
                } else {
                    crate::dates::extract(Path::new(&e.path), e.kind)
                };
                progress.inc(1);
                (i, out)
            })
            .collect();
        progress.check_cancel()?;
        for (i, (date, src)) in extracted {
            report.dated += usize::from(date.is_some());
            dates[i] = (
                date,
                if src.is_empty() {
                    "none".into()
                } else {
                    src.into()
                },
            );
        }
    }

    let mut identity_hashes: HashMap<String, String> = HashMap::new();
    let mut resolved: Vec<Option<String>> = vec![None; entries.len()];
    let mut to_hash: Vec<usize> = Vec::new();
    let mut pending_rep: HashMap<String, usize> = HashMap::new();
    let mut linked: Vec<(usize, usize)> = Vec::new();

    // validated cache hits first so hardlinks to unchanged files reuse the hash
    for (i, e) in entries.iter().enumerate() {
        if let Some(h) = cached.get(&e.path)
            && h.size == e.size
            && h.mtime_ns == e.mtime_ns
            && !h.hash.is_empty()
        {
            resolved[i] = Some(h.hash.clone());
            report.reused += 1;
            if let Some(id) = &e.identity {
                identity_hashes
                    .entry(id.clone())
                    .or_insert_with(|| h.hash.clone());
            }
        }
    }

    for (i, e) in entries.iter().enumerate() {
        if resolved[i].is_some() {
            continue;
        }
        if let Some(id) = &e.identity {
            if let Some(h) = identity_hashes.get(id) {
                resolved[i] = Some(h.clone());
                report.hardlinked += 1;
                continue;
            }
            if let Some(&rep) = pending_rep.get(id) {
                linked.push((i, rep));
                continue;
            }
            pending_rep.insert(id.clone(), i);
        }
        to_hash.push(i);
    }

    progress.check_cancel()?;
    progress.set_phase("hash", to_hash.len() as u64, "files");
    let results: Vec<(usize, Result<String, anyhow::Error>)> = to_hash
        .par_iter()
        .map(|&i| {
            let e = &entries[i];
            let res = if progress.is_cancelled() {
                Err(coded(ErrorCode::Cancelled, "operation cancelled"))
            } else {
                hash_file(Path::new(&e.path))
            };
            progress.inc(1);
            (i, res)
        })
        .collect();
    progress.check_cancel()?;

    for (i, res) in results {
        match res {
            Ok(h) => {
                if let Some(id) = &entries[i].identity {
                    identity_hashes.insert(id.clone(), h.clone());
                }
                resolved[i] = Some(h);
                report.hashed += 1;
            }
            Err(err) => errors.push(ScanError::new(
                error_code(&err),
                "hash",
                entries[i].path.clone(),
                format!("{err:#}"),
            )),
        }
    }

    for (i, rep) in linked {
        if let Some(h) = resolved[rep].clone() {
            resolved[i] = Some(h);
            report.hardlinked += 1;
        } else {
            // representative failed: hash this hardlink directly
            match hash_file(Path::new(&entries[i].path)) {
                Ok(h) => {
                    resolved[i] = Some(h);
                    report.hashed += 1;
                }
                Err(err) => errors.push(ScanError::new(
                    error_code(&err),
                    "hash",
                    entries[i].path.clone(),
                    err.to_string(),
                )),
            }
        }
    }

    let mut new_files = Vec::with_capacity(entries.len());
    for (i, e) in entries.iter().enumerate() {
        match e.kind {
            Kind::Image => report.images += 1,
            Kind::Video => report.videos += 1,
        }
        let (taken_at, taken_src) = &dates[i];
        let src = if taken_src.is_empty() {
            "none"
        } else {
            taken_src.as_str()
        };
        if let Some(h) = &resolved[i] {
            new_files.push(NewFile {
                path: &e.path,
                hash: h,
                size: e.size,
                mtime_ns: e.mtime_ns,
                ext: &e.ext,
                kind: e.kind,
                identity: e.identity.as_deref(),
                taken_at: taken_at.as_deref(),
                taken_src: src,
            });
        } else {
            // record metadata even when hashing failed so status reflects it
            cat.touch_file(
                &e.path,
                e.size,
                e.mtime_ns,
                e.identity.as_deref(),
                taken_at.as_deref(),
                src,
            )?;
        }
    }
    progress.check_cancel()?;
    cat.upsert_files(&new_files)?;
    if progress.is_cancelled() || errors.iter().any(|e| e.code == ErrorCode::Cancelled) {
        report.unique_hashes = cat.stats()?.unique_hashes as usize;
        return Ok((report, errors));
    }
    let seen: HashSet<String> = entries.iter().map(|e| e.path.clone()).collect();
    for scan in &scans {
        if !scan.complete {
            continue;
        }
        report.pruned += cat.prune_missing_under(Path::new(&scan.path), &seen, &excludes_canon)?;
    }
    report.unique_hashes = cat.stats()?.unique_hashes as usize;
    Ok((report, errors))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-test-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scan_reports_offline_root_and_scans_other_root() {
        let dir = tmpdir("scanoffline");
        let root = dir.join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.jpg"), b"a").unwrap();
        let missing = dir.join("unplugged");
        let mut cat = Catalog::open(&dir.join("cat.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        let (r, errs) = scan(&mut cat, &[missing, root], None, &pg).unwrap();
        assert_eq!(r.files_found, 1);
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].stage, "offline_root");
        drop(cat);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scan_with_out_skips_output_tree() {
        let dir = tmpdir("scanout");
        let root = dir.join("root");
        let out = root.join("sift-archive");
        std::fs::create_dir_all(out.join("sorted")).unwrap();
        std::fs::create_dir_all(out.join("_quarantine")).unwrap();
        std::fs::write(root.join("a.jpg"), b"a").unwrap();
        std::fs::write(out.join("sorted").join("a.jpg"), b"a").unwrap();
        std::fs::write(out.join("_quarantine").join("a.jpg"), b"a").unwrap();
        let mut cat = Catalog::open(&dir.join("cat.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        let (r, errs) =
            scan_with_out(&mut cat, std::slice::from_ref(&root), &out, None, &pg).unwrap();
        assert!(errs.is_empty());
        assert_eq!(r.files_found, 1);
        assert_eq!(r.images, 1);
        drop(cat);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn scan_skips_symlinks() {
        let dir = tmpdir("scansymlink");
        let root = dir.join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.jpg"), b"real").unwrap();
        std::os::unix::fs::symlink(root.join("a.jpg"), root.join("link.jpg")).unwrap();
        let mut cat = Catalog::open(&dir.join("cat.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        let (r, _) = scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        assert_eq!(r.files_found, 1);
        drop(cat);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scan_reuses_cache_and_hardlinks() {
        let dir = tmpdir("scan");
        let root = dir.join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.jpg"), b"same").unwrap();
        std::fs::write(root.join("b.jpg"), b"same").unwrap();
        std::fs::write(root.join("c.mp4"), b"video-data").unwrap();
        std::fs::write(root.join("note.txt"), b"ignored").unwrap();
        #[cfg(unix)]
        std::fs::hard_link(root.join("a.jpg"), root.join("e.jpg")).unwrap();

        let db = dir.join("catalog.sqlite");
        let mut cat = Catalog::open(&db).unwrap();
        let pg = crate::progress::Progress::noop();
        let (r1, errs) = scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        assert!(errs.is_empty());
        assert_eq!(r1.files_found, if cfg!(unix) { 4 } else { 3 });
        assert_eq!(r1.skipped_unsupported, 1);
        assert_eq!(r1.images, if cfg!(unix) { 3 } else { 2 });
        assert_eq!(r1.videos, 1);
        assert_eq!(r1.hashed, 3);
        #[cfg(unix)]
        assert_eq!(r1.hardlinked, 1);

        let ha = cat
            .file_hash(&root.join("a.jpg").canonicalize().unwrap().to_string_lossy())
            .unwrap()
            .unwrap();
        let hb = cat
            .file_hash(&root.join("b.jpg").canonicalize().unwrap().to_string_lossy())
            .unwrap()
            .unwrap();
        assert_eq!(ha, hb);
        assert_eq!(ha, blake3::hash(b"same").to_hex().to_string());
        #[cfg(unix)]
        {
            let he = cat
                .file_hash(&root.join("e.jpg").canonicalize().unwrap().to_string_lossy())
                .unwrap()
                .unwrap();
            assert_eq!(ha, he);
        }

        let (r2, _) = scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        assert_eq!(r2.hashed, 0);
        assert_eq!(r2.reused, if cfg!(unix) { 4 } else { 3 });
        assert_eq!(r2.hardlinked, 0);

        // modified file forces rehash
        let p = root.join("c.mp4");
        std::fs::write(&p, b"changed-video-data").unwrap();
        let (r3, _) = scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        assert_eq!(r3.hashed, 1);
        assert_eq!(r3.reused, if cfg!(unix) { 3 } else { 2 });

        drop(cat);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn cancelled_scan_does_not_prune_catalog_rows() {
        let dir = tmpdir("cancelprune");
        let root = dir.join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.jpg"), b"data").unwrap();
        let mut cat = Catalog::open(&dir.join("catalog.sqlite")).unwrap();
        let pg = Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let a = std::fs::canonicalize(root.join("a.jpg")).unwrap();
        std::fs::remove_file(&a).unwrap();
        let cancel = crate::progress::CancelToken::new();
        cancel.cancel();
        let pg = Progress::new_with_cancel(
            "scan",
            &dir.join("state"),
            crate::progress::ProgressMode::Never,
            cancel,
        );
        assert!(scan(&mut cat, std::slice::from_ref(&root), None, &pg).is_err());
        assert!(cat.file_hash(&a.to_string_lossy()).unwrap().is_some());
        drop(cat);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
