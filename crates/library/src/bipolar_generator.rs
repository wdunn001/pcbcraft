//! Generic NPN and PNP bipolar transistors from ratings, package and named pinout.
//!
//! # Rules
//! - No manufacturer part number; keywords mark the part as generic.
//! - Ratings are stored as entered; nothing is guessed.
//! - Symbol pin numbers match footprint pads; pin names show B, E or C from the pinout.
//!
//! # Dependencies
//! - crates/library/src/bjt_pinout.rs
//! - crates/library/src/footprint_generate.rs
//! - crates/library/src/online_import.rs (`generic_symbol_for`)
//!
//! # Do not
//! - Add packages beyond SOT-23 and TO-92 without a matching land pattern family.

use crate::bjt_pinout::{BipolarPackage, BipolarPolarity, BjtPinout, apply_terminal_names};
use crate::footprint_generate::{LandPatternDensity, LandPatternParams, generate_footprint};
use crate::online_import::generic_symbol_for;
use crate::{FootprintDefinition, SymbolDefinition};
use std::collections::BTreeMap;

/// Electrical ratings entered on the form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BipolarRatings {
    /// Maximum collector to emitter voltage in volts.
    pub vceo_v: f64,
    /// Maximum collector current in amperes.
    pub ic_a: f64,
    /// DC current gain (hFE).
    pub gain: f64,
}

/// A generated generic bipolar transistor.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedBipolar {
    /// Project-library symbol name, also used as the generic catalog label.
    pub catalog_name: String,
    /// Land pattern matching the chosen package.
    pub footprint: FootprintDefinition,
    /// Three-terminal schematic symbol with B, E and C names from the pinout.
    pub symbol: SymbolDefinition,
    /// NPN or PNP polarity used for the symbol body.
    pub polarity: BipolarPolarity,
    /// Footprint family (SOT-23 or TO-92).
    pub package: BipolarPackage,
    /// Pad to terminal mapping used for pin names and validation.
    pub pinout: BjtPinout,
    /// Ratings copied from the form input.
    pub ratings: BipolarRatings,
    /// Symbol parameters (`Vceo`, `Ic`, `hFE`) for the properties panel.
    pub parameters: BTreeMap<String, String>,
}

fn validate_ratings(r: &BipolarRatings) -> Result<(), String> {
    if !r.vceo_v.is_finite() || r.vceo_v <= 0.0 || r.vceo_v > 1_000.0 {
        return Err("collector to emitter voltage must be a positive number up to 1000 V".into());
    }
    if !r.ic_a.is_finite() || r.ic_a <= 0.0 || r.ic_a > 100.0 {
        return Err("collector current must be a positive number up to 100 A".into());
    }
    if !r.gain.is_finite() || r.gain <= 0.0 || r.gain > 1_000_000.0 {
        return Err("gain must be a positive number up to 1e6".into());
    }
    Ok(())
}

fn footprint_params(package: BipolarPackage, name: &str) -> LandPatternParams {
    match package {
        BipolarPackage::Sot23 => LandPatternParams {
            name: name.into(),
            description: "generic SOT-23 bipolar".into(),
            keywords: "generic sot-23 transistor bjt".into(),
            pitch: 0.95,
            pin_count: 3,
            body_length: 2.9,
            body_width: 1.6,
            ..LandPatternParams::default()
        },
        BipolarPackage::To92 => LandPatternParams {
            name: name.into(),
            description: "generic TO-92 bipolar".into(),
            keywords: "generic to-92 transistor bjt".into(),
            pitch: 2.54,
            pin_count: 3,
            // ON Semiconductor CASE 032AB TO-92 body outline.
            body_length: 4.8,
            body_width: 3.8,
            lead_diameter: 0.9,
            ..LandPatternParams::default()
        },
    }
}

fn land_family(package: BipolarPackage) -> &'static str {
    match package {
        BipolarPackage::Sot23 => "sot",
        BipolarPackage::To92 => "to_single",
    }
}

fn pinout_catalog_token(pinout: BjtPinout) -> String {
    if pinout.id == "custom" {
        format!(
            "b{}e{}c{}",
            pinout.base_pad, pinout.emitter_pad, pinout.collector_pad
        )
    } else {
        pinout.id.to_owned()
    }
}

fn ratings_catalog_token(ratings: &BipolarRatings) -> String {
    format!(
        "{}V-{}A-{}hFE",
        trim_num(ratings.vceo_v),
        trim_num(ratings.ic_a),
        trim_num(ratings.gain)
    )
}

