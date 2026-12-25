use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidInput,
    NotFound,
    Conflict,
    SourceChanged,
    SourceMissing,
    DiskFull,
    Permission,
    CatalogBusy,
    Cancelled,
    Io,
    #[default]
    Internal,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::InvalidInput => "invalid_input",
            ErrorCode::NotFound => "not_found",
            ErrorCode::Conflict => "conflict",
            ErrorCode::SourceChanged => "source_changed",
            ErrorCode::SourceMissing => "source_missing",
            ErrorCode::DiskFull => "disk_full",
            ErrorCode::Permission => "permission",
            ErrorCode::CatalogBusy => "catalog_busy",
            ErrorCode::Cancelled => "cancelled",
            ErrorCode::Io => "io",
            ErrorCode::Internal => "internal",
        }
    }

    pub fn classify(message: &str) -> Self {
        let m = message.to_ascii_lowercase();
        if m.contains("changed since scan") || m.contains("hash mismatch") {
            ErrorCode::SourceChanged
        } else if m.contains("destination exists") || m.contains("occupied") {
            ErrorCode::Conflict
        } else if m.contains("disk full") || m.contains("no space") || m.contains("enospc") {
            ErrorCode::DiskFull
        } else if m.contains("source file not found") || m.contains("not found") {
            ErrorCode::SourceMissing
        } else if m.contains("permission denied") || m.contains("read-only") {
            ErrorCode::Permission
        } else if m.contains("catalog busy") || m.contains("locked by another") {
            ErrorCode::CatalogBusy
        } else if m.contains("cancelled") || m.contains("canceled") {
            ErrorCode::Cancelled
        } else if m.contains("not a regular file") || m.contains("same path") {
            ErrorCode::InvalidInput
        } else if m.contains("os error") || m.contains("io error") {
            ErrorCode::Io
        } else {
            ErrorCode::Internal
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorInfo {
    pub code: ErrorCode,
    pub stage: String,
    pub path: String,
    pub error: String,
}

impl ErrorInfo {
    pub fn new(
        stage: impl Into<String>,
        path: impl Into<String>,
        error: impl Into<String>,
    ) -> Self {
        let error = error.into();
        Self {
            code: ErrorCode::classify(&error),
            stage: stage.into(),
            path: path.into(),
            error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_safety_errors() {
        assert_eq!(
            ErrorCode::classify("source content changed since scan"),
            ErrorCode::SourceChanged
        );
        assert_eq!(
            ErrorCode::classify("destination exists: /x"),
            ErrorCode::Conflict
        );
        assert_eq!(
            ErrorCode::classify("simulated disk full"),
            ErrorCode::DiskFull
        );
        assert_eq!(
            ErrorCode::classify("source is not a regular file"),
            ErrorCode::InvalidInput
        );
        assert_eq!(
            ErrorCode::classify("catalog busy: another sift process"),
            ErrorCode::CatalogBusy
        );
        assert_eq!(
            ErrorCode::classify("operation cancelled"),
            ErrorCode::Cancelled
        );
        assert_eq!(
            ErrorCode::classify("something unexpected"),
            ErrorCode::Internal
        );
    }
}
