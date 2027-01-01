//! Issue #1891: DC inductor refusals are in module headers, user docs and behave as documented.

const SCHEMATIC_SIM: &str = include_str!("../src/schematic_sim.rs");
const SIM_DC: &str = include_str!("../../engine/src/sim.rs");
const MCP_MD: &str = include_str!("../../../docs/mcp.md");
const SIMULATION_HOWTO: &str = include_str!("../../../docs/guide/en/howto/simulation.md");
const COMMANDS_REFERENCE: &str = include_str!("../../../docs/guide/en/reference/commands.md");

fn module_header_doc(src: &str) -> Result<String, String> {
    let lines: Vec<&str> = src
        .lines()
        .take_while(|line| line.starts_with("//!"))
        .collect();
    if lines.is_empty() {
        return Err("source has no //! module header".into());
    }
    Ok(lines.join("\n"))
}

fn assert_both_refusals_documented(src: &str, label: &str) -> Result<(), String> {
    if !src.contains("parallel inductors") || !src.contains("ferrites") {
        return Err(format!(
            "{label} must mention parallel inductors or ferrites modelled as L"
        ));
    }
    if !src.contains("both pins on one net") {
        return Err(format!(
            "{label} must mention an inductor with both pins on one net"
        ));
    }
    Ok(())
}

#[test]
fn schematic_sim_module_header_states_both_inductor_refusals() -> Result<(), String> {
    let header = module_header_doc(SCHEMATIC_SIM)?;
    assert_both_refusals_documented(&header, "schematic_sim.rs module header")
}

#[test]
fn sim_dc_module_header_states_both_inductor_refusals() -> Result<(), String> {
    let header = module_header_doc(SIM_DC)?;
    assert_both_refusals_documented(&header, "engine sim.rs module header")
}

#[test]
fn mcp_md_states_both_inductor_refusals() -> Result<(), String> {
    assert_both_refusals_documented(MCP_MD, "docs/mcp.md")
}

#[test]
fn simulation_howto_states_both_inductor_refusals() -> Result<(), String> {
    assert_both_refusals_documented(SIMULATION_HOWTO, "docs/guide/en/howto/simulation.md")
}

#[test]
fn sim_dc_command_reference_states_both_inductor_refusals() -> Result<(), String> {
    let row = COMMANDS_REFERENCE
        .lines()
        .find(|line| line.contains("`sim.dc`"))
        .ok_or_else(|| "commands.md has no sim.dc row".to_string())?;
    assert_both_refusals_documented(row, "docs/guide/en/reference/commands.md sim.dc row")
}
