//! Electrolytic and tantalum capacitor generators with polarity markings.
//!
//! # Rules
//! - Electrolytic parts use radial two lead land patterns; tantalum uses molded chip lands.
//! - Pinouts are chosen by name; symbol pin numbers match the footprint pads you pick.
//! - Voltage rating text is stored as entered; capacitance value is stored as farads internally.
//! - Symbol value labels round nF and uF to two decimal places and omit trailing zeros.
//! - Radial electrolytic body size follows value and voltage, then lead pitch; implausible mixes fail.
//! - Parts use generic names and keywords, not manufacturer part numbers.
//!
//! # Dependencies
//! - crates/library/src/footprint_generate.rs (`generate_footprint`)
//! - crates/library/src/passive_series.rs (`value_code`)
//! - crates/library/src/pin_pad_map.rs (`auto_fill`, `validate_pin_pad_map`)
//!
//! # Do not
//! - Guess voltage rating or pick a pinout when the caller did not name one.

use crate::footprint_generate::{
    LandPatternDensity, LandPatternParams, expand_courtyard_to_fit, generate_footprint,
};
use crate::passive_series::{PassiveKind, value_code};
use crate::pin_pad_map::{auto_fill, validate_pin_pad_map};
use crate::{
    ChamferCorners, FootprintDefinition, Graphic, PackageFamily, PackageKey, PadChamfer,
    SymbolDefinition, SymbolPin, UnitGraphic,
};
use pcbcraft_geom::Point;
use std::collections::BTreeMap;

const SILK: &str = "F.SilkS";
const GENERIC_KEYWORD: &str = "generic generated";
/// Half-length of each arm of the silk plus mark, in millimetres.
const PLUS_MARK_ARM_MM: f64 = 0.35;
/// Silk stroke width for the plus mark.
const PLUS_MARK_STROKE_MM: f64 = 0.2;
/// Gap from the fabrication body edge to the inner end of the plus arms.
const PLUS_MARK_BODY_CLEARANCE_MM: f64 = 0.21;

/// Which polarized capacitor generator card is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolarCapKind {
    /// Radial electrolytic capacitor generator.
    Electrolytic,
    /// Chip tantalum capacitor generator.
    Tantalum,
}

/// Named pin to pad assignment for polar two terminal capacitors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolarCapPinout {
    /// Stable id used in forms and part names.
    pub id: &'static str,
    /// Symbol pin name for pad number 1.
    pub pin1_name: &'static str,
    /// Symbol pin name for pad number 2.
    pub pin2_name: &'static str,
    /// Footprint pad number that gets the polarity mark.
    pub positive_pad: &'static str,
}

/// Every pinout the generator offers.
pub const POLAR_CAP_PINOUTS: [PolarCapPinout; 2] = [
    PolarCapPinout {
        id: "positive_pad_1",
        pin1_name: "+",
        pin2_name: "-",
        positive_pad: "1",
    },
    PolarCapPinout {
        id: "positive_pad_2",
        pin1_name: "-",
        pin2_name: "+",
        positive_pad: "2",
    },
];

/// Radial lead pitches for electrolytic capacitors, in millimetres.
pub const ELECTROLYTIC_PITCHES: [&str; 4] = ["P2.0", "P2.5", "P3.5", "P5.0"];

/// Largest radial can diameter allowed per millimetre of lead pitch (generic parts).
const MAX_BODY_DIAMETER_PER_PITCH_MM: f64 = 4.0;

/// Tantalum chip case codes offered in the form.
pub const TANTALUM_CASES: [&str; 4] = ["A", "B", "C", "D"];

/// One generated polarized capacitor with symbol and footprint.
#[derive(Clone, Debug)]
pub struct GeneratedPolarCap {
    /// Generic part name including package, value, voltage and pinout.
    pub generic_name: String,
    /// Land pattern with polarity marking on the positive pad.
    pub footprint: FootprintDefinition,
    /// Two-pin symbol with pin numbers matching the footprint pads.
    pub symbol: SymbolDefinition,
    /// Capacitance in farads.
    pub value: f64,
    /// Voltage rating as entered.
    pub voltage_rating: String,
    /// Generator inputs stored on the library entry.
    pub parameters: BTreeMap<String, String>,
    /// Pinout id embedded in the part name.
    pub pinout_id: &'static str,
}

/// Return the pinout with this id when it is offered.
pub fn pinout_by_id(id: &str) -> Option<&'static PolarCapPinout> {
    POLAR_CAP_PINOUTS.iter().find(|p| p.id == id)
}

/// Every pinout name the generator offers.
pub fn offered_pinouts() -> &'static [PolarCapPinout] {
    &POLAR_CAP_PINOUTS
}

