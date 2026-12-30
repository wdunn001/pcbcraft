//! Generic bridge rectifiers from ratings, package and named pinout.
//!
//! # Rules
//! - No manufacturer part number; keywords mark the part as generic.
//! - Ratings are stored as entered; nothing is guessed.
//! - Symbol pin numbers match footprint pads; pin names show +, - and AC terminals.
//!
//! # Dependencies
//! - crates/library/src/bridge_pinout.rs
//! - crates/library/src/footprint_generate.rs
//! - crates/library/src/online_import.rs (`generic_symbol_for`)
//!
//! # Do not
//! - Add packages beyond DIP-4 and SOIC-4 without a matching land pattern family.

// Through hole: Vishay DFM outline (document 88571), pins 5.0 to 5.2 mm apart in a row and
// rows 7.6 to 8.9 mm apart. Surface mount: Vishay MBS TO-269AA outline (document 88661), pins
// 2.41 to 2.67 mm apart and a 6.4 to 6.9 mm lead span.

/// In-row pin pitch for DB-style four-lead through-hole bridge bodies (~5.1 mm).
pub const BRIDGE_DIP4_PITCH_MM: f64 = 5.1;
/// Row spacing for DB-style four-lead through-hole bridge bodies (7.62 mm; nominal 300 mil DIP row).
pub const BRIDGE_DIP4_ROW_SPACING_MM: f64 = 7.62;
/// Gull-wing pitch for four-lead mini SMD bridge land patterns (2.5 mm; TO-269AA class).
pub const BRIDGE_SOIC4_PITCH_MM: f64 = 2.5;
/// Pad length along the lead for four-lead mini SMD bridge land patterns (1.5 mm; TO-269AA nominal land).
pub const BRIDGE_SOIC4_PAD_LENGTH_MM: f64 = 1.5;
/// Pad width across the lead for four-lead mini SMD bridge land patterns (1.0 mm; TO-269AA nominal land).
pub const BRIDGE_SOIC4_PAD_WIDTH_MM: f64 = 1.0;
/// Centre-to-centre spacing between opposite pad rows (6.0 mm; TO-269AA nominal land).
pub const BRIDGE_SOIC4_ROW_CENTER_SPACING_MM: f64 = 6.0;

use crate::bridge_pinout::{BridgePackage, BridgePinout, apply_terminal_names};
use crate::footprint_generate::{LandPatternDensity, LandPatternParams, generate_footprint};
use crate::online_import::generic_symbol_for;
use crate::{FootprintDefinition, SymbolDefinition};
use std::collections::BTreeMap;

/// Electrical ratings entered on the form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeRatings {
    /// Peak reverse voltage in volts.
    pub vrrm_v: f64,
    /// Average forward current in amperes.
    pub if_a: f64,
}

/// A generated generic bridge rectifier.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedBridge {
    /// Project-library name and generic catalog label.
    pub catalog_name: String,
    /// Land pattern for DIP-4 or SOIC-4.
    pub footprint: FootprintDefinition,
    /// Symbol whose pins match the footprint pads.
    pub symbol: SymbolDefinition,
    /// DIP or SOIC package family.
    pub package: BridgePackage,
    /// Named terminal-to-pad mapping used for this part.
    pub pinout: BridgePinout,
    /// Ratings copied from the form without guessing.
    pub ratings: BridgeRatings,
    /// Closed parameter keys for the part record.
    pub parameters: BTreeMap<String, String>,
}

fn validate_ratings(r: &BridgeRatings) -> Result<(), String> {
    if !r.vrrm_v.is_finite() || r.vrrm_v <= 0.0 || r.vrrm_v > 10_000.0 {
        return Err("reverse voltage must be a positive number up to 10000 V".into());
    }
    if !r.if_a.is_finite() || r.if_a <= 0.0 || r.if_a > 100.0 {
        return Err("forward current must be a positive number up to 100 A".into());
    }
    Ok(())
}

fn soic4_body_width_for_row_centers(row_center_mm: f64, pad_extent_mm: f64) -> f64 {
    row_center_mm - pad_extent_mm
}

