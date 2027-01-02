//! Issue #2977: DC and SPICE inductance limits are documented in user-facing simulation docs.

const MCP_MD: &str = include_str!("../../../docs/mcp.md");
const ADR_SIMULATION: &str = include_str!("../../../docs/adr-0001-simulation.md");

fn dc_limits_paragraph(mcp: &str) -> Result<&str, String> {
    let needle = "follow the limits of `sim.dc`";
    let start = mcp
        .find(needle)
        .ok_or_else(|| "docs/mcp.md has no sim.dc limits paragraph".to_string())?;
    let rest = &mcp[start..];
    let end = rest
        .find("\n\n")
        .ok_or_else(|| "docs/mcp.md sim.dc limits paragraph has no end".to_string())?;
    Ok(&rest[..end])
}

fn acceptance_fixture_paragraph(adr: &str) -> Result<&str, String> {
    let needle = "`sim.model`";
    let start = adr
        .find(needle)
        .ok_or_else(|| "docs/adr-0001-simulation.md has no sim.model text".to_string())?;
    let rest = &adr[start..];
    let end = rest
        .find("\n\n")
        .ok_or_else(|| "docs/adr-0001-simulation.md sim.model paragraph has no end".to_string())?;
    Ok(&rest[..end])
}

fn assert_l_dc_and_spice_export(src: &str, label: &str) -> Result<(), String> {
    if !src.contains("readable inductance") {
        return Err(format!(
            "{label} must say an L part needs no readable inductance for DC"
        ));
    }
    if !src.contains("SPICE export still needs") {
        return Err(format!(
            "{label} must say SPICE export still needs a readable value for L"
        ));
    }
    Ok(())
}

#[test]
fn mcp_md_dc_limits_say_l_needs_no_readable_inductance() -> Result<(), String> {
    let limits = dc_limits_paragraph(MCP_MD)?;
    assert_l_dc_and_spice_export(limits, "docs/mcp.md sim.dc limits paragraph")
}

#[test]
fn adr_simulation_sim_model_value_say_l_dc_and_spice_export() -> Result<(), String> {
    let paragraph = acceptance_fixture_paragraph(ADR_SIMULATION)?;
    if !paragraph.contains("`sim.value`") {
        return Err(
            "docs/adr-0001-simulation.md sim.model paragraph must mention sim.value".into(),
        );
    }
    assert_l_dc_and_spice_export(
        paragraph,
        "docs/adr-0001-simulation.md acceptance fixture section",
    )
}
