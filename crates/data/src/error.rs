use std::path::{Path, PathBuf};

use thiserror::Error;

/// Errors produced while loading game data files.
///
/// Messages are user-facing: they carry `file:line:col` when possible and
/// explain the problem in Turkish and English.
#[derive(Debug, Error)]
pub enum DataError {
    #[error("{path}: dosya okunamadı / could not read file: {source}", path = path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error(
        "{path}:{line}:{col}: RON dosyası okunamadı / invalid RON file: {message}",
        path = path.display()
    )]
    Ron {
        path: PathBuf,
        line: usize,
        col: usize,
        message: String,
    },

    #[error(
        "{path}:{line}:{col}: JSON dosyası okunamadı / invalid JSON file: {message}",
        path = path.display()
    )]
    Json {
        path: PathBuf,
        line: usize,
        col: usize,
        message: String,
    },

    /// A valid JSON file that uses a Tiled feature the engine does not support.
    #[error("{path}: {message}", path = path.display())]
    Tiled { path: PathBuf, message: String },
}

impl DataError {
    pub(crate) fn from_json(path: &Path, err: serde_json::Error) -> Self {
        DataError::Json {
            path: path.to_path_buf(),
            line: err.line(),
            col: err.column(),
            message: err.to_string(),
        }
    }

    pub(crate) fn tiled(path: &Path, message: impl Into<String>) -> Self {
        DataError::Tiled {
            path: path.to_path_buf(),
            message: message.into(),
        }
    }

    /// Converts a ron parse error into a `DataError` that points at `path`.
    pub(crate) fn from_ron(path: &Path, err: ron::error::SpannedError) -> Self {
        DataError::Ron {
            path: path.to_path_buf(),
            line: err.span.start.line,
            col: err.span.start.col,
            message: err.code.to_string(),
        }
    }
}