fn footprint_params(package: BridgePackage, name: &str) -> LandPatternParams {
    match package {
        BridgePackage::Dip4 => LandPatternParams {
            name: name.into(),
            description: "generic DIP-4 bridge rectifier".into(),
            keywords: "generic bridge rectifier dip".into(),
            pitch: BRIDGE_DIP4_PITCH_MM,
            pin_count: 4,
            row_spacing: BRIDGE_DIP4_ROW_SPACING_MM,
            ..LandPatternParams::default()
        },
        BridgePackage::Soic4 => LandPatternParams {
            name: name.into(),
            description: "generic SOIC-4 bridge rectifier".into(),
            keywords: "generic bridge rectifier soic".into(),
            pitch: BRIDGE_SOIC4_PITCH_MM,
            pin_count: 4,
            body_width: soic4_body_width_for_row_centers(
                BRIDGE_SOIC4_ROW_CENTER_SPACING_MM,
                BRIDGE_SOIC4_PAD_LENGTH_MM,
            ),
            lead_width: BRIDGE_SOIC4_PAD_WIDTH_MM,
            pad_length: BRIDGE_SOIC4_PAD_LENGTH_MM,
            ..LandPatternParams::default()
        },
    }
}

fn land_family(package: BridgePackage) -> &'static str {
    match package {
        BridgePackage::Dip4 => "dip",
        BridgePackage::Soic4 => "soic",
    }
}

fn catalog_name(package: BridgePackage, pinout: BridgePinout, ratings: &BridgeRatings) -> String {
    format!(
        "GEN-BRIDGE-{}-{}-V{}V-I{}A",
        package.token().replace('-', ""),
        pinout.name_token(),
        trim_num(ratings.vrrm_v),
        trim_num(ratings.if_a)
    )
}

fn parameters_map(ratings: &BridgeRatings) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("Vrrm".into(), format!("{}", ratings.vrrm_v));
    m.insert("If".into(), format!("{}", ratings.if_a));
    m
}

