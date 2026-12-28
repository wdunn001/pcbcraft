//! Provider traits for files, HTTP, secrets, dialogs and time.
//!
//! Apps pass a [`Providers`] bundle into UI and engine shells. Shared crates
//! name no OS APIs here; they depend only on these traits and on `MemFs` for tests.
//!
//! # Rules
//! - Logical paths only in [`FileStore`]; validate with [`path::check_logical_path`].
//! - Layer 0: depends on `pcbcraft-clock` only.
//!
//! # Dependencies
//! - crates/clock/src/lib.rs
//! - xtask/src/main.rs (layer map)
//!
//! # Do not
//! - Add egui, ureq, rfd, or std::fs in this crate.

mod clock;
mod http;
mod memfs;
mod path;
mod picker;
mod secret;
mod store;

pub use clock::{Clock, Instant, SystemTime, instant_now, system_now, unix_nanos, unix_secs};
pub use http::{HttpClient, HttpError, HttpRequest, HttpResponse};
pub use memfs::MemFs;
pub use path::{MAX_FILE_BYTES, MAX_LOGICAL_PATH_BYTES, check_logical_path};
pub use picker::{FilePicker, PickedPath, PickerError};
pub use secret::{MAX_SECRET_NAME_BYTES, MAX_SECRET_VALUE_BYTES, SecretError, SecretStore};
pub use store::{FileMetadata, FileStore, StoreError};

use std::sync::Arc;

/// Handles the shell injects for I/O outside pure logic crates.
#[derive(Clone)]
pub struct Providers {
    /// Project file storage.
    pub files: Arc<dyn FileStore>,
    /// Outbound HTTP.
    pub http: Arc<dyn HttpClient>,
    /// Named secrets.
    pub secrets: Arc<dyn SecretStore>,
    /// Open and save dialogs.
    pub picker: Arc<dyn FilePicker>,
    /// Whole-second time source.
    pub clock: Arc<dyn Clock>,
}

impl Providers {
    /// Bundles the five provider handles the app layer owns.
    pub fn new(
        files: Arc<dyn FileStore>,
        http: Arc<dyn HttpClient>,
        secrets: Arc<dyn SecretStore>,
        picker: Arc<dyn FilePicker>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            files,
            http,
            secrets,
            picker,
            clock,
        }
    }
}
