//! Regression for issue #3478: `dielectric_for` and `copper_thickness` docs in tuning.

const SRC: &str = include_str!("../src/tuning.rs");

fn window_before<'a>(src: &'a str, needle: &str) -> Result<&'a str, String> {
    let idx = src
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &src[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

#[test]
fn a_newcomer_reads_dielectric_for_neighbor_needs_thickness() -> Result<(), String> {
    let window = window_before(SRC, "fn dielectric_for(")?;
    if !window.contains("thickness") || window.contains("carries a permittivity") {
        return Err(
            "dielectric_for doc should require neighbour thickness, not permittivity".into(),
        );
    }
    if window.contains("Copper thickness for a layer") {
        return Err("dielectric_for doc must not describe copper thickness".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_reads_dielectric_for_missing_er_uses_board_er() -> Result<(), String> {
    let window = window_before(SRC, "fn dielectric_for(")?;
    if !window.contains("Board.er") {
        return Err("dielectric_for doc should mention Board.er fallback".into());
    }
    if !window.contains("no permittivity") && !window.contains("no permittivity of its own") {
        return Err("dielectric_for doc should say missing row permittivity uses Board.er".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_reads_dielectric_for_board_thickness_when_no_neighbor_thickness() -> Result<(), String>
{
    let window = window_before(SRC, "fn dielectric_for(")?;
    if !window.contains("Board thickness") {
        return Err(
            "dielectric_for doc should mention board thickness when neighbours lack it".into(),
        );
    }
    if !window.contains("neither") {
        return Err(
            "dielectric_for doc should say board fallback when neither neighbour has thickness"
                .into(),
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_reads_copper_thickness_on_copper_thickness_not_dielectric_for() -> Result<(), String>
{
    let dielectric = window_before(SRC, "fn dielectric_for(")?;
    if dielectric.contains("Copper thickness for a layer") {
        return Err("copper thickness line should not sit on dielectric_for".into());
    }
    let copper = window_before(SRC, "fn copper_thickness(")?;
    if !copper.contains("Copper thickness for a layer and where it came from.") {
        return Err("copper_thickness doc should describe copper thickness sourcing".into());
    }
    Ok(())
}
