//! Issue #3498: import plugin authors learn the sample byte requirement from docs and release notes.

use std::path::PathBuf;

const PLUGINS_MD: &str = include_str!("../../../docs/plugins.md");
const CHANGESET_SLUG: &str = "cur-issue-3498";

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Loads `.changes/<slug>.md`, or the same file under `.changes/released/*/` after a release.
fn read_changeset(slug: &str) -> Result<String, String> {
    let root = workspace_root();
    let name = format!("{slug}.md");
    let unreleased = root.join(".changes").join(&name);
    if unreleased.is_file() {
        return std::fs::read_to_string(&unreleased).map_err(|e| e.to_string());
    }
    let released_root = root.join(".changes/released");
    if released_root.is_dir()
        && let Ok(entries) = std::fs::read_dir(&released_root)
    {
        for entry in entries.flatten() {
            let path = entry.path().join(&name);
            if path.is_file() {
                return std::fs::read_to_string(&path).map_err(|e| e.to_string());
            }
        }
    }
    Err(format!(
        "changeset {slug} not found at .changes/{slug}.md or .changes/released/*/{slug}.md"
    ))
}

fn plugins_md_import_sample_section() -> Result<&'static str, String> {
    PLUGINS_MD
        .split("### Import contract sample bytes")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .ok_or_else(|| "docs/plugins.md needs ### Import contract sample bytes".into())
}

#[test]
fn plugins_md_requires_non_empty_contract_valid_and_truncated() -> Result<(), String> {
    let section = plugins_md_import_sample_section()?;
    if !section.contains("contract_valid") || !section.contains("contract_truncated") {
        return Err("import sample section must name contract_valid and contract_truncated".into());
    }
    if !section.contains("non-empty") {
        return Err("import sample section must say non-empty sample bytes".into());
    }
    if !section.contains("check_import_plugin") {
        return Err("import sample section must name check_import_plugin".into());
    }
    Ok(())
}

#[test]
fn plugins_md_valid_bytes_import_twice_same_outcome_truncated_bytes_error() -> Result<(), String> {
    let section = plugins_md_import_sample_section()?;
    if !section.contains("same outcome") {
        return Err(
            "import sample section must say valid bytes repeat with the same outcome".into(),
        );
    }
    let lower = section.to_ascii_lowercase();
    if !lower.contains("truncated") || !(lower.contains("error") || lower.contains("fail")) {
        return Err("import sample section must say truncated bytes error".into());
    }
    Ok(())
}

#[test]
fn release_notes_mention_import_sample_bytes_for_plugin_authors() -> Result<(), String> {
    let lower = read_changeset(CHANGESET_SLUG)?.to_ascii_lowercase();
    if !lower.contains("user_visible: true") {
        return Err("cur-issue-3498 changeset must be user visible".into());
    }
    if !lower.contains("contract_valid") || !lower.contains("contract_truncated") {
        return Err(
            "release notes changeset must mention contract_valid and contract_truncated".into(),
        );
    }
    if !lower.contains("check_import_plugin") {
        return Err("release notes changeset must mention check_import_plugin".into());
    }
    Ok(())
}