fn trim_num(v: f64) -> String {
    if !v.is_finite() {
        return format!("{v}");
    }
    if v == 0.0 {
        return "0".into();
    }
    let abs = v.abs();
    if abs < 1e-4 || abs >= 1_000_000.0 {
        let mut text = format!("{v:.3e}");
        if let Some((mant, exp)) = text.split_once('e') {
            let mant = mant.trim_end_matches('0').trim_end_matches('.');
            text = format!("{mant}e{exp}");
        }
        return text;
    }
    let text = format!("{v:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Value text for the schematic.
pub fn bridge_value_text(ratings: &BridgeRatings) -> String {
    format!(
        "{} V {} A bridge",
        trim_num(ratings.vrrm_v),
        trim_num(ratings.if_a)
    )
}

/// Build footprint, symbol and metadata for one configuration.
///
/// # Rules
/// - Pinout must use pads 1 to 4 exactly once.
/// - Returns a plain sentence when ratings or the map are out of range.
pub fn generate_bridge(
    package: BridgePackage,
    pinout: BridgePinout,
    ratings: &BridgeRatings,
) -> Result<GeneratedBridge, String> {
    validate_ratings(ratings)?;
    if !pinout.is_valid() {
        return Err("each terminal must use a different pad among 1 to 4".into());
    }
    let name = catalog_name(package, pinout, ratings);
    if name.len() > 128 {
        return Err("generated part name is too long for the library".into());
    }
    let params = footprint_params(package, &name);
    let family = land_family(package);
    let footprint = generate_footprint(family, LandPatternDensity::Nominal, &params)?;
    let mut symbol = generic_symbol_for(&footprint).map_err(|e| e.to_string())?;
    symbol.name.clone_from(&name);
    symbol.value = bridge_value_text(ratings);
    symbol.reference = "BR".into();
    symbol.footprint.clone_from(&footprint.name);
    symbol.description = format!(
        "generic {} bridge rectifier, pinout {}",
        package.token(),
        pinout.description_text()
    );
    symbol.keywords = format!(
        "generic bridge rectifier {}",
        package.token().to_ascii_lowercase()
    );
    apply_terminal_names(&mut symbol, pinout);
    symbol.validate().map_err(|e| e.to_string())?;
    let parameters = parameters_map(ratings);
    Ok(GeneratedBridge {
        catalog_name: name,
        footprint,
        symbol,
        package,
        pinout,
        ratings: *ratings,
        parameters,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FootprintPad;
    use crate::bridge_pinout::{bridge_pinouts, validate_bridge_geometry};

    #[test]
    fn whole_number_bridge_ratings_stay_readable_in_name_and_value() -> Result<(), String> {
        let pinout = bridge_pinouts()[0];
        let ratings = BridgeRatings {
            vrrm_v: 600.0,
            if_a: 10.0,
        };
        let part = generate_bridge(BridgePackage::Dip4, pinout, &ratings)?;
        if !part.catalog_name.contains("V600V") {
            return Err(format!(
                "600 V must stay in the catalog name, got {}",
                part.catalog_name
            ));
        }
        if !part.catalog_name.contains("I10A") {
            return Err(format!(
                "10 A must stay in the catalog name, got {}",
                part.catalog_name
            ));
        }
        let value = bridge_value_text(&ratings);
        if value != "600 V 10 A bridge" {
            return Err(format!("expected 600 V 10 A bridge, got {value}"));
        }
        Ok(())
    }

    #[test]
    #[test]
    fn a_tiny_rating_stays_within_the_name_limit() -> Result<(), String> {
        let pinout = bridge_pinouts()[0];
        let ratings = BridgeRatings {
            vrrm_v: 50.0,
            if_a: 1e-8,
        };
        let part = generate_bridge(BridgePackage::Dip4, pinout, &ratings)?;
        if part.catalog_name.len() > 128 {
            return Err(format!(
                "catalog name must fit the library limit, got {} bytes: {}",
                part.catalog_name.len(),
                part.catalog_name
            ));
        }
        if !part.catalog_name.contains('e') {
            return Err(format!(
                "tiny current should use compact notation, got {}",
                part.catalog_name
            ));
        }
        Ok(())
    }

    #[test]
    fn a_bad_voltage_is_refused() -> Result<(), String> {
        let pinout = bridge_pinouts()[0];
        let ratings = BridgeRatings {
            vrrm_v: 0.0,
            if_a: 1.0,
        };
        match generate_bridge(BridgePackage::Dip4, pinout, &ratings) {
            Err(err) if err.contains("reverse voltage") => Ok(()),
            Err(err) => Err(format!("unexpected error: {err}")),
            Ok(_) => Err("expected zero volts to be refused".into()),
        }
    }

    fn pad_by_number<'a>(
        footprint: &'a FootprintDefinition,
        number: &str,
    ) -> Result<&'a FootprintPad, String> {
        footprint
            .pads
            .iter()
            .find(|p| p.number == number)
            .ok_or_else(|| format!("missing pad {number}"))
    }

    fn approx_mm(a: f64, b: f64, label: &str) -> Result<(), String> {
        if (a - b).abs() > 0.05 {
            return Err(format!("{label}: expected {b:.3} mm, got {a:.3} mm"));
        }
        Ok(())
    }

    #[test]
    fn bridge_dip_and_soic_land_pitch_match_rectifier_packages() -> Result<(), String> {
        let ratings = BridgeRatings {
            vrrm_v: 400.0,
            if_a: 1.0,
        };
        let pinout = bridge_pinouts()[0];
        let dip = generate_bridge(BridgePackage::Dip4, pinout, &ratings)?;
        let p1 = pad_by_number(&dip.footprint, "1")?;
        let p2 = pad_by_number(&dip.footprint, "2")?;
        let p3 = pad_by_number(&dip.footprint, "3")?;
        approx_mm(
            (p2.position.y - p1.position.y).abs(),
            BRIDGE_DIP4_PITCH_MM,
            "DIP pitch",
        )?;
        approx_mm(
            (p3.position.x - p1.position.x).abs(),
            BRIDGE_DIP4_ROW_SPACING_MM,
            "DIP row spacing",
        )?;

        let soic = generate_bridge(BridgePackage::Soic4, pinout, &ratings)?;
        let s1 = pad_by_number(&soic.footprint, "1")?;
        let s2 = pad_by_number(&soic.footprint, "2")?;
        let s3 = pad_by_number(&soic.footprint, "3")?;
        approx_mm(
            (s2.position.y - s1.position.y).abs(),
            BRIDGE_SOIC4_PITCH_MM,
            "SOIC pitch",
        )?;
        approx_mm(
            (s3.position.x - s1.position.x).abs(),
            BRIDGE_SOIC4_ROW_CENTER_SPACING_MM,
            "SOIC row centre spacing",
        )?;
        approx_mm(
            s1.size.x,
            BRIDGE_SOIC4_PAD_LENGTH_MM,
            "SOIC pad along the lead",
        )?;
        approx_mm(
            s1.size.y,
            BRIDGE_SOIC4_PAD_WIDTH_MM,
            "SOIC pad across the lead",
        )?;
        Ok(())
    }

    #[test]
    fn dip_and_soic_pinouts_validate() -> Result<(), String> {
        let ratings = BridgeRatings {
            vrrm_v: 400.0,
            if_a: 2.0,
        };
        for &pinout in bridge_pinouts() {
            for package in [BridgePackage::Dip4, BridgePackage::Soic4] {
                let part = generate_bridge(package, pinout, &ratings)?;
                validate_bridge_geometry(&part.symbol, &part.footprint, pinout)?;
            }
        }
        Ok(())
    }
}
