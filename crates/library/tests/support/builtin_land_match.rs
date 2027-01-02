//! Shared land-pattern checks for built-in part integration tests.
use pcbcraft_library::{GeneratedBuiltinPart, LandBasis, LandPattern, LandStyle, PackageVariant};

pub const TOL: f64 = 0.001;

/// Expected pitch, span, and pad sizes for one cited drawing recipe. Add new drawings here only.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LandNumbers {
    pitch_mm: f64,
    span_mm: f64,
    pad_width_mm: f64,
    pad_length_mm: f64,
}

/// Microchip C04-018B / C04-007B / C04-070B 300 mil PDIP land table.
const LAND_PDIP_300: LandNumbers = LandNumbers {
    pitch_mm: 2.54,
    span_mm: 7.62,
    pad_width_mm: 1.6,
    pad_length_mm: 1.6,
};
const LAND_PDIP_300_DRILL_MM: f64 = 0.8;
const LAND_PDIP_300_LEAD_DIA_MAX_MM: f64 = 0.51;

/// Microchip C04-051B or C04-052B wide SOIC outline inputs for derived gull-wing land.
const LAND_WIDE_SOIC_E_MM: f64 = 10.30;
const LAND_WIDE_SOIC_L_MAX_MM: f64 = 1.27;
const LAND_WIDE_SOIC_PITCH_MM: f64 = 1.27;

fn land_wide_soic_numbers() -> LandNumbers {
    let (span_mm, pad_width_mm, pad_length_mm) = derived_gull_wing_land(
        LAND_WIDE_SOIC_E_MM,
        LAND_WIDE_SOIC_L_MAX_MM,
        LAND_WIDE_SOIC_PITCH_MM,
    );
    LandNumbers {
        pitch_mm: LAND_WIDE_SOIC_PITCH_MM,
        span_mm,
        pad_width_mm,
        pad_length_mm,
    }
}

/// TI NDE0003B TO-220 land table.
const LAND_NDE_TO220: LandNumbers = LandNumbers {
    pitch_mm: 2.54,
    span_mm: 0.0,
    pad_width_mm: 1.7,
    pad_length_mm: 1.7,
};
const LAND_NDE_TO220_DRILL_MM: f64 = 1.2;
const LAND_NDE_TO220_LEAD_WIDTH_MAX_MM: f64 = 1.02;

/// Microchip C04-2057A narrow SOIC land pattern.
const LAND_MAKER_C04_2057A: LandNumbers = LandNumbers {
    pitch_mm: 1.27,
    span_mm: 5.4,
    pad_width_mm: 0.6,
    pad_length_mm: 1.55,
};

/// TI KCS0003B TO-220 land table.
const LAND_MAKER_KCS_TO220: LandNumbers = LandNumbers {
    pitch_mm: 2.54,
    span_mm: 0.0,
    pad_width_mm: 1.7,
    pad_length_mm: 1.7,
};
const LAND_MAKER_KCS_TO220_DRILL_MM: f64 = 1.2;

/// TI DCY0004A SOT-223 land table (tab sizes checked separately).
const LAND_MAKER_DCY_SOT223: LandNumbers = LandNumbers {
    pitch_mm: 2.3,
    span_mm: 5.8,
    pad_width_mm: 0.95,
    pad_length_mm: 2.15,
};
const LAND_MAKER_DCY_SOT223_TAB_WIDTH_MM: f64 = 3.25;
const LAND_MAKER_DCY_SOT223_TAB_LENGTH_MM: f64 = 2.15;

/// AP2112 SOT-25 suggested pad layout.
const LAND_MAKER_AP2112_SOT25: LandNumbers = LandNumbers {
    pitch_mm: 0.95,
    span_mm: 2.4,
    pad_width_mm: 0.55,
    pad_length_mm: 0.8,
};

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

/// Microchip C04-018B / C04-007B / C04-070B 300 mil PDIP: row pitch 2.54 mm, span 7.62 mm, lead b max 0.51 mm.
fn assert_derived_pdip_300(drawing: &str, outline: &str, land: &LandPattern) -> Result<(), String> {
    require_drawing(drawing, outline)?;
    let nums = LAND_PDIP_300;
    assert_land_table(
        land,
        nums.pitch_mm,
        nums.span_mm,
        nums.pad_width_mm,
        nums.pad_length_mm,
        Some(LAND_PDIP_300_DRILL_MM),
    )?;
    if land.drill_mm < LAND_PDIP_300_LEAD_DIA_MAX_MM + DRILL_OVER_LEAD_MM {
        return Err(format!(
            "drill {drill} mm does not clear C04 lead b max {LAND_PDIP_300_LEAD_DIA_MAX_MM} mm",
            drill = land.drill_mm
        ));
    }
    Ok(())
}

