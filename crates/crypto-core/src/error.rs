use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum VaultError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("IO error at {path}: {source}")]
    IoWithPath {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Invalid file format: {0}")]
    InvalidFormat(String),

    #[error("Wrong password")]
    WrongPassword,

    #[error("Integrity check failed: expected {expected}, got {actual}")]
    IntegrityMismatch { expected: String, actual: String },

    #[error("Authentication tag verification failed at chunk {0}")]
    TagVerificationFailed(u64),

    #[error("Insufficient disk space: need {required}, available {available}")]
    InsufficientSpace { required: u64, available: u64 },

    #[error("File not found: {0}")]
    FileNotFound(PathBuf),

    #[error("Permission denied: {0}")]
    PermissionDenied(PathBuf),

    #[error("Compression error: {0}")]
    Compression(String),

    #[error("Encryption error: {0}")]
    Encryption(String),

    #[error("Operation cancelled by user")]
    Cancelled,

    #[error("Unsupported version: {0}")]
    UnsupportedVersion(u16),
}
