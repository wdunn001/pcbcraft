//! Test point generator: round pad or through-hole footprint and matching symbol.
//!
//! # Rules
//! - Pad diameters are 0.3 to 5.0 mm; drills are 0.3 to 3.0 mm.
//! - Pinouts name the pad number; the symbol pin uses the same number.
//! - Parts are generic: no manufacturer part number.
//!
//! # Dependencies
//! - crates/library/src/footprint_generate.rs (`generate_footprint`)
//!
//! # Do not
//! - Add paste to a surface-mount test pad.

use crate::footprint_generate::{LandPatternDensity, LandPatternParams, generate_footprint};
use crate::pin_pad_map::{PinPadMap, auto_fill};
use crate::{FootprintDefinition, Graphic, SymbolDefinition, SymbolPin, UnitGraphic};
use pcbcraft_geom::Point;

/// Surface-mount round pad or plated through-hole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestPointStyle {
    /// Round surface-mount pad; no paste aperture.
    RoundSmd,
    /// Plated through-hole with diameter equal to the drill size.
    RoundThru,
}

/// Named pin-to-pad numbering used by different libraries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestPointPinout {
    /// Pin and pad both numbered `1`.
    Pin1,
    /// Pin and pad both labeled `A`.
    PinA,
    /// Pin and pad both labeled `TP`.
    PinTp,
}

impl TestPointPinout {
    /// Every offered pinout.
    pub const ALL: [Self; 3] = [Self::Pin1, Self::PinA, Self::PinTp];

    /// Stable id for filenames and part names.
    pub fn id(self) -> &'static str {
        match self {
            Self::Pin1 => "pin1",
            Self::PinA => "pina",
            Self::PinTp => "pintp",
        }
    }

    /// Plain name shown in the Library form.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pin1 => "Pin 1",
            Self::PinA => "Pin A",
            Self::PinTp => "Pin TP",
        }
    }

    /// The symbol pin and footprint pad share this number.
    pub fn pad_number(self) -> &'static str {
        match self {
            Self::Pin1 => "1",
            Self::PinA => "A",
            Self::PinTp => "TP",
        }
    }

    /// Schematic pin name, the same text as the pin number.
    pub fn pin_name(self) -> &'static str {
        match self {
            Self::Pin1 => "1",
            Self::PinA => "A",
            Self::PinTp => "TP",
        }
    }
}

/// A generated generic test point.
#[derive(Clone, Debug)]
pub struct GeneratedTestPoint {
    /// Generic id, not a catalog part number.
    pub id: String,
    /// One-pad land pattern for the board.
    pub footprint: FootprintDefinition,
    /// One-pin schematic symbol linked to the footprint.
    pub symbol: SymbolDefinition,
    /// Surface-mount pad or through-hole.
    pub style: TestPointStyle,
    /// Pad diameter or drill size in millimetres.
    pub size_mm: f64,
    /// How the lone pin and pad are numbered.
    pub pinout: TestPointPinout,
}

/// Build a test point from style, size and pinout.
pub fn generate_test_point(
    style: TestPointStyle,
    size_mm: f64,
    pinout: TestPointPinout,
) -> Result<GeneratedTestPoint, String> {
    if !size_mm.is_finite() {
        return Err("size must be a finite number in millimetres".into());
    }
    match style {
        TestPointStyle::RoundSmd if !(0.3..=5.0).contains(&size_mm) => {
            return Err("round pad diameter must be 0.3 to 5.0 mm".into());
        }
        TestPointStyle::RoundThru if !(0.3..=3.0).contains(&size_mm) => {
            return Err("drill diameter must be 0.3 to 3.0 mm".into());
        }
        _ => {}
    }
    let pad_number = pinout.pad_number();
    let size_tag = format_size_mm(size_mm);
    let id = match style {
        TestPointStyle::RoundSmd => format!("GEN-TP-SMD-{size_tag}-{}", pinout.id()),
        TestPointStyle::RoundThru => format!("GEN-TP-TH-{size_tag}-{}", pinout.id()),
    };
    let family = match style {
        TestPointStyle::RoundSmd => "test_point_smd",
        TestPointStyle::RoundThru => "test_point_thru",
    };
    let params = LandPatternParams {
        name: id.clone(),
        description: String::new(),
        keywords: String::new(),
        pitch: 0.0,
        pin_count: 1,
        body_length: size_mm,
        body_width: size_mm,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: if style == TestPointStyle::RoundThru {
            size_mm
        } else {
            0.0
        },
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 0.0,
        pad_number: pad_number.to_owned(),
    };
    let footprint = generate_footprint(family, LandPatternDensity::Nominal, &params)?;
    let symbol = test_point_symbol(&id, &footprint.name, pinout)?;
    Ok(GeneratedTestPoint {
        id,
        footprint,
        symbol,
        style,
        size_mm,
        pinout,
    })
}

