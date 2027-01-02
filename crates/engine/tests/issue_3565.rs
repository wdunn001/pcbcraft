//! Issue #3565: repeat PartModel import leaves the library alone but still records an undo step.

use pcbcraft_engine::{Error, Session};
use serde_json::json;

const SRC: &str = include_str!("../src/library_binary.rs");
const PART_MODEL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");

fn module_rules_section() -> Result<&'static str, String> {
    let start = SRC
        .find("# Rules")
        .ok_or("library_binary.rs module header is missing # Rules")?;
    let end = SRC
        .find("# Dependencies")
        .ok_or("library_binary.rs module header is missing # Dependencies")?;
    if end <= start {
        return Err("# Dependencies must follow # Rules in the module header".into());
    }
    Ok(&SRC[start..end])
}

fn add_part_model_rules_section() -> Result<&'static str, String> {
    let anchor = "/// Add the symbols and footprints of a PartModel file.";
    let base = SRC
        .find(anchor)
        .ok_or("library_binary.rs is missing the add_part_model doc comment")?;
    let rules = SRC[base..]
        .find("# Rules")
        .ok_or("add_part_model doc block is missing # Rules")?
        + base;
    let end = SRC[rules..]
        .find("# Dependencies")
        .ok_or("add_part_model doc block is missing # Dependencies")?
        + rules;
    if end <= rules {
        return Err("# Dependencies must follow # Rules on add_part_model".into());
    }
    Ok(&SRC[rules..end])
}

fn rules_do_not_imply_full_noop(rules: &str, label: &str) -> Result<(), String> {
    if rules.contains("no-op") {
        return Err(format!("{label} must not call a repeat import a no-op"));
    }
    if rules.contains("changes nothing") {
        return Err(format!(
            "{label} must not say a repeat import changes nothing without naming undo and revision"
        ));
    }
    Ok(())
}

#[test]
fn module_rule_repeat_import_leaves_library_unchanged() -> Result<(), String> {
    let rules = module_rules_section()?;
    if !rules.contains("add or change no library entry when identical content is imported again") {
        return Err(
            "module rules must say a repeat import adds or changes no library entry for identical content"
                .into(),
        );
    }
    Ok(())
}

#[test]
fn add_part_model_rule_repeat_import_leaves_library_unchanged() -> Result<(), String> {
    let rules = add_part_model_rules_section()?;
    if !rules.contains("adds no library row and changes no stored definition") {
        return Err(
            "add_part_model rules must say a repeat import adds no row and changes no definition"
                .into(),
        );
    }
    Ok(())
}

#[test]
fn rules_do_not_claim_undo_or_revision_unchanged_on_repeat_import() -> Result<(), String> {
    let module = module_rules_section()?;
    let function = add_part_model_rules_section()?;
    rules_do_not_imply_full_noop(module, "module rules")?;
    rules_do_not_imply_full_noop(function, "add_part_model rules")?;
    if !module.contains("Revision and undo still advance") {
        return Err(
            "module rules must say revision and undo still advance on a repeat import".into(),
        );
    }
    if !function.contains("revision and undo still advance") {
        return Err(
            "add_part_model rules must say revision and undo still advance on a repeat import"
                .into(),
        );
    }
    Ok(())
}

#[test]
fn repeat_part_model_import_still_records_undo_step() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute(
        "library.import_part_model",
        json!({"text": PART_MODEL}),
        None,
    )?;
    let library = s.inspect()["project"]["library"].clone();
    let undo_before = s.inspect()["history"]["undo"].as_u64().unwrap_or(0);
    let revision_before = s.inspect()["revision"].as_u64().unwrap_or(0);
    s.execute(
        "library.import_part_model",
        json!({"text": PART_MODEL}),
        None,
    )?;
    assert_eq!(
        s.inspect()["project"]["library"],
        library,
        "the project library is unchanged after a repeat import"
    );
    assert_eq!(
        s.inspect()["history"]["undo"].as_u64().unwrap_or(0),
        undo_before + 1,
        "a repeat import still adds one undo step"
    );
    assert!(
        s.inspect()["revision"].as_u64().unwrap_or(0) > revision_before,
        "a repeat import still bumps the revision"
    );
    Ok(())
}
