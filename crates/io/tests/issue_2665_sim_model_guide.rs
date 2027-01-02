//! Issue #2665: the simulation how-to lists every sim.model value a reader needs for DC.

const SIMULATION_HOWTO: &str = include_str!("../../../docs/guide/en/howto/simulation.md");

fn probe_section(src: &str) -> Result<&str, String> {
    let start = src
        .find("## Read a voltage with a probe")
        .ok_or("simulation.md is missing the probe section")?;
    let rest = &src[start..];
    let end = rest[1..].find("\n## ").map(|i| i + 1).unwrap_or(rest.len());
    Ok(&rest[..end])
}

#[test]
fn guide_names_r_v_i_and_l_with_meanings() -> Result<(), String> {
    let section = probe_section(SIMULATION_HOWTO)?;
    for (token, meaning) in [
        ("R", "resistor"),
        ("V", "voltage source"),
        ("I", "current source"),
        ("L", "inductor"),
    ] {
        if !section.contains(token) {
            return Err(format!(
                "probe section must name sim.model {token} ({meaning})"
            ));
        }
        if !section.to_ascii_lowercase().contains(meaning) {
            return Err(format!("probe section must say {token} is a {meaning}"));
        }
    }
    Ok(())
}

#[test]
fn guide_says_l_is_short_at_dc() -> Result<(), String> {
    let section = probe_section(SIMULATION_HOWTO)?;
    let lower = section.to_ascii_lowercase();
    if !lower.contains("short") || !lower.contains("dc") {
        return Err("probe section must say L is a short at DC".into());
    }
    Ok(())
}

#[test]
fn guide_says_c_open_at_dc_omitted_from_netlist() -> Result<(), String> {
    let section = probe_section(SIMULATION_HOWTO)?;
    let lower = section.to_ascii_lowercase();
    if !lower.contains("c is open") || !lower.contains("dc") {
        return Err("probe section must say C is open at DC".into());
    }
    if !lower.contains("omit") {
        return Err("probe section must say C is omitted from the netlist".into());
    }
    Ok(())
}

#[test]
fn guide_says_d_and_ignore_are_skipped() -> Result<(), String> {
    let section = probe_section(SIMULATION_HOWTO)?;
    let lower = section.to_ascii_lowercase();
    if !lower.contains("d or ignore") {
        return Err("probe section must name D and ignore".into());
    }
    if !lower.contains("skip") {
        return Err("probe section must say D and ignore are skipped".into());
    }
    if !lower.contains("do not appear in the netlist") {
        return Err("probe section must say skipped parts stay out of the netlist".into());
    }
    Ok(())
}