fn format_size_mm(v: f64) -> String {
    let scaled = (v * 100.0).round() as u32;
    format!("{scaled}")
}

fn test_point_symbol(
    name: &str,
    footprint_name: &str,
    pinout: TestPointPinout,
) -> Result<SymbolDefinition, String> {
    const GRID: f64 = 2.54;
    let pin = SymbolPin {
        number: pinout.pad_number().to_owned(),
        name: pinout.pin_name().to_owned(),
        position: Point::new(-GRID, 0.0),
        angle: 0.0,
        length: GRID,
        electrical_type: "passive".into(),
        unit: 1,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    };
    let graphics = vec![UnitGraphic {
        unit: 1,
        body_style: 1,
        primitive: Graphic::Circle {
            center: Point::new(0.762, 0.0),
            radius: 0.762,
            width: 0.254,
            fill: "none".into(),
            layer: String::new(),
        },
    }];
    let symbol = SymbolDefinition {
        name: name.to_owned(),
        reference: "TP".into(),
        value: "Test point".into(),
        description: "Test point".into(),
        keywords: "test point generic".into(),
        footprint: footprint_name.to_owned(),
        set: String::new(),
        pins: vec![pin],
        graphics,
        extends: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    symbol.validate().map_err(|e| e.to_string())?;
    Ok(symbol)
}

/// Pin-to-pad map for a generated part (pin number equals pad number).
pub fn pin_pad_map_for(part: &GeneratedTestPoint) -> PinPadMap {
    auto_fill(&part.symbol, &part.footprint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin_pad_map::validate_pin_pad_map;

    #[test]
    fn every_pinout_maps_pins_to_pads_for_both_styles() -> Result<(), String> {
        for style in [TestPointStyle::RoundSmd, TestPointStyle::RoundThru] {
            let size = match style {
                TestPointStyle::RoundSmd => 1.0,
                TestPointStyle::RoundThru => 1.0,
            };
            for pinout in TestPointPinout::ALL {
                let part = generate_test_point(style, size, pinout)?;
                let map = pin_pad_map_for(&part);
                let findings = validate_pin_pad_map(&part.symbol, &part.footprint, &map);
                assert!(findings.is_empty(), "{style:?} {pinout:?}: {findings:?}");
                assert_eq!(part.symbol.pins.len(), 1);
                assert_eq!(part.footprint.pads.len(), 1);
                assert_eq!(part.symbol.pins[0].number, pinout.pad_number());
                assert_eq!(part.footprint.pads[0].number, pinout.pad_number());
            }
        }
        Ok(())
    }

    #[test]
    fn a_round_smd_test_point_has_mask_and_no_paste_layer() -> Result<(), String> {
        let part = generate_test_point(TestPointStyle::RoundSmd, 1.0, TestPointPinout::Pin1)?;
        let pad = part
            .footprint
            .pads
            .first()
            .ok_or("footprint needs one pad")?;
        assert!(
            pad.layers.iter().any(|layer| layer.contains("Mask")),
            "test pad needs a mask opening, layers: {:?}",
            pad.layers
        );
        assert!(
            !pad.layers.iter().any(|layer| layer.contains("Paste")),
            "test pad must not include paste, layers: {:?}",
            pad.layers
        );
        Ok(())
    }

    #[test]
    fn the_silkscreen_ring_stays_inside_the_courtyard() -> Result<(), String> {
        for style in [TestPointStyle::RoundSmd, TestPointStyle::RoundThru] {
            let part = generate_test_point(style, 1.0, TestPointPinout::Pin1)?;
            let mut ring = None;
            let mut courtyard = None;
            for graphic in &part.footprint.graphics {
                match graphic {
                    Graphic::Circle { radius, width, .. } => ring = Some(radius + width / 2.0),
                    Graphic::Rectangle { end, layer, .. } if layer == "pcbcraft.courtyard" => {
                        courtyard = Some(end.x);
                    }
                    _ => {}
                }
            }
            let ring = ring.ok_or("the footprint draws a ring")?;
            let courtyard = courtyard.ok_or("the footprint has a courtyard")?;
            assert!(ring <= courtyard + 1e-9, "{style:?}: {ring} {courtyard}");
        }
        Ok(())
    }

    #[test]
    fn a_bad_size_is_refused() {
        assert!(generate_test_point(TestPointStyle::RoundSmd, 0.1, TestPointPinout::Pin1).is_err());
        assert!(
            generate_test_point(TestPointStyle::RoundThru, 4.0, TestPointPinout::Pin1).is_err()
        );
    }
}
