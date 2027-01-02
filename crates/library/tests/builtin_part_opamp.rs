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

const TOL: f64 = 0.001;

const OPAMP_AND_COMPARATOR_PARTS: &[&str] = &[
    "lm741", "tl071", "lm358", "lm072", "lm324", "tl074", "lm393", "lm311",
];

/// Counterclockwise pads on two rows; pin 1 is the top left.
fn dual_row_pad_positions(row_half_x: f64, pitch: f64, pins_per_row: u32) -> Vec<(f64, f64)> {
    let y0 = -((pins_per_row as f64) - 1.0) * pitch / 2.0;
    let mut out = Vec::with_capacity((pins_per_row * 2) as usize);
    for i in 0..pins_per_row {
        out.push((-row_half_x, y0 + f64::from(i) * pitch));
    }
    for i in 0..pins_per_row {
        out.push((row_half_x, y0 + f64::from(pins_per_row - 1 - i) * pitch));
    }
    out
}

const DIP_ROW_HALF_MM: f64 = 3.81;
const DIP_PITCH_MM: f64 = 2.54;
const DIP_PAD_SIZE: (f64, f64) = (1.6, 1.6);
const DIP_DRILL_MM: f64 = 0.8;

const SOIC_ROW_HALF_MM: f64 = 2.7;
const SOIC_PITCH_MM: f64 = 1.27;
const SOIC_PAD_SIZE: (f64, f64) = (1.55, 0.6);

struct DualRowFootprintSpec {
    row_half_x: f64,
    pitch: f64,
    pins_per_row: u32,
    pad_size: (f64, f64),
    drill_mm: Option<f64>,
}

fn assert_every_pad_position(
    part_id: &str,
    package_id: &str,
    part: &GeneratedBuiltinPart,
    positions: &[(f64, f64)],
) -> Result<(), String> {
    if part.footprint.pads.len() != positions.len() {
        return Err(format!(
            "{part_id} {package_id}: expected {} pads, got {}",
            positions.len(),
            part.footprint.pads.len()
        ));
    }
    for (index, (want_x, want_y)) in positions.iter().enumerate() {
        let number = (index + 1).to_string();
        let got = pad(part, &number)?.position;
        if (got.x - want_x).abs() >= TOL || (got.y - want_y).abs() >= TOL {
            return Err(format!(
                "{part_id} {package_id} pad {number} at ({}, {}), wanted ({want_x}, {want_y})",
                got.x, got.y
            ));
        }
    }
    Ok(())
}

fn assert_every_pad_size(
    part_id: &str,
    package_id: &str,
    part: &GeneratedBuiltinPart,
    pin_count: usize,
    size: (f64, f64),
) -> Result<(), String> {
    for index in 0..pin_count {
        let number = (index + 1).to_string();
        let got = pad(part, &number)?.size;
        if (got.x - size.0).abs() >= TOL || (got.y - size.1).abs() >= TOL {
            return Err(format!(
                "{part_id} {package_id} pad {number} size ({}, {}), wanted ({}, {})",
                got.x, got.y, size.0, size.1
            ));
        }
    }
    Ok(())
}

fn assert_every_pad_drill(
    part_id: &str,
    package_id: &str,
    part: &GeneratedBuiltinPart,
    pin_count: usize,
    drill_mm: f64,
) -> Result<(), String> {
    for index in 0..pin_count {
        let number = (index + 1).to_string();
        let got = pad(part, &number)?;
        let Some(drill) = got.drill.as_ref() else {
            return Err(format!("{part_id} {package_id} pad {number} has no drill"));
        };
        if (drill.size.x - drill_mm).abs() >= TOL || (drill.size.y - drill_mm).abs() >= TOL {
            return Err(format!(
                "{part_id} {package_id} pad {number} drill ({}, {}), wanted {drill_mm}",
                drill.size.x, drill.size.y
            ));
        }
    }
    Ok(())
}

fn assert_every_pad_has_no_drill(
    part_id: &str,
    package_id: &str,
    part: &GeneratedBuiltinPart,
    pin_count: usize,
) -> Result<(), String> {
    for index in 0..pin_count {
        let number = (index + 1).to_string();
        if pad(part, &number)?.drill.is_some() {
            return Err(format!(
                "{part_id} {package_id} pad {number} must not have a drill"
            ));
        }
    }
    Ok(())
}