/// Generate a radial electrolytic capacitor.
pub fn generate_electrolytic(
    value: f64,
    voltage_rating: &str,
    pitch_code: &str,
    pinout_id: &str,
) -> Result<GeneratedPolarCap, String> {
    validate_capacitance(value)?;
    let voltage = normalize_voltage_rating(voltage_rating)?;
    let pinout =
        pinout_by_id(pinout_id).ok_or_else(|| "choose a pinout from the list".to_string())?;
    let (pitch, body_l, body_w) = electrolytic_land_dims(value, &voltage, pitch_code)?;
    let code = value_code(value, PassiveKind::Capacitor)?;
    let volts = voltage_slug(&voltage)?;
    let pinout_slug = pinout.id;
    let generic_name = format!("GEN-ECAP-{pitch_code}-{code}-{volts}V-{pinout_slug}");
    let params = LandPatternParams {
        name: generic_name.clone(),
        pitch,
        body_length: body_l,
        body_width: body_w,
        ..LandPatternParams::default()
    };
    let mut footprint = generate_footprint("radial", LandPatternDensity::Nominal, &params)?;
    footprint.name.clone_from(&generic_name);
    strip_default_pin1_silk_dot(&mut footprint);
    apply_positive_mark(&mut footprint, pinout.positive_pad)?;
    let value_label = value_label_farads(value);
    let symbol = polar_cap_symbol(
        &generic_name,
        &value_label,
        "Generic electrolytic capacitor, no manufacturer part number",
        "electrolytic capacitor generic",
        pinout,
    )?;
    let mut parameters = BTreeMap::new();
    parameters.insert("value_f".into(), value.to_string());
    parameters.insert("voltage_rating".into(), voltage.clone());
    parameters.insert("package".into(), pitch_code.into());
    parameters.insert("body_length_mm".into(), format_body_mm(body_l));
    parameters.insert("body_width_mm".into(), format_body_mm(body_w));
    Ok(GeneratedPolarCap {
        generic_name,
        footprint,
        symbol,
        value,
        voltage_rating: voltage,
        parameters,
        pinout_id: pinout.id,
    })
}

/// Generate a chip tantalum capacitor.
pub fn generate_tantalum(
    value: f64,
    voltage_rating: &str,
    case_code: &str,
    pinout_id: &str,
) -> Result<GeneratedPolarCap, String> {
    validate_capacitance(value)?;
    let voltage = normalize_voltage_rating(voltage_rating)?;
    let pinout =
        pinout_by_id(pinout_id).ok_or_else(|| "choose a pinout from the list".to_string())?;
    let key = tantalum_key(case_code)?;
    let code = value_code(value, PassiveKind::Capacitor)?;
    let volts = voltage_slug(&voltage)?;
    let pinout_slug = pinout.id;
    let generic_name = format!("GEN-TANT-{case_code}-{code}-{volts}V-{pinout_slug}");
    let params = LandPatternParams {
        name: generic_name.clone(),
        body_length: key.body_length_mm,
        body_width: key.body_width_mm,
        ..LandPatternParams::default()
    };
    let mut footprint =
        generate_footprint("tantalum_molded", LandPatternDensity::Nominal, &params)?;
    footprint.name.clone_from(&generic_name);
    strip_default_pin1_silk_dot(&mut footprint);
    apply_positive_mark(&mut footprint, pinout.positive_pad)?;
    let value_label = value_label_farads(value);
    let symbol = polar_cap_symbol(
        &generic_name,
        &value_label,
        "Generic tantalum capacitor, no manufacturer part number",
        "tantalum capacitor generic",
        pinout,
    )?;
    let mut parameters = BTreeMap::new();
    parameters.insert("value_f".into(), value.to_string());
    parameters.insert("voltage_rating".into(), voltage.clone());
    parameters.insert("package".into(), case_code.into());
    Ok(GeneratedPolarCap {
        generic_name,
        footprint,
        symbol,
        value,
        voltage_rating: voltage,
        parameters,
        pinout_id: pinout.id,
    })
}

fn validate_capacitance(value: f64) -> Result<(), String> {
    if !(1e-9..=1e-2).contains(&value) {
        return Err("capacitance must be 1 nF to 10 mF".into());
    }
    Ok(())
}

fn normalize_voltage_rating(text: &str) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("voltage rating is required".into());
    }
    if t.len() > 32 {
        return Err("voltage rating must be at most 32 characters".into());
    }
    if t.chars().any(char::is_control) {
        return Err("voltage rating has invalid characters".into());
    }
    Ok(t.to_owned())
}

