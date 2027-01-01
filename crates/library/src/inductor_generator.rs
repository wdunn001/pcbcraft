//! Chip inductor generator: footprint, symbol and generic part number from value and ratings.
//!
//! # Rules
//! - Package codes are imperial: 0402, 0603, 0805, 1206.
//! - Part numbers use the EIA value code with an H suffix, plus a current slug and tolerance.
//! - The swapped pinout appends `-P1P2` so two pinouts at the same value do not share one symbol name.
//! - Inductance: 1e-9 <= value <= 1e-3 henries. Tolerance is 1 to 20 percent.
//! - Current rating text is stored as entered; the slug in the part number keeps letters and digits only.
//! - Pinouts are offered by name; symbol pin numbers match the chosen footprint pads.
//!
//! # Dependencies
//! - crates/library/src/passive_series.rs (`ESeries`, `value_in_series`, `inductor_value_code`)
//! - crates/library/src/ipc7351.rs (`generate_footprint_from_key`)
//!
//! # Do not
//! - Add package codes beyond the four standard chip sizes without IPC review.

use crate::ipc7351::generate_footprint_from_key;
use crate::passive_series::{ESeries, inductor_value_code, value_in_series};
use crate::{
    FootprintDefinition, PackageFamily, PackageKey, SymbolDefinition, SymbolPin, UnitGraphic,
};
use pcbcraft_geom::Point;

/// Named pinout for chip inductors where makers disagree on terminal numbering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InductorPinout {
    /// Schematic pin 1 reaches footprint pad 1.
    Pin1AtPad1,
    /// Schematic pin 1 reaches footprint pad 2 and pin 2 reaches pad 1.
    Pin1AtPad2,
}

/// Every pinout the generator offers.
pub const INDUCTOR_PINOUTS: [InductorPinout; 2] =
    [InductorPinout::Pin1AtPad1, InductorPinout::Pin1AtPad2];

impl InductorPinout {
    /// Stable id for tests and storage.
    pub fn id(self) -> &'static str {
        match self {
            Self::Pin1AtPad1 => "pin_1_at_pad_1",
            Self::Pin1AtPad2 => "pin_1_at_pad_2",
        }
    }

    /// Footprint pad number wired to a schematic pin named `logical`.
    pub fn pad_for_logical(self, logical: &str) -> Option<&'static str> {
        match (self, logical) {
            (Self::Pin1AtPad1, "1") => Some("1"),
            (Self::Pin1AtPad1, "2") => Some("2"),
            (Self::Pin1AtPad2, "1") => Some("2"),
            (Self::Pin1AtPad2, "2") => Some("1"),
            _ => None,
        }
    }

    /// Suffix for generic part numbers; the default pinout keeps the shorter name.
    fn mpn_suffix(self) -> &'static str {
        match self {
            Self::Pin1AtPad1 => "",
            Self::Pin1AtPad2 => "-P1P2",
        }
    }
}

/// A generated chip inductor with footprint, symbol and generic part number.
#[derive(Clone, Debug)]
pub struct GeneratedInductor {
    /// Generic part number, not a manufacturer MPN.
    pub mpn: String,
    /// The two pad land pattern for the package.
    pub footprint: FootprintDefinition,
    /// The two pin symbol that matches the pads.
    pub symbol: SymbolDefinition,
    /// Inductance in henries.
    pub value: f64,
    /// The imperial package code such as 0603.
    pub package: String,
    /// Which footprint pad each schematic pin reaches.
    pub pinout: InductorPinout,
    /// Current rating exactly as entered.
    pub current_rating: String,
}

/// Generate a chip inductor from its value, package, series, tolerance, current and pinout.
///
/// # Rules
/// - Value must lie in the chosen E series.
/// - Returns Err for values outside the inductance range or unknown packages.
///
/// # Dependencies
/// - crates/library/src/passive_series.rs
/// - crates/library/src/ipc7351.rs
///
/// # Do not
/// - Fill in or alter the current rating text.
pub fn generate_inductor(
    series: ESeries,
    value: f64,
    package: &str,
    tolerance_pct: u8,
    current_rating: &str,
    pinout: InductorPinout,
) -> Result<GeneratedInductor, String> {
    if !(1..=20).contains(&tolerance_pct) {
        return Err("tolerance must be 1 to 20 percent".into());
    }
    value_in_series(series, value)?;
    validate_inductance(value)?;
    let current = normalize_current_rating(current_rating)?;
    let key = package_key_for_code(package)?;
    let code = inductor_value_code(value)?;
    let slug = current_slug(&current)?;
    let mpn = format!(
        "IND-{package}-{code}-{slug}-{tolerance_pct}{}",
        pinout.mpn_suffix()
    );
    let footprint = generate_footprint_from_key(&key, crate::LandPatternDensity::Nominal, &mpn)?;
    let symbol = inductor_symbol_for(&footprint, pinout)?;
    Ok(GeneratedInductor {
        mpn,
        footprint,
        symbol,
        value,
        package: package.to_owned(),
        pinout,
        current_rating: current,
    })
}

