//! LED and TVS generators: footprint, symbol and generic name from ratings.
//!
//! # Rules
//! - Chip LEDs use the same imperial sizes as chip passives: 0402, 0603, 0805, 1206.
//! - TVS parts use the `sod_tvs` land pattern with explicit pad pitch per package code.
//! - Pinouts are chosen by name; symbol pin numbers always match their footprint pads.
//! - Ratings are stored as entered; nothing is guessed.
//!
//! # Dependencies
//! - crates/library/src/ipc7351.rs (`generate_footprint_from_key`)
//! - crates/library/src/footprint_generate.rs (`generate_footprint`)
//! - crates/library/src/pin_pad_map.rs (`auto_fill`, `validate_pin_pad_map`)
//!
//! # Do not
//! - Invent a manufacturer part number; parts are marked generic in keywords.

use crate::footprint_generate::{LandPatternDensity, LandPatternParams, generate_footprint};
use crate::ipc7351::generate_footprint_from_key;
use crate::pin_pad_map::{auto_fill, validate_pin_pad_map};
use crate::{
    ChamferCorners, FootprintDefinition, Graphic, PackageFamily, PackageKey, PadChamfer,
    SymbolDefinition, SymbolPin, UnitGraphic,
};
use pcbcraft_geom::Point;
use std::collections::BTreeMap;

const SILK: &str = "F.SilkS";
const GENERIC_KEYWORD: &str = "generic generated";

/// Which generator card is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedTvsKind {
    /// Chip LED generator card.
    Led,
    /// TVS diode generator card.
    Tvs,
}

/// TVS conduction topology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TvsTopology {
    /// Clamps in one direction.
    OneWay,
    /// Clamps in both directions.
    TwoWay,
}

/// Allowed LED chip sizes.
pub const LED_PACKAGES: [&str; 4] = ["0402", "0603", "0805", "1206"];

/// Allowed TVS package codes.
pub const TVS_PACKAGES: [&str; 3] = ["SOD-123", "SOD-323", "SMA"];

/// A named pin to pad assignment for two terminal polar parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolarPinout {
    /// Stable id used in forms and saved parameters.
    pub id: &'static str,
    /// Symbol name for pin 1.
    pub pin1_name: &'static str,
    /// Symbol name for pin 2.
    pub pin2_name: &'static str,
    /// Footprint pad number for the cathode, or empty when symmetric.
    pub cathode_pad: &'static str,
}

/// Every polar pinout the generator offers.
pub const POLAR_PINOUTS: [PolarPinout; 2] = [
    PolarPinout {
        id: "cathode_pad_2",
        pin1_name: "A",
        pin2_name: "K",
        cathode_pad: "2",
    },
    PolarPinout {
        id: "cathode_pad_1",
        pin1_name: "K",
        pin2_name: "A",
        cathode_pad: "1",
    },
];

/// Symmetric two terminal pinout for bidirectional TVS parts.
pub const SYMMETRIC_PINOUT: PolarPinout = PolarPinout {
    id: "symmetric",
    pin1_name: "1",
    pin2_name: "2",
    cathode_pad: "",
};

/// One generated LED or TVS with symbol and footprint.
#[derive(Clone, Debug)]
pub struct GeneratedLedTvs {
    /// Generic part name such as GEN-LED-0603-GREEN-cathode_pad_2.
    pub generic_name: String,
    /// Land pattern for the chosen package.
    pub footprint: FootprintDefinition,
    /// Schematic symbol with pins aligned to the footprint.
    pub symbol: SymbolDefinition,
    /// Value field text such as a colour or standoff voltage.
    pub value: String,
    /// Extra fields stored on the placed part.
    pub parameters: BTreeMap<String, String>,
    /// Id of the pinout used to build the part.
    pub pinout_id: &'static str,
}