fn catalog_name(
    polarity: BipolarPolarity,
    package: BipolarPackage,
    pinout: BjtPinout,
    ratings: &BipolarRatings,
) -> String {
    format!(
        "GEN-{}-{}-{}-{}",
        polarity.token(),
        package.token().replace('-', ""),
        pinout_catalog_token(pinout),
        ratings_catalog_token(ratings)
    )
}

fn parameters_map(ratings: &BipolarRatings) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("Vceo".into(), format!("{}", ratings.vceo_v));
    m.insert("Ic".into(), format!("{}", ratings.ic_a));
    m.insert("hFE".into(), format!("{}", ratings.gain));
    m
}

/// Value text for the schematic, listing polarity and the three ratings.
pub fn bipolar_value_text(polarity: BipolarPolarity, ratings: &BipolarRatings) -> String {
    format!(
        "{} {} V {} A hFE {}",
        polarity.token(),
        trim_num(ratings.vceo_v),
        trim_num(ratings.ic_a),
        trim_num(ratings.gain)
    )
}

fn trim_num(v: f64) -> String {
    let text = format!("{v:.6}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    trimmed.to_owned()
}

/// Build footprint, symbol and metadata for one configuration.
pub fn generate_bipolar(
    polarity: BipolarPolarity,
    package: BipolarPackage,
    pinout: BjtPinout,
    ratings: &BipolarRatings,
) -> Result<GeneratedBipolar, String> {
    validate_ratings(ratings)?;
    if !pinout.is_valid() {
        return Err("each terminal must use a different pad among 1, 2 and 3".into());
    }
    let name = catalog_name(polarity, package, pinout, ratings);
    let params = footprint_params(package, &name);
    let family = land_family(package);
    let footprint = generate_footprint(family, LandPatternDensity::Nominal, &params)?;
    let mut symbol = generic_symbol_for(&footprint).map_err(|e| e.to_string())?;
    symbol.name.clone_from(&name);
    symbol.value = bipolar_value_text(polarity, ratings);
    symbol.reference = "Q".into();
    symbol.footprint.clone_from(&footprint.name);
    symbol.description = format!(
        "generic {} {} bipolar, pinout {}",
        polarity.token(),
        package.token(),
        pinout.label
    );
    symbol.keywords = format!(
        "generic transistor bjt {} {}",
        polarity.token().to_ascii_lowercase(),
        package.token().to_ascii_lowercase()
    );
    apply_terminal_names(&mut symbol, pinout);
    symbol.validate().map_err(|e| e.to_string())?;
    let parameters = parameters_map(ratings);
    Ok(GeneratedBipolar {
        catalog_name: name,
        footprint,
        symbol,
        polarity,
        package,
        pinout,
        ratings: *ratings,
        parameters,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Graphic;
    use crate::bjt_pinout::{bjt_pinouts_for_package, validate_bjt_geometry};

    fn fab_body_half_extents(footprint: &FootprintDefinition) -> Result<(f64, f64), String> {
        footprint
            .graphics
            .iter()
            .find_map(|g| match g {
                Graphic::Rectangle {
                    layer, start, end, ..
                } if layer == "F.Fab" => Some((
                    ((end.x - start.x).abs()) / 2.0,
                    ((end.y - start.y).abs()) / 2.0,
                )),
                _ => None,
            })
            .ok_or_else(|| "F.Fab body rectangle missing".into())
    }

    #[test]
    fn a_bad_voltage_is_refused() -> Result<(), String> {
        let pinout = bjt_pinouts_for_package(BipolarPackage::Sot23)[0];
        let ratings = BipolarRatings {
            vceo_v: 0.0,
            ic_a: 0.1,
            gain: 100.0,
        };
        match generate_bipolar(
            BipolarPolarity::Npn,
            BipolarPackage::Sot23,
            pinout,
            &ratings,
        ) {
            Err(err) => {
                assert!(err.contains("collector to emitter voltage"));
                Ok(())
            }
            Ok(_) => Err("zero voltage should be refused".into()),
        }
    }

    #[test]
    fn sot23_bipolar_spreads_pads_across_two_rows() -> Result<(), String> {
        let pinout = bjt_pinouts_for_package(BipolarPackage::Sot23)[0];
        let ratings = BipolarRatings {
            vceo_v: 40.0,
            ic_a: 0.2,
            gain: 100.0,
        };
        let part = generate_bipolar(
            BipolarPolarity::Npn,
            BipolarPackage::Sot23,
            pinout,
            &ratings,
        )?;
        let ys: std::collections::BTreeSet<i64> = part
            .footprint
            .pads
            .iter()
            .map(|p| (p.position.y * 1_000.0).round() as i64)
            .collect();
        if ys.len() < 2 {
            let coords: Vec<(f64, f64)> = part
                .footprint
                .pads
                .iter()
                .map(|p| (p.position.x, p.position.y))
                .collect();
            return Err(format!(
                "SOT-23 must place pads on two rows, not one; pads sit at {coords:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn two_different_ratings_get_distinct_catalog_names() -> Result<(), String> {
        let pinout = bjt_pinouts_for_package(BipolarPackage::Sot23)[0];
        let low = BipolarRatings {
            vceo_v: 40.0,
            ic_a: 0.2,
            gain: 100.0,
        };
        let high = BipolarRatings {
            vceo_v: 100.0,
            ic_a: 0.2,
            gain: 100.0,
        };
        let first = generate_bipolar(BipolarPolarity::Npn, BipolarPackage::Sot23, pinout, &low)?;
        let second = generate_bipolar(BipolarPolarity::Npn, BipolarPackage::Sot23, pinout, &high)?;
        if first.catalog_name == second.catalog_name {
            return Err("two ratings must not share one catalog name".into());
        }
        Ok(())
    }

    #[test]
    fn two_custom_pinouts_get_distinct_catalog_names() -> Result<(), String> {
        let ratings = BipolarRatings {
            vceo_v: 40.0,
            ic_a: 0.2,
            gain: 100.0,
        };
        let bec = BjtPinout {
            id: "custom",
            label: "custom",
            base_pad: 1,
            emitter_pad: 2,
            collector_pad: 3,
        };
        let cbe = BjtPinout {
            id: "custom",
            label: "custom",
            base_pad: 2,
            emitter_pad: 3,
            collector_pad: 1,
        };
        let first = generate_bipolar(BipolarPolarity::Npn, BipolarPackage::Sot23, bec, &ratings)?;
        let second = generate_bipolar(BipolarPolarity::Npn, BipolarPackage::Sot23, cbe, &ratings)?;
        if first.catalog_name == second.catalog_name {
            return Err("two different custom pad maps must not share one catalog name".into());
        }
        if !first.catalog_name.contains("b1e2c3") || !second.catalog_name.contains("b2e3c1") {
            return Err(format!(
                "custom names must encode pad numbers; got {} and {}",
                first.catalog_name, second.catalog_name
            ));
        }
        Ok(())
    }

    #[test]
    fn to92_footprint_body_matches_the_nominal_package_width() -> Result<(), String> {
        // ON Semiconductor CASE 032AB TO-92: 4.8 mm along the lead row, 3.8 mm across the body.
        let ratings = BipolarRatings {
            vceo_v: 40.0,
            ic_a: 0.2,
            gain: 100.0,
        };
        let part = generate_bipolar(
            BipolarPolarity::Npn,
            BipolarPackage::To92,
            bjt_pinouts_for_package(BipolarPackage::To92)[0],
            &ratings,
        )?;
        let (half_l, half_w) = fab_body_half_extents(&part.footprint)?;
        if (half_w - 1.9).abs() > 0.05 {
            return Err(format!(
                "TO-92 F.Fab half width should be 1.9 mm for a 3.8 mm body, got {half_w}"
            ));
        }
        if (half_l - 2.4).abs() > 0.05 {
            return Err(format!(
                "TO-92 F.Fab half length should be 2.4 mm for a 4.8 mm body, got {half_l}"
            ));
        }
        Ok(())
    }

    #[test]
    fn npn_sot23_and_pnp_to92_pinouts_validate() -> Result<(), String> {
        let ratings = BipolarRatings {
            vceo_v: 45.0,
            ic_a: 0.5,
            gain: 200.0,
        };
        let sot = generate_bipolar(
            BipolarPolarity::Npn,
            BipolarPackage::Sot23,
            bjt_pinouts_for_package(BipolarPackage::Sot23)[0],
            &ratings,
        )?;
        validate_bjt_geometry(
            &sot.symbol,
            &sot.footprint,
            bjt_pinouts_for_package(BipolarPackage::Sot23)[0],
        )?;
        for pinout in bjt_pinouts_for_package(BipolarPackage::To92) {
            let pnp = generate_bipolar(
                BipolarPolarity::Pnp,
                BipolarPackage::To92,
                *pinout,
                &ratings,
            )?;
            validate_bjt_geometry(&pnp.symbol, &pnp.footprint, *pinout)?;
        }
        Ok(())
    }
}
