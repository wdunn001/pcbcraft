//! Contract checks every default plugin and CAD source must pass.
//!
//! # Rules
//! - Checks use only in-memory inputs; no files or network.
//! - Export checks need a project snapshot; import byte checks use each kind's fixtures.
//! - Every import kind must set non-empty `contract_truncated` and `contract_valid` bytes.
//!
//! # Dependencies
//! - crates/plugin-sdk/src/lib.rs
use crate::{
    ExportPlugin, ImportPlugin, MAX_IMPORT_INPUT_BYTES, PluginExportKind, PluginImportKind,
};
use pcbcraft_doc::Project;

const UNKNOWN_KIND: &str = "__pcbcraft_unknown_kind__";

/// Export kind ids are unique and [`ExportPlugin::export_kinds`] is stable across calls.
pub fn export_kinds_are_stable_and_unique(plugin: &dyn ExportPlugin) -> Result<(), String> {
    let first = plugin.export_kinds();
    let second = plugin.export_kinds();
    if first != second {
        return Err("export_kinds changed between two calls".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for kind in first {
        if kind.id.is_empty() {
            return Err("export kind id must not be empty".into());
        }
        if !seen.insert(kind.id) {
            return Err(format!("duplicate export kind id {}", kind.id));
        }
    }
    Ok(())
}

/// [`ExportPlugin::export_files`] refuses an unknown kind id.
pub fn unknown_export_kinds_are_refused(
    plugin: &dyn ExportPlugin,
    project: &Project,
) -> Result<(), String> {
    match plugin.export_files(UNKNOWN_KIND, project) {
        Err(_) => Ok(()),
        Ok(_) => Err("unknown export kind should be refused".into()),
    }
}

/// The same project and kind yield the same files on repeated export.
pub fn export_same_input_same_output(
    plugin: &dyn ExportPlugin,
    project: &Project,
    kind: &PluginExportKind,
) -> Result<(), String> {
    let left = plugin.export_files(kind.id, project)?;
    let right = plugin.export_files(kind.id, project)?;
    if left != right {
        return Err(format!(
            "export output changed for kind {} between two calls",
            kind.id
        ));
    }
    Ok(())
}

/// Runs every export contract check against one implementation.
pub fn check_export_plugin(plugin: &dyn ExportPlugin, project: &Project) -> Result<(), String> {
    export_kinds_are_stable_and_unique(plugin)?;
    unknown_export_kinds_are_refused(plugin, project)?;
    for kind in plugin.export_kinds() {
        export_same_input_same_output(plugin, project, kind)?;
    }
    Ok(())
}

/// Import kind ids are unique and [`ImportPlugin::import_kinds`] is stable across calls.
pub fn import_kinds_are_stable_and_unique(plugin: &dyn ImportPlugin) -> Result<(), String> {
    let first = plugin.import_kinds();
    let second = plugin.import_kinds();
    if first != second {
        return Err("import_kinds changed between two calls".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for kind in first {
        if kind.id.is_empty() {
            return Err("import kind id must not be empty".into());
        }
        if !seen.insert(kind.id) {
            return Err(format!("duplicate import kind id {}", kind.id));
        }
    }
    Ok(())
}

/// [`ImportPlugin::import`] refuses an unknown kind id.
pub fn unknown_import_kinds_are_refused(
    plugin: &dyn ImportPlugin,
    project: &Project,
) -> Result<(), String> {
    match plugin.import(UNKNOWN_KIND, b"x", project) {
        Err(_) => Ok(()),
        Ok(_) => Err("unknown import kind should be refused".into()),
    }
}

/// Empty, truncated and oversized inputs are errors for every registered import kind.
pub fn empty_truncated_and_oversized_bytes_are_errors(
    plugin: &dyn ImportPlugin,
    project: &Project,
) -> Result<(), String> {
    for kind in plugin.import_kinds() {
        if plugin.import(kind.id, &[], project).is_ok() {
            return Err(format!("empty bytes should error for kind {}", kind.id));
        }
        if kind.contract_truncated.is_empty() {
            return Err(format!(
                "contract_truncated must not be empty for kind {}",
                kind.id
            ));
        }
        if plugin
            .import(kind.id, kind.contract_truncated, project)
            .is_ok()
        {
            return Err(format!("truncated bytes should error for kind {}", kind.id));
        }
        let oversized = vec![0u8; MAX_IMPORT_INPUT_BYTES.saturating_add(1)];
        if plugin.import(kind.id, &oversized, project).is_ok() {
            return Err(format!("oversized bytes should error for kind {}", kind.id));
        }
    }
    Ok(())
}

/// The same bytes and kind yield the same outcome on repeated import.
pub fn import_same_input_same_output(
    plugin: &dyn ImportPlugin,
    project: &Project,
    kind: &PluginImportKind,
    bytes: &[u8],
) -> Result<(), String> {
    let left = plugin.import(kind.id, bytes, project)?;
    left.check()?;
    let right = plugin.import(kind.id, bytes, project)?;
    right.check()?;
    if left != right {
        return Err(format!(
            "import outcome changed for kind {} between two calls",
            kind.id
        ));
    }
    Ok(())
}

/// Runs every import contract check against one implementation.
pub fn check_import_plugin(plugin: &dyn ImportPlugin, project: &Project) -> Result<(), String> {
    import_kinds_are_stable_and_unique(plugin)?;
    unknown_import_kinds_are_refused(plugin, project)?;
    empty_truncated_and_oversized_bytes_are_errors(plugin, project)?;
    for kind in plugin.import_kinds() {
        if kind.contract_valid.is_empty() {
            return Err(format!(
                "contract_valid must not be empty for kind {}",
                kind.id
            ));
        }
        import_same_input_same_output(plugin, project, kind, kind.contract_valid)?;
    }
    Ok(())
}
