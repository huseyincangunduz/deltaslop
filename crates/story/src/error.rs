use thiserror::Error;

/// A problem in a `.story` file, at `file:line:col`. Messages are written
/// for script authors: Turkish first, then English.
#[derive(Debug, Clone, PartialEq, Error)]
#[error("{file}:{line}:{col}: {message}")]
pub struct ScriptError {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
}

impl ScriptError {
    pub fn new(file: &str, line: usize, col: usize, message: impl Into<String>) -> Self {
        Self {
            file: file.to_string(),
            line,
            col,
            message: message.into(),
        }
    }
}
