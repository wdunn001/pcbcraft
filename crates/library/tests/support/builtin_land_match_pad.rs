//! Pad position and size checks shared by built-in land integration tests.
use pcbcraft_library::GeneratedBuiltinPart;

pub const TOL: f64 = 0.001;

pub fn assert_at(part: &GeneratedBuiltinPart, number: &str, x: f64, y: f64) -> Result<(), String> {
    let pad = part
        .footprint
        .pads
        .iter()
        .find(|p| p.number == number)
        .ok_or_else(|| format!("no pad {number}"))?;
    let got = pad.position;
    if (got.x - x).abs() >= TOL || (got.y - y).abs() >= TOL {
        return Err(format!(
            "{} pad {number} at ({}, {}), wanted ({x}, {y})",
            part.footprint.name, got.x, got.y
        ));
    }
    Ok(())
}

pub fn assert_size(
    part: &GeneratedBuiltinPart,
    number: &str,
    x: f64,
    y: f64,
) -> Result<(), String> {
    let pad = part
        .footprint
        .pads
        .iter()
        .find(|p| p.number == number)
        .ok_or_else(|| format!("no pad {number}"))?;
    let got = pad.size;
    if (got.x - x).abs() >= TOL || (got.y - y).abs() >= TOL {
        return Err(format!(
            "{} pad {number} size ({}, {}), wanted ({x}, {y})",
            part.footprint.name, got.x, got.y
        ));
    }
    Ok(())
}
