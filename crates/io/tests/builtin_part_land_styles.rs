//! Cited part land styles that no embedded part uses yet must still face up on the board.
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use pcbcraft_library::{generate_builtin_part, parse_part_file};
use serde_json::json;

/// Place the part on a board and check, in board coordinates (y up, as the copper files are),
/// that pin 1 is top left and the pins count counter clockwise.
fn board_ccw_for_land_text(text: &str, package_id: &str) -> Result<(), String> {
    let file = parse_part_file(text)?;
    let part = generate_builtin_part(&file, package_id)?;
    let mut session = Session::default();
    session
        .execute(
            "part.place",
            json!({
                "target": "board",
                "position": {"x": 30.0, "y": 25.0},
                "symbol": part.symbol,
                "footprint": part.footprint,
            }),
            None,
        )
        .map_err(|e| format!("{package_id}: {e}"))?;
    let footprint = session
        .project
        .board
        .footprints
        .first()
        .ok_or_else(|| format!("{package_id}: nothing on the board"))?;
    let pads = (1..=part.footprint.pads.len())
        .map(|n| footprint.pad_position(&n.to_string()))
        .collect::<Option<Vec<Point>>>()
        .ok_or_else(|| format!("{package_id}: a pad is missing"))?;
    let one = pads[0];
    if one.x >= footprint.position.x || one.y <= footprint.position.y {
        return Err(format!("{package_id}: pin 1 is not top left: {one:?}"));
    }
    let twice_area: f64 = pads
        .iter()
        .zip(pads.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    if twice_area <= 0.0 {
        return Err(format!("{package_id} land style is mirrored: {pads:?}"));
    }
    Ok(())
}

const PROVENANCE: &str = r#"
schema = 1
[datasheet]
url = "https://example.com/land-style-test.pdf"
revision = "test-1"
retrieved = "2026-01-01"
[part]
id = "land_test"
manufacturer = "Test"
mpn = "LAND"
"#;

const DUAL_PINS: &str = r#"
[[package.pin]]
number = "1"
name = "A"
kind = "passive"
[[package.pin]]
number = "2"
name = "B"
kind = "passive"
[[package.pin]]
number = "3"
name = "C"
kind = "passive"
[[package.pin]]
number = "4"
name = "D"
kind = "passive"
"#;

#[test]
fn cited_dual_land_is_not_mirrored() -> Result<(), String> {
    let text = format!(
        "{PROVENANCE}
[[package]]
id = \"soic4\"
label = \"SOIC-4\"
pin_count = 4
body_length_mm = 4.0
body_width_mm = 3.0
pinout = \"test\"
drawing = \"test\"
[package.land]
style = \"dual\"
pitch_mm = 1.27
span_mm = 4.0
pad_width_mm = 0.6
pad_length_mm = 1.5
basis = \"maker\"
{DUAL_PINS}"
    );
    board_ccw_for_land_text(&text, "soic4")
}

#[test]
fn cited_dip_land_is_not_mirrored() -> Result<(), String> {
    let text = format!(
        "{PROVENANCE}
[[package]]
id = \"dip4\"
label = \"DIP-4\"
pin_count = 4
body_length_mm = 7.62
body_width_mm = 3.0
pinout = \"test\"
drawing = \"test\"
[package.land]
style = \"dip\"
pitch_mm = 2.54
span_mm = 7.62
pad_width_mm = 1.6
drill_mm = 0.8
basis = \"maker\"
{DUAL_PINS}"
    );
    board_ccw_for_land_text(&text, "dip4")
}

const SOT223_PINS: &str = r#"
[[package.pin]]
number = "1"
name = "G"
kind = "passive"
[[package.pin]]
number = "2"
name = "D"
kind = "passive"
[[package.pin]]
number = "3"
name = "S"
kind = "passive"
[[package.pin]]
number = "4"
name = "TAB"
kind = "passive"
"#;

#[test]
fn cited_sot223_land_is_not_mirrored() -> Result<(), String> {
    let text = format!(
        "{PROVENANCE}
[[package]]
id = \"sot223\"
label = \"SOT-223\"
pin_count = 4
body_length_mm = 6.5
body_width_mm = 3.5
pinout = \"test\"
drawing = \"test\"
[package.land]
style = \"sot223\"
pitch_mm = 2.3
span_mm = 3.4
pad_width_mm = 1.0
pad_length_mm = 2.5
tab_width_mm = 3.0
tab_length_mm = 1.5
basis = \"maker\"
{SOT223_PINS}"
    );
    board_ccw_for_land_text(&text, "sot223")
}

const SOT25_PINS: &str = r#"
[[package.pin]]
number = "1"
name = "1"
kind = "passive"
[[package.pin]]
number = "2"
name = "2"
kind = "passive"
[[package.pin]]
number = "3"
name = "3"
kind = "passive"
[[package.pin]]
number = "4"
name = "4"
kind = "passive"
[[package.pin]]
number = "5"
name = "5"
kind = "passive"
"#;

#[test]
fn cited_sot25_land_is_not_mirrored() -> Result<(), String> {
    let text = format!(
        "{PROVENANCE}
[[package]]
id = \"sot25\"
label = \"SOT-25\"
pin_count = 5
body_length_mm = 2.9
body_width_mm = 1.6
pinout = \"test\"
drawing = \"test\"
[package.land]
style = \"sot25\"
pitch_mm = 0.95
span_mm = 2.2
pad_width_mm = 0.5
pad_length_mm = 1.0
basis = \"maker\"
{SOT25_PINS}"
    );
    board_ccw_for_land_text(&text, "sot25")
}
