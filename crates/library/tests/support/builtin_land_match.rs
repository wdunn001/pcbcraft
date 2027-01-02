//! Shared land-pattern checks for built-in part integration tests.
use pcbcraft_library::{GeneratedBuiltinPart, LandBasis, LandPattern, LandStyle, PackageVariant};

pub const TOL: f64 = 0.001;

/// Minimum drill clearance over the widest lead on the cited outline drawing.
const DRILL_OVER_LEAD_MM: f64 = 0.15;

fn near(got: f64, want: f64, label: &str) -> Result<(), String> {
    if (got - want).abs() >= TOL {
        return Err(format!("{label}: got {got}, wanted {want}"));
    }
    Ok(())
}

fn drawing_cites(drawing: &str, code: &str) -> bool {
    drawing
        .to_ascii_uppercase()
        .contains(&code.to_ascii_uppercase())
}

fn require_drawing(drawing: &str, code: &str) -> Result<(), String> {
    if drawing_cites(drawing, code) {
        Ok(())
    } else {
        Err(format!("package drawing must cite {code}, got {drawing}"))
    }
}

/// Gull-wing land table from `SCHEMA.md` using outline dimensions E and L max.
fn derived_gull_wing_land(
    e_overall_mm: f64,
    foot_length_max_mm: f64,
    pitch_mm: f64,
) -> (f64, f64, f64) {
    let outer = e_overall_mm + 0.7;
    let inner = e_overall_mm - 2.0 * foot_length_max_mm - 0.1;
    let span_mm = (outer + inner) / 2.0;
    let pad_length_mm = (outer - inner) / 2.0;
    let pad_width_mm = 0.6;
    let _ = pitch_mm;
    (span_mm, pad_width_mm, pad_length_mm)
}

fn assert_land_table(
    land: &LandPattern,
    pitch_mm: f64,
    span_mm: f64,
    pad_width_mm: f64,
    pad_length_mm: f64,
    drill_mm: Option<f64>,
) -> Result<(), String> {
    near(land.pitch_mm, pitch_mm, "pitch_mm")?;
    near(land.span_mm, span_mm, "span_mm")?;
    near(land.pad_width_mm, pad_width_mm, "pad_width_mm")?;
    if land.style == LandStyle::Dip || land.style == LandStyle::Single {
        near(land.pad_width_mm, pad_width_mm, "pad diameter")?;
    } else {
        near(land.pad_length_mm, pad_length_mm, "pad_length_mm")?;
    }
    if let Some(drill) = drill_mm {
        near(land.drill_mm, drill, "drill_mm")?;
    }
    Ok(())
}

fn ti_pdip_drawing(drawing: &str) -> bool {
    let lower = drawing.to_ascii_lowercase();
    lower.contains("p package drawing") || lower.contains("n package drawing")
}

fn ti_narrow_soic_drawing(drawing: &str) -> bool {
    drawing.to_ascii_lowercase().contains("d package drawing")
}

/// Through-hole DIP land from the TI P package drawing and N package drawing on built-in op amps; land values are derived.
fn assert_derived_ti_pdip(land: &LandPattern) -> Result<(), String> {
    assert_land_table(land, 2.54, 7.62, 1.6, 1.6, Some(0.8))
}

/// Gull-wing SOIC land from TI D0008A and D0014A at 1.27 mm pitch.
fn assert_derived_ti_narrow_soic(land: &LandPattern) -> Result<(), String> {
    assert_land_table(land, 1.27, 5.4, 0.6, 1.55, None)
}

/// Microchip C04-018B / C04-007B / C04-070B 300 mil PDIP: row pitch 2.54 mm, span 7.62 mm, lead b max 0.51 mm.
fn assert_derived_pdip_300(drawing: &str, outline: &str, land: &LandPattern) -> Result<(), String> {
    require_drawing(drawing, outline)?;
    const ROW_PITCH_MM: f64 = 2.54;
    const ROW_SPAN_MM: f64 = 7.62;
    const PAD_MM: f64 = 1.6;
    const DRILL_MM: f64 = 0.8;
    const LEAD_DIA_MAX_MM: f64 = 0.51;
    assert_land_table(
        land,
        ROW_PITCH_MM,
        ROW_SPAN_MM,
        PAD_MM,
        PAD_MM,
        Some(DRILL_MM),
    )?;
    if land.drill_mm < LEAD_DIA_MAX_MM + DRILL_OVER_LEAD_MM {
        return Err(format!(
            "drill {drill} mm does not clear C04 lead b max {LEAD_DIA_MAX_MM} mm",
            drill = land.drill_mm
        ));
    }
    Ok(())
}

