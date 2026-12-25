use anyhow::{Context, Result};
use serde::Serialize;
use std::fs;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::fsutil;
use crate::models;

#[derive(Debug, Serialize)]
pub struct ToolCheck {
    pub name: String,
    pub available: bool,
    pub version: String,
}

#[derive(Debug, Serialize)]
pub struct RootCheck {
    pub id: String,
    pub path: String,
    pub available: bool,
}

#[derive(Debug, Serialize)]
pub struct DoctorReport {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub out: String,
    pub data_dir: String,
    pub catalog: String,
    pub model: String,
    pub model_dir: String,
    pub model_installed: bool,
    pub tools: Vec<ToolCheck>,
    pub roots: Vec<RootCheck>,
    pub stats: crate::catalog::Stats,
    pub manifests: Vec<String>,
    pub warnings: Vec<String>,
    pub bundle: String,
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

pub fn diagnose(
    cat: &Catalog,
    catalog_path: &Path,
    out: &Path,
    state: &Path,
    model: &str,
    model_dir_base: &Path,
) -> Result<DoctorReport> {
    let start = Instant::now();
    let out_abs = fsutil::resolve_existing(out);
    let state_abs = fsutil::resolve_existing(state);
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
    for (id, path) in cat.roots()? {
        let available = Path::new(&path).is_dir();
        if !available {
            warnings.push(format!(
                "root offline or unmounted: {} ({id}); reconnect it and rescan",
                path
            ));
        }
        roots.push(RootCheck {
            id,
            path,
            available,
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
    let bundle_dir = state_abs.join("doctor");
    let report = DoctorReport {
        version: env!("CARGO_PKG_VERSION").into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        out: out_abs.to_string_lossy().into_owned(),
        data_dir: state_abs.to_string_lossy().into_owned(),
        catalog,
        model: model.into(),
        model_dir: dir.to_string_lossy().into_owned(),
        model_installed: installed,
        tools,
        roots,
        stats,
        manifests,
        warnings,
        bundle: bundle_dir.to_string_lossy().into_owned(),
        elapsed_ms: 0,
    };
    write_bundle(&bundle_dir, &state_abs, &report)?;
    let mut report = report;
    report.elapsed_ms = start.elapsed().as_millis();
    fsutil::atomic_write(
        &bundle_dir.join("report.json"),
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
}

fn summary_text(r: &DoctorReport) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "sift {} ({}/{})\nout: {}\ndata: {}\ncatalog: {}\nmodel: {}\n  dir: {} installed: {}\n",
        r.version,
        r.os,
        r.arch,
        r.out,
        r.data_dir,
        r.catalog,
        r.model,
        r.model_dir,
        r.model_installed
    ));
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
        s.push_str(&format!(
            "  {} {} ({})\n",
            if root.available { "ok" } else { "OFFLINE" },
            root.path,
            root.id
        ));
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

fn write_bundle(dir: &Path, state: &Path, report: &DoctorReport) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    fsutil::atomic_write(&dir.join("report.json"), b"{}\n")?;
    fsutil::atomic_write(&dir.join("summary.txt"), summary_text(report).as_bytes())?;
    // last 200 journal lines (if any)
    let journal = state.join("manifests").join("journal.jsonl");
    if journal.is_file() {
        let text = fs::read_to_string(&journal).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        let start = lines.len().saturating_sub(200);
        let tail = if lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", lines[start..].join("\n"))
        };
        fsutil::atomic_write(&dir.join("journal-tail.jsonl"), tail.as_bytes())?;
    }
    let progress = state.join("progress.json");
    if progress.is_file() {
        let bytes = fs::read(&progress).unwrap_or_default();
        fsutil::atomic_write(&dir.join("progress.json"), &bytes)?;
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
            models::default_model,
            &dir.join("models"),
        )
        .unwrap();
        assert!(report.roots.iter().any(|r| !r.available));
        assert!(report.warnings.iter().any(|w| w.contains("root offline")));
        assert!(report.warnings.iter().any(|w| w.contains("not downloaded")));
        assert!(!report.model_installed);
        assert!(Path::new(&report.bundle).join("report.json").is_file());
        assert!(Path::new(&report.bundle).join("summary.txt").is_file());
        let text = fs::read_to_string(Path::new(&report.bundle).join("summary.txt")).unwrap();
        assert!(text.contains("warnings:"));
        assert!(text.contains(models::default_model));
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
