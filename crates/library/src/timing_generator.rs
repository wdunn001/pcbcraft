//! Quartz crystal and clock oscillator generators (issue #981).
//!
//! # Rules
//! - Packages are chip 3225, 5032, 7050 and through hole HC-49 can (crystals only).
//! - Pinouts are offered by name; symbol pin numbers match footprint pads for the choice.
//! - Frequency, load capacitance and supply voltage are stored as entered, never guessed.
//! - Generated parts use generic part numbers, not a manufacturer MPN.
//!
//! # Dependencies
//! - crates/library/src/lib.rs (`FootprintDefinition`, `SymbolDefinition`)
//! # Do not
//! - Assume a pinout when more than one is offered.

use crate::{
    ChamferCorners, Drill, FootprintDefinition, FootprintPad, Graphic, PadChamfer,
    SymbolDefinition, SymbolPin, UnitGraphic,
};
use pcbcraft_geom::Point;

/// Crystal or clock oscillator generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingKind {
    /// Quartz crystal resonator.
    Crystal,
    /// Packaged clock oscillator.
    Oscillator,
}

/// Standard chip or can package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingPackage {
    /// Four pad chip, 3.2 by 2.5 mm.
    Chip3225,
    /// Four pad chip, 5.0 by 3.2 mm.
    Chip5032,
    /// Four pad chip, 7.0 by 5.0 mm.
    Chip7050,
    /// Through hole HC-49 can, two terminals (crystals only).
    Hc49Can,
}

/// How a footprint pad is used on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadRole {
    /// Resonator terminal.
    Crystal,
    /// Metal case connection.
    Case,
    /// Not wired on the schematic.
    Unused,
    /// Oscillator supply.
    Vdd,
    /// Oscillator ground.
    Gnd,
    /// Oscillator output.
    Out,
    /// Output enable or no connect.
    Enable,
}

/// Named four pad crystal pinout where makers disagree on case pad positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrystalPinout {
    /// Case on pads 1 and 3, resonator on 2 and 4.
    CaseOn13,
    /// Case on pads 2 and 4, resonator on 1 and 3.
    CaseOn24,
}

/// Every four pad crystal pinout the generator offers.
pub const CRYSTAL_PINOUTS: [CrystalPinout; 2] = [CrystalPinout::CaseOn13, CrystalPinout::CaseOn24];

impl CrystalPinout {
    /// Stable id for tests and UI keys.
    pub fn id(self) -> &'static str {
        match self {
            Self::CaseOn13 => "case_on_1_3",
            Self::CaseOn24 => "case_on_2_4",
        }
    }

    /// Footprint pad number for a logical crystal pin name.
    pub fn pad_for_logical(self, logical: &str) -> Option<&'static str> {
        match (self, logical) {
            (Self::CaseOn13, "X1") => Some("2"),
            (Self::CaseOn13, "X2") => Some("4"),
            (Self::CaseOn13, "CASE1") => Some("1"),
            (Self::CaseOn13, "CASE2") => Some("3"),
            (Self::CaseOn24, "X1") => Some("1"),
            (Self::CaseOn24, "X2") => Some("3"),
            (Self::CaseOn24, "CASE1") => Some("2"),
            (Self::CaseOn24, "CASE2") => Some("4"),
            _ => None,
        }
    }

    /// Role of each numbered pad for display before saving.
    pub fn pad_role(self, pad: &str) -> Option<PadRole> {
        let role = match (self, pad) {
            (Self::CaseOn13, "1" | "3") => PadRole::Case,
            (Self::CaseOn13, "2" | "4") => PadRole::Crystal,
            (Self::CaseOn24, "2" | "4") => PadRole::Case,
            (Self::CaseOn24, "1" | "3") => PadRole::Crystal,
            _ => return None,
        };
        Some(role)
    }
}

/// Named four pad oscillator pinout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OscillatorPinout {
    /// Pin 1 is VDD, 2 GND, 3 OUT, 4 enable.
    VddOnPin1,
    /// Pin 1 is enable, 4 is VDD.
    VddOnPin4,
}

/// Lowest accepted timing frequency in hertz.
pub const TIMING_FREQUENCY_MIN_HZ: f64 = 32_000.0;

/// Highest accepted timing frequency in hertz.
pub const TIMING_FREQUENCY_MAX_HZ: f64 = 200_000_000.0;

/// Every oscillator pinout the generator offers.
pub const OSCILLATOR_PINOUTS: [OscillatorPinout; 2] =
    [OscillatorPinout::VddOnPin1, OscillatorPinout::VddOnPin4];

impl OscillatorPinout {
    /// Stable id for tests and UI keys.
    pub fn id(self) -> &'static str {
        match self {
            Self::VddOnPin1 => "vdd_on_pin_1",
            Self::VddOnPin4 => "vdd_on_pin_4",
        }
    }

    /// Footprint pad number for a logical oscillator pin name.
    pub fn pad_for_logical(self, logical: &str) -> Option<&'static str> {
        match (self, logical) {
            (Self::VddOnPin1, "VDD") => Some("1"),
            (Self::VddOnPin1, "GND") => Some("2"),
            (Self::VddOnPin1, "OUT") => Some("3"),
            (Self::VddOnPin1, "EN") => Some("4"),
            (Self::VddOnPin4, "EN") => Some("1"),
            (Self::VddOnPin4, "GND") => Some("2"),
            (Self::VddOnPin4, "OUT") => Some("3"),
            (Self::VddOnPin4, "VDD") => Some("4"),
            _ => None,
        }
    }

    /// Role of each numbered pad for display before saving.
    pub fn pad_role(self, pad: &str) -> Option<PadRole> {
        let logical = match (self, pad) {
            (Self::VddOnPin1, "1") => "VDD",
            (Self::VddOnPin1, "2") => "GND",
            (Self::VddOnPin1, "3") => "OUT",
            (Self::VddOnPin1, "4") => "EN",
            (Self::VddOnPin4, "1") => "EN",
            (Self::VddOnPin4, "2") => "GND",
            (Self::VddOnPin4, "3") => "OUT",
            (Self::VddOnPin4, "4") => "VDD",
            _ => return None,
        };
        Some(match logical {
            "VDD" => PadRole::Vdd,
            "GND" => PadRole::Gnd,
            "OUT" => PadRole::Out,
            "EN" => PadRole::Enable,
            _ => PadRole::Unused,
        })
    }
}

