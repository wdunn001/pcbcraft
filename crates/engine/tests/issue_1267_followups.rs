//! Regression checks from the review follow-ups in issue #1267.

#[test]
fn run_polish_doc_names_layout_place_polish_command() -> Result<(), String> {
    let src = include_str!("../src/placement/mod.rs");
    if src.contains("/// The command body of `layout.polish`") {
        return Err("run_polish must name layout.place_polish, not layout.polish".into());
    }
    if !src.contains("/// The command body of `layout.place_polish`") {
        return Err("run_polish doc is missing layout.place_polish".into());
    }
    Ok(())
}

#[test]
fn placement_harness_header_does_not_claim_every_test_is_ignored() -> Result<(), String> {
    let header = include_str!("placement/main.rs");
    if header.contains("Every test that a later slice must make pass is written here") {
        return Err("placement/main.rs should not say every later test is ignored".into());
    }
    Ok(())
}
