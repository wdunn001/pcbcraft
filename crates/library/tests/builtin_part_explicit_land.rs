//! Explicit `land_pad` rows must name each package pin.
use pcbcraft_library::parse_part_file;

const PROVENANCE: &str = r#"
schema = 1
[datasheet]
url = "https://example.com/explicit-land-test.pdf"
revision = "test-1"
retrieved = "2026-01-01"
[part]
id = "explicit_land_test"
manufacturer = "Test"
mpn = "EXPL"
"#;

const TWO_PINS: &str = r#"
[[package.pin]]
number = "1"
name = "A"
kind = "passive"
[[package.pin]]
number = "2"
name = "B"
kind = "passive"
"#;

const TWO_LAND_PADS: &str = r#"
[[package.land_pad]]
number = "1"
x_mm = -1.0
y_mm = 0.0
width_mm = 0.5
length_mm = 1.0
[[package.land_pad]]
number = "2"
x_mm = 1.0
y_mm = 0.0
width_mm = 0.5
length_mm = 1.0
"#;

fn minimal_explicit_part(pins: &str, land_pads: &str) -> String {
    format!(
        "{PROVENANCE}
[[package]]
id = \"pkg2\"
label = \"PKG-2\"
pin_count = 2
body_length_mm = 3.0
body_width_mm = 2.0
pinout = \"test figure\"
drawing = \"test drawing\"
[package.land]
style = \"explicit\"
pitch_mm = 1.27
span_mm = 2.0
pad_width_mm = 0.5
pad_length_mm = 1.0
basis = \"maker\"
{land_pads}
{pins}"
    )
}

#[test]
fn an_explicit_land_file_accepts_matching_pad_numbers() -> Result<(), String> {
    let text = minimal_explicit_part(TWO_PINS, TWO_LAND_PADS);
    parse_part_file(&text)?;
    Ok(())
}

#[test]
fn an_explicit_land_pad_with_the_wrong_number_is_refused() -> Result<(), String> {
    let land_pads = TWO_LAND_PADS.replace("number = \"2\"", "number = \"9\"");
    let text = minimal_explicit_part(TWO_PINS, &land_pads);
    let Err(said) = parse_part_file(&text) else {
        return Err("wrong explicit pad number must be refused".into());
    };
    assert!(
        said.contains("pin 2 has no explicit land pad"),
        "message names the missing pin: {said}"
    );
    Ok(())
}