/// One generated crystal or oscillator.
#[derive(Clone, Debug)]
pub struct GeneratedTimingPart {
    /// Generic part number, not a manufacturer MPN.
    pub mpn: String,
    /// Generated footprint matching the chosen package and pinout.
    pub footprint: FootprintDefinition,
    /// Generated symbol with pin numbers aligned to footprint pads.
    pub symbol: SymbolDefinition,
    /// Resonance or output frequency in hertz.
    pub frequency_hz: f64,
    /// Chip or can package used for the part.
    pub package: TimingPackage,
    /// Crystal resonator or packaged oscillator.
    pub kind: TimingKind,
    /// Load capacitance text for crystals.
    pub load_capacitance: String,
    /// Supply voltage text for oscillators.
    pub supply_voltage: String,
}

/// Generate a crystal or oscillator from frequency, package, ratings and pinout.
///
/// # Rules
/// - Frequency must be from 32 kHz to 200 MHz.
/// - Oscillators use four pad chip packages only.
/// - Returns Err when a field is out of range or a rating is empty.
///
/// # Dependencies
/// - crates/library/src/timing_generator.rs (footprint builders below)
///
/// # Do not
/// - Fill in load capacitance or supply voltage.
pub fn generate_timing_part(
    kind: TimingKind,
    frequency_hz: f64,
    package: TimingPackage,
    load_capacitance: &str,
    supply_voltage: &str,
    crystal_pinout: CrystalPinout,
    oscillator_pinout: OscillatorPinout,
) -> Result<GeneratedTimingPart, String> {
    validate_frequency(frequency_hz)?;
    match kind {
        TimingKind::Crystal => {
            let load = normalize_rating(load_capacitance, "load capacitance")?;
            if matches!(package, TimingPackage::Hc49Can) {
                return generate_hc49_crystal(frequency_hz, &load);
            }
            let mpn = format!(
                "XTAL-{}-{}-{}-{}",
                package_code(package),
                frequency_slug(frequency_hz)?,
                id_token(crystal_pinout.id()),
                rating_slug(&load)
            );
            let footprint = footprint_chip_four_pad(package, kind, &mpn)?;
            let symbol = crystal_symbol_for(&footprint, crystal_pinout)?;
            Ok(GeneratedTimingPart {
                mpn,
                footprint,
                symbol,
                frequency_hz,
                package,
                kind,
                load_capacitance: load,
                supply_voltage: String::new(),
            })
        }
        TimingKind::Oscillator => {
            let supply = normalize_rating(supply_voltage, "supply voltage")?;
            if matches!(package, TimingPackage::Hc49Can) {
                return Err("oscillators are not offered in the HC-49 can".into());
            }
            let mpn = format!(
                "XO-{}-{}-{}-{}",
                package_code(package),
                frequency_slug(frequency_hz)?,
                id_token(oscillator_pinout.id()),
                rating_slug(&supply)
            );
            let footprint = footprint_chip_four_pad(package, kind, &mpn)?;
            let symbol = oscillator_symbol_for(&footprint, oscillator_pinout)?;
            Ok(GeneratedTimingPart {
                mpn,
                footprint,
                symbol,
                frequency_hz,
                package,
                kind,
                load_capacitance: String::new(),
                supply_voltage: supply,
            })
        }
    }
}

fn generate_hc49_crystal(frequency_hz: f64, load: &str) -> Result<GeneratedTimingPart, String> {
    let slug = frequency_slug(frequency_hz)?;
    let name = format!("XTAL-HC49-{}-{}", slug, rating_slug(load));
    let footprint = footprint_hc49_can(&name)?;
    let symbol = hc49_crystal_symbol_for(&footprint)?;
    Ok(GeneratedTimingPart {
        mpn: name.clone(),
        footprint,
        symbol,
        frequency_hz,
        package: TimingPackage::Hc49Can,
        kind: TimingKind::Crystal,
        load_capacitance: load.to_owned(),
        supply_voltage: String::new(),
    })
}

fn validate_frequency(hz: f64) -> Result<(), String> {
    if !hz.is_finite() || !(TIMING_FREQUENCY_MIN_HZ..=TIMING_FREQUENCY_MAX_HZ).contains(&hz) {
        return Err("frequency must be from 32 kHz to 200 MHz".into());
    }
    Ok(())
}

fn id_token(id: &str) -> String {
    id.to_ascii_uppercase()
}

fn rating_slug(text: &str) -> String {
    let slug: String = text
        .trim()
        .chars()
        .filter_map(|c| {
            if c.is_ascii_alphanumeric() {
                Some(c.to_ascii_uppercase())
            } else if c == '.' || c == ',' {
                Some('.')
            } else {
                None
            }
        })
        .collect();
    if slug.is_empty() {
        "R".into()
    } else if slug.len() > 32 {
        slug[..32].to_owned()
    } else {
        slug
    }
}

fn normalize_rating(text: &str, label: &str) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err(format!("{label} is required"));
    }
    if t.len() > 32 {
        return Err(format!("{label} must be at most 32 characters"));
    }
    if t.chars().any(char::is_control) {
        return Err(format!("{label} has invalid characters"));
    }
    Ok(t.to_owned())
}

