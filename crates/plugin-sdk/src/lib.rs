//! Shared types for PCBCraft default plugins (compiled in Rust, not user TOML packs).
//!
//! # Rules
//! - No file, network or clock access in this crate.
//! - Import plugins return proposed commands or read-only results; they never edit a project.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs
//! - crates/plugin-sdk/src/contract.rs
mod contract;

pub use contract::{
    check_export_plugin, check_import_plugin, empty_truncated_and_oversized_bytes_are_errors,
    export_kinds_are_stable_and_unique, export_same_input_same_output,
    import_kinds_are_stable_and_unique, import_same_input_same_output,
    unknown_export_kinds_are_refused, unknown_import_kinds_are_refused,
};

use pcbcraft_doc::Project;

/// Largest import payload a plugin must accept or refuse with an error.
pub const MAX_IMPORT_INPUT_BYTES: usize = 8 * 1024 * 1024;
/// Largest number of engine commands one import may propose.
pub const MAX_PROPOSED_CHANGES: usize = 128;
/// Largest number of key-value result rows one import may return.
pub const MAX_IMPORT_RESULT_ITEMS: usize = 64;
/// Longest command id string inside a proposed change.
pub const MAX_PROPOSED_COMMAND_BYTES: usize = 128;
/// Longest JSON object text for proposed command parameters.
pub const MAX_PROPOSED_PARAMS_BYTES: usize = 262_144;
/// Longest key or value string in a result row.
pub const MAX_IMPORT_RESULT_FIELD_BYTES: usize = 65_536;

/// Metadata shipped beside a plugin (see `plugins/*/plugin.toml` for user packs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginManifest {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub description: &'static str,
}

/// One export kind a plugin adds outside [`pcbcraft_doc::OUTPUT_KINDS`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginExportKind {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

/// One import kind a default plugin registers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginImportKind {
    /// Stable id passed to [`ImportPlugin::import`].
    pub id: &'static str,
    /// Short label for menus and pickers.
    pub title: &'static str,
    /// One line shown beside the title.
    pub summary: &'static str,
    /// Bytes too short to parse; required by import contract tests.
    pub contract_truncated: &'static [u8],
    /// Minimal valid bytes for repeatability tests; required by import contract tests.
    pub contract_valid: &'static [u8],
}

/// One engine command a plugin proposes; the engine validates and batches it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposedChange {
    /// Engine command id from the registry.
    pub command: String,
    /// JSON object text validated before apply.
    pub params_json: String,
}

impl ProposedChange {
    /// Rejects empty ids, oversize fields and params that are not a JSON object text.
    pub fn check(&self) -> Result<(), String> {
        if self.command.is_empty() || self.command.len() > MAX_PROPOSED_COMMAND_BYTES {
            return Err(format!(
                "command id must be 1 to {MAX_PROPOSED_COMMAND_BYTES} bytes"
            ));
        }
        if self.params_json.len() > MAX_PROPOSED_PARAMS_BYTES {
            return Err(format!(
                "params_json must be at most {MAX_PROPOSED_PARAMS_BYTES} bytes"
            ));
        }
        let trimmed = self.params_json.trim();
        if trimmed.is_empty() {
            return Err("params_json must be a JSON object".into());
        }
        let bytes = trimmed.as_bytes();
        if bytes.first() != Some(&b'{') || bytes.last() != Some(&b'}') {
            return Err("params_json must be a JSON object".into());
        }
        Ok(())
    }
}

/// One labelled value returned when an import does not edit the design.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportResultItem {
    /// Row label shown in the import preview.
    pub key: String,
    /// Row text; need not be JSON.
    pub value: String,
}

impl ImportResultItem {
    /// Rejects empty keys and oversize fields.
    pub fn check(&self) -> Result<(), String> {
        if self.key.is_empty() || self.key.len() > MAX_IMPORT_RESULT_FIELD_BYTES {
            return Err(format!(
                "result key must be 1 to {MAX_IMPORT_RESULT_FIELD_BYTES} bytes"
            ));
        }
        if self.value.len() > MAX_IMPORT_RESULT_FIELD_BYTES {
            return Err(format!(
                "result value must be at most {MAX_IMPORT_RESULT_FIELD_BYTES} bytes"
            ));
        }
        Ok(())
    }
}

/// Either proposed design edits or read-only results from one import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    /// Engine commands to validate and apply as one undo step.
    Changes(Vec<ProposedChange>),
    /// Labels and values shown without changing the project.
    Results(Vec<ImportResultItem>),
}

impl ImportOutcome {
    /// Enforces outcome-specific count and field bounds.
    pub fn check(&self) -> Result<(), String> {
        match self {
            ImportOutcome::Changes(changes) => {
                if changes.is_empty() || changes.len() > MAX_PROPOSED_CHANGES {
                    return Err(format!(
                        "proposed changes must be 1 to {MAX_PROPOSED_CHANGES} commands"
                    ));
                }
                for change in changes {
                    change.check()?;
                }
            }
            ImportOutcome::Results(items) => {
                if items.is_empty() || items.len() > MAX_IMPORT_RESULT_ITEMS {
                    return Err(format!(
                        "import results must be 1 to {MAX_IMPORT_RESULT_ITEMS} items"
                    ));
                }
                for item in items {
                    item.check()?;
                }
            }
        }
        Ok(())
    }
}

/// Read-only export from the open project.
///
/// # Rules
/// - [`check_export_plugin`] must pass on every implementation.
///
/// # Implementations
/// - crates/plugin-firmware-target/src/lib.rs
pub trait ExportPlugin: Send + Sync {
    fn manifest(&self) -> &PluginManifest;
    fn export_kinds(&self) -> &[PluginExportKind];
    fn export_files(&self, kind: &str, project: &Project)
    -> Result<Vec<(String, Vec<u8>)>, String>;
}

/// Read-only import from bytes plus a project snapshot.
///
/// # Rules
/// - Refuses inputs over [`MAX_IMPORT_INPUT_BYTES`] and unknown kind ids.
/// - Never mutates `project`; returns [`ImportOutcome::Changes`] or [`ImportOutcome::Results`].
/// - [`check_import_plugin`] must pass on every implementation.
///
/// # Implementations
/// - none yet
pub trait ImportPlugin: Send + Sync {
    /// Plugin metadata for registration and about boxes.
    fn manifest(&self) -> &PluginManifest;
    /// Registered kinds; ids must stay stable for the plugin lifetime.
    fn import_kinds(&self) -> &[PluginImportKind];
    /// Parses `bytes` for one kind without editing `project`.
    fn import(&self, kind: &str, bytes: &[u8], project: &Project) -> Result<ImportOutcome, String>;
}
