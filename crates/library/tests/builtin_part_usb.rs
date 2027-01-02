//! Pin and pad checks for built-in USB connectors and serial bridge parts.

const SELF_SRC: &str = include_str!("builtin_part_usb.rs");

use pcbcraft_geom::Point;
use pcbcraft_library::{
    FindingSeverity, FootprintPad, GeneratedBuiltinPart, auto_fill, builtin_ids, catalog_listings,
    check_footprint, generate_builtin_part, load_builtin, parse_part_file, validate_pin_pad_map,
};

fn make(id: &str, package: &str) -> Result<GeneratedBuiltinPart, String> {
    generate_builtin_part(&load_builtin(id)?, package)
}

fn pad_named<'a>(part: &'a GeneratedBuiltinPart, number: &str) -> Result<&'a FootprintPad, String> {
    part.footprint
        .pads
        .iter()
        .find(|p| p.number == number)
        .ok_or_else(|| format!("pad {number} is missing"))
}

/// `names` lists pin 1 first. Use `_` inside a token for a space.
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
    assert!(
        findings.is_empty(),
        "{id} {package} pin pad map: {findings:?}"
    );
    Ok(())
}

fn assert_pin_pad_map(id: &str, package: &str) -> Result<(), String> {
    let part = make(id, package)?;
    let map = auto_fill(&part.symbol, &part.footprint);
    let findings = validate_pin_pad_map(&part.symbol, &part.footprint, &map);
    assert!(
        findings.is_empty(),
        "{id} {package} pin pad map: {findings:?}"
    );
    Ok(())
}

#[test]
fn the_catalog_lists_usb_connectors_and_serial_bridges() -> Result<(), String> {
    let list = catalog_listings()?;
    for (id, cat) in [
        ("usb4105-gf-a", "connector"),
        ("cp2102n", "ic_logic"),
        ("ft232rl", "ic_logic"),
        ("ch340g", "ic_logic"),
    ] {
        let row = list
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| format!("catalog missing {id}"))?;
        assert_eq!(row.dock_category, cat, "{id} category");
    }
    Ok(())
}

/// The library dock reads the catalog on every frame, so a read must not parse the files again.
#[test]
fn reading_the_catalog_again_returns_the_rows_already_parsed() -> Result<(), String> {
    let (first, second) = (catalog_listings()?, catalog_listings()?);
    assert_eq!(first.len(), builtin_ids().len(), "one row per part");
    assert!(
        std::ptr::eq(first, second),
        "the second read parsed the part files again"
    );
    Ok(())
}

#[test]
fn usb_type_c_receptacle_pins_match_its_footprint_pads() -> Result<(), String> {
    assert_pin_pad_map("usb4105-gf-a", "smt_top")
}

/// USB4105 revision B4, sheet 1, recommended PCB layout seen from the component side:
/// solder tails at the top, board edge at the bottom, contacts listed left to right.
#[test]
fn usb_type_c_contacts_follow_the_maker_layout_from_a1_on_the_left() -> Result<(), String> {
    let part = make("usb4105-gf-a", "smt_top")?;
    let front = pad_named(&part, "14")?.position;
    for (number, name, x) in [
        ("1", "GND", -3.2),
        ("2", "VBUS", -2.4),
        ("3", "SBU2", -1.75),
        ("4", "CC1", -1.25),
        ("5", "D-", -0.75),
        ("6", "D+", -0.25),
        ("7", "D-", 0.25),
        ("8", "D+", 0.75),
        ("9", "SBU1", 1.25),
        ("10", "CC2", 1.75),
        ("11", "VBUS", 2.4),
        ("12", "GND", 3.2),
    ] {
        let pin = part
            .symbol
            .pins
            .iter()
            .find(|p| p.number == number)
            .ok_or_else(|| format!("pin {number} is missing"))?;
        assert_eq!(pin.name, name, "signal on contact {number}");
        let at = pad_named(&part, number)?.position;
        assert!(
            (at.x - x).abs() < 0.001,
            "contact {number} ({name}) sits at x {}, the drawing has {x}",
            at.x
        );
        // Contact edge 4.18 behind the front stakes, plus half of the 1.15 pad.
        assert!(
            (front.y - at.y - 4.755).abs() < 0.001,
            "contact {number} ({name}) is not on the tail side of the front stakes"
        );
        let pad = pad_named(&part, number)?;
        let (want_w, want_h) = if number == "1" || number == "2" || number == "11" || number == "12"
        {
            (0.60, 1.15)
        } else {
            (0.30, 1.15)
        };
        if (pad.size.x - want_w).abs() > 0.001 || (pad.size.y - want_h).abs() > 0.001 {
            return Err(format!(
                "contact {number} copper size {:?}, drawing has {want_w} by {want_h}",
                pad.size
            ));
        }
    }
    Ok(())
}

