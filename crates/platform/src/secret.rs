//! Named secrets outside project files.

/// Longest secret name the store accepts.
pub const MAX_SECRET_NAME_BYTES: usize = 128;
/// Longest secret value the store accepts.
pub const MAX_SECRET_VALUE_BYTES: usize = 4096;

/// Why a secret operation failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    /// The store could not do it, with a plain reason.
    #[error("{0}")]
    Failed(String),
}

/// Read and write secrets by name, never inside a project file.
///
/// # Implementations
/// - crates/library/src/credentials.rs (`MemoryKeyStore`, tests)
///
/// # Do not
/// - Store secrets in project JSON or library interchange files.
pub trait SecretStore: Send + Sync {
    /// Reads a secret, `None` when the name is unknown.
    fn get(&self, name: &str) -> Result<Option<String>, SecretError>;
    /// Stores or replaces a secret.
    fn set(&self, name: &str, value: &str) -> Result<(), SecretError>;
    /// Removes a secret.
    fn delete(&self, name: &str) -> Result<(), SecretError>;
}