/// Return the pinout with this id, if it is valid for this kind and topology.
pub fn pinout_by_id(
    kind: LedTvsKind,
    topology: TvsTopology,
    id: &str,
) -> Option<&'static PolarPinout> {
    match kind {
        LedTvsKind::Led => POLAR_PINOUTS.iter().find(|p| p.id == id),
        LedTvsKind::Tvs => match topology {
            TvsTopology::OneWay => POLAR_PINOUTS.iter().find(|p| p.id == id),
            TvsTopology::TwoWay => {
                if id == SYMMETRIC_PINOUT.id {
                    Some(&SYMMETRIC_PINOUT)
                } else {
                    None
                }
            }
        },
    }
}

/// List pinouts offered for this kind and TVS topology.
pub fn offered_pinouts(kind: LedTvsKind, topology: TvsTopology) -> Vec<&'static PolarPinout> {
    match kind {
        LedTvsKind::Led => POLAR_PINOUTS.iter().collect(),
        LedTvsKind::Tvs => match topology {
            TvsTopology::OneWay => POLAR_PINOUTS.iter().collect(),
            TvsTopology::TwoWay => vec![&SYMMETRIC_PINOUT],
        },
    }
}

/// Generate a chip LED.
pub fn generate_led(
    colour_label: &str,
    colour_id: &str,
    package: &str,
    pinout_id: &str,
) -> Result<GeneratedLedTvs, String> {
    let colour_label = colour_label.trim();
    if colour_label.is_empty() || colour_label.len() > 32 {
        return Err("colour must be 1 to 32 characters".into());
    }
    let colour_id = colour_id.trim();
    if colour_id.is_empty() || colour_id.len() > 32 {
        return Err("colour id must be 1 to 32 characters".into());
    }
    let pinout = pinout_by_id(LedTvsKind::Led, TvsTopology::OneWay, pinout_id)
        .ok_or_else(|| "choose a pinout from the list".to_string())?;
    let key = chip_key(package)?;
    let slug = colour_slug(colour_id);
    let generic_name = format!("GEN-LED-{package}-{slug}-{}", pinout.id);
    let mut footprint =
        generate_footprint_from_key(&key, LandPatternDensity::Nominal, &generic_name)?;
    footprint.name.clone_from(&generic_name);
    strip_default_pin1_silk_dot(&mut footprint);
    apply_cathode_mark(&mut footprint, pinout.cathode_pad)?;
    let symbol = polar_symbol(
        &generic_name,
        "D",
        colour_label,
        "Generic light-emitting diode",
        "led generic",
        pinout,
        SchematicBody::Led,
    )?;
    let mut parameters = BTreeMap::new();
    parameters.insert("colour".into(), colour_id.into());
    parameters.insert("package".into(), package.into());
    Ok(GeneratedLedTvs {
        generic_name,
        footprint,
        symbol,
        value: colour_label.into(),
        parameters,
        pinout_id: pinout.id,
    })
}

