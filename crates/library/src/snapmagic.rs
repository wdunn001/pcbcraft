//! SnapMagic part drawings: search link and hand import only.
//!
//! # Rules
//! - The terms at `TERMS_URL` forbid automated agents and scrapers; the app opens
//!   `SEARCH_PREFIX` in the person's browser and reads only files they import.
//! - No network calls and no shipped key; see `part_services.rs` and
//!   `part_archive.rs`.
//!
//! # Dependencies
//! - crates/library/src/part_archive.rs
//!
//! # Do not
//! - Add a `PartSource` that fetches from SnapMagic.

/// Stable service id stored in import notices and command parameters.
pub const ID: &str = "snapmagic";
/// Name shown on cards and hyperlinks.
pub const NAME: &str = "SnapMagic";
/// Search page address up to the query text.
pub const SEARCH_PREFIX: &str = "https://www.snapeda.com/search/?q=";
/// Terms of use link recorded on issue #1765 before implementation.
pub const TERMS_URL: &str = "https://www.snapeda.com/about/terms";
/// Short note on the supported interface, also in `docs/library-tab.md`.
pub const INTERFACE_NOTE: &str =
    "Search link and archive import; no public fetch interface; access on request only.";