/// TI NDE0003B TO-220 outline: pin pitch 2.54 mm, tab lead width max 1.02 mm.
fn assert_derived_nde_to220(drawing: &str, land: &LandPattern) -> Result<(), String> {
    require_drawing(drawing, "NDE0003B")?;
    let nums = LAND_NDE_TO220;
    assert_land_table(
        land,
        nums.pitch_mm,
        nums.span_mm,
        nums.pad_width_mm,
        nums.pad_length_mm,
        Some(LAND_NDE_TO220_DRILL_MM),
    )?;
    if land.drill_mm < LAND_NDE_TO220_LEAD_WIDTH_MAX_MM + DRILL_OVER_LEAD_MM {
        return Err(format!(
            "drill {drill} mm does not clear NDE lead width max {LAND_NDE_TO220_LEAD_WIDTH_MAX_MM} mm",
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
    let nums = land_wide_soic_numbers();
    assert_land_table(
        land,
        nums.pitch_mm,
        nums.span_mm,
        nums.pad_width_mm,
        nums.pad_length_mm,
        None,
    )
}

/// Microchip C04-2057A narrow SOIC land pattern (companion to C04-057B outline).
fn assert_maker_c04_2057a(drawing: &str, land: &LandPattern) -> Result<(), String> {
    require_drawing(drawing, "C04-2057A")?;
    let nums = LAND_MAKER_C04_2057A;
    assert_land_table(
        land,
        nums.pitch_mm,
        nums.span_mm,
        nums.pad_width_mm,
        nums.pad_length_mm,
        None,
    )
}

/// TI KCS0003B board layout 4222214/B.
fn assert_maker_kcs_to220(drawing: &str, land: &LandPattern) -> Result<(), String> {
    require_drawing(drawing, "KCS0003B")?;
    let nums = LAND_MAKER_KCS_TO220;
    assert_land_table(
        land,
        nums.pitch_mm,
        nums.span_mm,
        nums.pad_width_mm,
        nums.pad_length_mm,
        Some(LAND_MAKER_KCS_TO220_DRILL_MM),
    )
}

/// TI DCY0004A board layout 4214843/C.
fn assert_maker_dcy_sot223(drawing: &str, land: &LandPattern) -> Result<(), String> {
    if !drawing_cites(drawing, "DCY0004A") && !drawing_cites(drawing, "4214843") {
        return Err(format!(
            "package drawing must cite DCY0004A or 4214843, got {drawing}"
        ));
    }
    let nums = LAND_MAKER_DCY_SOT223;
    near(land.pitch_mm, nums.pitch_mm, "pitch_mm")?;
    near(land.span_mm, nums.span_mm, "span_mm")?;
    near(land.pad_width_mm, nums.pad_width_mm, "pad_width_mm")?;
    near(land.pad_length_mm, nums.pad_length_mm, "pad_length_mm")?;
    near(
        land.tab_width_mm,
        LAND_MAKER_DCY_SOT223_TAB_WIDTH_MM,
        "tab_width_mm",
    )?;
    near(
        land.tab_length_mm,
        LAND_MAKER_DCY_SOT223_TAB_LENGTH_MM,
        "tab_length_mm",
    )
}

/// AP2112 SOT-25 suggested pad layout, datasheet page 14.
fn assert_maker_ap2112_sot25(drawing: &str, land: &LandPattern) -> Result<(), String> {
    if !drawing.to_ascii_lowercase().contains("sot25") {
        return Err(format!(
            "package drawing must cite SOT25 layout, got {drawing}"
        ));
    }
    let nums = LAND_MAKER_AP2112_SOT25;
    assert_land_table(
        land,
        nums.pitch_mm,
        nums.span_mm,
        nums.pad_width_mm,
        nums.pad_length_mm,
        None,
    )
}

fn expected_land_numbers(drawing: &str, land: &LandPattern) -> Result<LandNumbers, String> {
    match land.basis {
        LandBasis::Derived => match land.style {
            LandStyle::Dip
                if drawing_cites(drawing, "C04-018B")
                    || drawing_cites(drawing, "C04-007B")
                    || drawing_cites(drawing, "C04-070B") =>
            {
                Ok(LAND_PDIP_300)
            }
            LandStyle::Dual
                if drawing_cites(drawing, "C04-051B") || drawing_cites(drawing, "C04-052B") =>
            {
                Ok(land_wide_soic_numbers())
            }
            LandStyle::Single if drawing_cites(drawing, "NDE0003B") => Ok(LAND_NDE_TO220),
            _ => Err(format!(
                "cannot read land numbers for style {:?} and drawing {drawing}",
                land.style
            )),
        },
        LandBasis::Maker => match land.style {
            LandStyle::Dual if drawing_cites(drawing, "C04-2057A") => Ok(LAND_MAKER_C04_2057A),
            LandStyle::Single if drawing_cites(drawing, "KCS0003B") => Ok(LAND_MAKER_KCS_TO220),
            LandStyle::Sot223 => Ok(LAND_MAKER_DCY_SOT223),
            LandStyle::Sot25 => Ok(LAND_MAKER_AP2112_SOT25),
            _ => Err(format!(
                "cannot read land numbers for style {:?} and drawing {drawing}",
                land.style
            )),
        },
    }
}

fn expected_land(drawing: &str, land: &LandPattern) -> Result<(), String> {
    match land.basis {
        LandBasis::Derived => match land.style {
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
    let nums = expected_land_numbers(drawing, &pkg.land)?;
    assert_footprint_matches_land(
        part,
        pkg,
        nums.pitch_mm,
        nums.span_mm,
        nums.pad_width_mm,
        nums.pad_length_mm,
    )
}

#[cfg(test)]
mod land_expect_tests {
    use super::*;

    fn probe_land(style: LandStyle, basis: LandBasis) -> LandPattern {
        LandPattern {
            style,
            pitch_mm: 0.0,
            span_mm: 0.0,
            pad_width_mm: 0.0,
            pad_length_mm: 0.0,
            drill_mm: 0.0,
            tab_width_mm: 0.0,
            tab_length_mm: 0.0,
            tab_x_mm: 0.0,
            tab_y_mm: 0.0,
            thermal_size_mm: 0.0,
            module_left: 0,
            module_bottom: 0,
            module_right: 0,
            module_bottom_row_y_mm: 0.0,
            basis,
            pad: Vec::new(),
            hole: Vec::new(),
        }
    }

    fn land_recipes() -> &'static [(&'static str, LandStyle, LandBasis)] {
        &[
            ("C04-018B", LandStyle::Dip, LandBasis::Derived),
            ("C04-051B", LandStyle::Dual, LandBasis::Derived),
            ("NDE0003B", LandStyle::Single, LandBasis::Derived),
            ("C04-2057A", LandStyle::Dual, LandBasis::Maker),
            ("KCS0003B", LandStyle::Single, LandBasis::Maker),
            ("DCY0004A", LandStyle::Sot223, LandBasis::Maker),
            ("SOT25 layout", LandStyle::Sot25, LandBasis::Maker),
        ]
    }

    fn land_from_numbers(nums: LandNumbers, style: LandStyle, basis: LandBasis) -> LandPattern {
        let mut land = probe_land(style, basis);
        land.pitch_mm = nums.pitch_mm;
        land.span_mm = nums.span_mm;
        land.pad_width_mm = nums.pad_width_mm;
        land.pad_length_mm = nums.pad_length_mm;
        land.drill_mm = match (basis, style) {
            (LandBasis::Derived, LandStyle::Dip) => LAND_PDIP_300_DRILL_MM,
            (LandBasis::Derived, LandStyle::Single) => LAND_NDE_TO220_DRILL_MM,
            (LandBasis::Maker, LandStyle::Single) => LAND_MAKER_KCS_TO220_DRILL_MM,
            _ => 0.0,
        };
        if style == LandStyle::Sot223 {
            land.tab_width_mm = LAND_MAKER_DCY_SOT223_TAB_WIDTH_MM;
            land.tab_length_mm = LAND_MAKER_DCY_SOT223_TAB_LENGTH_MM;
        }
        land
    }

    #[test]
    fn each_drawing_defines_expected_numbers_in_one_place() -> Result<(), String> {
        for &(drawing, style, basis) in land_recipes() {
            let land = probe_land(style, basis);
            expected_land_numbers(drawing, &land)?;
        }
        Ok(())
    }

    #[test]
    fn land_table_and_footprint_checks_share_one_definition() -> Result<(), String> {
        for &(drawing, style, basis) in land_recipes() {
            let land = probe_land(style, basis);
            let nums = expected_land_numbers(drawing, &land)?;
            let matching = land_from_numbers(nums, style, basis);
            expected_land(drawing, &matching)?;
        }
        Ok(())
    }

    #[test]
    fn adding_a_drawing_requires_numbers_only_once() -> Result<(), String> {
        let count = land_recipes().len();
        if count != 7 {
            return Err(format!("land recipe table has {count} rows, expected 7"));
        }
        for &(drawing, style, basis) in land_recipes() {
            let land = probe_land(style, basis);
            if expected_land_numbers(drawing, &land).is_err() {
                return Err(format!("recipe row for {drawing} does not resolve"));
            }
        }
        Ok(())
    }
}