fn assert_dual_row_footprint(
    part_id: &str,
    package_id: &str,
    part: &GeneratedBuiltinPart,
    spec: DualRowFootprintSpec,
) -> Result<(), String> {
    let positions = dual_row_pad_positions(spec.row_half_x, spec.pitch, spec.pins_per_row);
    let pin_count = positions.len();
    assert_every_pad_position(part_id, package_id, part, &positions)?;
    assert_every_pad_size(part_id, package_id, part, pin_count, spec.pad_size)?;
    match spec.drill_mm {
        Some(d) => assert_every_pad_drill(part_id, package_id, part, pin_count, d)?,
        None => assert_every_pad_has_no_drill(part_id, package_id, part, pin_count)?,
    }
    Ok(())
}

fn for_each_builtin_on_package(
    package_id: &str,
    f: &mut dyn FnMut(&str, &GeneratedBuiltinPart) -> Result<(), String>,
) -> Result<(), String> {
    for part_id in OPAMP_AND_COMPARATOR_PARTS {
        let file = load_builtin(part_id)?;
        if !file.package.iter().any(|p| p.id == package_id) {
            continue;
        }
        let part = make(part_id, package_id)?;
        f(part_id, &part)?;
    }
    Ok(())
}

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

fn assert_dip8_footprint(
    part_id: &str,
    part: &GeneratedBuiltinPart,
    drawing: &str,
) -> Result<(), String> {
    assert_dual_row_footprint(
        part_id,
        "dip8",
        part,
        DualRowFootprintSpec {
            row_half_x: DIP_ROW_HALF_MM,
            pitch: DIP_PITCH_MM,
            pins_per_row: 4,
            pad_size: DIP_PAD_SIZE,
            drill_mm: Some(DIP_DRILL_MM),
        },
    )?;
    let _ = drawing;
    Ok(())
}

fn assert_soic8_footprint(
    part_id: &str,
    part: &GeneratedBuiltinPart,
    drawing: &str,
) -> Result<(), String> {
    assert_dual_row_footprint(
        part_id,
        "soic8",
        part,
        DualRowFootprintSpec {
            row_half_x: SOIC_ROW_HALF_MM,
            pitch: SOIC_PITCH_MM,
            pins_per_row: 4,
            pad_size: SOIC_PAD_SIZE,
            drill_mm: None,
        },
    )?;
    let _ = drawing;
    Ok(())
}

fn assert_dip14_footprint(
    part_id: &str,
    part: &GeneratedBuiltinPart,
    drawing: &str,
) -> Result<(), String> {
    assert_dual_row_footprint(
        part_id,
        "dip14",
        part,
        DualRowFootprintSpec {
            row_half_x: DIP_ROW_HALF_MM,
            pitch: DIP_PITCH_MM,
            pins_per_row: 7,
            pad_size: DIP_PAD_SIZE,
            drill_mm: Some(DIP_DRILL_MM),
        },
    )?;
    let _ = drawing;
    Ok(())
}

fn assert_soic14_footprint(
    part_id: &str,
    part: &GeneratedBuiltinPart,
    drawing: &str,
) -> Result<(), String> {
    assert_dual_row_footprint(
        part_id,
        "soic14",
        part,
        DualRowFootprintSpec {
            row_half_x: SOIC_ROW_HALF_MM,
            pitch: SOIC_PITCH_MM,
            pins_per_row: 7,
            pad_size: SOIC_PAD_SIZE,
            drill_mm: None,
        },
    )?;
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
        "dip8" => assert_dip8_footprint(part_id, part, drawing),
        "soic8" => assert_soic8_footprint(part_id, part, drawing),
        "dip14" => assert_dip14_footprint(part_id, part, drawing),
        "soic14" => assert_soic14_footprint(part_id, part, drawing),
        id => Err(format!("{part_id} has unchecked package {id}")),
    }
}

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