fn validate_inductance(value: f64) -> Result<(), String> {
    if !(1e-9..=1e-3).contains(&value) {
        return Err("inductance must be 1 nH to 1 mH".into());
    }
    Ok(())
}

fn normalize_current_rating(text: &str) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("current rating is required".into());
    }
    if t.len() > 32 {
        return Err("current rating must be at most 32 characters".into());
    }
    if t.chars().any(char::is_control) {
        return Err("current rating has invalid characters".into());
    }
    Ok(t.to_owned())
}

/// Builds the current portion of a generic part number from rating text.
///
/// A leading `.` or `,` before digits is treated as an implicit leading zero for the slug only.
/// The caller keeps the rating string exactly as entered.
fn current_slug(text: &str) -> Result<String, String> {
    let normalized = text.trim().replace(['µ', 'μ'], "u");
    if normalized.is_empty() {
        return Err("current rating is required".into());
    }
    let mut slug = String::new();
    let mut chars = normalized.chars().peekable();
    let mut saw_digit = false;
    let mut saw_decimal = false;
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            saw_digit = true;
            slug.push(c);
            chars.next();
        } else if (c == '.' || c == ',') && !saw_decimal {
            if !saw_digit {
                slug.push('0');
            }
            saw_decimal = true;
            slug.push('D');
            chars.next();
        } else if c.is_ascii_whitespace() {
            chars.next();
        } else {
            break;
        }
    }
    if !saw_digit {
        return Err("current rating must include a number".into());
    }
    for c in chars {
        if c.is_ascii_whitespace() {
            continue;
        }
        if c.is_ascii_alphanumeric() {
            slug.push(if c == 'µ' || c == 'μ' { 'u' } else { c });
        } else {
            return Err(
                "current rating has characters that cannot be encoded in the part number".into(),
            );
        }
    }
    if slug.len() > 16 {
        return Err("current rating is too long for the part number".into());
    }
    Ok(slug)
}

