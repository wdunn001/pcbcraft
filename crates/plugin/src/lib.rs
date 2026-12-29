//! Data-only plugin manifests, a local registry, and pin-map export templates.
//!
//! # Rules
//! - Plugins never mutate the project; exports read the same pin map view as other writers.
//! - Schema version 1 is data only (TOML manifests and templates). No code execution.
//! - Rule sets bundled in a plugin still import through the rules library path.
//!
//! # Dependencies
//! - crates/plugin/SCHEMA.md manifest and template fields
//! - crates/engine/profiles
//! - crates/library/src/sources.rs for prior art on data packs.
//!
//! # Do not
//! - Open network connections or run WebAssembly in this crate.
//! - Change core document types; plugins sit beside the engine.
pub mod approval;
pub mod export;
pub mod manifest;
pub mod pin_map;
pub mod pin_map_check;
pub mod pin_map_detail;
pub mod pin_map_export;
pub mod pin_map_relocate;
pub mod registry;

pub use approval::{
    approval_digest_for_manifest, approval_digest_for_plugin_folder, is_approved, load_approvals,
    manifest_digest, manifest_hash_for_plugin_folder, record_approval,
};
pub use export::{ExportTemplate, load_export_template, render_pin_map};
pub use manifest::{
    ExportTemplateEntry, ImporterEntry, PluginManifest, load_manifest, parse_manifest,
    referenced_files_content_hash,
};
pub use pin_map::{PinMapRow, pin_map_rows};
pub use pin_map_check::{PinMapMismatch, check_pin_map_text};
pub use pin_map_detail::{PinDetail, PinDetailRow, pin_map_detail};
pub use pin_map_export::{render_pin_map_csv, render_pin_map_json};
pub use pin_map_relocate::{PinRowState, Relocation, pin_row_state, relocate_assignment};
pub use registry::{export_output_name, export_template_path, load_registry};
