#![allow(non_upper_case_globals)]
use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

use crate::progress::Progress;

/// Default model: SigLIP2 SO400M ONNX export, Apache-2.0 weights.
pub const default_model: &str = "RuteNL/ViT-SO400M-16-SigLIP2-384-ONNX";

pub struct ModelInfo {
    pub id: &'static str,
    pub license: &'static str,
    pub commercial_use: bool,
    pub source: &'static str,
    pub notes: &'static str,
}

const APPLE_AMLR: &str = "Apple AMLR (research only)";
const APPLE_NOTE: &str = "Apple Machine Learning Research Model license: research purposes only, not for commercial use.";

pub const MODELS: &[ModelInfo] = &[
    ModelInfo {
        id: default_model,
        license: "Apache-2.0",
        commercial_use: true,
        source: "https://huggingface.co/RuteNL/ViT-SO400M-16-SigLIP2-384-ONNX",
        notes: "ONNX export of timm/ViT-SO400M-16-SigLIP2-384 (Apache-2.0, WebLI).",
    },
    ModelInfo {
        id: "RuteNL/ViT-gopt-16-SigLIP2-384-ONNX",
        license: "Apache-2.0",
        commercial_use: true,
        source: "https://huggingface.co/RuteNL/ViT-gopt-16-SigLIP2-384-ONNX",
        notes: "ONNX export of SigLIP2 gopt (Apache-2.0).",
    },
    ModelInfo {
        id: "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX",
        license: APPLE_AMLR,
        commercial_use: false,
        source: "https://huggingface.co/apple/MobileCLIP2-S2",
        notes: APPLE_NOTE,
    },
    ModelInfo {
        id: "RuteNL/MobileCLIP2-S3-OpenCLIP-ONNX",
        license: APPLE_AMLR,
        commercial_use: false,
        source: "https://huggingface.co/apple/MobileCLIP2-S3",
        notes: APPLE_NOTE,
    },
    ModelInfo {
        id: "RuteNL/MobileCLIP2-S4-OpenCLIP-ONNX",
        license: APPLE_AMLR,
        commercial_use: false,
        source: "https://huggingface.co/apple/MobileCLIP2-S4",
        notes: APPLE_NOTE,
    },
    ModelInfo {
        id: "RuteNL/MobileCLIP2-B-OpenCLIP-ONNX",
        license: APPLE_AMLR,
        commercial_use: false,
        source: "https://huggingface.co/apple/MobileCLIP2-B",
        notes: APPLE_NOTE,
    },
    ModelInfo {
        id: "RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX",
        license: APPLE_AMLR,
        commercial_use: false,
        source: "https://huggingface.co/apple/MobileCLIP2-S0",
        notes: APPLE_NOTE,
    },
    ModelInfo {
        id: "RuteNL/DFN5B-CLIP-ViT-H-14-378-ONNX",
        license: APPLE_AMLR,
        commercial_use: false,
        source: "https://huggingface.co/RuteNL/DFN5B-CLIP-ViT-H-14-378-ONNX",
        notes: "DFN5B CLIP ONNX export; weight license is research-only.",
    },
];

pub fn info(model_id: &str) -> Option<&'static ModelInfo> {
    MODELS.iter().find(|m| m.id == model_id)
}

