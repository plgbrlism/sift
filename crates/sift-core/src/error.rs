use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;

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

    /// Typed mapping from an OS/IO error. Never inspects message text.
    pub fn from_io(err: &io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::PermissionDenied => ErrorCode::Permission,
            io::ErrorKind::NotFound => ErrorCode::SourceMissing,
            io::ErrorKind::AlreadyExists => ErrorCode::Conflict,
            io::ErrorKind::StorageFull => ErrorCode::DiskFull,
            _ => ErrorCode::Io,
        }
    }

    /// True when the same operation may succeed after remediation without replanning.
    pub fn retryable(self) -> bool {
        matches!(
            self,
            ErrorCode::DiskFull
                | ErrorCode::Permission
                | ErrorCode::CatalogBusy
                | ErrorCode::Cancelled
                | ErrorCode::SourceMissing
                | ErrorCode::Io
        )
    }

    pub fn hint(self) -> &'static str {
        match self {
            ErrorCode::InvalidInput => "check the command arguments and file types",
            ErrorCode::NotFound => "check the path and rescan the root",
            ErrorCode::Conflict => "resolve the destination conflict before retrying",
            ErrorCode::SourceChanged => "rescan, replan, and regenerate review decisions",
            ErrorCode::SourceMissing => "reconnect the drive or restore the file, then retry",
            ErrorCode::DiskFull => "free disk space and retry",
            ErrorCode::Permission => "grant read/write permission and retry",
            ErrorCode::CatalogBusy => "wait for the other sift process to finish",
            ErrorCode::Cancelled => "rerun the command; completed work is cached",
            ErrorCode::Io => "check filesystem health and retry",
            ErrorCode::Internal => "run `sift doctor` and report the issue with its bundle",
        }
    }
}

/// An anyhow-compatible error carrying a typed public code at its origin.
#[derive(Debug)]
pub struct CodedError {
    pub code: ErrorCode,
    pub message: String,
}

impl fmt::Display for CodedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CodedError {}

pub fn coded(code: ErrorCode, message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(CodedError {
        code,
        message: message.into(),
    })
}

/// Extract the typed code from an anyhow chain (coded error > io error > internal).
pub fn error_code(err: &anyhow::Error) -> ErrorCode {
    for cause in err.chain() {
        if let Some(c) = cause.downcast_ref::<CodedError>() {
            return c.code;
        }
        if let Some(io) = cause.downcast_ref::<io::Error>() {
            return ErrorCode::from_io(io);
        }
    }
    ErrorCode::Internal
}

/// Public per-item error record with stable code, retryability, and remediation hint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorRecord {
    pub code: ErrorCode,
    pub path: String,
    pub stage: String,
    pub error: String,
    pub retryable: bool,
    pub hint: String,
}

impl ErrorRecord {
    pub fn new(
        code: ErrorCode,
        stage: impl Into<String>,
        path: impl Into<String>,
        error: impl Into<String>,
    ) -> Self {
        Self {
            code,
            path: path.into(),
            stage: stage.into(),
            error: error.into(),
            retryable: code.retryable(),
            hint: code.hint().into(),
        }
    }
}

/// Backwards-compatible alias for error records.
pub type ErrorInfo = ErrorRecord;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_originate_from_sites_not_message_text() {
        let r = ErrorRecord::new(
            ErrorCode::SourceChanged,
            "hash",
            "/x.jpg",
            "totally custom wording that mentions nothing",
        );
        assert_eq!(r.code, ErrorCode::SourceChanged);
        assert!(!r.retryable);
        assert!(r.hint.contains("rescan"));
        let r = ErrorRecord::new(ErrorCode::DiskFull, "copy", "/x.jpg", "whatever");
        assert!(r.retryable);
        assert!(r.hint.contains("free disk"));
    }

    #[test]
    fn io_errors_map_by_kind() {
        let perm = io::Error::new(io::ErrorKind::PermissionDenied, "anything");
        let missing = io::Error::new(io::ErrorKind::NotFound, "anything");
        let exists = io::Error::new(io::ErrorKind::AlreadyExists, "anything");
        let full = io::Error::new(io::ErrorKind::StorageFull, "anything");
        let other = io::Error::other("anything");
        assert_eq!(ErrorCode::from_io(&perm), ErrorCode::Permission);
        assert_eq!(ErrorCode::from_io(&missing), ErrorCode::SourceMissing);
        assert_eq!(ErrorCode::from_io(&exists), ErrorCode::Conflict);
        assert_eq!(ErrorCode::from_io(&full), ErrorCode::DiskFull);
        assert_eq!(ErrorCode::from_io(&other), ErrorCode::Io);
    }

    #[test]
    fn error_code_reads_anyhow_chain() {
        let io = io::Error::new(io::ErrorKind::PermissionDenied, "no");
        let err = anyhow::Error::new(io).context("outer text with no keywords");
        assert_eq!(error_code(&err), ErrorCode::Permission);
        let err = coded(ErrorCode::SourceChanged, "wording").context("wrapper");
        assert_eq!(error_code(&err), ErrorCode::SourceChanged);
        let err = anyhow::anyhow!("untyped");
        assert_eq!(error_code(&err), ErrorCode::Internal);
    }
}
