//! Pin tables and pad layouts of the built-in op amps and comparators, typed from the datasheets.
use pcbcraft_library::{
    FootprintPad, GeneratedBuiltinPart, LandPattern, LandStyle, PackageVariant, PinKind, auto_fill,
    builtin_ids, generate_builtin_part, load_builtin, parse_part_file, validate_pin_pad_map,
};

fn make(id: &str, package: &str) -> Result<GeneratedBuiltinPart, String> {
    generate_builtin_part(&load_builtin(id)?, package)
}

/// `names` lists pin 1 first, with `_` for a space inside a name.
fn assert_pinout(id: &str, package: &str, names: &str) -> Result<(), String> {
    let part = make(id, package)?;
    let got: Vec<String> = part
        .symbol
        .pins
        .iter()
        .map(|p| format!("{}={}", p.number, p.name))
        .collect();
    let want: Vec<String> = names
        .split_whitespace()
        .enumerate()
        .map(|(i, name)| format!("{}={}", i + 1, name.replace('_', " ")))
        .collect();
    assert_eq!(got, want, "{id} {package}");
    let map = auto_fill(&part.symbol, &part.footprint);
    let findings = validate_pin_pad_map(&part.symbol, &part.footprint, &map);
    assert!(findings.is_empty(), "{id} {package}: {findings:?}");
    Ok(())
}

fn pad(part: &GeneratedBuiltinPart, number: &str) -> Result<FootprintPad, String> {
    part.footprint
        .pads
        .iter()
        .find(|p| p.number == number)
        .cloned()
        .ok_or_else(|| format!("no pad {number}"))
}

fn assert_at(part: &GeneratedBuiltinPart, number: &str, x: f64, y: f64) -> Result<(), String> {
    let got = pad(part, number)?.position;
    assert!(
        (got.x - x).abs() < 0.001 && (got.y - y).abs() < 0.001,
        "{} pad {number} at {got:?}, wanted {x}, {y}",
        part.footprint.name
    );
    Ok(())
}

fn assert_size(part: &GeneratedBuiltinPart, number: &str, x: f64, y: f64) -> Result<(), String> {
    let got = pad(part, number)?.size;
    assert!(
        (got.x - x).abs() < 0.001 && (got.y - y).abs() < 0.001,
        "{} pad {number} size {got:?}, wanted {x}, {y}",
        part.footprint.name
    );
    Ok(())
}

const TOL: f64 = 0.001;

const SELF_SRC: &str = include_str!("builtin_part_opamp.rs");

/// Through-hole DIP land checks match the TI P package drawing and N package drawing cited on built-in parts; land values are derived.
fn assert_dip_land_params(land: &LandPattern) -> Result<(), String> {
    assert!((land.pitch_mm - 2.54).abs() < TOL, "DIP pitch");
    assert!((land.span_mm - 7.62).abs() < TOL, "DIP row span");
    assert!((land.pad_width_mm - 1.6).abs() < TOL, "DIP pad width");
    assert!((land.drill_mm - 0.8).abs() < TOL, "DIP drill");
    Ok(())
}

fn assert_dip_land_params_doc_comment() -> Result<String, String> {
    const FN: &str = "fn assert_dip_land_params";
    let start = SELF_SRC
        .find(FN)
        .ok_or("builtin_part_opamp.rs is missing assert_dip_land_params")?;
    let before = &SELF_SRC[..start];
    let mut lines = Vec::new();
    for line in before.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("///") else {
            break;
        };
        lines.push(rest.trim());
    }
    lines.reverse();
    if lines.is_empty() {
        return Err("assert_dip_land_params must have a doc comment".into());
    }
    Ok(lines.join(" "))
}

/// Gull-wing SOIC land from TI D0008A and D0014A at 1.27 mm pitch.
fn assert_soic_land_params(land: &LandPattern) -> Result<(), String> {
    assert!((land.pitch_mm - 1.27).abs() < TOL, "SOIC pitch");
    assert!((land.span_mm - 5.4).abs() < TOL, "SOIC row span");
    assert!((land.pad_width_mm - 0.6).abs() < TOL, "SOIC pad width");
    assert!((land.pad_length_mm - 1.55).abs() < TOL, "SOIC pad length");
    Ok(())
}