/// Shortest distance from `point` to the copper rectangle of an unrotated pad.
fn distance_to_pad(point: Point, pad: &FootprintPad) -> f64 {
    let dx = ((point.x - pad.position.x).abs() - pad.size.x / 2.0).max(0.0);
    let dy = ((point.y - pad.position.y).abs() - pad.size.y / 2.0).max(0.0);
    dx.hypot(dy)
}

#[test]
fn no_unplated_hole_cuts_into_a_pad() -> Result<(), String> {
    for id in builtin_ids() {
        let file = load_builtin(id)?;
        for pkg in &file.package {
            let part = generate_builtin_part(&file, &pkg.id)?;
            let (holes, copper): (Vec<_>, Vec<_>) = part
                .footprint
                .pads
                .iter()
                .partition(|p| p.pad_type == "unplated");
            for hole in holes {
                let drill = hole
                    .drill
                    .as_ref()
                    .ok_or_else(|| format!("{id} {} has a hole with no drill", pkg.id))?;
                let radius = drill.size.x.max(drill.size.y) / 2.0;
                for pad in &copper {
                    assert!(
                        distance_to_pad(hole.position, pad) > radius,
                        "{id} {}: the hole at {:?} cuts into pad {}",
                        pkg.id,
                        hole.position,
                        pad.number
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn usb_type_c_shell_stakes_keep_the_cited_oval_size_and_slot_drill() -> Result<(), String> {
    let part = make("usb4105-gf-a", "smt_top")?;
    let stake = pad_named(&part, "13")?;
    if stake.size != Point::new(1.0, 2.1) {
        return Err(format!("stake 13 copper size {:?}", stake.size));
    }
    if stake.shape != "oval" {
        return Err("stake 13 must be oval".into());
    }
    let drill = stake.drill.as_ref().ok_or("stake 13 needs a drill")?;
    if drill.size != Point::new(0.6, 1.7) {
        return Err(format!("stake 13 drill {:?}", drill.size));
    }
    Ok(())
}

#[test]
fn usb_type_c_has_two_locating_holes_from_the_maker_drawing() -> Result<(), String> {
    let part = make("usb4105-gf-a", "smt_top")?;
    let holes: Vec<_> = part
        .footprint
        .pads
        .iter()
        .filter(|p| p.pad_type == "unplated" && p.number.is_empty())
        .collect();
    if holes.len() != 2 {
        return Err(format!("expected two locating holes, got {}", holes.len()));
    }
    // The drawing puts the pegs 5.78 apart and 3.68 behind the front stakes.
    let front = pad_named(&part, "14")?.position;
    for hole in holes {
        let drill = hole.drill.as_ref().ok_or("a locating hole needs a drill")?;
        if drill.size != Point::new(0.65, 0.65) {
            return Err(format!("locating hole drill {:?}", drill.size));
        }
        if hole.size != Point::default() {
            return Err(format!("a locating hole has no land, got {:?}", hole.size));
        }
        let at = hole.position;
        if (at.x.abs() - 2.89).abs() > 0.001 || (front.y - at.y - 3.68).abs() > 0.001 {
            return Err(format!("locating hole position {at:?}"));
        }
    }
    Ok(())
}

// CP2102N Table 5.2, page 29.
const CP2102N_GQFN24: &str = "RI/CLK GND D+ D- VIO VDD VREGIN VBUS ~RST NC GPIO.3/WAKEUP \
    GPIO.2/RS485 GPIO.1/RXT GPIO.0/TXT SUSPENDb NC SUSPEND CTS RTS RXD TXD DSR DTR DCD GND";

#[test]
fn cp2102n_pins_match_table_5_2_on_page_29() -> Result<(), String> {
    assert_pinout("cp2102n", "gqfn24", CP2102N_GQFN24)
}

#[test]
fn cp2102n_qfn24_land_pads_do_not_overlap() -> Result<(), String> {
    let part = make("cp2102n", "gqfn24")?;
    let overlap = check_footprint(&part.footprint)
        .into_iter()
        .any(|f| f.code == "lib_pad_overlap" && f.severity == FindingSeverity::Error);
    assert!(!overlap, "cp2102n gqfn24 pads must not share copper");
    Ok(())
}

/// Figure 7.2 recommended PCB land pattern, page 39 (maker dimensions in the part file).
#[test]
fn cp2102n_gqfn24_land_matches_figure_7_2_on_page_39() -> Result<(), String> {
    let part = make("cp2102n", "gqfn24")?;
    const TOL: f64 = 0.001;
    let off = 3.90 / 2.0;
    let along0 = slot(0, 6, 0.5);
    let pad1 = pad_named(&part, "1")?;
    if (pad1.position.x - (-off)).abs() > TOL || (pad1.position.y - along0).abs() > TOL {
        return Err(format!(
            "pad 1 at {:?}, expected ({}, {})",
            pad1.position, -off, along0
        ));
    }
    if (pad1.size.x - 0.85).abs() > TOL || (pad1.size.y - 0.30).abs() > TOL {
        return Err(format!("pad 1 size {:?}, expected 0.85 by 0.30", pad1.size));
    }
    let tab = pad_named(&part, "25")?;
    if (tab.size.x - 2.55).abs() > TOL || (tab.size.y - 2.55).abs() > TOL {
        return Err(format!("exposed pad size {:?}", tab.size));
    }
    Ok(())
}

fn slot(i: usize, n: usize, pitch: f64) -> f64 {
    (i as f64 - (n as f64 - 1.0) / 2.0) * pitch
}

/// Row span from derived gull-wing lands in `crates/library/data/parts/SCHEMA.md`.
fn schema_gull_wing_row_span_mm(
    e_largest_mm: f64,
    e_smallest_mm: f64,
    foot_length_max_mm: f64,
) -> f64 {
    let outer = e_largest_mm + 0.7;
    let inner = e_smallest_mm - 2.0 * foot_length_max_mm - 0.1;
    (outer + inner) / 2.0
}

/// Doc comment on the land test `test_fn`, newest `///` lines first in the returned string.
fn land_test_doc_comment(test_fn: &str) -> Result<String, String> {
    let needle = format!("fn {test_fn}");
    let start = SELF_SRC
        .find(&needle)
        .ok_or_else(|| format!("builtin_part_usb.rs is missing {test_fn}"))?;
    let before = &SELF_SRC[..start];
    let mut lines = Vec::new();
    for line in before.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("///") {
            lines.push(rest.trim());
            continue;
        }
        if trimmed.starts_with("#[") {
            continue;
        }
        break;
    }
    lines.reverse();
    if lines.is_empty() {
        return Err(format!("{test_fn} must have a doc comment"));
    }
    Ok(lines.join(" "))
}

fn comment_lists_gull_wing_fields(
    comment: &str,
    e_largest_mm: f64,
    e_smallest_mm: f64,
    l_max_mm: f64,
    pitch_mm: f64,
) -> Result<(), String> {
    let lower = comment.to_ascii_lowercase();
    for token in [
        format!("{e_largest_mm:.2} mm"),
        format!("{e_smallest_mm:.2} mm"),
        format!("{l_max_mm:.2} mm"),
        format!("{pitch_mm:.2} mm"),
        "largest lead span".to_string(),
        "smallest lead span".to_string(),
        "schema.md".to_string(),
    ] {
        if !lower.contains(&token.to_ascii_lowercase()) {
            return Err(format!("comment must mention {token}, got {comment}"));
        }
    }
    Ok(())
}

// DS_FT232R Table 3.4, page 8.
const FT232RL_SSOP28: &str = "TXD DTR# RTS# VCCIO RXD RI# GND NC DSR# DCD# CTS# CBUS4 CBUS2 \
    CBUS3 USBDP USBDM 3V3OUT GND RESET# VCC GND CBUS1 CBUS0 NC AGND TEST OSCI OSCO";

#[test]
fn ft232rl_pins_match_table_3_4_on_page_8() -> Result<(), String> {
    assert_pinout("ft232rl", "ssop28", FT232RL_SSOP28)
}

/// Figure 9.1 SSOP-28 on page 31 (datasheet revision FT000053-2.16). Derived gull-wing row span per `crates/library/data/parts/SCHEMA.md`.
/// Figure 9.1 table: E overall including leads 7.65 min, 7.80 nom, 7.90 max mm; L 0.55 min, 0.75 nom, 0.95 max mm; e pitch 0.65 mm BSC.
/// SCHEMA uses largest lead span E max 7.90 mm, smallest lead span E min 7.65 mm, and L max 0.95 mm.
/// SCHEMA outer land edge to edge: E max + 0.7 mm = 8.60 mm.
/// SCHEMA inner land edge to edge: E min - 2 * L max - 0.1 mm = 5.65 mm.
/// Row span (pad centre to pad centre): (8.60 + 5.65) / 2 = 7.125 mm (`span_mm` in the part file).
/// SCHEMA land length (outer minus inner) / 2 = 1.475 mm (`pad_length_mm` in the part file).
/// Pad width 0.38 mm at 0.65 mm pitch; SCHEMA pad width 0.6 mm applies at 1.27 mm pitch only.
#[test]
fn ft232rl_ssop28_land_matches_the_derived_0_65_mm_pitch_pattern() -> Result<(), String> {
    let part = make("ft232rl", "ssop28")?;
    let off = 7.125 / 2.0;
    let pin1_y = slot(0, 14, 0.65);
    let at1 = pad_named(&part, "1")?.position;
    assert!(
        (at1.x - (-off)).abs() < 0.001 && (at1.y - pin1_y).abs() < 0.001,
        "pad 1 at {:?}",
        at1
    );
    let at28 = pad_named(&part, "28")?.position;
    assert!(
        (at28.x - off).abs() < 0.001 && (at28.y - pin1_y).abs() < 0.001,
        "pad 28 at {:?}",
        at28
    );
    let size = pad_named(&part, "1")?.size;
    assert_eq!((size.x, size.y), (1.475, 0.38));
    Ok(())
}

// CH340G SOP16 pin table, page 4.
const CH340G_SOP16: &str = "GND TXD RXD V3 UD+ UD- XI XO CTS# DSR# RI# DCD# DTR# RTS# R232 VCC";

#[test]
fn ch340g_pins_match_the_sop16_table_on_page_4() -> Result<(), String> {
    assert_pinout("ch340g", "sop16", CH340G_SOP16)
}

/// Package SOP-16 on page 3. Derived gull-wing row span per `crates/library/data/parts/SCHEMA.md`.
/// Drawing fields: largest lead span 6.00 mm, smallest lead span 6.00 mm (nominal figure), L max 0.90 mm, e pitch 1.27 mm.
/// SCHEMA outer land edge to edge: E max + 0.7 mm = 6.70 mm.
/// SCHEMA inner land edge to edge: E min - 2 * L max - 0.1 mm = 4.10 mm.
/// Row span (pad centre to pad centre): (6.70 + 4.10) / 2 = 5.40 mm (`span_mm` in the part file).
/// SCHEMA land length (outer minus inner) / 2 = 1.30 mm.
/// Pad length 1.50 mm adds 0.10 mm at the toe and 0.10 mm at the heel for solder fillet on L max 0.90 mm feet because the drawing gives no recommended land.
/// The 1.50 mm length matches the library narrow SOIC derived pattern (C04-2057A land 1.55 mm at the same 5.4 mm row span).
/// Copper outer edge to edge 6.90 mm and inner 3.90 mm for those pads; pad width 0.60 mm follows SCHEMA at 1.27 mm pitch.
#[test]
fn ch340g_sop16_land_matches_the_derived_soic_style_pattern() -> Result<(), String> {
    let part = make("ch340g", "sop16")?;
    let off = 5.4 / 2.0;
    let pin1_y = slot(0, 8, 1.27);
    let at1 = pad_named(&part, "1")?.position;
    assert!(
        (at1.x - (-off)).abs() < 0.001 && (at1.y - pin1_y).abs() < 0.001,
        "pad 1 at {:?}",
        at1
    );
    let size = pad_named(&part, "1")?.size;
    assert_eq!((size.x, size.y), (1.5, 0.6));
    Ok(())
}

#[test]
fn ch340g_comment_lists_drawing_dimensions_for_row_span() -> Result<(), String> {
    comment_lists_gull_wing_fields(
        &land_test_doc_comment("ch340g_sop16_land_matches_the_derived_soic_style_pattern")?,
        6.00,
        6.00,
        0.90,
        1.27,
    )
}

#[test]
fn ch340g_comment_shows_arithmetic_for_5_4_mm_row_span() -> Result<(), String> {
    let comment =
        land_test_doc_comment("ch340g_sop16_land_matches_the_derived_soic_style_pattern")?;
    for phrase in [
        "6.70", "4.10", "5.40 mm", "/ 2", "0.7 mm", "0.1 mm", "6.90", "3.90",
    ] {
        if !comment.contains(phrase) {
            return Err(format!("comment must show row span arithmetic ({phrase})"));
        }
    }
    Ok(())
}

#[test]
fn ft232rl_comment_lists_drawing_dimensions_for_row_span() -> Result<(), String> {
    comment_lists_gull_wing_fields(
        &land_test_doc_comment("ft232rl_ssop28_land_matches_the_derived_0_65_mm_pitch_pattern")?,
        7.90,
        7.65,
        0.95,
        0.65,
    )
}

#[test]
fn ft232rl_comment_shows_arithmetic_for_7_125_mm_row_span() -> Result<(), String> {
    let comment =
        land_test_doc_comment("ft232rl_ssop28_land_matches_the_derived_0_65_mm_pitch_pattern")?;
    for phrase in [
        "8.60", "5.65", "7.125 mm", "/ 2", "0.7 mm", "0.1 mm", "1.475",
    ] {
        if !comment.contains(phrase) {
            return Err(format!("comment must show row span arithmetic ({phrase})"));
        }
    }
    Ok(())
}

#[test]
fn row_span_expectation_matches_schema_or_comment_explains_deviation() -> Result<(), String> {
    const TOL: f64 = 0.001;
    let ch_span = schema_gull_wing_row_span_mm(6.00, 6.00, 0.90);
    if (ch_span - 5.4).abs() > TOL {
        return Err(format!("CH340G SCHEMA span {ch_span}, expected 5.4 mm"));
    }
    let ch_comment =
        land_test_doc_comment("ch340g_sop16_land_matches_the_derived_soic_style_pattern")?;
    let ch_lower = ch_comment.to_ascii_lowercase();
    if !ch_lower.contains("toe") || !ch_lower.contains("heel") {
        return Err("CH340G comment must explain longer pad at toe and heel".into());
    }
    if !ch_lower.contains("no recommended land") {
        return Err("CH340G comment must say why the pad is longer than SCHEMA".into());
    }
    let ft_span = schema_gull_wing_row_span_mm(7.90, 7.65, 0.95);
    if (ft_span - 7.125).abs() > TOL {
        return Err(format!("FT232RL SCHEMA span {ft_span}, expected 7.125 mm"));
    }
    let ft_comment =
        land_test_doc_comment("ft232rl_ssop28_land_matches_the_derived_0_65_mm_pitch_pattern")?;
    if !ft_comment.contains("1.27 mm pitch only") {
        return Err(
            "FT232RL comment must note SCHEMA pad width applies at 1.27 mm pitch only".into(),
        );
    }
    if !ft_comment.contains("7.65 min") || !ft_comment.contains("7.90 max") {
        return Err("FT232RL comment must quote Figure 9.1 E min and max from the table".into());
    }
    if !ft_comment.contains("1.475 mm (`pad_length_mm`") {
        return Err("FT232RL comment must tie pad length to SCHEMA land length".into());
    }
    Ok(())
}

#[test]
fn a_part_file_without_a_datasheet_revision_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/usb4105-gf-a.toml")
        .replace("revision = \"USB4105-B4\"", "revision = \"\"");
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet revision must be refused".into());
    };
    assert!(
        said.contains("datasheet revision"),
        "message names revision"
    );
    Ok(())
}
