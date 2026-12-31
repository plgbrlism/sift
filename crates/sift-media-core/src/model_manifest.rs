use anyhow::{Result, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub const S2_ID: &str = "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX";
pub const S0_ID: &str = "RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX";
pub const DEFAULT_MODEL_ID: &str = S2_ID;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ModelFile {
    pub name: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ModelManifest {
    pub model_id: &'static str,
    pub revision: &'static str,
    pub files: &'static [ModelFile],
}

pub const S2_REVISION: &str = "5ee5cc157edb6159c20e8d72b14a1a59feea3310";
pub const S0_REVISION: &str = "2a4361b87cd76f8493625cc31f36031ee9d52110";

pub const S2_FILES: &[ModelFile] = &[
    ModelFile {
        name: "model_config.json",
        bytes: 179,
        sha256: "b1eb12c6733f5bc7ca46370b604f65a2ace1e9a2c5f6c0028608cc4ebe3e39e3",
    },
    ModelFile {
        name: "open_clip_config.json",
        bytes: 725,
        sha256: "e3b764439eccd2dcd77308978093f6b91cf0a7653606c9c2e758a43b375f7bb6",
    },
    ModelFile {
        name: "special_tokens_map.json",
        bytes: 588,
        sha256: "2cdb3b8331a60c92fc1e55a13e9fd61fd2293c5a51275fdcccd62b780052530e",
    },
    ModelFile {
        name: "text.onnx",
        bytes: 1_517_435,
        sha256: "c7046e2a3c4078fd0b10865f3063bfa8e89c0808de3bd2fcaf89ba0d0a2fe90f",
    },
    ModelFile {
        name: "text.onnx.data",
        bytes: 253_755_392,
        sha256: "b0e6225b1a9e8b15b1abedcc430ebb369c9695831c9b0922acf9e83906e03e47",
    },
    ModelFile {
        name: "tokenizer.json",
        bytes: 3_642_035,
        sha256: "43d4281659ce30b6aca2c7485944b3d73925bb7f87c7234daf3b6b094a6d618c",
    },
    ModelFile {
        name: "tokenizer_config.json",
        bytes: 736,
        sha256: "39bae5313c2da6467866dee758e754d69f0e302a875027b142531cb9c51c7c28",
    },
    ModelFile {
        name: "visual.onnx",
        bytes: 2_310_022,
        sha256: "8bb691c4085f8767c8237e324816a430f8264b5c2d4542ec2d9f88d701faa823",
    },
    ModelFile {
        name: "visual.onnx.data",
        bytes: 143_589_376,
        sha256: "365f1b95476a0852aaf5b136432383ff9405eedc3deb5347c2b8398a3838f50c",
    },
];

pub const S0_FILES: &[ModelFile] = &[
    ModelFile {
        name: "model_config.json",
        bytes: 178,
        sha256: "54c6bd22b4eff0224abc08a5eb299a8d69db12311cf69a34ffb725c14d0e41d4",
    },
    ModelFile {
        name: "open_clip_config.json",
        bytes: 725,
        sha256: "43e7162c531e845155dbf47e8fef8fe5718b0eab3d6beefb8d615a2c55b4c1e5",
    },
    ModelFile {
        name: "special_tokens_map.json",
        bytes: 588,
        sha256: "2cdb3b8331a60c92fc1e55a13e9fd61fd2293c5a51275fdcccd62b780052530e",
    },
    ModelFile {
        name: "text.onnx",
        bytes: 1_471_113,
        sha256: "f073494cc3c1c383f5f8396572f97e7b73b5d6116657ebb71aba80b7fea0b171",
    },
    ModelFile {
        name: "text.onnx.data",
        bytes: 253_755_392,
        sha256: "52f21c52cf421b2af19eea9f942ea8fac606c7d5e937929342c1acf3f40f3da8",
    },
    ModelFile {
        name: "tokenizer.json",
        bytes: 3_642_035,
        sha256: "43d4281659ce30b6aca2c7485944b3d73925bb7f87c7234daf3b6b094a6d618c",
    },
    ModelFile {
        name: "tokenizer_config.json",
        bytes: 736,
        sha256: "39bae5313c2da6467866dee758e754d69f0e302a875027b142531cb9c51c7c28",
    },
    ModelFile {
        name: "visual.onnx",
        bytes: 1_216_604,
        sha256: "7f8232fa8fd99cbf6ff4c9da11a24c39c3ec4fe0af2ef9db2856f84c7335876e",
    },
    ModelFile {
        name: "visual.onnx.data",
        bytes: 45_416_448,
        sha256: "0090fa77264217b1993ae9de50068f151f7efea2fc19412441605b22e12c6342",
    },
];

pub const S2_MANIFEST: ModelManifest = ModelManifest {
    model_id: S2_ID,
    revision: S2_REVISION,
    files: S2_FILES,
};
pub const S0_MANIFEST: ModelManifest = ModelManifest {
    model_id: S0_ID,
    revision: S0_REVISION,
    files: S0_FILES,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Validation {
    pub model_id: String,
    pub revision: String,
    pub files: usize,
    pub bytes: u64,
    pub hashes_verified: bool,
}

/// S2 is the default. S0 requires its exact model id.
pub fn resolve_model_id(explicit: Option<&str>) -> Result<&'static str> {
    match explicit {
        None | Some("") => Ok(S2_ID),
        Some(id) if id == S2_ID => Ok(S2_ID),
        Some(id) if id == S0_ID => Ok(S0_ID),
        Some(id) => bail!("unknown model id {id:?}"),
    }
}

pub fn manifest_for(model_id: &str) -> Result<&'static ModelManifest> {
    match model_id {
        S2_ID => Ok(&S2_MANIFEST),
        S0_ID => Ok(&S0_MANIFEST),
        other => bail!("unknown model id {other:?}"),
    }
}

pub fn validate_model_dir(
    dir: &Path,
    explicit_model_id: Option<&str>,
    verify_hashes: bool,
) -> Result<Validation> {
    let model_id = resolve_model_id(explicit_model_id)?;
    let manifest = manifest_for(model_id)?;
    if !dir.is_dir() {
        bail!("model directory missing: {}", dir.display());
    }
    let mut expected: Vec<&str> = manifest.files.iter().map(|f| f.name).collect();
    expected.sort_unstable();
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if !ft.is_file() || ft.is_symlink() {
            bail!(
                "model entry is not a regular file: {}",
                entry.file_name().to_string_lossy()
            );
        }
        found.push(entry.file_name().to_string_lossy().into_owned());
    }
    found.sort();
    if found != expected {
        bail!("model folder file set mismatch for {model_id}");
    }
    let mut total = 0u64;
    for file in manifest.files {
        let path = dir.join(file.name);
        let meta = std::fs::metadata(&path)?;
        if meta.len() != file.bytes {
            bail!(
                "model file {} has size {}, expected {}",
                file.name,
                meta.len(),
                file.bytes
            );
        }
        if verify_hashes {
            let got = sha256_file(&path)?;
            if !got.eq_ignore_ascii_case(file.sha256) {
                bail!("model file {} checksum mismatch", file.name);
            }
        }
        total += file.bytes;
    }
    Ok(Validation {
        model_id: manifest.model_id.to_string(),
        revision: manifest.revision.to_string(),
        files: manifest.files.len(),
        bytes: total,
        hashes_verified: verify_hashes,
    })
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let mut out = String::with_capacity(64);
    for b in hasher.finalize() {
        write!(&mut out, "{b:02x}")?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn s2_is_default_and_s0_needs_explicit_selection() {
        assert_eq!(resolve_model_id(None).unwrap(), S2_ID);
        assert_eq!(resolve_model_id(Some("")).unwrap(), S2_ID);
        assert_eq!(resolve_model_id(Some(S0_ID)).unwrap(), S0_ID);
        assert!(resolve_model_id(Some("other/model")).is_err());
    }

    #[test]
    fn s0_does_not_validate_as_default() {
        let dir = std::env::temp_dir().join(format!("sift-s0-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for name in ["model_config.json", "visual.onnx"] {
            fs::write(dir.join(name), b"x").unwrap();
        }
        assert!(validate_model_dir(&dir, None, false).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
