//! Issue #2370: `CadSource` rules and plugin docs name both CAD source contract check forms.

const CAD_RS: &str = include_str!("../src/cad.rs");
const PLUGINS_MD: &str = include_str!("../../../docs/plugins.md");

const FULL: &str = "check_cad_source_contract";
const WITH_PROBE: &str = "check_cad_source_contract_with_probe";
const PROBE: &str = "CadSourceContractProbe";

fn cad_source_trait_doc() -> Result<&'static str, String> {
    let needle = "pub trait CadSource";
    let idx = CAD_RS
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &CAD_RS[..idx];
    let start = head
        .rfind("/// One online supplier")
        .ok_or("CadSource trait doc block not found")?;
    Ok(&head[start..])
}

fn assert_both_contract_forms_named(text: &str, label: &str) -> Result<(), String> {
    for name in [FULL, WITH_PROBE, PROBE] {
        if !text.contains(name) {
            return Err(format!("{label} must name {name}"));
        }
    }
    Ok(())
}

#[test]
fn cad_source_trait_rules_name_both_contract_check_forms() -> Result<(), String> {
    let doc = cad_source_trait_doc()?;
    if !doc.contains("# Rules") {
        return Err("CadSource trait doc must have a # Rules section".into());
    }
    assert_both_contract_forms_named(doc, "crates/library/src/cad.rs CadSource trait")
}

#[test]
fn plugins_md_names_both_contract_check_forms() -> Result<(), String> {
    assert_both_contract_forms_named(PLUGINS_MD, "docs/plugins.md")
}
