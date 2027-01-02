//! Docs acceptance for the default shared part library licence (issue #2648).
use std::path::PathBuf;

const SECTION_HEADING: &str = "## Shared part libraries";
const DEFAULT_REPO: &str = "https://github.com/wdunn001/pcbcraft-parts";
const LICENCE_BLOB: &str = "https://github.com/wdunn001/pcbcraft-parts/blob/main/LICENSE";

fn shared_part_libraries_section(text: &str) -> Result<&str, String> {
    let after = text
        .split(SECTION_HEADING)
        .nth(1)
        .ok_or_else(|| "shared part libraries section missing from library-tab.md".to_string())?;
    match after.find("\n## ") {
        Some(pos) => Ok(after[..pos].trim_end()),
        None => Ok(after.trim_end()),
    }
}

#[test]
fn library_tab_doc_names_or_links_the_licence() -> Result<(), String> {
    let docs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/library-tab.md");
    let text = std::fs::read_to_string(&docs)
        .map_err(|e| format!("docs/library-tab.md is missing: {e}"))?;
    let section = shared_part_libraries_section(&text)?;
    assert!(
        section.contains(DEFAULT_REPO),
        "library-tab.md should name the default shared library repository"
    );
    let lower = section.to_lowercase();
    assert!(
        lower.contains("mit licence") || section.contains(LICENCE_BLOB),
        "shared part libraries section should name the MIT Licence or link to LICENSE on GitHub"
    );
    Ok(())
}
