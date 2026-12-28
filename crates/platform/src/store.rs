//! Logical file storage behind one trait.

use crate::path::{MAX_FILE_BYTES, check_logical_path};

/// Why a store operation failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// The operation failed, with a plain reason.
    #[error("{0}")]
    Failed(String),
    /// The path is not a safe logical path.
    #[error("{0}")]
    InvalidPath(String),
    /// No file is stored at this path.
    #[error("no file at {0}")]
    NotFound(String),
}

/// Metadata for one stored file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMetadata {
    /// Content length in bytes.
    pub len: usize,
    /// Time of the last write, in clock seconds.
    pub modified_secs: u64,
}

/// Read and write project files by logical path, not by OS path.
///
/// # Implementations
/// - crates/platform/src/memfs.rs (`MemFs`)
///
/// # Do not
/// - Accept OS absolute paths; validate with [`check_logical_path`] first.
pub trait FileStore: Send + Sync {
    /// Returns the whole content of a file.
    fn read(&self, path: &str) -> Result<Vec<u8>, StoreError>;
    /// Creates or replaces a file in one step.
    fn write_atomic(&self, path: &str, bytes: &[u8]) -> Result<(), StoreError>;
    /// Names of the files directly inside `directory`, sorted.
    fn list(&self, directory: &str) -> Result<Vec<String>, StoreError>;
    /// True when a file is stored at `path`.
    fn exists(&self, path: &str) -> Result<bool, StoreError>;
    /// Deletes a file.
    fn remove(&self, path: &str) -> Result<(), StoreError>;
    /// Moves a file; refuses, changing nothing, when `to` already exists.
    fn rename(&self, from: &str, to: &str) -> Result<(), StoreError>;
    /// Length and modification time of a file.
    fn metadata(&self, path: &str) -> Result<FileMetadata, StoreError>;
}

/// Reject oversize content before a write.
pub(crate) fn check_file_bytes(bytes: &[u8]) -> Result<(), StoreError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(StoreError::Failed("the file is too large to store".into()));
    }
    Ok(())
}

/// Validate `path` then run `op`.
pub(crate) fn with_logical_path<T, F>(path: &str, op: F) -> Result<T, StoreError>
where
    F: FnOnce(&str) -> Result<T, StoreError>,
{
    check_logical_path(path)?;
    op(path)
}
