#![allow(non_upper_case_globals)]
#[cfg(feature = "semantic")]
use anyhow::Context;
#[cfg(feature = "semantic")]
use anyhow::{Result, anyhow};
use serde::Serialize;
#[cfg(feature = "semantic")]
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(feature = "semantic")]
use crate::progress::Progress;

/// Default model: MobileCLIP2-S2 ONNX export (fast CPU vision-language model).
pub const default_model: &str = "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX";

#[derive(Debug, Serialize)]
pub struct FetchReport {
    pub model: String,
    pub dir: String,
    pub files: usize,
    pub fetched: usize,
    pub existing: usize,
    pub bytes: u64,
}

pub fn model_dir(base: &Path, model_id: &str) -> PathBuf {
    base.join(model_id)
}

#[cfg(feature = "semantic")]
fn split_id(model_id: &str) -> Result<(&str, &str)> {
    model_id
        .split_once('/')
        .filter(|(o, n)| !o.is_empty() && !n.is_empty() && !n.contains('/'))
        .ok_or_else(|| anyhow!("invalid model id {model_id:?}: expected owner/name"))
}

#[cfg(feature = "semantic")]
pub fn fetch(base: &Path, model_id: &str, progress: &Progress) -> Result<FetchReport> {
    let (owner, name) = split_id(model_id)?;
    let dest = model_dir(base, model_id);
    fs::create_dir_all(&dest).with_context(|| format!("create {}", dest.display()))?;
    let client =
        hf_hub::HFClientSync::new().context("init Hugging Face client (download needs network)")?;
    let repo = client.model(owner, name);
    let mut report = FetchReport {
        model: model_id.into(),
        dir: dest.to_string_lossy().into_owned(),
        files: 0,
        fetched: 0,
        existing: 0,
        bytes: 0,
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
    Ok(report)
}

#[cfg(feature = "semantic")]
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
    fn default_model_is_mobileclip2_s2() {
        assert_eq!(default_model, "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX");
    }
}
