//! Licence acceptance for the default shared part library (issue #2648). Fixtures mirror
//! wdunn001/pcbcraft-parts on main; no network.
use std::path::PathBuf;

const SECTION_HEADING: &str = "## Shared part libraries";
const FIXTURES: &str = "tests/fixtures/pcbcraft_parts";
const DEFAULT_REPO: &str = "https://github.com/wdunn001/pcbcraft-parts";
const LICENCE_BLOB: &str = "https://github.com/wdunn001/pcbcraft-parts/blob/main/LICENSE";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join(name)
}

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
fn pcbcraft_parts_has_a_licence_file() -> Result<(), String> {
    let path = fixture("LICENSE");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("fixture LICENSE is missing or unreadable: {e}"))?;
    assert!(
        text.contains("MIT License"),
        "fixture LICENSE should be the MIT Licence"
    );
    assert!(
        text.contains("Permission is hereby granted"),
        "fixture LICENSE should include the MIT permission grant"
    );
    Ok(())
}

#[test]
fn pcbcraft_parts_explains_contribution_terms() -> Result<(), String> {
    let path = fixture("README.md");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("fixture README is missing or unreadable: {e}"))?;
    let lower = text.to_lowercase();
    assert!(
        text.contains("## Contributing"),
        "fixture README should have a Contributing section"
    );
    assert!(
        lower.contains("pull request") && lower.contains("mit licence"),
        "fixture README should say contributions use the MIT Licence via pull request"
    );
    assert!(
        text.contains("(LICENSE)"),
        "fixture README should point at the licence file"
    );
    Ok(())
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