fn assert_dip8_footprint(part: &GeneratedBuiltinPart, drawing: &str) -> Result<(), String> {
    assert_at(part, "1", -3.81, -3.81)?;
    assert_at(part, "4", -3.81, 3.81)?;
    assert_at(part, "5", 3.81, 3.81)?;
    assert_at(part, "8", 3.81, -3.81)?;
    assert_size(part, "1", 1.6, 1.6)?;
    let _ = drawing;
    Ok(())
}

fn assert_soic8_footprint(part: &GeneratedBuiltinPart, drawing: &str) -> Result<(), String> {
    assert_at(part, "1", -2.7, -1.905)?;
    assert_at(part, "4", -2.7, 1.905)?;
    assert_at(part, "5", 2.7, 1.905)?;
    assert_at(part, "8", 2.7, -1.905)?;
    assert_size(part, "1", 1.55, 0.6)?;
    let _ = drawing;
    Ok(())
}

fn assert_dip14_footprint(part: &GeneratedBuiltinPart, drawing: &str) -> Result<(), String> {
    assert_at(part, "1", -3.81, -7.62)?;
    assert_at(part, "7", -3.81, 7.62)?;
    assert_at(part, "8", 3.81, 7.62)?;
    assert_at(part, "14", 3.81, -7.62)?;
    assert_size(part, "1", 1.6, 1.6)?;
    let _ = drawing;
    Ok(())
}

fn assert_soic14_footprint(part: &GeneratedBuiltinPart, drawing: &str) -> Result<(), String> {
    assert_at(part, "1", -2.7, -3.81)?;
    assert_at(part, "7", -2.7, 3.81)?;
    assert_at(part, "8", 2.7, 3.81)?;
    assert_at(part, "14", 2.7, -3.81)?;
    assert_size(part, "1", 1.55, 0.6)?;
    let _ = drawing;
    Ok(())
}

fn assert_land_matches_drawing(
    part_id: &str,
    pkg: &PackageVariant,
    part: &GeneratedBuiltinPart,
) -> Result<(), String> {
    let drawing = pkg.drawing.trim();
    if drawing.is_empty() {
        return Err(format!("{part_id} {} must cite a package drawing", pkg.id));
    }
    match pkg.land.style {
        LandStyle::Dip => assert_dip_land_params(&pkg.land)?,
        LandStyle::Dual => assert_soic_land_params(&pkg.land)?,
        other => {
            return Err(format!(
                "{part_id} {} uses unexpected land style {:?}",
                pkg.id, other
            ));
        }
    }
    match pkg.id.as_str() {
        "dip8" => assert_dip8_footprint(part, drawing),
        "soic8" => assert_soic8_footprint(part, drawing),
        "dip14" => assert_dip14_footprint(part, drawing),
        "soic14" => assert_soic14_footprint(part, drawing),
        id => Err(format!("{part_id} has unchecked package {id}")),
    }
}

const OPAMP_AND_COMPARATOR_PARTS: &[&str] = &[
    "lm741", "tl071", "lm358", "tl072", "lm324", "tl074", "lm393", "lm311",
];

// SNOSBJ1E, pin configuration, page 20.
const LM311: &str = "GND IN+ IN- V- BALANCE BALANCE/STROBE OUTPUT V+";

// SLOS080W, pin configuration, page 3.
const TL071: &str = "OFFSET_N1 IN- IN+ V- OFFSET_N2 OUT V+ NC";

// SNOSC25D, pin configuration, page 3.
const LM741: &str = "OFFSET_N1 IN- IN+ V- OFFSET_N2 OUT V+ NC";

// SLOS068AB, pin configuration, page 3.
const LM358: &str = "OUTA INA- INA+ GND INB+ INB- OUTB VCC";

// SLOS080W, pin configuration, page 5.
const TL072: &str = "OUTA INA- INA+ V- INB+ INB- OUTB V+";

// SLCS005AH, pin configuration, page 3.
const LM393: &str = "OUTA INA- INA+ GND INB+ INB- OUTB VCC";

// SLOS066AE, pin configuration, page 3.
const LM324: &str = "OUT1 IN1- IN1+ VCC IN2+ IN2- OUT2 OUT3 IN3- IN3+ GND IN4+ IN4- OUT4";

// SLOS080W, pin configuration, page 8.
const TL074: &str = "OUT1 IN1- IN1+ V+ IN2+ IN2- OUT2 OUT3 IN3- IN3+ V- IN4+ IN4- OUT4";

