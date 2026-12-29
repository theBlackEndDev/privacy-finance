use crate::error::{AppError, AppResult};

/// Validate that a path does not contain directory traversal sequences.
pub fn validate_path(path: &str) -> AppResult<()> {
    if path.contains("..") {
        return Err(AppError::Validation("Path must not contain '..' traversal".into()));
    }
    Ok(())
}