fn frequency_slug(hz: f64) -> Result<String, String> {
    let slug = if hz >= 1_000_000.0 {
        let mhz = hz / 1_000_000.0;
        if (mhz - mhz.round()).abs() < 1e-6 {
            format!("{}MHZ", mhz.round() as u64)
        } else {
            format!("{:.3}MHZ", mhz)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_uppercase()
        }
    } else if hz >= 1_000.0 {
        let khz = hz / 1_000.0;
        if (khz - khz.round()).abs() < 1e-3 {
            format!("{}KHZ", khz.round() as u64)
        } else {
            format!("{:.3}KHZ", khz)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_uppercase()
        }
    } else {
        format!("{}HZ", hz.round() as u64)
    };
    if slug.len() > 24 {
        return Err("frequency is too long for the part number".into());
    }
    Ok(slug)
}

fn package_code(package: TimingPackage) -> &'static str {
    match package {
        TimingPackage::Chip3225 => "3225",
        TimingPackage::Chip5032 => "5032",
        TimingPackage::Chip7050 => "7050",
        TimingPackage::Hc49Can => "HC49",
    }
}

fn mark_pin1(mut pad: FootprintPad) -> FootprintPad {
    pad.shape = "chamfered".into();
    pad.roundrect_ratio = None;
    pad.chamfer = Some(PadChamfer {
        ratio: 0.3,
        corners: ChamferCorners {
            top_left: true,
            ..ChamferCorners::default()
        },
    });
    pad
}