/// TI NDE0003B TO-220 outline: pin pitch 2.54 mm, tab lead width max 1.02 mm.
fn assert_derived_nde_to220(drawing: &str, land: &LandPattern) -> Result<(), String> {
    require_drawing(drawing, "NDE0003B")?;
    const PITCH_MM: f64 = 2.54;
    const PAD_MM: f64 = 1.7;
    const DRILL_MM: f64 = 1.2;
    const LEAD_WIDTH_MAX_MM: f64 = 1.02;
    assert_land_table(land, PITCH_MM, 0.0, PAD_MM, PAD_MM, Some(DRILL_MM))?;
    if land.drill_mm < LEAD_WIDTH_MAX_MM + DRILL_OVER_LEAD_MM {
        return Err(format!(
            "drill {drill} mm does not clear NDE lead width max {LEAD_WIDTH_MAX_MM} mm",
            drill = land.drill_mm
        ));
    }
    Ok(())
}

/// Microchip C04-051B or C04-052B wide SOIC outline: E 10.30 mm, L max 1.27 mm, e 1.27 mm.
fn assert_derived_wide_soic(
    drawing: &str,
    outline: &str,
    land: &LandPattern,
) -> Result<(), String> {
    require_drawing(drawing, outline)?;
    const E_MM: f64 = 10.30;
    const L_MAX_MM: f64 = 1.27;
    const PITCH_MM: f64 = 1.27;
    let (span, width, length) = derived_gull_wing_land(E_MM, L_MAX_MM, PITCH_MM);
    assert_land_table(land, PITCH_MM, span, width, length, None)
}

/// Microchip C04-2057A narrow SOIC land pattern (companion to C04-057B outline).
fn assert_maker_c04_2057a(drawing: &str, land: &LandPattern) -> Result<(), String> {
    require_drawing(drawing, "C04-2057A")?;
    assert_land_table(land, 1.27, 5.4, 0.6, 1.55, None)
}

/// TI KCS0003B board layout 4222214/B.
fn assert_maker_kcs_to220(drawing: &str, land: &LandPattern) -> Result<(), String> {
    require_drawing(drawing, "KCS0003B")?;
    assert_land_table(land, 2.54, 0.0, 1.7, 1.7, Some(1.2))
}

/// TI DCY0004A board layout 4214843/C.
fn assert_maker_dcy_sot223(drawing: &str, land: &LandPattern) -> Result<(), String> {
    if !drawing_cites(drawing, "DCY0004A") && !drawing_cites(drawing, "4214843") {
        return Err(format!(
            "package drawing must cite DCY0004A or 4214843, got {drawing}"
        ));
    }
    near(land.pitch_mm, 2.3, "pitch_mm")?;
    near(land.span_mm, 5.8, "span_mm")?;
    near(land.pad_width_mm, 0.95, "pad_width_mm")?;
    near(land.pad_length_mm, 2.15, "pad_length_mm")?;
    near(land.tab_width_mm, 3.25, "tab_width_mm")?;
    near(land.tab_length_mm, 2.15, "tab_length_mm")
}

/// AP2112 SOT-25 suggested pad layout, datasheet page 14.
fn assert_maker_ap2112_sot25(drawing: &str, land: &LandPattern) -> Result<(), String> {
    if !drawing.to_ascii_lowercase().contains("sot25") {
        return Err(format!(
            "package drawing must cite SOT25 layout, got {drawing}"
        ));
    }
    assert_land_table(land, 0.95, 2.4, 0.55, 0.8, None)
}

