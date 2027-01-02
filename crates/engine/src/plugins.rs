//! Local plugin registry commands (data-only manifests and export templates).
use pcbcraft_doc::Project;
use pcbcraft_plugin::{
    approval_digest_for_manifest, export_output_name, export_template_path, is_approved,
    load_export_template, load_registry, record_approval, render_pin_map,
};
use serde_json::{Value, json};
use std::path::Path;

const MAX_ROOT: usize = 4096;
const MAX_PLUGIN_ID: usize = 64;
const MAX_TEMPLATE_ID: usize = 64;
const MAX_DIRECTORY: usize = 4096;

fn bounded(label: &str, value: &str, max: usize) -> Result<(), String> {
    if value.is_empty() || value.len() > max {
        return Err(format!("{label} must be 1 to {max} bytes"));
    }
    Ok(())
}

fn find_plugin(root: &Path, plugin_id: &str) -> Result<pcbcraft_plugin::PluginManifest, String> {
    let manifests = load_registry(root)?;
    manifests
        .into_iter()
        .find(|m| m.id == plugin_id)
        .ok_or_else(|| format!("plugin {plugin_id} not found"))
}

fn plugin_hash(manifest: &pcbcraft_plugin::PluginManifest) -> Result<String, String> {
    approval_digest_for_manifest(manifest)
}

fn plugin_list_entry(
    root: &Path,
    manifest: pcbcraft_plugin::PluginManifest,
) -> Result<Value, String> {
    let hash = plugin_hash(&manifest)?;
    let approved = is_approved(root, &manifest.id, &hash)?;
    Ok(json!({
        "id": manifest.id,
        "name": manifest.name,
        "version": manifest.version,
        "license": manifest.license,
        "manifest_hash": hash,
        "approved": approved,
        "export_templates": {
            let mut templates = Vec::with_capacity(manifest.export_templates.len());
            for t in &manifest.export_templates {
                templates.push(json!({
                    "id": t.id,
                    "description": t.description,
                    "output_name": if t.output_name.is_empty() { Value::Null } else { json!(t.output_name) },
                    "resolved_output_name": export_output_name(&manifest, &t.id)?,
                }));
            }
            templates
        },
        "rule_set_bundles": manifest.rule_set_bundles,
        "importers": manifest.importers.iter().map(|i| json!({"id": i.id})).collect::<Vec<_>>(),
    }))
}

/// List plugins discovered under a local root directory.
pub fn plugins_list(params: &Value) -> Result<Value, String> {
    let root = params
        .get("root")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing root".to_string())?;
    bounded("root", root, MAX_ROOT)?;
    let registry = Path::new(root);
    let manifests = load_registry(registry)?;
    let plugins: Vec<Value> = manifests
        .into_iter()
        .map(|m| plugin_list_entry(registry, m))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"root": root, "plugins": plugins}))
}

/// Record that the user approved one plugin at its current manifest hash.
pub fn plugins_approve(params: &Value) -> Result<Value, String> {
    let root = params
        .get("root")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing root".to_string())?;
    bounded("root", root, MAX_ROOT)?;
    let plugin_id = params
        .get("plugin_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing plugin_id".to_string())?;
    bounded("plugin_id", plugin_id, MAX_PLUGIN_ID)?;
    let registry = Path::new(root);
    let manifest = find_plugin(registry, plugin_id)?;
    let hash = plugin_hash(&manifest)?;
    record_approval(registry, plugin_id, &hash)?;
    Ok(json!({
        "root": root,
        "plugin_id": plugin_id,
        "manifest_hash": hash,
        "approved": true,
    }))
}

/// Render a plugin export template and optionally write it under `directory`.
pub fn plugins_export(p: &Project, params: &Value) -> Result<Value, String> {
    let root = params
        .get("root")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing root".to_string())?;
    bounded("root", root, MAX_ROOT)?;
    let plugin_id = params
        .get("plugin_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing plugin_id".to_string())?;
    bounded("plugin_id", plugin_id, MAX_PLUGIN_ID)?;
    let template_id = params
        .get("template_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing template_id".to_string())?;
    bounded("template_id", template_id, MAX_TEMPLATE_ID)?;
    let registry = Path::new(root);
    let manifest = find_plugin(registry, plugin_id)?;
    let hash = plugin_hash(&manifest)?;
    if !is_approved(registry, plugin_id, &hash)? {
        return Err(format!(
            "plugin {plugin_id} is not approved yet; approve it after you check the name, version, licence and manifest hash"
        ));
    }
    let template_path = export_template_path(&manifest, template_id)?;
    let template = load_export_template(&template_path)?;
    let text = render_pin_map(p, &template)?;
    let file_name = export_output_name(&manifest, template_id)?;
    if let Some(directory) = params.get("directory").and_then(Value::as_str) {
        bounded("directory", directory, MAX_DIRECTORY)?;
        let path = Path::new(directory).join(&file_name);
        pcbcraft_io::atomic_write(&path, text.as_bytes())
            .map_err(|e| format!("could not write export: {e}"))?;
        return Ok(json!({
            "plugin_id": plugin_id,
            "template_id": template_id,
            "directory": directory,
            "file": file_name,
            "bytes": text.len(),
        }));
    }
    Ok(json!({
        "plugin_id": plugin_id,
        "template_id": template_id,
        "file": file_name,
        "text": text,
    }))
}