fn voltage_slug(text: &str) -> Result<String, String> {
    let mut slug: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.')
        .collect();
    if slug
        .chars()
        .last()
        .is_some_and(|c| c.eq_ignore_ascii_case(&'v'))
    {
        slug.pop();
    }
    if slug.is_empty() {
        return Err("voltage rating must include a number".into());
    }
    if slug.len() > 12 {
        return Err("voltage rating is too long for the part name".into());
    }
    Ok(slug)
}

/// Return lead pitch and body length and width in millimetres for a radial electrolytic.
///
/// # Rules
/// - Body size is the larger of the pitch default can and the value and voltage estimate.
/// - Returns an error when the value needs a can wider than this pitch supports.
///
/// # Dependencies
/// - crates/library/src/polarized_capacitor_generator.rs (`electrolytic_pitch_floor`)
pub fn electrolytic_land_dims(
    value: f64,
    voltage_rating: &str,
    pitch_code: &str,
) -> Result<(f64, f64, f64), String> {
    validate_capacitance(value)?;
    let voltage = normalize_voltage_rating(voltage_rating)?;
    let volts = voltage_volts(&voltage)?;
    let (pitch, pitch_l, pitch_w) = electrolytic_pitch_floor(pitch_code)?;
    let from_value = electrolytic_value_body_diameter_mm(value, volts);
    let max_diameter = pitch * MAX_BODY_DIAMETER_PER_PITCH_MM;
    if from_value > max_diameter + 1e-6 {
        return Err(format!(
            "a {} mm body is too large for {pitch_code} lead pitch; choose a wider pitch or a smaller value",
            format_body_mm(from_value),
        ));
    }
    let diameter = from_value.max(pitch_l).max(pitch_w);
    Ok((pitch, diameter, diameter))
}

fn electrolytic_pitch_floor(code: &str) -> Result<(f64, f64, f64), String> {
    match code {
        "P2.0" => Ok((2.0, 5.0, 5.0)),
        "P2.5" => Ok((2.5, 6.3, 6.3)),
        "P3.5" => Ok((3.5, 8.0, 8.0)),
        "P5.0" => Ok((5.0, 10.0, 10.0)),
        _ => Err(format!("unknown electrolytic pitch {code}")),
    }
}

/// Typical radial can diameter at 16 V, scaled slightly for other voltage ratings.
fn electrolytic_value_body_diameter_mm(capacitance_f: f64, voltage_v: f64) -> f64 {
    // Microfarads from `capacitance_f / 1e-6` can sit slightly above a tier boundary (for example 1000 uF).
    let uf = (capacitance_f / 1e-6 * 1_000.0).round() / 1_000.0;
    let base = if uf < 4.7 {
        4.0
    } else if uf < 22.0 {
        5.0
    } else if uf < 100.0 {
        6.3
    } else if uf < 330.0 {
        8.0
    } else if uf <= 1_000.0 {
        10.0
    } else if uf < 2_200.0 {
        12.5
    } else {
        16.0
    };
    let volts = voltage_v.clamp(4.0, 100.0);
    let scale = (volts / 16.0).powf(0.25);
    base * scale
}

fn voltage_volts(rating: &str) -> Result<f64, String> {
    let slug = voltage_slug(rating)?;
    let numeric: String = slug
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if numeric.is_empty() {
        return Err("voltage rating must include a number".into());
    }
    numeric
        .parse::<f64>()
        .map_err(|_| "voltage rating must include a number".into())
}

