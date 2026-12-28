use std::io;

use thiserror::Error;

use crate::undo::UndoId;

/// Errors produced by RuneRing worker tasks and undo operations.
#[derive(Debug, Error)]
pub enum WorkerError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Image processing error: {0}")]
    Image(String),

    #[error("Archive error: {0}")]
    Zip(String),

    #[error("PDF processing error: {0}")]
    Pdf(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Command `{cmd}` failed (status: {status:?}): {stderr}")]
    CommandFailed {
        cmd: String,
        status: Option<i32>,
        stderr: String,
    },

    #[error("Undo entry {0} not found")]
    UndoNotFound(UndoId),

    #[error("Undo entry {0} was already reverted")]
    AlreadyReverted(UndoId),
}

impl From<image::ImageError> for WorkerError {
    fn from(err: image::ImageError) -> Self {
        Self::Image(err.to_string())
    }
}

impl From<zip::result::ZipError> for WorkerError {
    fn from(err: zip::result::ZipError) -> Self {
        Self::Zip(err.to_string())
    }
}

impl From<lopdf::Error> for WorkerError {
    fn from(err: lopdf::Error) -> Self {
        Self::Pdf(err.to_string())
    }
}
