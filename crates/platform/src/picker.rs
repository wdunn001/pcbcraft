//! Native or browser file dialogs that yield logical paths.

/// Why a picker call failed or was cancelled.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PickerError {
    /// The dialog could not run, with a plain reason.
    #[error("{0}")]
    Failed(String),
}

/// A path the user picked, valid for [`crate::FileStore`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickedPath(
    /// The logical path.
    pub String,
);

/// Ask the user to open, save or pick a folder.
///
/// # Do not
/// - Open `std::fs` or `rfd` from shared UI crates; the app supplies an implementation.
pub trait FilePicker: Send + Sync {
    /// Asks for one file to open, `None` when cancelled.
    fn pick_open(
        &self,
        title: &str,
        extensions: &[&str],
    ) -> Result<Option<PickedPath>, PickerError>;
    /// Asks where to save, `None` when cancelled.
    fn pick_save(
        &self,
        title: &str,
        suggested_name: &str,
        extensions: &[&str],
    ) -> Result<Option<PickedPath>, PickerError>;
    /// Asks for a folder, `None` when cancelled.
    fn pick_folder(&self, title: &str) -> Result<Option<PickedPath>, PickerError>;
}