fn format_body_mm(mm: f64) -> String {
    let rounded = (mm * 10.0).round() / 10.0;
    if (rounded.fract()).abs() < 1e-6 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

fn tantalum_key(case: &str) -> Result<PackageKey, String> {
    let (length, width) = match case {
        "A" => (3.2, 1.6),
        "B" => (3.5, 2.8),
        "C" => (6.0, 3.2),
        "D" => (7.3, 4.3),
        _ => return Err(format!("unknown tantalum case {case}")),
    };
    Ok(PackageKey {
        family: PackageFamily::Chip,
        pin_count: 2,
        pitch_mm: 0.0,
        body_length_mm: length,
        body_width_mm: width,
        lead_span_mm: 0.0,
        exposed_pad_mm: 0.0,
        height_mm: 0.0,
        courtyard_half_x: None,
        courtyard_half_y: None,
    })
}

/// Formats a capacitance in farads for symbol and name labels.
/// After rounding in nanofarads, values at or above 1000 nF roll up to microfarads.
fn value_label_farads(value: f64) -> String {
    if value >= 1e-6 {
        format_microfarads_label(value / 1e-6)
    } else if value >= 1e-9 {
        let nf = value / 1e-9;
        let number = (nf * 100.0).round() / 100.0;
        if number >= 1000.0 {
            format_microfarads_label(number / 1000.0)
        } else {
            format!("{number} nF")
        }
    } else {
        format!("{:.0} pF", value / 1e-12)
    }
}

/// Drop the generic pin 1 silk circle; polarity uses the plus mark on the positive pad.
fn strip_default_pin1_silk_dot(footprint: &mut FootprintDefinition) {
    footprint.graphics.retain(|g| {
        !matches!(
            g,
            Graphic::Circle {
                layer,
                fill,
                ..
            } if layer == SILK && fill.is_empty()
        )
    });
}

fn format_microfarads_label(uf: f64) -> String {
    if (uf.fract()).abs() < 1e-6 {
        format!("{uf:.0} uF")
    } else {
        format!("{} uF", (uf * 100.0).round() / 100.0)
    }
}

fn fab_bounds(footprint: &FootprintDefinition) -> Option<(f64, f64, f64, f64)> {
    const FAB: &str = "F.Fab";
    for graphic in &footprint.graphics {
        if let Graphic::Rectangle {
            start, end, layer, ..
        } = graphic
            && layer == FAB
        {
            return Some((
                start.x.min(end.x),
                start.y.min(end.y),
                start.x.max(end.x),
                start.y.max(end.y),
            ));
        }
    }
    None
}

fn apply_positive_mark(
    footprint: &mut FootprintDefinition,
    positive_pad: &str,
) -> Result<(), String> {
    let pad = footprint
        .pads
        .iter()
        .find(|p| p.number == positive_pad)
        .ok_or_else(|| "footprint is missing the positive pad".to_string())?;
    let (cx, cy) = (pad.position.x, pad.position.y);
    let mark_offset = PLUS_MARK_BODY_CLEARANCE_MM + PLUS_MARK_ARM_MM;
    let half_w = pad.size.x / 2.0;
    let pad_outer_x = if cx >= 0.0 { cx + half_w } else { cx - half_w };
    let mark_x = if let Some((min_x, _, max_x, _)) = fab_bounds(footprint) {
        if cx >= 0.0 {
            (max_x + mark_offset).max(pad_outer_x + mark_offset)
        } else {
            (min_x - mark_offset).min(pad_outer_x - mark_offset)
        }
    } else if cx >= 0.0 {
        pad_outer_x + mark_offset
    } else {
        pad_outer_x - mark_offset
    };
    footprint.graphics.push(Graphic::Line {
        start: Point::new(mark_x, cy - PLUS_MARK_ARM_MM),
        end: Point::new(mark_x, cy + PLUS_MARK_ARM_MM),
        width: PLUS_MARK_STROKE_MM,
        layer: SILK.into(),
    });
    footprint.graphics.push(Graphic::Line {
        start: Point::new(mark_x - PLUS_MARK_ARM_MM, cy),
        end: Point::new(mark_x + PLUS_MARK_ARM_MM, cy),
        width: PLUS_MARK_STROKE_MM,
        layer: SILK.into(),
    });
    if let Some(pad) = footprint.pads.iter_mut().find(|p| p.number == positive_pad) {
        pad.shape = "chamfered".into();
        pad.roundrect_ratio = None;
        pad.chamfer = Some(PadChamfer {
            ratio: 0.3,
            corners: ChamferCorners {
                top_left: cx < 0.0,
                top_right: cx >= 0.0,
                bottom_left: false,
                bottom_right: false,
            },
        });
    }
    expand_courtyard_to_fit(footprint);
    Ok(())
}

fn polar_cap_symbol(
    name: &str,
    value: &str,
    description: &str,
    kind_words: &str,
    pinout: &PolarCapPinout,
) -> Result<SymbolDefinition, String> {
    let pins = vec![
        symbol_pin("1", pinout.pin1_name, -5.08, 0.0, 0.0),
        symbol_pin("2", pinout.pin2_name, 5.08, 0.0, 180.0),
    ];
    let mut graphics = cap_body_graphics();
    graphics.push(sym_line((-2.54, 0.0), (-0.508, 0.0)));
    graphics.push(sym_line((0.508, 0.0), (2.54, 0.0)));
    if pinout.pin1_name == "+" {
        graphics.extend(plus_mark((-1.27, -1.8)));
    } else {
        graphics.extend(plus_mark((1.27, -1.8)));
    }
    let keywords = format!("{kind_words} {GENERIC_KEYWORD}");
    let symbol = SymbolDefinition {
        name: name.to_owned(),
        reference: "C".into(),
        value: value.into(),
        description: description.into(),
        keywords,
        footprint: name.to_owned(),
        set: String::new(),
        pins,
        graphics,
        extends: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    symbol
        .validate()
        .map_err(|e| format!("the generated symbol is not usable: {e}"))?;
    Ok(symbol)
}

fn symbol_pin(number: &str, name: &str, x: f64, y: f64, angle: f64) -> SymbolPin {
    SymbolPin {
        number: number.into(),
        name: name.into(),
        position: Point::new(x, y),
        angle,
        length: 2.54,
        electrical_type: "passive".into(),
        unit: 1,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    }
}

fn sym_line(a: (f64, f64), b: (f64, f64)) -> UnitGraphic {
    UnitGraphic {
        unit: 1,
        body_style: 1,
        primitive: Graphic::Line {
            start: Point::new(a.0, a.1),
            end: Point::new(b.0, b.1),
            width: 0.254,
            layer: String::new(),
        },
    }
}

fn cap_body_graphics() -> Vec<UnitGraphic> {
    vec![
        sym_line((-0.508, -2.032), (-0.508, 2.032)),
        UnitGraphic {
            unit: 1,
            body_style: 1,
            primitive: Graphic::Arc {
                start: Point::new(0.508, -2.032),
                mid: Point::new(1.778, 0.0),
                end: Point::new(0.508, 2.032),
                width: 0.254,
                layer: String::new(),
            },
        },
    ]
}

fn plus_mark(center: (f64, f64)) -> Vec<UnitGraphic> {
    let (cx, cy) = center;
    vec![
        sym_line((cx, cy - 0.5), (cx, cy + 0.5)),
        sym_line((cx - 0.5, cy), (cx + 0.5, cy)),
    ]
}

/// True when every symbol pin number matches a footprint pad for this part.
pub fn pins_match_pads(part: &GeneratedPolarCap) -> bool {
    if part.symbol.pins.len() != 2 || part.footprint.pads.len() != 2 {
        return false;
    }
    let map = auto_fill(&part.symbol, &part.footprint);
    if !validate_pin_pad_map(&part.symbol, &part.footprint, &map).is_empty() {
        return false;
    }
    let pads: std::collections::BTreeSet<&str> = part
        .footprint
        .pads
        .iter()
        .map(|p| p.number.as_str())
        .collect();
    part.symbol
        .pins
        .iter()
        .all(|p| pads.contains(p.number.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Graphic;
    use crate::footprint_check::{FindingSeverity, check_footprint};

    fn has_pin1_silk_dot(footprint: &FootprintDefinition) -> bool {
        footprint.graphics.iter().any(|g| {
            matches!(
                g,
                Graphic::Circle {
                    layer,
                    fill,
                    ..
                } if layer == SILK && fill.is_empty()
            )
        })
    }

    fn negative_pad_for_pinout(pinout: &PolarCapPinout) -> &'static str {
        if pinout.positive_pad == "1" { "2" } else { "1" }
    }

    fn pad_has_chamfer(footprint: &FootprintDefinition, pad_number: &str) -> bool {
        footprint
            .pads
            .iter()
            .any(|p| p.number == pad_number && p.chamfer.is_some())
    }

    #[test]
    fn positive_pad_2_parts_drop_the_pin1_dot_and_keep_polarity_on_the_positive_pad()
    -> Result<(), String> {
        let pinout = pinout_by_id("positive_pad_2").ok_or("positive_pad_2 missing")?;
        let negative = negative_pad_for_pinout(pinout);
        let electrolytic = generate_electrolytic(10e-6, "16 V", "P2.5", pinout.id)?;
        let tantalum = generate_tantalum(2.2e-6, "10 V", "B", pinout.id)?;
        for part in [&electrolytic, &tantalum] {
            assert!(
                !has_pin1_silk_dot(&part.footprint),
                "{} still draws a pin 1 silk dot",
                part.generic_name
            );
            assert!(
                !pad_has_chamfer(&part.footprint, negative),
                "{} chamfers the negative pad like a polarity mark",
                part.generic_name
            );
            assert!(positive_pad_marked(&part.footprint, pinout.positive_pad));
        }
        Ok(())
    }

    fn positive_pad_marked(footprint: &FootprintDefinition, positive_pad: &str) -> bool {
        footprint
            .pads
            .iter()
            .any(|p| p.number == positive_pad && p.chamfer.is_some())
    }

    #[test]
    fn every_electrolytic_pinout_maps_symbol_pins_to_radial_pads() -> Result<(), String> {
        for pitch in ELECTROLYTIC_PITCHES {
            for pinout in offered_pinouts() {
                let part = generate_electrolytic(10e-6, "16 V", pitch, pinout.id)?;
                assert!(pins_match_pads(&part), "{}", part.generic_name);
                assert!(positive_pad_marked(&part.footprint, pinout.positive_pad));
                assert!(part.symbol.keywords.contains("generic"));
            }
        }
        Ok(())
    }

    #[test]
    fn every_tantalum_pinout_maps_symbol_pins_to_chip_pads() -> Result<(), String> {
        for case in TANTALUM_CASES {
            for pinout in offered_pinouts() {
                let part = generate_tantalum(2.2e-6, "10 V", case, pinout.id)?;
                assert!(pins_match_pads(&part), "{}", part.generic_name);
                assert!(positive_pad_marked(&part.footprint, pinout.positive_pad));
            }
        }
        Ok(())
    }

    #[test]
    fn a_fractional_nanofarad_value_shows_on_the_symbol_not_whole_nf() -> Result<(), String> {
        let part = generate_tantalum(4.7e-9, "10 V", "A", POLAR_CAP_PINOUTS[0].id)?;
        assert_eq!(part.symbol.value, "4.7 nF");
        Ok(())
    }

    #[test]
    fn a_fractional_microfarad_value_shows_on_the_symbol_without_trailing_zero()
    -> Result<(), String> {
        let part = generate_electrolytic(4.7e-6, "16 V", "P2.5", POLAR_CAP_PINOUTS[0].id)?;
        assert_eq!(part.symbol.value, "4.7 uF");
        assert_eq!(value_label_farads(4.7e-6), "4.7 uF");
        Ok(())
    }

    #[test]
    fn a_whole_microfarad_value_shows_on_the_symbol_without_decimals() -> Result<(), String> {
        let part = generate_electrolytic(10e-6, "16 V", "P2.5", POLAR_CAP_PINOUTS[0].id)?;
        assert_eq!(part.symbol.value, "10 uF");
        assert_eq!(value_label_farads(10e-6), "10 uF");
        Ok(())
    }

    #[test]
    fn a_finer_microfarad_value_keeps_up_to_two_decimals_like_nanofarads() {
        assert_eq!(value_label_farads(2.25e-6), "2.25 uF");
        assert_eq!(value_label_farads(1.234e-6), "1.23 uF");
        assert_eq!(value_label_farads(1.236e-6), "1.24 uF");
    }

    #[test]
    fn a_value_just_under_one_microfarad_reads_one_microfarad_not_one_thousand_nanofarads() {
        assert_eq!(value_label_farads(999.999e-9), "1 uF");
    }

    #[test]
    fn nine_hundred_ninety_nine_nanofarads_stay_in_nanofarads() {
        assert_eq!(value_label_farads(999e-9), "999 nF");
    }

    #[test]
    fn rounded_nanofarads_on_each_side_of_the_microfarad_threshold_use_the_expected_unit() {
        assert_eq!(value_label_farads(999.99e-9), "999.99 nF");
        assert_eq!(value_label_farads(999.995e-9), "1 uF");
    }

    #[test]
    fn a_bad_voltage_rating_is_refused() {
        assert!(generate_electrolytic(1e-6, "", "P2.5", POLAR_CAP_PINOUTS[0].id).is_err());
        assert!(generate_tantalum(1e-6, "   ", "A", POLAR_CAP_PINOUTS[0].id).is_err());
    }

    #[test]
    fn a_capacitance_outside_range_is_refused() {
        assert!(generate_electrolytic(1e-12, "25 V", "P2.5", POLAR_CAP_PINOUTS[0].id).is_err());
        assert!(generate_tantalum(1e-1, "25 V", "A", POLAR_CAP_PINOUTS[0].id).is_err());
    }

    #[test]
    fn an_unknown_pinout_is_refused() {
        assert!(generate_electrolytic(1e-6, "16 V", "P2.5", "missing").is_err());
    }

    #[test]
    fn a_sixteen_volt_part_name_has_one_v_suffix() -> Result<(), String> {
        let part = generate_electrolytic(10e-6, "16 V", "P2.5", POLAR_CAP_PINOUTS[0].id)?;
        assert!(part.generic_name.contains("16V"), "{}", part.generic_name);
        assert!(!part.generic_name.contains("16VV"), "{}", part.generic_name);
        let tant = generate_tantalum(2.2e-6, "16 V", "A", POLAR_CAP_PINOUTS[0].id)?;
        assert!(tant.generic_name.contains("16V"), "{}", tant.generic_name);
        assert!(!tant.generic_name.contains("16VV"), "{}", tant.generic_name);
        Ok(())
    }

    #[test]
    fn the_part_name_includes_the_pinout_so_two_choices_stay_distinct() -> Result<(), String> {
        let a = generate_electrolytic(10e-6, "16 V", "P2.5", POLAR_CAP_PINOUTS[0].id)?;
        let b = generate_electrolytic(10e-6, "16 V", "P2.5", POLAR_CAP_PINOUTS[1].id)?;
        assert_ne!(a.generic_name, b.generic_name);
        assert!(a.generic_name.ends_with(POLAR_CAP_PINOUTS[0].id));
        assert!(b.generic_name.ends_with(POLAR_CAP_PINOUTS[1].id));
        Ok(())
    }

    const BODY_INSET_MM: f64 = 0.05;

    fn fab_inner(footprint: &FootprintDefinition) -> Option<(Point, Point)> {
        const FAB: &str = "F.Fab";
        for graphic in &footprint.graphics {
            if let Graphic::Rectangle {
                start, end, layer, ..
            } = graphic
                && layer == FAB
            {
                let min = Point::new(start.x.min(end.x), start.y.min(end.y));
                let max = Point::new(start.x.max(end.x), start.y.max(end.y));
                let inner_min = Point::new(min.x + BODY_INSET_MM, min.y + BODY_INSET_MM);
                let inner_max = Point::new(max.x - BODY_INSET_MM, max.y - BODY_INSET_MM);
                if inner_min.x < inner_max.x && inner_min.y < inner_max.y {
                    return Some((inner_min, inner_max));
                }
            }
        }
        None
    }

    fn silk_plus_segments(footprint: &FootprintDefinition) -> Vec<(Point, Point)> {
        const SILK: &str = "F.SilkS";
        let mut lines = Vec::new();
        for graphic in &footprint.graphics {
            if let Graphic::Line {
                start, end, layer, ..
            } = graphic
                && layer == SILK
            {
                lines.push((*start, *end));
            }
        }
        for i in 0..lines.len() {
            for j in (i + 1)..lines.len() {
                if segments_form_plus_sign(lines[i], lines[j]) {
                    return vec![lines[i], lines[j]];
                }
            }
        }
        vec![]
    }

    fn segments_form_plus_sign(a: (Point, Point), b: (Point, Point)) -> bool {
        let (a0, a1) = a;
        let (b0, b1) = b;
        let dxa = a1.x - a0.x;
        let dya = a1.y - a0.y;
        let dxb = b1.x - b0.x;
        let dyb = b1.y - b0.y;
        let ax = dxa.abs();
        let ay = dya.abs();
        let bx = dxb.abs();
        let by = dyb.abs();
        if !((ax > ay && bx < by) || (ay > ax && by < bx)) {
            return false;
        }
        let denom = dxa * dyb - dya * dxb;
        if denom.abs() < 1e-9 {
            return false;
        }
        let t = ((b0.x - a0.x) * dyb - (b0.y - a0.y) * dxb) / denom;
        let u = ((b0.x - a0.x) * dya - (b0.y - a0.y) * dxa) / denom;
        (0.12..=0.88).contains(&t) && (0.12..=0.88).contains(&u)
    }

    fn point_in_rect(p: Point, min: Point, max: Point) -> bool {
        p.x >= min.x && p.x <= max.x && p.y >= min.y && p.y <= max.y
    }

    fn segment_has_part_inside_rect(a: Point, b: Point, min: Point, max: Point) -> bool {
        if point_in_rect(a, min, max) || point_in_rect(b, min, max) {
            return true;
        }
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        let sides = [
            (-dx, a.x - min.x),
            (dx, max.x - a.x),
            (-dy, a.y - min.y),
            (dy, max.y - a.y),
        ];
        for (p, q) in sides {
            if p.abs() < 1e-12 {
                if q < 0.0 {
                    return false;
                }
            } else {
                let t = q / p;
                if p < 0.0 {
                    if t > t1 {
                        return false;
                    }
                    t0 = t0.max(t);
                } else if t < t0 {
                    return false;
                } else {
                    t1 = t1.min(t);
                }
            }
        }
        t1 - t0 > 1e-9
    }

    fn plus_mark_hidden_under_body(footprint: &FootprintDefinition) -> bool {
        let Some((inner_min, inner_max)) = fab_inner(footprint) else {
            return false;
        };
        let segments = silk_plus_segments(footprint);
        if segments.len() != 2 {
            return true;
        }
        segments
            .iter()
            .any(|(a, b)| segment_has_part_inside_rect(*a, *b, inner_min, inner_max))
    }

    fn footprint_with_crossing_plus_mark() -> FootprintDefinition {
        const FAB: &str = "F.Fab";
        let graphics = vec![
            Graphic::Rectangle {
                start: Point::new(-2.0, -2.0),
                end: Point::new(2.0, 2.0),
                width: 0.1,
                fill: String::new(),
                layer: FAB.into(),
            },
            Graphic::Line {
                start: Point::new(2.2, -PLUS_MARK_ARM_MM),
                end: Point::new(2.2, PLUS_MARK_ARM_MM),
                width: PLUS_MARK_STROKE_MM,
                layer: SILK.into(),
            },
            Graphic::Line {
                start: Point::new(1.85, 0.0),
                end: Point::new(2.55, 0.0),
                width: PLUS_MARK_STROKE_MM,
                layer: SILK.into(),
            },
        ];
        FootprintDefinition {
            name: "test_crossing_plus".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![],
            graphics,
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        }
    }

    fn footprint_errors(part: &GeneratedPolarCap) -> Vec<String> {
        check_footprint(&part.footprint)
            .into_iter()
            .filter(|f| f.severity == FindingSeverity::Error)
            .map(|f| f.code.clone())
            .collect()
    }

    #[test]
    fn one_thousand_microfarad_on_default_pitch_generates() -> Result<(), String> {
        let (_, body_l, body_w) = electrolytic_land_dims(1000e-6, "16 V", "P2.5")?;
        assert!(body_l <= 10.0 + 1e-6, "body length was {body_l}");
        assert_eq!(body_l, body_w);
        generate_electrolytic(1000e-6, "16 V", "P2.5", POLAR_CAP_PINOUTS[0].id)?;
        Ok(())
    }

    #[test]
    fn a_plus_stroke_with_one_end_outside_but_crossing_the_body_is_hidden() {
        let footprint = footprint_with_crossing_plus_mark();
        let segments = silk_plus_segments(&footprint);
        assert_eq!(
            segments.len(),
            2,
            "fixture strokes must be recognised as a plus sign"
        );
        assert!(
            plus_mark_hidden_under_body(&footprint),
            "a plus stroke that crosses the fab body should count as hidden"
        );
    }

    #[test]
    fn every_electrolytic_plus_mark_sits_outside_the_body() -> Result<(), String> {
        for pitch in ELECTROLYTIC_PITCHES {
            for pinout in offered_pinouts() {
                let part = generate_electrolytic(10e-6, "16 V", pitch, pinout.id)?;
                assert!(
                    !plus_mark_hidden_under_body(&part.footprint),
                    "{}",
                    part.generic_name
                );
            }
        }
        Ok(())
    }

    #[test]
    fn multi_millifarad_on_p2_0_body_not_pitch_only_small() -> Result<(), String> {
        let err = generate_electrolytic(2.2e-3, "16 V", "P2.0", POLAR_CAP_PINOUTS[0].id);
        assert!(
            err.is_err(),
            "a multi-millifarad part on P2.0 should not get a pitch-only small body"
        );
        let part = generate_electrolytic(2.2e-3, "16 V", "P5.0", POLAR_CAP_PINOUTS[0].id)?;
        let (_, body_l, _) = electrolytic_land_dims(2.2e-3, "16 V", "P5.0")?;
        assert!(body_l > 10.0, "body length was {body_l}");
        assert!(part.parameters.contains_key("body_length_mm"));
        Ok(())
    }

    #[test]
    fn invalid_value_pitch_voltage_combo_refused_or_warned() {
        assert!(
            generate_electrolytic(4.7e-3, "16 V", "P2.0", POLAR_CAP_PINOUTS[0].id).is_err(),
            "4.7 mF on the narrowest pitch should be refused"
        );
    }

    #[test]
    fn every_generated_polar_cap_passes_footprint_check() -> Result<(), String> {
        for pitch in ELECTROLYTIC_PITCHES {
            for pinout in offered_pinouts() {
                let part = generate_electrolytic(10e-6, "16 V", pitch, pinout.id)?;
                let errs = footprint_errors(&part);
                assert!(errs.is_empty(), "{}: {errs:?}", part.generic_name);
            }
        }
        for case in TANTALUM_CASES {
            for pinout in offered_pinouts() {
                let part = generate_tantalum(2.2e-6, "10 V", case, pinout.id)?;
                let errs = footprint_errors(&part);
                assert!(errs.is_empty(), "{}: {errs:?}", part.generic_name);
            }
        }
        Ok(())
    }

    #[test]
    fn cans_much_wider_than_the_lead_pitch_pass_footprint_check() -> Result<(), String> {
        for (value, pitch) in [(1000e-6, "P2.5"), (1000e-6, "P3.5"), (2.2e-3, "P5.0")] {
            for pinout in offered_pinouts() {
                let part = generate_electrolytic(value, "16 V", pitch, pinout.id)?;
                let errs = footprint_errors(&part);
                assert!(errs.is_empty(), "{}: {errs:?}", part.generic_name);
            }
        }
        Ok(())
    }
}