fn package_key_for_code(code: &str) -> Result<PackageKey, String> {
    let (length, width) = match code {
        "0402" => (1.0, 0.5),
        "0603" => (1.6, 0.8),
        "0805" => (2.0, 1.25),
        "1206" => (3.2, 1.6),
        _ => return Err(format!("unknown package code {code}")),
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

fn inductor_symbol_for(
    footprint: &FootprintDefinition,
    pinout: InductorPinout,
) -> Result<SymbolDefinition, String> {
    const GRID: f64 = 2.54;
    const HALF_WIDTH: f64 = 6.35;
    let pin = |logical: &str, x: f64| -> Result<SymbolPin, String> {
        let number = pinout
            .pad_for_logical(logical)
            .ok_or_else(|| format!("unknown logical pin {logical}"))?
            .to_owned();
        Ok(SymbolPin {
            number,
            name: logical.to_owned(),
            position: Point::new(x, 0.0),
            angle: if x < 0.0 { 0.0 } else { 180.0 },
            length: GRID,
            electrical_type: "passive".into(),
            unit: 1,
            body_style: 1,
            graphical_style: "line".into(),
            visible: true,
        })
    };
    let pins = vec![
        pin("1", -(HALF_WIDTH + GRID))?,
        pin("2", HALF_WIDTH + GRID)?,
    ];
    let graphics = vec![UnitGraphic {
        unit: 1,
        body_style: 1,
        primitive: crate::Graphic::Rectangle {
            start: Point::new(-HALF_WIDTH, -GRID),
            end: Point::new(HALF_WIDTH, GRID),
            width: 0.254,
            fill: "background".into(),
            layer: String::new(),
        },
    }];
    let symbol = SymbolDefinition {
        name: footprint.name.clone(),
        reference: "L".into(),
        value: footprint.name.clone(),
        description: "Generic inductor, no manufacturer part number.".into(),
        keywords: "inductor generic".into(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::passive_series::ESeries;

    fn pin_numbers(part: &GeneratedInductor) -> Vec<(String, String)> {
        part.symbol
            .pins
            .iter()
            .map(|p| (p.name.clone(), p.number.clone()))
            .collect()
    }

    #[test]
    fn each_pinout_wires_symbol_pins_to_footprint_pads() -> Result<(), String> {
        for pinout in INDUCTOR_PINOUTS {
            let part = generate_inductor(ESeries::E12, 10e-6, "0603", 10, "1.2 A", pinout)?;
            assert_eq!(part.footprint.pads.len(), 2);
            for pin in &part.symbol.pins {
                let pad = pinout
                    .pad_for_logical(&pin.name)
                    .ok_or_else(|| format!("logical pin {}", pin.name))?;
                assert_eq!(pin.number, pad, "pinout {:?} pin {}", pinout, pin.name);
                assert!(
                    part.footprint.pads.iter().any(|p| p.number == pad),
                    "pad {pad}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn pin_1_at_pad_2_swaps_pin_numbers() -> Result<(), String> {
        let direct = generate_inductor(
            ESeries::E12,
            10e-6,
            "0805",
            5,
            "500 mA",
            InductorPinout::Pin1AtPad1,
        )?;
        let swapped = generate_inductor(
            ESeries::E12,
            10e-6,
            "0805",
            5,
            "500 mA",
            InductorPinout::Pin1AtPad2,
        )?;
        assert_eq!(
            pin_numbers(&direct),
            vec![("1".into(), "1".into()), ("2".into(), "2".into())]
        );
        assert_eq!(
            pin_numbers(&swapped),
            vec![("1".into(), "2".into()), ("2".into(), "1".into())]
        );
        Ok(())
    }

    #[test]
    fn a_value_outside_the_chosen_series_is_refused() {
        let err = generate_inductor(
            ESeries::E24,
            10.5e-6,
            "0603",
            5,
            "1 A",
            InductorPinout::Pin1AtPad1,
        );
        assert!(err.is_err());
    }

    #[test]
    fn a_current_rating_with_only_a_decimal_separator_is_refused() {
        for rating in [".", ",", ". A", ".A"] {
            let err = generate_inductor(
                ESeries::E12,
                10e-6,
                "0603",
                10,
                rating,
                InductorPinout::Pin1AtPad1,
            );
            assert!(err.is_err(), "expected refusal for {rating:?}");
        }
    }

    #[test]
    fn a_leading_decimal_current_rating_is_accepted() -> Result<(), String> {
        let part = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            ".5 A",
            InductorPinout::Pin1AtPad1,
        )?;
        assert_eq!(part.current_rating, ".5 A");
        assert_eq!(part.mpn, "IND-0603-10UH-0D5A-10");
        Ok(())
    }

    #[test]
    fn leading_dot_and_zero_dot_current_ratings_share_part_number() -> Result<(), String> {
        let from_dot = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            ".5 A",
            InductorPinout::Pin1AtPad1,
        )?;
        let from_zero = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "0.5 A",
            InductorPinout::Pin1AtPad1,
        )?;
        assert_eq!(from_dot.mpn, from_zero.mpn);
        assert!(from_dot.mpn.contains("0D5A"));
        Ok(())
    }

    #[test]
    fn comma_decimal_current_rating_matches_dot_form_part_number() -> Result<(), String> {
        let comma = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            ",5 A",
            InductorPinout::Pin1AtPad1,
        )?;
        let dot = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "0.5 A",
            InductorPinout::Pin1AtPad1,
        )?;
        assert_eq!(comma.mpn, dot.mpn);
        assert_eq!(comma.current_rating, ",5 A");
        Ok(())
    }

    #[test]
    fn a_ten_microhenry_0603_part_is_named_ind_0603_10uh() -> Result<(), String> {
        let part = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "1.2 A",
            InductorPinout::Pin1AtPad1,
        )?;
        assert_eq!(part.mpn, "IND-0603-10UH-1D2A-10");
        assert_eq!(part.current_rating, "1.2 A");
        Ok(())
    }

    #[test]
    fn different_current_ratings_get_different_part_numbers() -> Result<(), String> {
        let a = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "1.2 A",
            InductorPinout::Pin1AtPad1,
        )?;
        let b = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "12 A",
            InductorPinout::Pin1AtPad1,
        )?;
        assert_ne!(a.mpn, b.mpn);
        let micro = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "500 µA",
            InductorPinout::Pin1AtPad1,
        )?;
        assert!(micro.mpn.contains("500uA"));
        Ok(())
    }

    #[test]
    fn comma_decimals_get_distinct_part_numbers_from_whole_numbers() -> Result<(), String> {
        let comma = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "1,2 A",
            InductorPinout::Pin1AtPad1,
        )?;
        let whole = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "12 A",
            InductorPinout::Pin1AtPad1,
        )?;
        assert_ne!(comma.mpn, whole.mpn);
        assert!(comma.mpn.contains("1D2A"));
        Ok(())
    }

    #[test]
    fn a_fraction_slash_in_the_rating_is_refused() {
        let err = generate_inductor(
            ESeries::E12,
            10e-6,
            "0603",
            10,
            "1/2 A",
            InductorPinout::Pin1AtPad1,
        );
        assert!(err.is_err());
    }

    #[test]
    fn the_swapped_pinout_gets_its_own_part_number() -> Result<(), String> {
        let args = (ESeries::E12, 10e-6, "0603", 10, "1 A");
        let direct = generate_inductor(
            args.0,
            args.1,
            args.2,
            args.3,
            args.4,
            InductorPinout::Pin1AtPad1,
        )?;
        let swapped = generate_inductor(
            args.0,
            args.1,
            args.2,
            args.3,
            args.4,
            InductorPinout::Pin1AtPad2,
        )?;
        assert_ne!(direct.mpn, swapped.mpn);
        assert_eq!(swapped.mpn, "IND-0603-10UH-1A-10-P1P2");
        assert_eq!(direct.symbol.name, direct.mpn);
        assert_eq!(swapped.symbol.name, swapped.mpn);
        Ok(())
    }
}
