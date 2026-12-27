//! Plugin approval records kept beside the registry root, outside each plugin folder.
//!
//! # Rules
//! - Export uses a plugin only when its stored hash matches the current approval digest.
//! - The digest covers `plugin.toml` and every path the manifest references.
//! - At most 128 approved plugins per registry root.
//!
//! # Dependencies
//! - crates/plugin/SCHEMA.md (trust and manifest hash)
//!
//! # Do not
//! - Write approval files inside a plugin subfolder.
use crate::manifest::PluginManifest;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const FILE_NAME: &str = "plugin-approvals.toml";
const MAX_ENTRIES: usize = 128;
const MAX_PLUGIN_ID: usize = 64;
const MAX_HASH: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ApprovalDoc {
    schema: u32,
    #[serde(default)]
    entries: Vec<ApprovalEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ApprovalEntry {
    plugin_id: String,
    manifest_hash: String,
}

/// The sha256 digest of manifest bytes with a `sha256:` prefix.
pub fn manifest_digest(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let hex = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    format!("sha256:{hex}")
}

/// Read and hash `plugin.toml` in a plugin folder (manifest file only).
pub fn manifest_hash_for_plugin_folder(folder: &Path) -> Result<String, String> {
    let path = folder.join("plugin.toml");
    let bytes =
        std::fs::read(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    Ok(manifest_digest(&bytes))
}

fn feed_file(hasher: &mut Sha256, label: &str, path: &Path) -> Result<(), String> {
    hasher.update(label.as_bytes());
    hasher.update(b"\0");
    let bytes =
        std::fs::read(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    hasher.update(&bytes);
    hasher.update(b"\0");
    Ok(())
}

/// The sha256 digest used for approval: manifest bytes plus every referenced file.
pub fn approval_digest_for_manifest(manifest: &PluginManifest) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let manifest_path = manifest.root.join("plugin.toml");
    feed_file(&mut hasher, "plugin.toml", &manifest_path)?;
    let mut paths = Vec::new();
    for entry in &manifest.export_templates {
        paths.push(entry.path.as_str());
    }
    for path in &manifest.rule_set_bundles {
        paths.push(path.as_str());
    }
    for entry in &manifest.importers {
        paths.push(entry.path.as_str());
    }
    paths.sort_unstable();
    paths.dedup();
    for rel in paths {
        feed_file(&mut hasher, rel, &manifest.root.join(rel))?;
    }
    Ok(manifest_digest(&hasher.finalize()))
}

/// Approval digest for one plugin folder (loads and validates the manifest).
pub fn approval_digest_for_plugin_folder(folder: &Path) -> Result<String, String> {
    let manifest = crate::manifest::load_manifest(folder)?;
    approval_digest_for_manifest(&manifest)
}

fn approvals_path(registry_root: &Path) -> PathBuf {
    registry_root.join(FILE_NAME)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_PLUGIN_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn valid_hash(hash: &str) -> bool {
    hash.starts_with("sha256:")
        && hash.len() <= MAX_HASH
        && hash[7..].len() == 64
        && hash[7..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn load_doc(registry_root: &Path) -> Result<ApprovalDoc, String> {
    let path = approvals_path(registry_root);
    if !path.is_file() {
        return Ok(ApprovalDoc {
            schema: 1,
            entries: Vec::new(),
        });
    }
    let text =
        std::fs::read_to_string(&path).map_err(|e| format!("could not read approvals: {e}"))?;
    if text.len() > 65_536 {
        return Err("plugin approvals file is too large".into());
    }
    let doc: ApprovalDoc =
        toml::from_str(&text).map_err(|e| format!("invalid plugin approvals file: {e}"))?;
    if doc.schema != 1 {
        return Err(format!(
            "unsupported plugin approvals schema {}",
            doc.schema
        ));
    }
    if doc.entries.len() > MAX_ENTRIES {
        return Err(format!("at most {MAX_ENTRIES} plugin approvals allowed"));
    }
    Ok(doc)
}

fn save_doc(registry_root: &Path, doc: &ApprovalDoc) -> Result<(), String> {
    let path = approvals_path(registry_root);
    let text = toml::to_string_pretty(doc)
        .map_err(|e| format!("could not encode plugin approvals: {e}"))?;
    std::fs::write(&path, text).map_err(|e| format!("could not write plugin approvals: {e}"))
}

fn map_from_doc(doc: &ApprovalDoc) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for entry in &doc.entries {
        if !valid_id(&entry.plugin_id) {
            return Err("plugin approval id is invalid".into());
        }
        if !valid_hash(&entry.manifest_hash) {
            return Err("plugin approval hash is invalid".into());
        }
        if map
            .insert(entry.plugin_id.clone(), entry.manifest_hash.clone())
            .is_some()
        {
            return Err(format!("duplicate plugin approval id {}", entry.plugin_id));
        }
    }
    Ok(map)
}

/// Load approvals for a registry root as plugin id to manifest hash.
pub fn load_approvals(registry_root: &Path) -> Result<BTreeMap<String, String>, String> {
    map_from_doc(&load_doc(registry_root)?)
}

/// True when the plugin id has an approval matching `current_hash`.
pub fn is_approved(
    registry_root: &Path,
    plugin_id: &str,
    current_hash: &str,
) -> Result<bool, String> {
    if !valid_id(plugin_id) {
        return Err("plugin id is invalid".into());
    }
    if !valid_hash(current_hash) {
        return Err("manifest hash is invalid".into());
    }
    let map = load_approvals(registry_root)?;
    Ok(map.get(plugin_id) == Some(&current_hash.to_string()))
}

/// Record approval for one plugin at the current manifest hash.
pub fn record_approval(
    registry_root: &Path,
    plugin_id: &str,
    manifest_hash: &str,
) -> Result<(), String> {
    if !valid_id(plugin_id) {
        return Err("plugin id is invalid".into());
    }
    if !valid_hash(manifest_hash) {
        return Err("manifest hash is invalid".into());
    }
    let mut doc = load_doc(registry_root)?;
    doc.entries.retain(|e| e.plugin_id != plugin_id);
    doc.entries.push(ApprovalEntry {
        plugin_id: plugin_id.to_owned(),
        manifest_hash: manifest_hash.to_owned(),
    });
    if doc.entries.len() > MAX_ENTRIES {
        return Err(format!("at most {MAX_ENTRIES} plugin approvals allowed"));
    }
    save_doc(registry_root, &doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_is_required_again_after_the_manifest_changes() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let registry = dir.path();
        let plugin_dir = registry.join("demo");
        std::fs::create_dir_all(&plugin_dir).map_err(|e| e.to_string())?;
        std::fs::write(
            plugin_dir.join("plugin.toml"),
            b"schema = 1\nid = \"demo\"\nname = \"Demo\"\nversion = \"0.1.0\"\nlicense = \"MIT\"\n",
        )
        .map_err(|e| e.to_string())?;
        let hash_a = approval_digest_for_plugin_folder(&plugin_dir)?;
        record_approval(registry, "demo", &hash_a)?;
        assert!(is_approved(registry, "demo", &hash_a)?);
        std::fs::write(
            plugin_dir.join("plugin.toml"),
            b"schema = 1\nid = \"demo\"\nname = \"Renamed\"\nversion = \"0.1.0\"\nlicense = \"MIT\"\n",
        )
        .map_err(|e| e.to_string())?;
        let hash_b = approval_digest_for_plugin_folder(&plugin_dir)?;
        assert_ne!(hash_a, hash_b);
        assert!(!is_approved(registry, "demo", &hash_b)?);
        Ok(())
    }

    #[test]
    fn approval_is_required_again_after_an_export_template_changes() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let registry = dir.path();
        let plugin_dir = registry.join("demo");
        std::fs::create_dir_all(plugin_dir.join("templates")).map_err(|e| e.to_string())?;
        std::fs::write(
            plugin_dir.join("plugin.toml"),
            b"schema = 1\nid = \"demo\"\nname = \"Demo\"\nversion = \"0.1.0\"\nlicense = \"MIT\"\n\n[[export_templates]]\nid = \"out\"\npath = \"templates/out.toml\"\n",
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(
            plugin_dir.join("templates/out.toml"),
            b"schema = 1\nkind = \"pin_map\"\nrow = \"{net}\"\n",
        )
        .map_err(|e| e.to_string())?;
        let hash_a = approval_digest_for_plugin_folder(&plugin_dir)?;
        record_approval(registry, "demo", &hash_a)?;
        assert!(is_approved(registry, "demo", &hash_a)?);
        std::fs::write(
            plugin_dir.join("templates/out.toml"),
            b"schema = 1\nkind = \"pin_map\"\nrow = \"{reference}\"\n",
        )
        .map_err(|e| e.to_string())?;
        let hash_b = approval_digest_for_plugin_folder(&plugin_dir)?;
        assert_ne!(hash_a, hash_b);
        assert!(!is_approved(registry, "demo", &hash_b)?);
        Ok(())
    }
}
