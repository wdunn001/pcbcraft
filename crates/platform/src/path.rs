//! Logical project paths used by [`crate::FileStore`] and [`crate::FilePicker`].
use crate::StoreError;

/// Longest logical path the store accepts.
pub const MAX_LOGICAL_PATH_BYTES: usize = 512;

/// Longest file content a store reads or writes in one call.
pub const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;

/// Returns `Ok(())` when `path` is a safe logical project path.
///
/// # Rules
/// - Relative only: no leading slash, no drive letters, no `..` segments.
///
/// # Do not
/// - Accept OS absolute paths or backslashes.
pub fn check_logical_path(path: &str) -> Result<(), StoreError> {
    if path.is_empty() {
        return Err(StoreError::InvalidPath(
            "a logical path must not be empty".into(),
        ));
    }
    if path.len() > MAX_LOGICAL_PATH_BYTES {
        return Err(StoreError::InvalidPath(
            "the logical path is too long".into(),
        ));
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return Err(StoreError::InvalidPath(
            "a logical path must not be absolute".into(),
        ));
    }
    if path.contains('\\') {
        return Err(StoreError::InvalidPath(
            "a logical path must use forward slashes".into(),
        ));
    }
    if path.contains(':') {
        return Err(StoreError::InvalidPath(
            "a logical path must not look like a drive path".into(),
        ));
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." {
            return Err(StoreError::InvalidPath(
                "a logical path must not contain empty segments".into(),
            ));
        }
        if segment == ".." {
            return Err(StoreError::InvalidPath(
                "a logical path must not contain parent segments".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check_logical_path;

    #[test]
    fn rejects_unix_absolute_paths() {
        assert!(check_logical_path("/etc/passwd").is_err());
    }

    #[test]
    fn rejects_parent_segments() {
        assert!(check_logical_path("a/../b").is_err());
    }
}