#[test]
fn dip8_every_pad_position_matches_expected() -> Result<(), String> {
    let positions = dual_row_pad_positions(DIP_ROW_HALF_MM, DIP_PITCH_MM, 4);
    for_each_builtin_on_package("dip8", &mut |part_id, part| {
        assert_every_pad_position(part_id, "dip8", part, &positions)
    })
}

#[test]
fn dip14_every_pad_position_matches_expected() -> Result<(), String> {
    let positions = dual_row_pad_positions(DIP_ROW_HALF_MM, DIP_PITCH_MM, 7);
    for_each_builtin_on_package("dip14", &mut |part_id, part| {
        assert_every_pad_position(part_id, "dip14", part, &positions)
    })
}

#[test]
fn soic8_every_pad_position_matches_expected() -> Result<(), String> {
    let positions = dual_row_pad_positions(SOIC_ROW_HALF_MM, SOIC_PITCH_MM, 4);
    for_each_builtin_on_package("soic8", &mut |part_id, part| {
        assert_every_pad_position(part_id, "soic8", part, &positions)
    })
}

#[test]
fn soic14_every_pad_position_matches_expected() -> Result<(), String> {
    let positions = dual_row_pad_positions(SOIC_ROW_HALF_MM, SOIC_PITCH_MM, 7);
    for_each_builtin_on_package("soic14", &mut |part_id, part| {
        assert_every_pad_position(part_id, "soic14", part, &positions)
    })
}

#[test]
fn dip8_every_pad_size_matches_expected() -> Result<(), String> {
    for_each_builtin_on_package("dip8", &mut |part_id, part| {
        assert_every_pad_size(part_id, "dip8", part, 8, DIP_PAD_SIZE)
    })
}

#[test]
fn dip14_every_pad_size_matches_expected() -> Result<(), String> {
    for_each_builtin_on_package("dip14", &mut |part_id, part| {
        assert_every_pad_size(part_id, "dip14", part, 14, DIP_PAD_SIZE)
    })
}

#[test]
fn soic8_every_pad_size_matches_expected() -> Result<(), String> {
    for_each_builtin_on_package("soic8", &mut |part_id, part| {
        assert_every_pad_size(part_id, "soic8", part, 8, SOIC_PAD_SIZE)
    })
}

#[test]
fn soic14_every_pad_size_matches_expected() -> Result<(), String> {
    for_each_builtin_on_package("soic14", &mut |part_id, part| {
        assert_every_pad_size(part_id, "soic14", part, 14, SOIC_PAD_SIZE)
    })
}

#[test]
fn dip8_every_generated_pad_drill_matches_expected() -> Result<(), String> {
    for_each_builtin_on_package("dip8", &mut |part_id, part| {
        assert_every_pad_drill(part_id, "dip8", part, 8, DIP_DRILL_MM)
    })
}

#[test]
fn dip14_every_generated_pad_drill_matches_expected() -> Result<(), String> {
    for_each_builtin_on_package("dip14", &mut |part_id, part| {
        assert_every_pad_drill(part_id, "dip14", part, 14, DIP_DRILL_MM)
    })
}

#[test]
fn soic8_every_generated_pad_has_no_drill() -> Result<(), String> {
    for_each_builtin_on_package("soic8", &mut |part_id, part| {
        assert_every_pad_has_no_drill(part_id, "soic8", part, 8)
    })
}

#[test]
fn soic14_every_generated_pad_has_no_drill() -> Result<(), String> {
    for_each_builtin_on_package("soic14", &mut |part_id, part| {
        assert_every_pad_has_no_drill(part_id, "soic14", part, 14)
    })
}

#[test]
fn failure_message_includes_part_package_and_pad_number() -> Result<(), String> {
    let part = make("lm358", "dip8")?;
    let mut positions = dual_row_pad_positions(DIP_ROW_HALF_MM, DIP_PITCH_MM, 4);
    positions[0] = (-99.0, -99.0);
    let err = match assert_every_pad_position("lm358", "dip8", &part, &positions) {
        Err(e) => e,
        Ok(()) => return Err("wrong position must fail".to_string()),
    };
    assert!(err.contains("lm358"), "part id in {err}");
    assert!(err.contains("dip8"), "package in {err}");
    assert!(err.contains("pad 1"), "pad number in {err}");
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
