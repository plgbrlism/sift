use anyhow::{Context, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::fsutil;
use crate::models;

#[derive(Debug, Clone, Serialize)]
pub struct ToolCheck {
    pub name: String,
    pub available: bool,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RootCheck {
    pub id: String,
    pub path: String,
    pub available: bool,
    pub managed_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub semantic_feature: bool,
    pub out: String,
    pub out_mode: String,
    pub data_dir: String,
    pub state_dir: String,
    pub config_dir: String,
    pub catalog: String,
    pub lock_path: String,
    pub lock_held: bool,
    pub model: String,
    pub model_dir: String,
    pub model_installed: bool,
    pub disk_free_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
    pub tools: Vec<ToolCheck>,
    pub roots: Vec<RootCheck>,
    pub stats: crate::catalog::Stats,
    pub manifests: Vec<String>,
    pub warnings: Vec<String>,
    pub bundle: String,
    pub bundle_redacted: bool,
    pub elapsed_ms: u128,
}

fn tool_version(program: &str) -> ToolCheck {
    match Command::new(program).arg("-version").output() {
        Ok(out) => {
            let version = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            ToolCheck {
                name: program.into(),
                available: out.status.success(),
                version,
            }
        }
        Err(_) => ToolCheck {
            name: program.into(),
            available: false,
            version: String::new(),
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub fn diagnose(
    cat: &Catalog,
    catalog_path: &Path,
    out: &Path,
    state: &Path,
    config_dir: &Path,
    out_explicit: bool,
    model: &str,
    model_dir_base: &Path,
    lock_held: bool,
) -> Result<DoctorReport> {
    let start = Instant::now();
    let out_abs = fsutil::resolve_existing(out);
    let state_abs = fsutil::resolve_existing(state);
    let config_abs = fsutil::resolve_existing(config_dir);
    let catalog = catalog_path.to_string_lossy().into_owned();

    let ffmpeg = tool_version("ffmpeg");
    let ffprobe = tool_version("ffprobe");
    let libheif = ToolCheck {
        name: "libheif".into(),
        available: crate::heif::available(),
        version: if crate::heif::available() {
            "loaded dynamically".into()
        } else {
            String::new()
        },
    };
    let tools = vec![ffmpeg, ffprobe, libheif];

    let dir = models::model_dir(model_dir_base, model);
    #[cfg(feature = "semantic")]
    let installed = open_clip_inference::model_manager::verify_model_dir(&dir).is_ok();
    #[cfg(not(feature = "semantic"))]
    let installed = false;

    let mut warnings = Vec::new();
    let mut roots = Vec::new();
    for rec in cat.root_records()? {
        let available = Path::new(&rec.path).is_dir();
        if !available {
            warnings.push(format!(
                "root offline or unmounted: {} ({id}); reconnect it and rescan",
                rec.path,
                id = rec.id
            ));
        }
        roots.push(RootCheck {
            id: rec.id,
            path: rec.path,
            available,
            managed_dir: rec.managed_dir,
        });
    }
    for t in &tools {
        if !t.available {
            match t.name.as_str() {
                "ffmpeg" | "ffprobe" => warnings.push(format!(
                    "{} not found on PATH; video near-dup and video keyframes need it",
                    t.name
                )),
                "libheif" => warnings
                    .push("libheif not found; HEIC/HEIF/AVIF decoding disabled (optional)".into()),
                _ => {}
            }
        }
    }
    if !installed {
        #[cfg(feature = "semantic")]
        warnings.push(format!(
            "optional semantic model {model} not downloaded at {}; run `sift models fetch --model {model}` only if you want experimental embed/cluster/classify",
            dir.display()
        ));
        #[cfg(not(feature = "semantic"))]
        warnings.push(format!(
            "optional semantic model {model} not downloaded at {}; semantic feature is not enabled in this build",
            dir.display()
        ));
    }

    let manifest_names = [
        "scan.json",
        "dedup.plan.json",
        "dedup.apply.json",
        "clean.json",
        "review.json",
        "dates.json",
        "embed.json",
        "cluster.json",
        "classify.json",
        "organize.json",
        "run.json",
    ];
    let manifests_dir = state_abs.join("manifests");
    let manifests: Vec<String> = manifest_names
        .iter()
        .filter(|n| manifests_dir.join(n).is_file())
        .map(|n| (*n).to_string())
        .collect();

    let stats = cat.stats()?;
    let disk_base = if out_explicit {
        out_abs.clone()
    } else {
        roots
            .iter()
            .map(|r| PathBuf::from(&r.path))
            .find(|p| p.is_dir())
            .unwrap_or_else(|| state_abs.clone())
    };
    let disk = fsutil::disk_space(&disk_base).or_else(|| fsutil::disk_space(&state_abs));
    let bundle_dir = state_abs.join("doctor");
    let mut report = DoctorReport {
        version: env!("CARGO_PKG_VERSION").into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        semantic_feature: cfg!(feature = "semantic"),
        out: if out_explicit {
            out_abs.to_string_lossy().into_owned()
        } else {
            "<in-place per root>".into()
        },
        out_mode: if out_explicit { "external" } else { "in_place" }.into(),
        data_dir: state_abs.to_string_lossy().into_owned(),
        state_dir: state_abs.to_string_lossy().into_owned(),
        config_dir: config_abs.to_string_lossy().into_owned(),
        catalog,
        lock_path: state_abs.join(".sift.lock").to_string_lossy().into_owned(),
        lock_held,
        model: model.into(),
        model_dir: dir.to_string_lossy().into_owned(),
        model_installed: installed,
        disk_free_bytes: disk.map(|(free, _)| free),
        disk_total_bytes: disk.map(|(_, total)| total),
        tools,
        roots,
        stats,
        manifests,
        warnings,
        bundle: bundle_dir.to_string_lossy().into_owned(),
        bundle_redacted: true,
        elapsed_ms: 0,
    };
    report.elapsed_ms = start.elapsed().as_millis();
    let mut mappings = redaction_mappings(&report);
    for (raw, alias) in [
        (out, "<out>"),
        (state, "<data>"),
        (config_dir, "<config>"),
        (catalog_path, "<catalog>"),
        (model_dir_base, "<cache>/models"),
    ] {
        let raw = raw.to_string_lossy().into_owned();
        if !raw.is_empty() && !mappings.iter().any(|(from, _)| from == &raw) {
            mappings.push((raw, alias.to_string()));
        }
    }
    mappings.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
    let redacted = redact_report(&report, &mappings);
    write_bundle(&bundle_dir, &state_abs, &redacted, &mappings)?;
    Ok(report)
}

fn redaction_mappings(report: &DoctorReport) -> Vec<(String, String)> {
    let mut mappings = vec![
        (report.out.clone(), "<out>".to_string()),
        (report.data_dir.clone(), "<data>".to_string()),
        (report.config_dir.clone(), "<config>".to_string()),
        (report.catalog.clone(), "<catalog>".to_string()),
        (report.lock_path.clone(), "<data>/.sift.lock".to_string()),
        (report.model_dir.clone(), "<model-dir>".to_string()),
        (report.bundle.clone(), "<data>/doctor".to_string()),
    ];
    for (i, root) in report.roots.iter().enumerate() {
        let alias = format!("root-{}", i + 1);
        mappings.push((root.path.clone(), format!("<{alias}>")));
        mappings.push((root.id.clone(), alias.clone()));
        if let Some(managed) = &root.managed_dir {
            mappings.push((managed.clone(), format!("<{alias}>/Sift")));
        }
    }
    mappings.retain(|(from, _)| !from.is_empty());
    mappings.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
    mappings
}

fn redact_text(text: &str, mappings: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (from, to) in mappings {
        out = out.replace(from, to);
    }
    out
}

fn redact_report(report: &DoctorReport, mappings: &[(String, String)]) -> DoctorReport {
    let mut r = report.clone();
    r.out = if r.out_mode == "external" {
        "<out>".into()
    } else {
        "<in-place per root>".into()
    };
    r.data_dir = "<data>".into();
    r.state_dir = "<data>".into();
    r.config_dir = "<config>".into();
    r.catalog = "<catalog>".into();
    r.lock_path = "<data>/.sift.lock".into();
    r.model_dir = "<model-dir>".into();
    r.bundle = "<data>/doctor".into();
    for (i, root) in r.roots.iter_mut().enumerate() {
        root.id = format!("root-{}", i + 1);
        root.path = format!("<root-{}>", i + 1);
        if let Some(managed) = &root.managed_dir {
            root.managed_dir = Some(redact_text(managed, mappings));
        }
    }
    for t in &mut r.tools {
        t.version = redact_text(&t.version, mappings);
    }
    for w in &mut r.warnings {
        *w = redact_text(w, mappings);
    }
    r
}

fn summary_text(r: &DoctorReport) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "sift {} ({}/{})\nsemantic feature: {}\nout: {} ({})\ndata: {}\nconfig: {}\ncatalog: {}\nlock: {} (held: {})\nmodel: {}\n  dir: {} installed: {}\n",
        r.version,
        r.os,
        r.arch,
        r.semantic_feature,
        r.out,
        r.out_mode,
        r.data_dir,
        r.config_dir,
        r.catalog,
        r.lock_path,
        r.lock_held,
        r.model,
        r.model_dir,
        r.model_installed
    ));
    match (r.disk_free_bytes, r.disk_total_bytes) {
        (Some(free), Some(total)) => s.push_str(&format!(
            "disk: {} MB free / {} MB total\n",
            free / 1_048_576,
            total / 1_048_576
        )),
        _ => s.push_str("disk: unknown\n"),
    }
    s.push_str("tools:\n");
    for t in &r.tools {
        s.push_str(&format!(
            "  {}: {} {}\n",
            t.name,
            if t.available { "ok" } else { "missing" },
            t.version
        ));
    }
    s.push_str("roots:\n");
    if r.roots.is_empty() {
        s.push_str("  (none)\n");
    }
    for root in &r.roots {
        match &root.managed_dir {
            Some(managed) => s.push_str(&format!(
                "  {} {} ({}) managed: {}\n",
                if root.available { "ok" } else { "OFFLINE" },
                root.path,
                root.id,
                managed
            )),
            None => s.push_str(&format!(
                "  {} {} ({})\n",
                if root.available { "ok" } else { "OFFLINE" },
                root.path,
                root.id
            )),
        }
    }
    s.push_str(&format!(
        "catalog: {} files ({} images, {} videos), {} unique hashes\nmanifests: {}\n",
        r.stats.files,
        r.stats.images,
        r.stats.videos,
        r.stats.unique_hashes,
        if r.manifests.is_empty() {
            "(none)".into()
        } else {
            r.manifests.join(", ")
        }
    ));
    if r.warnings.is_empty() {
        s.push_str("warnings: none\n");
    } else {
        s.push_str("warnings:\n");
        for w in &r.warnings {
            s.push_str(&format!("  - {w}\n"));
        }
    }
    s
}

fn redacted_journal_tail(journal: &Path, mappings: &[(String, String)]) -> Option<String> {
    let text = fs::read_to_string(journal).ok()?;
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(200);
    let mut out = String::new();
    for line in &lines[start..] {
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let Some(obj) = value.as_object_mut() {
            for key in ["src", "dst", "meta"] {
                if obj
                    .get(key)
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| !v.is_empty())
                {
                    obj.insert(key.into(), serde_json::Value::String("<redacted>".into()));
                }
            }
            for key in ["hash", "op", "kind", "status", "op_id"] {
                if let Some(v) = obj.get(key).and_then(|v| v.as_str()) {
                    let redacted = redact_text(v, mappings);
                    if redacted != v {
                        obj.insert(key.into(), serde_json::Value::String(redacted));
                    }
                }
            }
        }
        out.push_str(&serde_json::to_string(&value).unwrap_or_default());
        out.push('\n');
    }
    Some(out)
}

fn write_bundle(
    dir: &Path,
    state: &Path,
    report: &DoctorReport,
    mappings: &[(String, String)],
) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    fsutil::atomic_write(
        &dir.join("report.json"),
        format!("{}\n", serde_json::to_string_pretty(report)?).as_bytes(),
    )?;
    fsutil::atomic_write(&dir.join("summary.txt"), summary_text(report).as_bytes())?;
    let journal = state.join("manifests").join("journal.jsonl");
    if journal.is_file()
        && let Some(tail) = redacted_journal_tail(&journal, mappings)
    {
        fsutil::atomic_write(&dir.join("journal-tail.jsonl"), tail.as_bytes())?;
    }
    let progress = state.join("progress.json");
    if progress.is_file() {
        let text = fs::read_to_string(&progress).unwrap_or_default();
        let sanitized = redact_text(&text, mappings);
        fsutil::atomic_write(&dir.join("progress.json"), sanitized.as_bytes())?;
    }
    Ok(())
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
            std::env::temp_dir().join(format!("sift-doctor-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn doctor_writes_bundle_and_flags_offline_root_and_missing_model() {
        let dir = tmpdir("bundle");
        let out = dir.join("out");
        let state = dir.join("state");
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        let missing_root = dir.join("unplugged-drive");
        cat.add_roots(std::slice::from_ref(&missing_root)).unwrap();
        let catalog_path = state.join("catalog.sqlite");
        let report = diagnose(
            &cat,
            &catalog_path,
            &out,
            &state,
            &dir.join("config"),
            true,
            models::default_model,
            &dir.join("models"),
            true,
        )
        .unwrap();
        assert!(report.roots.iter().any(|r| !r.available));
        assert!(report.warnings.iter().any(|w| w.contains("root offline")));
        assert!(report.warnings.iter().any(|w| w.contains("not downloaded")));
        assert!(!report.model_installed);
        assert!(report.bundle_redacted);
        assert!(report.lock_held);
        assert!(report.lock_path.ends_with(".sift.lock"));
        if let Some((_, total)) = fsutil::disk_space(&dir) {
            assert_eq!(report.disk_total_bytes, Some(total));
        }
        if let (Some(free), Some(total)) = (report.disk_free_bytes, report.disk_total_bytes) {
            assert!(free <= total);
        }
        let bundle = Path::new(&report.bundle);
        assert!(bundle.join("report.json").is_file());
        assert!(bundle.join("summary.txt").is_file());
        let text = fs::read_to_string(bundle.join("summary.txt")).unwrap();
        assert!(text.contains("warnings:"));
        assert!(text.contains(models::default_model));
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn doctor_bundle_redacts_paths_and_skips_media() {
        let dir = tmpdir("redact");
        let root = dir.join("secret-root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("secret-photo.jpg"), b"nowhere-in-bundle").unwrap();
        let out = dir.join("secret-out");
        let state = dir.join("secret-state");
        fs::create_dir_all(state.join("manifests")).unwrap();
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        cat.add_roots(std::slice::from_ref(&root)).unwrap();
        let root_id = cat.roots().unwrap()[0].0.clone();
        let journal = serde_json::json!({
            "ts": 1,
            "op_id": "op-1",
            "op": "move:dates:2024-01",
            "kind": "dates",
            "src": root.join("secret-photo.jpg").to_string_lossy(),
            "dst": out.join("Dates/2024-01/secret-root/secret-photo.jpg").to_string_lossy(),
            "hash": "abc123",
            "meta": "secret-meta",
            "status": "ok"
        });
        fs::write(
            state.join("manifests").join("journal.jsonl"),
            format!("{journal}\n"),
        )
        .unwrap();
        fs::write(
            state.join("progress.json"),
            format!(
                "{{\"command\":\"scan\",\"state\":\"{}\",\"done\":1,\"total\":2}}",
                state.display()
            ),
        )
        .unwrap();
        let catalog_path = state.join("catalog.sqlite");
        let report = diagnose(
            &cat,
            &catalog_path,
            &out,
            &state,
            &dir.join("secret-config"),
            true,
            models::default_model,
            &dir.join("secret-models"),
            true,
        )
        .unwrap();
        let bundle = Path::new(&report.bundle);
        let secret = dir.to_string_lossy().into_owned();
        for file in [
            "report.json",
            "summary.txt",
            "journal-tail.jsonl",
            "progress.json",
        ] {
            let p = bundle.join(file);
            assert!(p.is_file(), "missing {}", p.display());
            let text = fs::read_to_string(&p).unwrap();
            assert!(
                !text.contains(&secret),
                "{} leaked absolute path: {text}",
                p.display()
            );
            assert!(
                !text.contains("secret-root"),
                "{} leaked root name",
                p.display()
            );
        }
        let report_text = fs::read_to_string(bundle.join("report.json")).unwrap();
        assert!(report_text.contains("<out>"));
        assert!(report_text.contains("<data>"));
        assert!(report_text.contains("<root-1>"));
        assert!(!report_text.contains(&root_id));
        let journal_text = fs::read_to_string(bundle.join("journal-tail.jsonl")).unwrap();
        let row: serde_json::Value = serde_json::from_str(journal_text.trim()).unwrap();
        assert_eq!(row["src"], "<redacted>");
        assert_eq!(row["dst"], "<redacted>");
        assert_eq!(row["meta"], "<redacted>");
        assert_eq!(row["op"], "move:dates:2024-01");
        assert_eq!(row["hash"], "abc123");
        let bundle_files: Vec<String> = fs::read_dir(bundle)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            bundle_files
                .iter()
                .all(|n| !n.ends_with(".jpg") && !n.ends_with(".mp4")),
            "media copied into bundle: {bundle_files:?}"
        );
        assert!(
            bundle_files.iter().all(|n| [
                "report.json",
                "summary.txt",
                "journal-tail.jsonl",
                "progress.json"
            ]
            .contains(&n.as_str())),
            "unexpected bundle files: {bundle_files:?}"
        );
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