fn expected_land(drawing: &str, land: &LandPattern) -> Result<(), String> {
    match land.basis {
        LandBasis::Derived => match land.style {
            LandStyle::Dip if ti_pdip_drawing(drawing) => assert_derived_ti_pdip(land),
            LandStyle::Dual if ti_narrow_soic_drawing(drawing) => {
                assert_derived_ti_narrow_soic(land)
            }
            LandStyle::Dip if drawing_cites(drawing, "C04-018B") => {
                assert_derived_pdip_300(drawing, "C04-018B", land)
            }
            LandStyle::Dip if drawing_cites(drawing, "C04-007B") => {
                assert_derived_pdip_300(drawing, "C04-007B", land)
            }
            LandStyle::Dip if drawing_cites(drawing, "C04-070B") => {
                assert_derived_pdip_300(drawing, "C04-070B", land)
            }
            LandStyle::Dual if drawing_cites(drawing, "C04-051B") => {
                assert_derived_wide_soic(drawing, "C04-051B", land)
            }
            LandStyle::Dual if drawing_cites(drawing, "C04-052B") => {
                assert_derived_wide_soic(drawing, "C04-052B", land)
            }
            LandStyle::Single if drawing_cites(drawing, "NDE0003B") => {
                assert_derived_nde_to220(drawing, land)
            }
            _ => Err(format!(
                "no derived land rules for style {:?} and drawing {drawing}",
                land.style
            )),
        },
        LandBasis::Maker => match land.style {
            LandStyle::Dual if drawing_cites(drawing, "C04-2057A") => {
                assert_maker_c04_2057a(drawing, land)
            }
            LandStyle::Single if drawing_cites(drawing, "KCS0003B") => {
                assert_maker_kcs_to220(drawing, land)
            }
            LandStyle::Sot223 => assert_maker_dcy_sot223(drawing, land),
            LandStyle::Sot25 => assert_maker_ap2112_sot25(drawing, land),
            _ => Err(format!(
                "no maker land rules for style {:?} and drawing {drawing}",
                land.style
            )),
        },
    }
}

fn row_slot(index: usize, row_pins: usize, pitch: f64) -> f64 {
    (index as f64 - (row_pins as f64 - 1.0) / 2.0) * pitch
}

/// Pad centre after `land.rs` placement and `upright` for DIP or gull-wing dual rows.
fn dual_row_pad(pin: usize, pin_count: usize, pitch: f64, span: f64) -> Result<(f64, f64), String> {
    if !pin_count.is_multiple_of(2) || pin == 0 || pin > pin_count {
        return Err(format!("invalid pin {pin} for count {pin_count}"));
    }
    let row = pin_count / 2;
    let off = span / 2.0;
    let i = pin - 1;
    let column = row_slot(i % row, row, pitch);
    let (x, y) = if i < row {
        (column, -off)
    } else {
        (-column, off)
    };
    Ok((y, x))
}

pub fn assert_at(part: &GeneratedBuiltinPart, number: &str, x: f64, y: f64) -> Result<(), String> {
    let pad = part
        .footprint
        .pads
        .iter()
        .find(|p| p.number == number)
        .ok_or_else(|| format!("no pad {number}"))?;
    let got = pad.position;
    assert!(
        (got.x - x).abs() < TOL && (got.y - y).abs() < TOL,
        "{} pad {number} at {got:?}, wanted {x}, {y}",
        part.footprint.name
    );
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
    assert!(
        (got.x - x).abs() < TOL && (got.y - y).abs() < TOL,
        "{} pad {number} size {got:?}, wanted {x}, {y}",
        part.footprint.name
    );
    Ok(())
}

fn assert_dual_row_footprint(
    part: &GeneratedBuiltinPart,
    pin_count: usize,
    pitch: f64,
    span: f64,
    pad_width: f64,
    pad_length: f64,
) -> Result<(), String> {
    let row = pin_count / 2;
    let pins = [1, row, row + 1, pin_count];
    for pin in pins {
        let (x, y) = dual_row_pad(pin, pin_count, pitch, span)?;
        assert_at(part, &pin.to_string(), x, y)?;
    }
    assert_size(part, "1", pad_length, pad_width)?;
    Ok(())
}

fn assert_dip_footprint(
    part: &GeneratedBuiltinPart,
    pin_count: usize,
    pitch: f64,
    span: f64,
    pad: f64,
) -> Result<(), String> {
    assert_dual_row_footprint(part, pin_count, pitch, span, pad, pad)
}

fn assert_to220_footprint(part: &GeneratedBuiltinPart, pitch: f64, pad: f64) -> Result<(), String> {
    for (number, x) in [(1, -pitch), (2, 0.0), (3, pitch)] {
        assert_at(part, &number.to_string(), x, 0.0)?;
    }
    assert_size(part, "1", pad, pad)?;
    Ok(())
}

fn assert_sot223_footprint(
    part: &GeneratedBuiltinPart,
    pitch: f64,
    span: f64,
    pad_w: f64,
    pad_l: f64,
    tab_w: f64,
    tab_l: f64,
) -> Result<(), String> {
    let off = span / 2.0;
    let leg_x = -off;
    let tab_x = off;
    for (n, col) in [(1, 0usize), (2, 1), (3, 2)] {
        let y = row_slot(col, 3, pitch);
        assert_at(part, &n.to_string(), leg_x, y)?;
    }
    assert_at(part, "4", tab_x, 0.0)?;
    assert_size(part, "1", pad_l, pad_w)?;
    assert_size(part, "4", tab_l, tab_w)?;
    Ok(())
}

