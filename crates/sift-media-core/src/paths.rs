use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{ErrorCode, coded};

/// A normalized path relative to the library root, using `/` separators.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct RelPath(String);

impl<'de> Deserialize<'de> for RelPath {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        RelPath::parse(&value).map_err(serde::de::Error::custom)
    }
}

impl RelPath {
    pub fn parse(value: &str) -> Result<Self> {
        if value.is_empty() {
            bail!(coded(
                ErrorCode::InvalidInput,
                "empty library-relative path"
            ));
        }
        if value.starts_with('/') || value.contains('\\') || value.contains('\0') {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("path is not a canonical library-relative path: {value}")
            ));
        }
        for part in value.split('/') {
            if part.is_empty() || part == "." || part == ".." {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!("path contains an unsafe component: {value}")
                ));
            }
            if part.contains(':') {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!("path contains a drive-like component: {value}")
                ));
            }
            if part.chars().any(char::is_control) {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!("path contains a control character: {value}")
                ));
            }
        }
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn join(&self, next: &str) -> Result<Self> {
        if next.is_empty() {
            return Ok(self.clone());
        }
        Self::parse(&format!("{}/{}", self.0, next))
    }

    pub fn parent(&self) -> Option<Self> {
        self.0.rsplit_once('/').map(|(p, _)| Self(p.to_string()))
    }

    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    pub fn to_path(&self, root: &Path) -> PathBuf {
        let mut path = root.to_path_buf();
        for part in self.0.split('/') {
            path.push(part);
        }
        path
    }

    pub fn starts_with(&self, prefix: &str) -> bool {
        self.0 == prefix || self.0.starts_with(&format!("{prefix}/"))
    }

    pub fn folded(&self) -> String {
        self.0.to_lowercase()
    }
}

impl std::fmt::Display for RelPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Convert an absolute path below `root` into a UTF-8 library-relative path.
pub fn relative_to(root: &Path, path: &Path) -> Result<RelPath> {
    let rel = path.strip_prefix(root).map_err(|_| {
        coded(
            ErrorCode::InvalidInput,
            format!(
                "path {} is outside library root {}",
                path.display(),
                root.display()
            ),
        )
    })?;
    let mut parts = Vec::new();
    for c in rel.components() {
        let std::path::Component::Normal(part) = c else {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("non-normal path component in {}", path.display())
            ));
        };
        let Some(part) = part.to_str() else {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("path is not valid UTF-8: {}", path.display())
            ));
        };
        parts.push(part);
    }
    RelPath::parse(&parts.join("/"))
}

/// True when `rel` is in a protected area that is never a source or destination.
pub fn is_protected(rel: &RelPath) -> bool {
    let folded = rel.folded();
    let protected = [
        "sift/.sift",
        "sift/trash",
        "sift/duplicates/staged",
        "sift/tags",
        "sift/groups",
        "sift/onebyone",
    ];
    protected
        .iter()
        .any(|p| folded == *p || folded.starts_with(&format!("{p}/")))
}

/// Reject symlinks in every existing component below `root`. Missing components are allowed.
pub fn ensure_no_symlink(root: &Path, rel: &RelPath) -> Result<()> {
    let mut current = root.to_path_buf();
    for part in rel.as_str().split('/') {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    bail!(coded(
                        ErrorCode::Conflict,
                        format!("symlink path component is not allowed: {}", rel)
                    ));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_relative_paths() {
        for bad in [
            "", "/a", "a/../b", "./a", "a//b", "a\\b", "C:/x", "a/\u{0}b",
        ] {
            assert!(RelPath::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(
            RelPath::parse("Pictures/a.jpg").unwrap().as_str(),
            "Pictures/a.jpg"
        );
    }

    #[test]
    fn protected_paths_are_case_folded() {
        assert!(is_protected(
            &RelPath::parse("Sift/.sift/library.json").unwrap()
        ));
        assert!(is_protected(&RelPath::parse("sift/Trash/x.jpg").unwrap()));
        assert!(!is_protected(
            &RelPath::parse("Sift/Dates/2026/a.jpg").unwrap()
        ));
    }
}