#[test]
fn comment_names_ti_p_and_n_package_drawings() -> Result<(), String> {
    let comment = assert_dip_land_params_doc_comment()?;
    let lower = comment.to_ascii_lowercase();
    if !lower.contains("p package drawing") || !lower.contains("n package drawing") {
        return Err("comment must name the TI P and N package drawings".into());
    }
    Ok(())
}

#[test]
fn comment_states_dip_land_values_are_derived() -> Result<(), String> {
    let comment = assert_dip_land_params_doc_comment()?;
    if !comment.to_ascii_lowercase().contains("derived") {
        return Err("comment must say DIP land values are derived".into());
    }
    Ok(())
}

#[test]
fn comment_does_not_reference_c04_018b() -> Result<(), String> {
    let comment = assert_dip_land_params_doc_comment()?;
    if comment.to_ascii_uppercase().contains("C04-018B") {
        return Err("comment must not cite Microchip C04-018B".into());
    }
    Ok(())
}

#[test]
fn lm311_pins_match_snosbj1e_on_every_package() -> Result<(), String> {
    assert_pinout("lm311", "dip8", LM311)?;
    assert_pinout("lm311", "soic8", LM311)
}

#[test]
fn tl071_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("tl071", "dip8", TL071)?;
    assert_pinout("tl071", "soic8", TL071)
}

#[test]
fn lm741_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("lm741", "dip8", LM741)
}

#[test]
fn lm358_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("lm358", "dip8", LM358)?;
    assert_pinout("lm358", "soic8", LM358)
}

#[test]
fn tl072_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("tl072", "dip8", TL072)?;
    assert_pinout("tl072", "soic8", TL072)
}

#[test]
fn lm393_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("lm393", "dip8", LM393)?;
    assert_pinout("lm393", "soic8", LM393)
}

#[test]
fn lm324_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("lm324", "dip14", LM324)?;
    assert_pinout("lm324", "soic14", LM324)
}

#[test]
fn tl074_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("tl074", "dip14", TL074)?;
    assert_pinout("tl074", "soic14", TL074)
}

#[test]
fn an_opamp_part_file_without_a_datasheet_url_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/lm358.toml").replace(
        "url = \"https://www.ti.com/lit/ds/symlink/lm358.pdf\"",
        "url = \"\"",
    );
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet url must be refused".into());
    };
    assert!(said.contains("datasheet url"), "message names url");
    Ok(())
}

#[test]
fn embedded_opamp_parts_use_the_analog_dock_category() -> Result<(), String> {
    let ids: Vec<_> = builtin_ids().to_vec();
    for part in OPAMP_AND_COMPARATOR_PARTS {
        assert!(ids.contains(part), "catalog lists {part}");
    }
    for id in OPAMP_AND_COMPARATOR_PARTS {
        let file = load_builtin(id)?;
        assert_eq!(file.part.dock_category, "ic_analog", "{id} dock category");
    }
    Ok(())
}

#[test]
fn each_op_amp_and_comparator_land_matches_its_cited_drawing() -> Result<(), String> {
    for id in OPAMP_AND_COMPARATOR_PARTS {
        let file = load_builtin(id)?;
        for pkg in &file.package {
            let part = make(id, &pkg.id)?;
            assert_land_matches_drawing(id, pkg, &part).map_err(|e| {
                format!(
                    "{id} {} ({}, basis {:?}): {e}",
                    pkg.id, pkg.drawing, pkg.land.basis
                )
            })?;
        }
    }
    Ok(())
}

/// Supply pins take power, unused pins stay unconnected and outputs are not inputs.
#[test]
fn opamp_pin_kinds_follow_their_names() -> Result<(), String> {
    for id in OPAMP_AND_COMPARATOR_PARTS {
        for package in &load_builtin(id)?.package {
            for pin in &package.pin {
                let name = pin.name.as_str();
                let ok = if ["V+", "V-", "VCC", "GND"].contains(&name) {
                    pin.kind == PinKind::PowerIn
                } else if name == "NC" {
                    pin.kind == PinKind::NoConnect
                } else if name.starts_with("OUT") {
                    matches!(pin.kind, PinKind::Output | PinKind::OpenCollector)
                } else {
                    true
                };
                assert!(ok, "{id} {} pin {name} is {:?}", package.id, pin.kind);
            }
        }
    }
    Ok(())
}