fn assert_sot25_footprint(
    part: &GeneratedBuiltinPart,
    pitch: f64,
    span: f64,
    pad_w: f64,
    pad_l: f64,
) -> Result<(), String> {
    let off = span / 2.0;
    let leg_x = -off;
    let top_x = off;
    for (n, col) in [(1, 0usize), (2, 1), (3, 2)] {
        let y = row_slot(col, 3, pitch);
        assert_at(part, &n.to_string(), leg_x, y)?;
    }
    assert_at(part, "4", top_x, pitch)?;
    assert_at(part, "5", top_x, -pitch)?;
    assert_size(part, "1", pad_l, pad_w)?;
    Ok(())
}

fn assert_footprint_matches_land(
    part: &GeneratedBuiltinPart,
    pkg: &PackageVariant,
    pitch: f64,
    span: f64,
    pad_w: f64,
    pad_l: f64,
) -> Result<(), String> {
    match pkg.land.style {
        LandStyle::Dip => assert_dip_footprint(part, pkg.pin_count as usize, pitch, span, pad_w),
        LandStyle::Dual => {
            assert_dual_row_footprint(part, pkg.pin_count as usize, pitch, span, pad_w, pad_l)
        }
        LandStyle::Single => assert_to220_footprint(part, pitch, pad_w),
        LandStyle::Sot223 => assert_sot223_footprint(
            part,
            pitch,
            span,
            pad_w,
            pad_l,
            pkg.land.tab_width_mm,
            pkg.land.tab_length_mm,
        ),
        LandStyle::Sot25 => assert_sot25_footprint(part, pitch, span, pad_w, pad_l),
        other => Err(format!("footprint checks missing for style {:?}", other)),
    }
}

/// Land dimensions read from the drawing named in the package row.
fn land_numbers_from_drawing(
    drawing: &str,
    land: &LandPattern,
) -> Result<(f64, f64, f64, f64), String> {
    match land.basis {
        LandBasis::Derived => match land.style {
            LandStyle::Dip if ti_pdip_drawing(drawing) => Ok((2.54, 7.62, 1.6, 1.6)),
            LandStyle::Dual if ti_narrow_soic_drawing(drawing) => Ok((1.27, 5.4, 0.6, 1.55)),
            LandStyle::Dip => Ok((2.54, 7.62, 1.6, 1.6)),
            LandStyle::Dual
                if drawing_cites(drawing, "C04-051B") || drawing_cites(drawing, "C04-052B") =>
            {
                let (span, width, length) = derived_gull_wing_land(10.30, 1.27, 1.27);
                Ok((1.27, span, width, length))
            }
            LandStyle::Single if drawing_cites(drawing, "NDE0003B") => Ok((2.54, 0.0, 1.7, 1.7)),
            _ => Err(format!("cannot read land numbers for drawing {drawing}")),
        },
        LandBasis::Maker => match land.style {
            LandStyle::Dual if drawing_cites(drawing, "C04-2057A") => Ok((1.27, 5.4, 0.6, 1.55)),
            LandStyle::Single if drawing_cites(drawing, "KCS0003B") => Ok((2.54, 0.0, 1.7, 1.7)),
            LandStyle::Sot223 => Ok((2.3, 5.8, 0.95, 2.15)),
            LandStyle::Sot25 => Ok((0.95, 2.4, 0.55, 0.8)),
            _ => Err(format!("cannot read land numbers for drawing {drawing}")),
        },
    }
}

/// Check land table values and generated pad geometry against the cited package drawing.
pub fn assert_land_matches_drawing(
    part_id: &str,
    pkg: &PackageVariant,
    part: &GeneratedBuiltinPart,
) -> Result<(), String> {
    let drawing = pkg.drawing.trim();
    if drawing.is_empty() {
        return Err(format!("{part_id} {} must cite a package drawing", pkg.id));
    }
    expected_land(drawing, &pkg.land)?;
    let (pitch, span, pad_w, pad_l) = land_numbers_from_drawing(drawing, &pkg.land)?;
    assert_footprint_matches_land(part, pkg, pitch, span, pad_w, pad_l)
}