/// Refuse known research-only models unless explicitly opted in.
pub fn check_usable(model_id: &str, allow_research: bool) -> Result<()> {
    match info(model_id) {
        Some(i) if !i.commercial_use && !allow_research => {
            anyhow::bail!(
                "model {model_id} is licensed under {} (not cleared for commercial use); \
                 pass --allow-research-model or set SIFT_ALLOW_RESEARCH_MODEL=1 to opt in",
                i.license
            );
        }
        Some(_) => {}
        None => {
            eprintln!(
                "warning: model {model_id} has no license metadata in sift; verify its license before commercial use"
            );
        }
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct FetchReport {
    pub model: String,
    pub dir: String,
    pub files: usize,
    pub fetched: usize,
    pub existing: usize,
    pub bytes: u64,
    pub license: String,
    pub commercial_use: Option<bool>,
    pub license_source: String,
    pub license_notes: String,
}

pub fn model_dir(base: &Path, model_id: &str) -> PathBuf {
    base.join(model_id)
}

fn split_id(model_id: &str) -> Result<(&str, &str)> {
    model_id
        .split_once('/')
        .filter(|(o, n)| !o.is_empty() && !n.is_empty() && !n.contains('/'))
        .ok_or_else(|| anyhow!("invalid model id {model_id:?}: expected owner/name"))
}

pub fn fetch(
    base: &Path,
    model_id: &str,
    allow_research: bool,
    progress: &Progress,
) -> Result<FetchReport> {
    check_usable(model_id, allow_research)?;
    let (owner, name) = split_id(model_id)?;
    let dest = model_dir(base, model_id);
    fs::create_dir_all(&dest).with_context(|| format!("create {}", dest.display()))?;
    let client =
        hf_hub::HFClientSync::new().context("init Hugging Face client (download needs network)")?;
    let repo = client.model(owner, name);
    let mi = info(model_id);
    let mut report = FetchReport {
        model: model_id.into(),
        dir: dest.to_string_lossy().into_owned(),
        files: 0,
        fetched: 0,
        existing: 0,
        bytes: 0,
        license: mi
            .map(|m| m.license.to_string())
            .unwrap_or_else(|| "unknown".into()),
        commercial_use: mi.map(|m| m.commercial_use),
        license_source: mi
            .map(|m| m.source.to_string())
            .unwrap_or_else(|| "unknown".into()),
        license_notes: mi
            .map(|m| m.notes.to_string())
            .unwrap_or_else(|| "license not verified by sift".into()),
    };
    progress.set_phase(
        "fetch",
        open_clip_inference::model_manager::MODEL_FILES.len() as u64,
        "files",
    );
    for file in open_clip_inference::model_manager::MODEL_FILES {
        let target = dest.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let src = repo
            .download_file()
            .filename(*file)
            .send()
            .with_context(|| format!("fetch {file} from {model_id}"))?;
        let size = fs::metadata(&src)?.len();
        if target.exists() && fs::metadata(&target)?.len() == size {
            report.existing += 1;
        } else {
            let tmp = target.with_file_name(format!("{file}.sift-tmp"));
            fs::copy(&src, &tmp).with_context(|| format!("copy {file} to {}", tmp.display()))?;
            fs::rename(&tmp, &target).with_context(|| format!("rename {file}"))?;
            report.fetched += 1;
        }
        report.files += 1;
        report.bytes += size;
        progress.inc(1);
    }
    open_clip_inference::model_manager::verify_model_dir(&dest)
        .map_err(|e| anyhow!("model at {} is incomplete: {e}", dest.display()))?;
    crate::fsutil::atomic_write(
        &dest.join("SIFT_MODEL_LICENSE.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&serde_json::json!({
                "model": report.model,
                "license": report.license,
                "commercial_use": report.commercial_use,
                "source": report.license_source,
                "notes": report.license_notes,
            }))?
        )
        .as_bytes(),
    )?;
    Ok(report)
}

pub fn ensure_model(base: &Path, model_id: &str) -> Result<PathBuf> {
    let dir = model_dir(base, model_id);
    if let Err(e) = open_clip_inference::model_manager::verify_model_dir(&dir) {
        anyhow::bail!(
            "model {model_id} not ready at {} ({e}); run `sift models fetch --model {model_id}` first",
            dir.display()
        );
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_model_is_cleared_for_commercial_use() {
        let i = info(default_model).expect("default model must have metadata");
        assert!(i.commercial_use);
        assert_eq!(i.license, "Apache-2.0");
        check_usable(default_model, false).unwrap();
    }

    #[test]
    fn mobileclip_requires_explicit_opt_in() {
        let id = "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX";
        let err = check_usable(id, false).unwrap_err().to_string();
        assert!(err.contains("not cleared for commercial use"));
        assert!(err.contains("--allow-research-model"));
        check_usable(id, true).unwrap();
    }

    #[test]
    fn unknown_model_is_allowed_with_warning() {
        check_usable("someone/custom-model", false).unwrap();
    }
}
