//! Regression checks for issue #2054: fiber laser module rules document
//! the unsourced stencil-cut kerf read.

const SRC: &str = include_str!("../src/fiber_laser.rs");

fn module_rules_section() -> Result<&'static str, String> {
    let start = SRC
        .find("# Rules")
        .ok_or("fiber_laser.rs module header is missing # Rules")?;
    let end = SRC
        .find("# Dependencies")
        .ok_or("fiber_laser.rs module header is missing # Dependencies")?;
    if end <= start {
        return Err("# Dependencies must follow # Rules in the module header".into());
    }
    Ok(&SRC[start..end])
}

#[test]
fn fiber_laser_module_rules_document_unsourced_stencil_cut_kerf() -> Result<(), String> {
    let rules = module_rules_section()?;
    if !rules.contains("names its `source`") {
        return Err("module rules must say settings come from rows that name source".into());
    }
    if !rules.contains("`stencil-cut`") {
        return Err("module rules must name the stencil-cut row for kerf".into());
    }
    if !rules.contains("no `source`") {
        return Err(
            "module rules must state stencil kerf is read when stencil-cut has no source".into(),
        );
    }
    if !rules.contains("Stencil kerf for opening geometry") {
        return Err("module rules must tie the exception to opening geometry kerf".into());
    }
    Ok(())
}