/// Generate a TVS diode.
pub fn generate_tvs(
    standoff_v: f64,
    topology: TvsTopology,
    package: &str,
    pinout_id: &str,
) -> Result<GeneratedLedTvs, String> {
    if !standoff_v.is_finite() || standoff_v <= 0.0 || standoff_v > 500.0 {
        return Err("standoff voltage must be greater than 0 and at most 500 volts".into());
    }
    let pinout = pinout_by_id(LedTvsKind::Tvs, topology, pinout_id)
        .ok_or_else(|| "choose a pinout from the list".to_string())?;
    let land = tvs_land(package)?;
    let ways = match topology {
        TvsTopology::OneWay => "1W",
        TvsTopology::TwoWay => "2W",
    };
    let generic_name = format!(
        "GEN-TVS-{package}-{}V-{ways}-{}",
        standoff_label(standoff_v),
        pinout.id
    );
    let params = LandPatternParams {
        name: generic_name.clone(),
        body_length: land.body_length,
        body_width: land.body_width,
        pitch: land.pad_pitch,
        lead_width: land.pad_length,
        row_spacing: land.pad_width,
        ..LandPatternParams::default()
    };
    let mut footprint = generate_footprint("sod_tvs", LandPatternDensity::Nominal, &params)?;
    footprint.name.clone_from(&generic_name);
    strip_default_pin1_silk_dot(&mut footprint);
    if topology == TvsTopology::OneWay {
        apply_cathode_mark(&mut footprint, pinout.cathode_pad)?;
    }
    let value = format!("{standoff} V TVS", standoff = standoff_label(standoff_v));
    let description = match topology {
        TvsTopology::OneWay => "Generic unidirectional TVS, no manufacturer part number",
        TvsTopology::TwoWay => "Generic bidirectional TVS, no manufacturer part number",
    };
    let body = match topology {
        TvsTopology::OneWay => SchematicBody::PlainDiode,
        TvsTopology::TwoWay => SchematicBody::Box,
    };
    let symbol = polar_symbol(
        &generic_name,
        "D",
        &value,
        description,
        "tvs generic diode",
        pinout,
        body,
    )?;
    let mut parameters = BTreeMap::new();
    parameters.insert("standoff_v".into(), standoff_label(standoff_v));
    parameters.insert("package".into(), package.into());
    parameters.insert(
        "topology".into(),
        match topology {
            TvsTopology::OneWay => "one_way".into(),
            TvsTopology::TwoWay => "two_way".into(),
        },
    );
    Ok(GeneratedLedTvs {
        generic_name,
        footprint,
        symbol,
        value,
        parameters,
        pinout_id: pinout.id,
    })
}

fn standoff_label(v: f64) -> String {
    let mut s = format!("{v:.2}");
    while s.contains('.') && (s.ends_with('0') || s.ends_with('.')) {
        s.pop();
    }
    s
}

fn colour_slug(colour: &str) -> String {
    colour
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(8)
        .collect()
}

