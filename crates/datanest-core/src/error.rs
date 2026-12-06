use thiserror::Error;

pub type Result<T, E = DataNestError> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum DataNestError {
    #[error("unsupported format: {0}")]
    UnsupportedFormat(String),

    #[error("unsupported operation: {0}")]
    UnsupportedOperation(String),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("file not found: {0}")]
    NotFound(String),

    #[error("permission denied: {0}")]
    PermissionDenied(String),

    #[error("source changed on disk since it was imported: {0}")]
    SourceConflict(String),

    #[error("database error: {0}")]
    Database(String),

    #[error("parse error in {path}: {message}")]
    Parse { path: String, message: String },

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("cancelled")]
    Cancelled,

    #[error("{0}")]
    Other(String),
}

// Infrastructure-specific error conversions live in their own crates so that
// the domain layer never depends on a database, CSV or archive library.