fn smd_pad(number: &str, x: f64, y: f64, w: f64, h: f64) -> FootprintPad {
    FootprintPad {
        number: number.to_owned(),
        pad_type: "smd".into(),
        shape: "roundrect".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(w, h),
        layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
        drill: None,
        roundrect_ratio: Some(0.25),
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn th_pad(number: &str, x: f64, y: f64, drill: f64) -> FootprintPad {
    FootprintPad {
        number: number.to_owned(),
        pad_type: "thru_hole".into(),
        shape: "circle".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(drill + 0.6, drill + 0.6),
        layers: vec!["*.Cu".into(), "*.Mask".into()],
        drill: Some(Drill {
            size: Point::new(drill, drill),
            offset: Point::new(0.0, 0.0),
        }),
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn fab_rect(body_l: f64, body_w: f64) -> Graphic {
    Graphic::Rectangle {
        start: Point::new(-body_l / 2.0, -body_w / 2.0),
        end: Point::new(body_l / 2.0, body_w / 2.0),
        width: 0.1,
        fill: String::new(),
        layer: "F.Fab".into(),
    }
}

fn footprint_chip_four_pad(
    package: TimingPackage,
    kind: TimingKind,
    name: &str,
) -> Result<FootprintDefinition, String> {
    let (body_l, body_w, pad_w, pad_h, px, py) = match package {
        TimingPackage::Chip3225 => (3.2, 2.5, 1.4, 1.15, 1.1, 0.85),
        TimingPackage::Chip5032 => (5.0, 3.2, 1.8, 1.4, 1.8, 1.1),
        TimingPackage::Chip7050 => (7.0, 5.0, 2.2, 1.8, 2.6, 1.85),
        TimingPackage::Hc49Can => {
            return Err("use the HC-49 builder for can crystals".into());
        }
    };
    let pads = vec![
        mark_pin1(smd_pad("1", -px, py, pad_w, pad_h)),
        smd_pad("2", px, py, pad_w, pad_h),
        smd_pad("3", px, -py, pad_w, pad_h),
        smd_pad("4", -px, -py, pad_w, pad_h),
    ];
    let desc = match kind {
        TimingKind::Crystal => format!("Four pad crystal, {body_l} by {body_w} mm"),
        TimingKind::Oscillator => format!("Four pad oscillator, {body_l} by {body_w} mm"),
    };
    let mut graphics = vec![fab_rect(body_l, body_w)];
    let silk_y = -py - pad_h / 2.0 - 0.2;
    graphics.push(Graphic::Line {
        start: Point::new(-body_l / 2.0 + 0.2, silk_y),
        end: Point::new(body_l / 2.0 - 0.2, silk_y),
        width: 0.12,
        layer: "F.SilkS".into(),
    });
    let def = FootprintDefinition {
        name: name.to_owned(),
        description: desc,
        keywords: "timing generic".into(),
        pads,
        graphics,
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    def.validate().map_err(|e| e.to_string())?;
    Ok(def)
}

fn footprint_hc49_can(name: &str) -> Result<FootprintDefinition, String> {
    let body_l = 11.0;
    let body_w = 4.8;
    let pitch = 2.44;
    let pads = vec![
        mark_pin1(th_pad("1", -pitch, 0.0, 0.8)),
        th_pad("2", pitch, 0.0, 0.8),
    ];
    let graphics = vec![fab_rect(body_l, body_w)];
    let def = FootprintDefinition {
        name: name.to_owned(),
        description: "HC-49 through hole crystal can".into(),
        keywords: "crystal generic".into(),
        pads,
        graphics,
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    def.validate().map_err(|e| e.to_string())?;
    Ok(def)
}

const GRID: f64 = 2.54;
const HALF_WIDTH: f64 = 6.35;
/// Horizontal position of the vertical crystal plate lines (millimetres, y-down).
const CRYSTAL_PLATE_X: f64 = GRID;
/// Top of the crystal plate lines in the four-pad symbol (millimetres, y-down).
const CRYSTAL_PLATE_Y: f64 = 2.032;
/// Case pin connection y on the four-pad crystal symbol (on the 2.54 mm grid).
const CASE_PIN_Y: f64 = 2.0 * GRID;
/// Case pin stem length from the connection point to the plate line.
const CASE_PIN_STEM_LENGTH: f64 = CASE_PIN_Y - CRYSTAL_PLATE_Y;

fn crystal_symbol_for(
    footprint: &FootprintDefinition,
    pinout: CrystalPinout,
) -> Result<SymbolDefinition, String> {
    let pin =
        |logical: &str, x: f64, y: f64, angle: f64, length: f64| -> Result<SymbolPin, String> {
            let number = pinout
                .pad_for_logical(logical)
                .ok_or_else(|| format!("unknown logical pin {logical}"))?
                .to_owned();
            Ok(SymbolPin {
                number,
                name: logical.to_owned(),
                position: Point::new(x, y),
                angle,
                length,
                electrical_type: "passive".into(),
                unit: 1,
                body_style: 1,
                graphical_style: "line".into(),
                visible: true,
            })
        };
    let pins = vec![
        pin("X1", -5.08, 0.0, 0.0, GRID)?,
        pin("X2", 5.08, 0.0, 180.0, GRID)?,
        pin(
            "CASE1",
            -CRYSTAL_PLATE_X,
            CASE_PIN_Y,
            90.0,
            CASE_PIN_STEM_LENGTH,
        )?,
        pin(
            "CASE2",
            CRYSTAL_PLATE_X,
            CASE_PIN_Y,
            90.0,
            CASE_PIN_STEM_LENGTH,
        )?,
    ];
    crystal_symbol_body(footprint, pins)
}

fn hc49_crystal_symbol_for(footprint: &FootprintDefinition) -> Result<SymbolDefinition, String> {
    let pins = vec![
        SymbolPin {
            number: "1".into(),
            name: "X1".into(),
            position: Point::new(-(2.54 + GRID), 0.0),
            angle: 0.0,
            length: GRID,
            electrical_type: "passive".into(),
            unit: 1,
            body_style: 1,
            graphical_style: "line".into(),
            visible: true,
        },
        SymbolPin {
            number: "2".into(),
            name: "X2".into(),
            position: Point::new(2.54 + GRID, 0.0),
            angle: 180.0,
            length: GRID,
            electrical_type: "passive".into(),
            unit: 1,
            body_style: 1,
            graphical_style: "line".into(),
            visible: true,
        },
    ];
    crystal_symbol_body(footprint, pins)
}

fn crystal_symbol_body(
    footprint: &FootprintDefinition,
    pins: Vec<SymbolPin>,
) -> Result<SymbolDefinition, String> {
    let graphics = vec![
        UnitGraphic {
            unit: 1,
            body_style: 1,
            primitive: Graphic::Rectangle {
                start: Point::new(-1.016, -1.778),
                end: Point::new(1.016, 1.778),
                width: 0.254,
                fill: "background".into(),
                layer: String::new(),
            },
        },
        UnitGraphic {
            unit: 1,
            body_style: 1,
            primitive: Graphic::Line {
                start: Point::new(-CRYSTAL_PLATE_X, -CRYSTAL_PLATE_Y),
                end: Point::new(-CRYSTAL_PLATE_X, CRYSTAL_PLATE_Y),
                width: 0.254,
                layer: String::new(),
            },
        },
        UnitGraphic {
            unit: 1,
            body_style: 1,
            primitive: Graphic::Line {
                start: Point::new(CRYSTAL_PLATE_X, -CRYSTAL_PLATE_Y),
                end: Point::new(CRYSTAL_PLATE_X, CRYSTAL_PLATE_Y),
                width: 0.254,
                layer: String::new(),
            },
        },
    ];
    let symbol = SymbolDefinition {
        name: footprint.name.clone(),
        reference: "Y".into(),
        value: footprint.name.clone(),
        description: "Generic quartz crystal, no manufacturer part number.".into(),
        keywords: "crystal generic".into(),
        footprint: footprint.name.clone(),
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

fn oscillator_symbol_for(
    footprint: &FootprintDefinition,
    pinout: OscillatorPinout,
) -> Result<SymbolDefinition, String> {
    let pin = |logical: &str, x: f64, y: f64, angle: f64| -> Result<SymbolPin, String> {
        let number = pinout
            .pad_for_logical(logical)
            .ok_or_else(|| format!("unknown logical pin {logical}"))?
            .to_owned();
        let electrical_type = match logical {
            "VDD" | "GND" => "power_in",
            "OUT" => "output",
            "EN" => "input",
            _ => return Err(format!("unknown logical pin {logical}")),
        };
        Ok(SymbolPin {
            number,
            name: logical.to_owned(),
            position: Point::new(x, y),
            angle,
            length: GRID,
            electrical_type: electrical_type.into(),
            unit: 1,
            body_style: 1,
            graphical_style: "line".into(),
            visible: true,
        })
    };
    let edge = HALF_WIDTH + GRID;
    let pins = vec![
        pin("VDD", -edge, -2.54, 0.0)?,
        pin("GND", -edge, 2.54, 0.0)?,
        pin("OUT", edge, 0.0, 180.0)?,
        pin("EN", 0.0, edge, 90.0)?,
    ];
    let graphics = vec![UnitGraphic {
        unit: 1,
        body_style: 1,
        primitive: Graphic::Rectangle {
            start: Point::new(-HALF_WIDTH, -HALF_WIDTH),
            end: Point::new(HALF_WIDTH, HALF_WIDTH),
            width: 0.254,
            fill: "background".into(),
            layer: String::new(),
        },
    }];
    let symbol = SymbolDefinition {
        name: footprint.name.clone(),
        reference: "U".into(),
        value: footprint.name.clone(),
        description: "Generic clock oscillator, no manufacturer part number.".into(),
        keywords: "oscillator generic".into(),
        footprint: footprint.name.clone(),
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

/// Frequencies offered for a decade exponent (Hz = 10^exp scale).
pub fn frequencies_for_decade(exp: i32) -> Vec<f64> {
    match exp {
        3 => vec![32.768e3],
        4 => vec![100e3, 384e3, 500e3],
        5 => vec![768e3],
        6 => vec![1e6, 2e6, 4e6, 8e6],
        7 => vec![10e6, 12e6, 16e6, 20e6, 24e6, 25e6, 32e6],
        8 => vec![40e6, 48e6, 50e6, 64e6, 100e6],
        _ => Vec::new(),
    }
}

/// Describe each footprint pad role for the chosen pinout (for the Library form).
pub fn pad_role_lines(
    kind: TimingKind,
    package: TimingPackage,
    crystal_pinout: CrystalPinout,
    oscillator_pinout: OscillatorPinout,
) -> Vec<(String, PadRole)> {
    let mut out = Vec::new();
    match (kind, package) {
        (TimingKind::Crystal, TimingPackage::Hc49Can) => {
            out.push(("1".into(), PadRole::Crystal));
            out.push(("2".into(), PadRole::Crystal));
        }
        (TimingKind::Crystal, _) => {
            for pad in ["1", "2", "3", "4"] {
                if let Some(role) = crystal_pinout.pad_role(pad) {
                    out.push((pad.to_owned(), role));
                }
            }
        }
        (TimingKind::Oscillator, _) => {
            for pad in ["1", "2", "3", "4"] {
                if let Some(role) = oscillator_pinout.pad_role(pad) {
                    out.push((pad.to_owned(), role));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check_symbol;

    fn chip_four_pad_layout(package: TimingPackage) -> (f64, f64, f64, f64) {
        match package {
            TimingPackage::Chip3225 => (1.1, 0.85, 1.4, 1.15),
            TimingPackage::Chip5032 => (1.8, 1.1, 1.8, 1.4),
            TimingPackage::Chip7050 => (2.6, 1.85, 2.2, 1.8),
            TimingPackage::Hc49Can => (0.0, 0.0, 0.0, 0.0),
        }
    }

    fn pad_center(footprint: &FootprintDefinition, number: &str) -> Result<Point, String> {
        footprint
            .pads
            .iter()
            .find(|p| p.number == number)
            .map(|p| p.position)
            .ok_or_else(|| format!("pad {number} missing"))
    }

    /// Vertical crystal plate segments from symbol graphics as `(x, y_min, y_max)`, sorted by x.
    fn crystal_plate_vertical_lines(
        symbol: &SymbolDefinition,
    ) -> Result<Vec<(f64, f64, f64)>, String> {
        let mut lines = Vec::new();
        for ug in &symbol.graphics {
            let Graphic::Line { start, end, .. } = &ug.primitive else {
                continue;
            };
            if (start.x - end.x).abs() >= 1e-9 {
                continue;
            }
            if (start.y.abs() - CRYSTAL_PLATE_Y).abs() >= 1e-6
                || (end.y.abs() - CRYSTAL_PLATE_Y).abs() >= 1e-6
            {
                continue;
            }
            let y_min = start.y.min(end.y);
            let y_max = start.y.max(end.y);
            lines.push((start.x, y_min, y_max));
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        if lines.len() != 2 {
            return Err(format!(
                "expected two crystal plate lines, found {}",
                lines.len()
            ));
        }
        Ok(lines)
    }

    fn assert_hc49_pin_stems_touch_plate_graphics(symbol: &SymbolDefinition) -> Result<(), String> {
        let plates = crystal_plate_vertical_lines(symbol)?;
        let (left_x, left_y_min, left_y_max) = plates[0];
        let (right_x, right_y_min, right_y_max) = plates[1];
        for pin in &symbol.pins {
            let (plate_x, y_min, y_max) = match pin.name.as_str() {
                "X1" => (left_x, left_y_min, left_y_max),
                "X2" => (right_x, right_y_min, right_y_max),
                other => return Err(format!("unexpected HC-49 symbol pin {other}")),
            };
            let stem = pin.stem_end();
            if stem.x.is_nan() {
                return Err(format!("pin {} stem end x is not finite", pin.name));
            }
            if stem.y.is_nan() {
                return Err(format!("pin {} stem end y is not finite", pin.name));
            }
            if (stem.x - plate_x).abs() >= 1e-6 {
                return Err(format!("pin {} stem must end at the plate", pin.name));
            }
            if stem.y < y_min - 1e-6 || stem.y > y_max + 1e-6 {
                return Err(format!(
                    "pin {} stem end y {} must lie on the plate between y {} and y {}",
                    pin.name, stem.y, y_min, y_max
                ));
            }
        }
        Ok(())
    }

    fn sample_hc49_crystal_symbol() -> Result<SymbolDefinition, String> {
        Ok(generate_timing_part(
            TimingKind::Crystal,
            8e6,
            TimingPackage::Hc49Can,
            "20 pF",
            "",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?
        .symbol)
    }

    fn assert_pins_match_pads(
        part: &GeneratedTimingPart,
        pinout_crystal: CrystalPinout,
        pinout_osc: OscillatorPinout,
    ) -> Result<(), String> {
        for pin in &part.symbol.pins {
            let pad = match part.kind {
                TimingKind::Crystal if part.package == TimingPackage::Hc49Can => {
                    pin.number.as_str()
                }
                TimingKind::Crystal => pinout_crystal
                    .pad_for_logical(&pin.name)
                    .ok_or_else(|| format!("logical {}", pin.name))?,
                TimingKind::Oscillator => pinout_osc
                    .pad_for_logical(&pin.name)
                    .ok_or_else(|| format!("logical {}", pin.name))?,
            };
            assert_eq!(
                pin.number.as_str(),
                pad,
                "pin {} should reach pad {}",
                pin.name,
                pad
            );
            assert!(
                part.footprint.pads.iter().any(|p| p.number == pad),
                "footprint must have pad {pad}"
            );
        }
        Ok(())
    }

    #[test]
    fn each_crystal_pinout_wires_symbol_pins_to_footprint_pads() -> Result<(), String> {
        for pinout in CRYSTAL_PINOUTS {
            for package in [
                TimingPackage::Chip3225,
                TimingPackage::Chip5032,
                TimingPackage::Chip7050,
            ] {
                let part = generate_timing_part(
                    TimingKind::Crystal,
                    16e6,
                    package,
                    "18 pF",
                    "",
                    pinout,
                    OscillatorPinout::VddOnPin1,
                )?;
                assert_eq!(part.footprint.pads.len(), 4);
                assert_pins_match_pads(&part, pinout, OscillatorPinout::VddOnPin1)?;
            }
        }
        let can = generate_timing_part(
            TimingKind::Crystal,
            8e6,
            TimingPackage::Hc49Can,
            "20 pF",
            "",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        )?;
        assert_eq!(can.footprint.pads.len(), 2);
        assert_pins_match_pads(&can, CrystalPinout::CaseOn13, OscillatorPinout::VddOnPin1)?;
        Ok(())
    }

    fn oscillator_pin_electrical_type(name: &str) -> Result<&'static str, String> {
        match name {
            "VDD" | "GND" => Ok("power_in"),
            "OUT" => Ok("output"),
            "EN" => Ok("input"),
            other => Err(format!("unexpected oscillator pin {other}")),
        }
    }

    #[test]
    fn oscillator_symbol_pins_use_matching_electrical_types() -> Result<(), String> {
        for pinout in OSCILLATOR_PINOUTS {
            let part = generate_timing_part(
                TimingKind::Oscillator,
                25e6,
                TimingPackage::Chip3225,
                "",
                "3.3 V",
                CrystalPinout::CaseOn13,
                pinout,
            )?;
            for pin in &part.symbol.pins {
                let expected = oscillator_pin_electrical_type(&pin.name)?;
                assert_eq!(
                    pin.electrical_type.as_str(),
                    expected,
                    "pin {} on {:?} should be {}",
                    pin.name,
                    pinout,
                    expected
                );
            }
        }
        Ok(())
    }

    #[test]
    fn each_oscillator_pinout_wires_symbol_pins_to_footprint_pads() -> Result<(), String> {
        for pinout in OSCILLATOR_PINOUTS {
            for package in [
                TimingPackage::Chip3225,
                TimingPackage::Chip5032,
                TimingPackage::Chip7050,
            ] {
                let part = generate_timing_part(
                    TimingKind::Oscillator,
                    25e6,
                    package,
                    "",
                    "3.3 V",
                    CrystalPinout::CaseOn13,
                    pinout,
                )?;
                assert_eq!(part.footprint.pads.len(), 4);
                assert_pins_match_pads(&part, CrystalPinout::CaseOn13, pinout)?;
            }
        }
        Ok(())
    }

    #[test]
    fn a_frequency_outside_range_is_refused() {
        let err = generate_timing_part(
            TimingKind::Crystal,
            10.0,
            TimingPackage::Chip3225,
            "18 pF",
            "",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        );
        assert!(err.is_err());
    }

    #[test]
    fn an_oscillator_in_hc49_can_is_refused() {
        let err = generate_timing_part(
            TimingKind::Oscillator,
            8e6,
            TimingPackage::Hc49Can,
            "",
            "5 V",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        );
        assert!(err.is_err());
    }

    #[test]
    fn load_capacitance_is_stored_as_entered() -> Result<(), String> {
        let part = generate_timing_part(
            TimingKind::Crystal,
            32.768e3,
            TimingPackage::Chip3225,
            " 12.5 pF ",
            "",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        )?;
        assert_eq!(part.load_capacitance, "12.5 pF");
        assert_eq!(part.mpn, "XTAL-3225-32.768KHZ-CASE_ON_1_3-12.5PF");
        Ok(())
    }

    #[test]
    fn two_crystal_choices_get_distinct_library_names() -> Result<(), String> {
        let shared = (
            TimingKind::Crystal,
            16e6,
            TimingPackage::Chip3225,
            "18 pF",
            "",
        );
        let case_on_13 = generate_timing_part(
            shared.0,
            shared.1,
            shared.2,
            shared.3,
            shared.4,
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        )?;
        let case_on_24 = generate_timing_part(
            shared.0,
            shared.1,
            shared.2,
            shared.3,
            shared.4,
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin1,
        )?;
        let other_load = generate_timing_part(
            shared.0,
            shared.1,
            shared.2,
            "22 pF",
            shared.4,
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        )?;
        assert_ne!(case_on_13.mpn, case_on_24.mpn);
        assert_ne!(case_on_13.symbol.name, case_on_24.symbol.name);
        assert_ne!(case_on_13.mpn, other_load.mpn);
        Ok(())
    }

    #[test]
    fn two_oscillator_choices_get_distinct_library_names() -> Result<(), String> {
        let vdd_on_1 = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "3.3 V",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        )?;
        let vdd_on_4 = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "3.3 V",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin4,
        )?;
        let other_supply = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "5 V",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        )?;
        assert_ne!(vdd_on_1.mpn, vdd_on_4.mpn);
        assert_ne!(vdd_on_1.mpn, other_supply.mpn);
        Ok(())
    }

    #[test]
    fn chip_footprints_use_counterclockwise_pad_numbering_from_bottom_left() -> Result<(), String> {
        for package in [
            TimingPackage::Chip3225,
            TimingPackage::Chip5032,
            TimingPackage::Chip7050,
        ] {
            let (px, py, _pad_w, pad_h) = chip_four_pad_layout(package);
            let part = generate_timing_part(
                TimingKind::Crystal,
                16e6,
                package,
                "18 pF",
                "",
                CrystalPinout::CaseOn24,
                OscillatorPinout::VddOnPin4,
            )?;
            let expected = [
                ("1", Point::new(-px, py)),
                ("2", Point::new(px, py)),
                ("3", Point::new(px, -py)),
                ("4", Point::new(-px, -py)),
            ];
            for (num, center) in expected {
                let got = pad_center(&part.footprint, num)?;
                assert!(
                    (got.x - center.x).abs() < 1e-9 && (got.y - center.y).abs() < 1e-9,
                    "package {package:?} pad {num} at ({}, {}), expected ({}, {})",
                    got.x,
                    got.y,
                    center.x,
                    center.y
                );
            }
            let silk_y = -py - pad_h / 2.0 - 0.2;
            let silk = part
                .footprint
                .graphics
                .iter()
                .find_map(|g| match g {
                    Graphic::Line { start, layer, .. } if layer == "F.SilkS" => Some(start.y),
                    _ => None,
                })
                .ok_or_else(|| "silk line missing".to_string())?;
            assert!(
                silk < -py - pad_h / 2.0,
                "silk must sit above the north pads"
            );
            assert_eq!(silk, silk_y, "silk y must match the generator formula");
        }
        Ok(())
    }

    #[test]
    fn logical_pins_reach_literal_footprint_pads_for_every_pinout() -> Result<(), String> {
        let pad_xy = |num: &str| -> Result<(f64, f64), String> {
            let c = pad_center(
                &generate_timing_part(
                    TimingKind::Crystal,
                    16e6,
                    TimingPackage::Chip3225,
                    "18 pF",
                    "",
                    CrystalPinout::CaseOn24,
                    OscillatorPinout::VddOnPin4,
                )?
                .footprint,
                num,
            )?;
            Ok((c.x, c.y))
        };
        let at1 = pad_xy("1")?;
        let at2 = pad_xy("2")?;
        let at3 = pad_xy("3")?;
        let at4 = pad_xy("4")?;

        let crystal_cases: &[(&str, CrystalPinout, &str, (f64, f64))] = &[
            ("X1", CrystalPinout::CaseOn13, "2", at2),
            ("X2", CrystalPinout::CaseOn13, "4", at4),
            ("CASE1", CrystalPinout::CaseOn13, "1", at1),
            ("CASE2", CrystalPinout::CaseOn13, "3", at3),
            ("X1", CrystalPinout::CaseOn24, "1", at1),
            ("X2", CrystalPinout::CaseOn24, "3", at3),
            ("CASE1", CrystalPinout::CaseOn24, "2", at2),
            ("CASE2", CrystalPinout::CaseOn24, "4", at4),
        ];
        for (logical, pinout, pad_num, (x, y)) in crystal_cases {
            let part = generate_timing_part(
                TimingKind::Crystal,
                16e6,
                TimingPackage::Chip3225,
                "18 pF",
                "",
                *pinout,
                OscillatorPinout::VddOnPin4,
            )?;
            let pin = part
                .symbol
                .pins
                .iter()
                .find(|p| p.name == *logical)
                .ok_or_else(|| format!("pin {logical} missing"))?;
            assert_eq!(pin.number, *pad_num);
            let center = pad_center(&part.footprint, pad_num)?;
            assert!((center.x - x).abs() < 1e-9 && (center.y - y).abs() < 1e-9);
        }

        let osc_common: &[(&str, &str, (f64, f64))] = &[
            ("EN", "1", at1),
            ("GND", "2", at2),
            ("OUT", "3", at3),
            ("VDD", "4", at4),
        ];
        let part_v4 = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "3.3 V",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?;
        for (logical, pad_num, (x, y)) in osc_common {
            let pin = part_v4
                .symbol
                .pins
                .iter()
                .find(|p| p.name == *logical)
                .ok_or_else(|| format!("pin {logical} missing"))?;
            assert_eq!(pin.number, *pad_num);
            let center = pad_center(&part_v4.footprint, pad_num)?;
            assert!((center.x - x).abs() < 1e-9 && (center.y - y).abs() < 1e-9);
        }

        let part_v1 = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "3.3 V",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin1,
        )?;
        let osc_v1: &[(&str, &str, (f64, f64))] = &[
            ("VDD", "1", at1),
            ("GND", "2", at2),
            ("OUT", "3", at3),
            ("EN", "4", at4),
        ];
        for (logical, pad_num, (x, y)) in osc_v1 {
            let pin = part_v1
                .symbol
                .pins
                .iter()
                .find(|p| p.name == *logical)
                .ok_or_else(|| format!("pin {logical} missing"))?;
            assert_eq!(pin.number, *pad_num);
            let center = pad_center(&part_v1.footprint, pad_num)?;
            assert!((center.x - x).abs() < 1e-9 && (center.y - y).abs() < 1e-9);
        }

        let can = generate_timing_part(
            TimingKind::Crystal,
            8e6,
            TimingPackage::Hc49Can,
            "20 pF",
            "",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?;
        for (logical, num, x) in [("X1", "1", -2.44), ("X2", "2", 2.44)] {
            let pin = can
                .symbol
                .pins
                .iter()
                .find(|p| p.name == logical)
                .ok_or_else(|| format!("pin {logical} missing"))?;
            assert_eq!(pin.number, num);
            let center = pad_center(&can.footprint, num)?;
            assert!((center.x - x).abs() < 1e-9 && center.y.abs() < 1e-9);
        }
        Ok(())
    }

    #[test]
    fn oscillator_symbol_pins_sit_outside_the_square_body() -> Result<(), String> {
        let part = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "3.3 V",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?;
        for pin in &part.symbol.pins {
            let outboard = pin.position.x.abs() > HALF_WIDTH || pin.position.y.abs() > HALF_WIDTH;
            assert!(
                outboard,
                "pin {} connection must sit outside the body",
                pin.name
            );
            let inner = pin.stem_end();
            assert!(
                inner.x.abs() <= HALF_WIDTH + 1e-6 && inner.y.abs() <= HALF_WIDTH + 1e-6,
                "pin {} stem must reach the body edge",
                pin.name
            );
        }
        Ok(())
    }

    #[test]
    fn plate_x_is_not_duplicated_between_symbol_and_test() -> Result<(), String> {
        let symbol = sample_hc49_crystal_symbol()?;
        for (x, _, _) in crystal_plate_vertical_lines(&symbol)? {
            assert!(
                (x.abs() - CRYSTAL_PLATE_X).abs() < 1e-9,
                "plate line x {x} must match CRYSTAL_PLATE_X"
            );
        }
        Ok(())
    }

    #[test]
    fn moving_plates_without_moving_pin_stems_fails() -> Result<(), String> {
        let mut shifted = sample_hc49_crystal_symbol()?;
        for ug in &mut shifted.graphics {
            let Graphic::Line { start, end, .. } = &mut ug.primitive else {
                continue;
            };
            if (start.x - end.x).abs() >= 1e-9 {
                continue;
            }
            if (start.y.abs() - CRYSTAL_PLATE_Y).abs() >= 1e-6 {
                continue;
            }
            start.x += 0.1;
            end.x += 0.1;
        }
        if assert_hc49_pin_stems_touch_plate_graphics(&shifted).is_ok() {
            return Err("offset plates should break pin alignment".into());
        }
        Ok(())
    }

    #[test]
    fn hc49_symbol_pins_touch_the_crystal_plates_passes_with_current_symbol() -> Result<(), String>
    {
        assert_hc49_pin_stems_touch_plate_graphics(&sample_hc49_crystal_symbol()?)
    }

    #[test]
    fn hc49_symbol_pins_touch_the_crystal_plates() -> Result<(), String> {
        hc49_symbol_pins_touch_the_crystal_plates_passes_with_current_symbol()
    }

    #[test]
    fn nan_stem_end_x_fails_hc49_symbol_pins_touch_the_crystal_plates() -> Result<(), String> {
        let mut symbol = sample_hc49_crystal_symbol()?;
        let pin = symbol
            .pins
            .iter_mut()
            .find(|p| p.name == "X1")
            .ok_or_else(|| "pin X1 missing".to_string())?;
        pin.position.x = f64::NAN;
        if assert_hc49_pin_stems_touch_plate_graphics(&symbol).is_ok() {
            return Err("NaN stem end x must fail the HC-49 plate touch check".into());
        }
        Ok(())
    }

    #[test]
    fn nan_stem_end_y_fails_hc49_symbol_pins_touch_the_crystal_plates() -> Result<(), String> {
        let mut symbol = sample_hc49_crystal_symbol()?;
        let pin = symbol
            .pins
            .iter_mut()
            .find(|p| p.name == "X1")
            .ok_or_else(|| "pin X1 missing".to_string())?;
        pin.position.y = f64::NAN;
        if assert_hc49_pin_stems_touch_plate_graphics(&symbol).is_ok() {
            return Err("NaN stem end y must fail the HC-49 plate touch check".into());
        }
        Ok(())
    }

    #[test]
    fn plate_x_and_y_limits_still_apply_for_hc49_symbol_pins() -> Result<(), String> {
        let mut off_plate_x = sample_hc49_crystal_symbol()?;
        let pin = off_plate_x
            .pins
            .iter_mut()
            .find(|p| p.name == "X1")
            .ok_or_else(|| "pin X1 missing".to_string())?;
        pin.position.x += 0.5;
        if assert_hc49_pin_stems_touch_plate_graphics(&off_plate_x).is_ok() {
            return Err("stem end x off the plate must fail the HC-49 plate touch check".into());
        }
        let mut off_plate_y = sample_hc49_crystal_symbol()?;
        let pin = off_plate_y
            .pins
            .iter_mut()
            .find(|p| p.name == "X1")
            .ok_or_else(|| "pin X1 missing".to_string())?;
        pin.position.y = 5.0;
        if assert_hc49_pin_stems_touch_plate_graphics(&off_plate_y).is_ok() {
            return Err("stem end y off the plate must fail the HC-49 plate touch check".into());
        }
        Ok(())
    }

    #[test]
    fn four_pad_crystal_case_pins_touch_the_plates() -> Result<(), String> {
        let part = generate_timing_part(
            TimingKind::Crystal,
            16e6,
            TimingPackage::Chip3225,
            "20 pF",
            "",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?;
        for pin in &part.symbol.pins {
            if pin.name != "CASE1" && pin.name != "CASE2" {
                continue;
            }
            assert!(
                (pin.position.y - CASE_PIN_Y).abs() < 1e-6,
                "case pin {} connection must stay on the schematic grid",
                pin.name
            );
            let stem = pin.stem_end();
            assert!(
                (stem.x - pin.position.x).abs() < 1e-6,
                "case pin {} stem must stay on the plate x",
                pin.name
            );
            assert!(
                (stem.y - CRYSTAL_PLATE_Y).abs() < 1e-6,
                "case pin {} stem must touch the plate top",
                pin.name
            );
        }
        let off_grid = check_symbol(&part.symbol)
            .iter()
            .any(|f| f.code == "lib_pin_off_grid");
        assert!(
            !off_grid,
            "four-pad crystal symbol must not report lib_pin_off_grid"
        );
        Ok(())
    }

    #[test]
    fn two_comma_decimal_load_capacitances_get_distinct_library_names() -> Result<(), String> {
        let twelve_five = generate_timing_part(
            TimingKind::Crystal,
            16e6,
            TimingPackage::Chip3225,
            "12,5 pF",
            "",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?;
        let one_twenty_five = generate_timing_part(
            TimingKind::Crystal,
            16e6,
            TimingPackage::Chip3225,
            "125 pF",
            "",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?;
        assert_ne!(twelve_five.mpn, one_twenty_five.mpn);
        assert_ne!(twelve_five.symbol.name, one_twenty_five.symbol.name);
        Ok(())
    }

    #[test]
    fn two_comma_decimal_ratings_get_distinct_library_names() -> Result<(), String> {
        let three_three = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "3,3 V",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?;
        let thirty_three = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "33 V",
            CrystalPinout::CaseOn24,
            OscillatorPinout::VddOnPin4,
        )?;
        assert_ne!(three_three.mpn, thirty_three.mpn);
        assert_ne!(three_three.symbol.name, thirty_three.symbol.name);
        Ok(())
    }

    #[test]
    fn two_supply_voltages_that_differ_only_by_decimal_placement_get_distinct_names()
    -> Result<(), String> {
        let one_two_five = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "1.25 V",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        )?;
        let twelve_five = generate_timing_part(
            TimingKind::Oscillator,
            25e6,
            TimingPackage::Chip3225,
            "",
            "12.5 V",
            CrystalPinout::CaseOn13,
            OscillatorPinout::VddOnPin1,
        )?;
        assert_ne!(one_two_five.mpn, twelve_five.mpn);
        assert_ne!(one_two_five.symbol.name, twelve_five.symbol.name);
        Ok(())
    }
}