fn chip_key(code: &str) -> Result<PackageKey, String> {
    let (length, width) = match code {
        "0402" => (1.0, 0.5),
        "0603" => (1.6, 0.8),
        "0805" => (2.0, 1.25),
        "1206" => (3.2, 1.6),
        _ => return Err(format!("unknown chip size {code}")),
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

/// Nominal land pattern for a named TVS package (millimetres).
struct TvsLand {
    body_length: f64,
    body_width: f64,
    pad_pitch: f64,
    pad_length: f64,
    pad_width: f64,
}

fn tvs_land(package: &str) -> Result<TvsLand, String> {
    match package {
        // Nexperia SOD323 package information, 27 May 2022, Fig. 2 sod323_fr reflow footprint.
        // Body D/E nominal 1.7 mm x 1.25 mm; Cu pads 0.6 mm x 0.5 mm; land pitch 2.1 mm.
        // https://assets.nexperia.com/documents/package-information/SOD323.pdf
        "SOD-323" => Ok(TvsLand {
            body_length: 1.7,
            body_width: 1.25,
            pad_pitch: 2.1,
            pad_length: 0.6,
            pad_width: 0.5,
        }),
        // Nexperia SOD123 package information, 27 May 2022, Fig. 2 sod123_fr reflow footprint.
        // Body length D 2.55 to 2.80 mm (midpoint 2.675); width E 1.5 to 1.7 mm; e pitch 3.27 mm;
        // Cu pads 0.81 mm x 1.12 mm.
        // https://assets.nexperia.com/documents/package-information/SOD123.pdf
        "SOD-123" => Ok(TvsLand {
            body_length: 2.675,
            body_width: 1.6,
            pad_pitch: 3.27,
            pad_length: 0.81,
            pad_width: 1.12,
        }),
        // Diodes Incorporated DO-214AC package file, 2019-10-14, outline and suggested pad layout.
        // Body length E 3.99 to 4.75 mm (midpoint 4.37); width D 2.40 to 2.83 mm (midpoint 2.615);
        // pads G gap 1.6 mm, X 2.0 mm along axis, Y 2.1 mm across; pitch G + X = 3.6 mm.
        // https://www.diodes.com/assets/Package-Files/DO-214AC.pdf
        "SMA" => Ok(TvsLand {
            body_length: 4.37,
            body_width: 2.615,
            pad_pitch: 3.6,
            pad_length: 2.0,
            pad_width: 2.1,
        }),
        _ => Err(format!("unknown TVS package {package}")),
    }
}

/// Drop the generic pin-1 silk dot; these parts use the cathode bar or no polarity mark.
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

fn courtyard_half_extents(footprint: &FootprintDefinition) -> Option<(f64, f64)> {
    footprint.graphics.iter().find_map(|g| {
        if let Graphic::Rectangle {
            start, end, layer, ..
        } = g
            && layer == "pcbcraft.courtyard"
        {
            Some(((end.x - start.x).abs() / 2.0, (end.y - start.y).abs() / 2.0))
        } else {
            None
        }
    })
}

fn apply_cathode_mark(
    footprint: &mut FootprintDefinition,
    cathode_pad: &str,
) -> Result<(), String> {
    if cathode_pad.is_empty() {
        return Ok(());
    }
    let pad = footprint
        .pads
        .iter()
        .find(|p| p.number == cathode_pad)
        .ok_or_else(|| "footprint is missing the cathode pad".to_string())?;
    let (cx, cy) = (pad.position.x, pad.position.y);
    let half_w = pad.size.x / 2.0;
    let half_h = pad.size.y / 2.0;
    let inset = 0.1;
    let (courtyard_hx, _) = courtyard_half_extents(footprint)
        .ok_or("footprint is missing a courtyard rectangle before the cathode mark")?;
    let line_x = if cx >= 0.0 {
        (cx + half_w + 0.25).min(courtyard_hx - inset)
    } else {
        (cx - half_w - 0.25).max(-courtyard_hx + inset)
    };
    footprint.graphics.push(Graphic::Line {
        start: Point::new(line_x, cy - half_h),
        end: Point::new(line_x, cy + half_h),
        width: 0.2,
        layer: SILK.into(),
    });
    if let Some(pad) = footprint.pads.iter_mut().find(|p| p.number == cathode_pad) {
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
    Ok(())
}

#[derive(Clone, Copy)]
enum SchematicBody {
    Led,
    PlainDiode,
    Box,
}

fn polar_symbol(
    name: &str,
    reference: &str,
    value: &str,
    description: &str,
    kind_words: &str,
    pinout: &PolarPinout,
    body: SchematicBody,
) -> Result<SymbolDefinition, String> {
    let cathode_left = pinout.cathode_pad == "1";
    let pins = vec![
        symbol_pin("1", pinout.pin1_name, -5.08, 0.0, 0.0),
        symbol_pin("2", pinout.pin2_name, 5.08, 0.0, 180.0),
    ];
    let mut graphics = match body {
        SchematicBody::Led => led_diode_graphics(cathode_left),
        SchematicBody::PlainDiode => plain_diode_graphics(cathode_left),
        SchematicBody::Box => vec![sym_rect((-1.27, -1.27), (1.27, 1.27))],
    };
    graphics.push(sym_line((-2.54, 0.0), (-1.27, 0.0)));
    graphics.push(sym_line((1.27, 0.0), (2.54, 0.0)));
    let keywords = format!("{kind_words} {GENERIC_KEYWORD}");
    let symbol = SymbolDefinition {
        name: name.to_owned(),
        reference: reference.into(),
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

fn sym_rect(a: (f64, f64), b: (f64, f64)) -> UnitGraphic {
    UnitGraphic {
        unit: 1,
        body_style: 1,
        primitive: Graphic::Rectangle {
            start: Point::new(a.0, a.1),
            end: Point::new(b.0, b.1),
            width: 0.254,
            fill: "background".into(),
            layer: String::new(),
        },
    }
}

fn led_diode_graphics(cathode_left: bool) -> Vec<UnitGraphic> {
    let (tip_x, bar_x, tri_a) = if cathode_left {
        (-1.27, -1.27, 1.27)
    } else {
        (1.27, 1.27, -1.27)
    };
    let mut out = vec![
        UnitGraphic {
            unit: 1,
            body_style: 1,
            primitive: Graphic::Polyline {
                points: vec![
                    Point::new(tri_a, -1.27),
                    Point::new(tri_a, 1.27),
                    Point::new(tip_x, 0.0),
                    Point::new(tri_a, -1.27),
                ],
                width: 0.254,
                fill: "none".into(),
                layer: String::new(),
            },
        },
        sym_line((bar_x, -1.27), (bar_x, 1.27)),
    ];
    let (arrow_a, arrow_b, arrow_c, arrow_d) = if cathode_left {
        ((0.0, -2.0), (-1.4, -3.4), (-1.2, -2.0), (-2.6, -3.4))
    } else {
        ((0.0, -2.0), (1.4, -3.4), (1.2, -2.0), (2.6, -3.4))
    };
    out.push(sym_line(arrow_a, arrow_b));
    out.push(sym_line(arrow_c, arrow_d));
    out
}

fn plain_diode_graphics(cathode_left: bool) -> Vec<UnitGraphic> {
    let (tip_x, bar_x, tri_a) = if cathode_left {
        (-1.27, -1.27, 1.27)
    } else {
        (1.27, 1.27, -1.27)
    };
    vec![
        UnitGraphic {
            unit: 1,
            body_style: 1,
            primitive: Graphic::Polyline {
                points: vec![
                    Point::new(tri_a, -1.27),
                    Point::new(tri_a, 1.27),
                    Point::new(tip_x, 0.0),
                    Point::new(tri_a, -1.27),
                ],
                width: 0.254,
                fill: "none".into(),
                layer: String::new(),
            },
        },
        sym_line((bar_x, -1.27), (bar_x, 1.27)),
    ]
}

/// True when every symbol pin number matches a footprint pad for this part.
pub fn pins_match_pads(part: &GeneratedLedTvs) -> bool {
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

    fn cathode_silk_bar_x(footprint: &FootprintDefinition) -> Option<f64> {
        cathode_silk_bar(footprint).map(|(x, _)| x)
    }

    fn cathode_silk_bar(footprint: &FootprintDefinition) -> Option<(f64, f64)> {
        footprint.graphics.iter().find_map(|g| {
            if let Graphic::Line {
                start,
                end,
                width,
                layer,
            } = g
                && layer == SILK
                && (width - 0.2).abs() < 1e-6
                && (start.x - end.x).abs() < 1e-6
            {
                Some((start.x, *width))
            } else {
                None
            }
        })
    }

    fn footprint_fab_half_length(footprint: &FootprintDefinition) -> Result<f64, String> {
        footprint
            .graphics
            .iter()
            .find_map(|g| {
                if let Graphic::Rectangle {
                    start, end, layer, ..
                } = g
                    && layer == "F.Fab"
                {
                    Some((end.x - start.x).abs() / 2.0)
                } else {
                    None
                }
            })
            .ok_or_else(|| "footprint is missing a fab rectangle".into())
    }

    fn cathode_pad_marked(footprint: &FootprintDefinition, cathode_pad: &str) -> bool {
        if cathode_pad.is_empty() {
            return true;
        }
        let Some(pad) = footprint.pads.iter().find(|p| p.number == cathode_pad) else {
            return false;
        };
        let chamfer = pad.chamfer.is_some();
        let bar = cathode_silk_bar_x(footprint);
        match bar {
            Some(bx) => chamfer && bx.signum() == pad.position.x.signum(),
            None => false,
        }
    }

    const LED_COLOURS: [&str; 5] = ["Red", "Green", "Blue", "Amber", "White"];

    fn pin_x(symbol: &SymbolDefinition, name: &str) -> Option<f64> {
        symbol
            .pins
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.position.x)
    }

    fn cathode_bar_x(symbol: &SymbolDefinition) -> Option<f64> {
        for g in &symbol.graphics {
            if let Graphic::Line {
                start, end, width, ..
            } = &g.primitive
                && (width - 0.254).abs() < 1e-6
                && (start.x - end.x).abs() < 1e-6
                && (start.y - end.y).abs() > 1.0
            {
                return Some(start.x);
            }
        }
        None
    }

    fn symbol_has_light_arrows(symbol: &SymbolDefinition) -> bool {
        symbol.graphics.iter().any(|g| {
            if let Graphic::Line { start, end, .. } = &g.primitive {
                start.y < -1.8 && end.y < -2.5
            } else {
                false
            }
        })
    }

    #[test]
    fn polar_footprints_drop_the_pin1_dot_and_keep_the_cathode_silk_bar() -> Result<(), String> {
        for pinout in offered_pinouts(LedTvsKind::Led, TvsTopology::OneWay) {
            let part = generate_led("Green", "green", "0603", pinout.id)?;
            if has_pin1_silk_dot(&part.footprint) {
                return Err("chip LED still draws a pin 1 silk dot".into());
            }
            if !cathode_pad_marked(&part.footprint, pinout.cathode_pad) {
                return Err(format!("LED pinout {} cathode silk missing", pinout.id));
            }
        }
        for package in TVS_PACKAGES {
            let one = generate_tvs(5.0, TvsTopology::OneWay, package, POLAR_PINOUTS[0].id)?;
            if has_pin1_silk_dot(&one.footprint) {
                return Err(format!("{package} one way TVS still has a pin 1 dot"));
            }
            let two = generate_tvs(12.0, TvsTopology::TwoWay, package, SYMMETRIC_PINOUT.id)?;
            if has_pin1_silk_dot(&two.footprint) {
                return Err(format!("{package} two way TVS still has a pin 1 dot"));
            }
            if cathode_silk_bar_x(&two.footprint).is_some() {
                return Err(format!("{package} two way TVS must not draw a cathode bar"));
            }
        }
        Ok(())
    }

    #[test]
    fn each_polar_pinout_puts_the_cathode_bar_beside_the_k_pin() -> Result<(), String> {
        for pinout in offered_pinouts(LedTvsKind::Led, TvsTopology::OneWay) {
            let part = generate_led("Green", "green", "0603", pinout.id)?;
            let bar = cathode_bar_x(&part.symbol).ok_or("cathode bar missing")?;
            let kx = pin_x(&part.symbol, "K").ok_or("K pin missing")?;
            assert!(
                bar.signum() == kx.signum(),
                "{} bar {bar} vs K at {kx}",
                pinout.id
            );
        }
        for package in TVS_PACKAGES {
            for pinout in offered_pinouts(LedTvsKind::Tvs, TvsTopology::OneWay) {
                let part = generate_tvs(5.0, TvsTopology::OneWay, package, pinout.id)?;
                let bar = cathode_bar_x(&part.symbol).ok_or("cathode bar missing")?;
                let kx = pin_x(&part.symbol, "K").ok_or("K pin missing")?;
                assert!(
                    bar.signum() == kx.signum(),
                    "{} {} bar {bar} vs K at {kx}",
                    package,
                    pinout.id
                );
                assert!(
                    !symbol_has_light_arrows(&part.symbol),
                    "one way TVS must not draw LED arrows"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn sma_tvs_fab_outline_uses_cited_body_length_not_lead_span() -> Result<(), String> {
        // Diodes Inc. DO-214AC package file (2019-10-14): outline E midpoint 4.37 mm body length.
        const CITED_SMA_BODY_MM: f64 = 4.37;
        let part = generate_tvs(5.0, TvsTopology::OneWay, "SMA", POLAR_PINOUTS[0].id)?;
        let half = footprint_fab_half_length(&part.footprint)?;
        let expected = CITED_SMA_BODY_MM / 2.0;
        if (half - expected).abs() > 1e-6 {
            return Err(format!(
                "SMA fab half length {half} expected {expected} from cited body"
            ));
        }
        Ok(())
    }

    #[test]
    fn each_tvs_package_uses_its_named_land_pattern() -> Result<(), String> {
        // Independent literals typed from the same datasheets as `tvs_land` (not read from it).
        // SOD-323: Nexperia SOD323 Fig. 2 sod323_fr, land pitch 2.1 mm, pads 0.6 x 0.5 mm, D nom 1.7 mm.
        // SOD-123: Nexperia SOD123 Fig. 2 sod123_fr, e 3.27 mm pitch, pads 0.81 x 1.12 mm, D midpoint 2.675 mm.
        // SMA: Diodes DO-214AC suggested layout, pitch 1.6 + 2.0 = 3.6 mm (G + X), pads 2.0 x 2.1 mm,
        // body E midpoint 4.37 mm.
        const EXPECTED: [(&str, f64, f64, f64, f64); 3] = [
            ("SOD-323", 1.05, 0.6, 0.5, 0.85),
            ("SOD-123", 1.635, 0.81, 1.12, 1.3375),
            ("SMA", 1.8, 2.0, 2.1, 2.185),
        ];
        for (package, half, pad_l, pad_w, fab_half) in EXPECTED {
            let part = generate_tvs(5.0, TvsTopology::OneWay, package, POLAR_PINOUTS[0].id)?;
            let outline_half = footprint_fab_half_length(&part.footprint)?;
            if (outline_half - fab_half).abs() > 1e-6 {
                return Err(format!(
                    "{package} fab half length {outline_half} expected {fab_half}"
                ));
            }
            for (number, expected_x) in [("1", -half), ("2", half)] {
                let pad = part
                    .footprint
                    .pads
                    .iter()
                    .find(|p| p.number == number)
                    .ok_or("pad missing")?;
                if (pad.position.x - expected_x).abs() > 1e-6 {
                    return Err(format!(
                        "{package} pad {number} at {} expected {expected_x}",
                        pad.position.x
                    ));
                }
                if (pad.size.x - pad_l).abs() > 1e-6 || (pad.size.y - pad_w).abs() > 1e-6 {
                    return Err(format!(
                        "{package} pad {number} size {:?} expected {pad_l} x {pad_w}",
                        pad.size
                    ));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn cathode_silk_bar_stays_inside_the_courtyard() -> Result<(), String> {
        for pinout in offered_pinouts(LedTvsKind::Led, TvsTopology::OneWay) {
            for package in LED_PACKAGES {
                let part = generate_led("Green", "green", package, pinout.id)?;
                let (bar, width) =
                    cathode_silk_bar(&part.footprint).ok_or("cathode bar missing")?;
                let (hx, _) = courtyard_half_extents(&part.footprint).ok_or("courtyard missing")?;
                if bar.abs() + width / 2.0 > hx + 1e-6 {
                    return Err(format!(
                        "LED {package} {} cathode bar {bar} with stroke outside courtyard {hx}",
                        pinout.id
                    ));
                }
            }
        }
        for pinout in offered_pinouts(LedTvsKind::Tvs, TvsTopology::OneWay) {
            for package in TVS_PACKAGES {
                let part = generate_tvs(5.0, TvsTopology::OneWay, package, pinout.id)?;
                let (bar, width) =
                    cathode_silk_bar(&part.footprint).ok_or("cathode bar missing")?;
                let (hx, _) = courtyard_half_extents(&part.footprint).ok_or("courtyard missing")?;
                if bar.abs() + width / 2.0 > hx + 1e-6 {
                    return Err(format!(
                        "{package} {} cathode bar {bar} with stroke outside courtyard {hx}",
                        pinout.id
                    ));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn standoff_volts_drop_trailing_zeros() -> Result<(), String> {
        let part = generate_tvs(3.3, TvsTopology::OneWay, "SOD-323", POLAR_PINOUTS[0].id)?;
        assert!(part.value.starts_with("3.3 "), "value was {}", part.value);
        assert!(!part.value.starts_with("3.30 "));
        Ok(())
    }

    #[test]
    fn polar_pinouts_get_distinct_generic_names() -> Result<(), String> {
        let a = generate_led("Green", "green", "0603", POLAR_PINOUTS[0].id)?;
        let b = generate_led("Green", "green", "0603", POLAR_PINOUTS[1].id)?;
        assert_ne!(a.generic_name, b.generic_name);
        assert!(a.generic_name.contains(POLAR_PINOUTS[0].id));
        assert!(b.generic_name.contains(POLAR_PINOUTS[1].id));
        let tvs_a = generate_tvs(5.0, TvsTopology::OneWay, "SOD-323", POLAR_PINOUTS[0].id)?;
        let tvs_b = generate_tvs(5.0, TvsTopology::OneWay, "SOD-323", POLAR_PINOUTS[1].id)?;
        assert_ne!(tvs_a.generic_name, tvs_b.generic_name);
        Ok(())
    }

    #[test]
    fn chip_leds_still_draw_light_arrows() -> Result<(), String> {
        let part = generate_led("Green", "green", "0603", POLAR_PINOUTS[0].id)?;
        assert!(symbol_has_light_arrows(&part.symbol));
        Ok(())
    }

    #[test]
    fn every_led_pinout_maps_symbol_pins_to_chip_footprint_pads() -> Result<(), String> {
        for colour in LED_COLOURS {
            for package in LED_PACKAGES {
                for pinout in offered_pinouts(LedTvsKind::Led, TvsTopology::OneWay) {
                    let part = generate_led(colour, "green", package, pinout.id)?;
                    assert!(pins_match_pads(&part), "{}", part.generic_name);
                    assert!(cathode_pad_marked(&part.footprint, pinout.cathode_pad));
                    assert!(part.symbol.keywords.contains("generic"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn every_tvs_pinout_maps_symbol_pins_to_sod_footprint_pads() -> Result<(), String> {
        for package in TVS_PACKAGES {
            for pinout in offered_pinouts(LedTvsKind::Tvs, TvsTopology::OneWay) {
                let part = generate_tvs(5.0, TvsTopology::OneWay, package, pinout.id)?;
                assert!(pins_match_pads(&part), "{}", part.generic_name);
                assert!(cathode_pad_marked(&part.footprint, pinout.cathode_pad));
            }
            let part = generate_tvs(12.0, TvsTopology::TwoWay, package, SYMMETRIC_PINOUT.id)?;
            assert!(pins_match_pads(&part));
            assert!(
                part.footprint.pads.iter().all(|p| p.chamfer.is_none()),
                "a two way TVS has no cathode chamfer"
            );
        }
        Ok(())
    }

    #[test]
    fn a_bad_led_colour_is_refused() {
        assert!(generate_led("", "green", "0603", POLAR_PINOUTS[0].id).is_err());
    }

    #[test]
    fn a_bad_tvs_voltage_is_refused() {
        assert!(generate_tvs(0.0, TvsTopology::OneWay, "SOD-323", POLAR_PINOUTS[0].id).is_err());
        assert!(generate_tvs(600.0, TvsTopology::OneWay, "SOD-323", POLAR_PINOUTS[0].id).is_err());
    }

    #[test]
    fn a_two_way_tvs_refuses_polar_pinouts() {
        assert!(generate_tvs(5.0, TvsTopology::TwoWay, "SOD-323", POLAR_PINOUTS[0].id).is_err());
    }
}
