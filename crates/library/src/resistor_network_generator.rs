//! Generic resistor networks from value, ratings, style and named pinout.
//!
//! # Rules
//! - No manufacturer part number; keywords mark the part as generic.
//! - Ratings are stored as entered; nothing is guessed.
//! - Isolated networks use eight pins; bussed networks use five.
//!
//! # Dependencies
//! - crates/library/src/resistor_network_pinout.rs
//! - crates/library/src/footprint_generate.rs
//! - crates/library/src/online_import.rs (`generic_symbol_for`)
//!
//! # Do not
//! - Mix isolated and bussed pad counts in one generated footprint.

use crate::footprint_generate::{LandPatternDensity, LandPatternParams, generate_footprint};
use crate::online_import::generic_symbol_for;
use crate::resistor_network_pinout::{
    BussedPinout, IsolatedPinout, NetworkPackage, NetworkStyle, apply_bussed_names,
    apply_isolated_names, package_for_style,
};
use crate::{FootprintDefinition, SymbolDefinition};
use std::collections::BTreeMap;

/// Electrical ratings entered on the form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkRatings {
    /// Resistance shared by all four elements, in ohms.
    pub resistance_ohms: f64,
    /// Tolerance as an integer percent from 1 to 20.
    pub tolerance_pct: u8,
    /// Per-element power rating in watts.
    pub power_w: f64,
}

/// Unified pinout choice for generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkPinoutChoice {
    /// Eight pin isolated mapping.
    Isolated(IsolatedPinout),
    /// Five pin bussed mapping.
    Bussed(BussedPinout),
}

/// A generated generic resistor network.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedResistorNetwork {
    /// Project-library name and generic catalog label.
    pub catalog_name: String,
    /// Land pattern for the chosen SIP package.
    pub footprint: FootprintDefinition,
    /// Symbol whose pins match the footprint pads.
    pub symbol: SymbolDefinition,
    /// Isolated or common-pin layout.
    pub style: NetworkStyle,
    /// SIP-8 or SIP-5 footprint family.
    pub package: NetworkPackage,
    /// Ratings copied from the form without guessing.
    pub ratings: NetworkRatings,
    /// Closed parameter keys for the part record.
    pub parameters: BTreeMap<String, String>,
}

fn validate_ratings(r: &NetworkRatings) -> Result<(), String> {
    if !r.resistance_ohms.is_finite() || r.resistance_ohms <= 0.0 || r.resistance_ohms > 1e12 {
        return Err("resistance must be 0 < value <= 1e12 ohms".into());
    }
    if !(1..=20).contains(&r.tolerance_pct) {
        return Err("tolerance must be 1 to 20 percent".into());
    }
    if !r.power_w.is_finite() || r.power_w <= 0.0 || r.power_w > 10.0 {
        return Err("power rating must be a positive number up to 10 W".into());
    }
    Ok(())
}

fn footprint_params(package: NetworkPackage, name: &str) -> LandPatternParams {
    let count = package.pad_count();
    LandPatternParams {
        name: name.into(),
        description: format!("generic {} resistor network", package.token()),
        keywords: format!(
            "generic resistor network {}",
            package.token().to_ascii_lowercase()
        ),
        pitch: 2.54,
        pin_count: count,
        ..LandPatternParams::default()
    }
}

fn catalog_name(style: NetworkStyle, pinout_token: &str, ratings: &NetworkRatings) -> String {
    let style_token = match style {
        NetworkStyle::Isolated => "ISO",
        NetworkStyle::CommonPin => "BUS",
    };
    format!(
        "GEN-RNET-{style_token}-{pinout_token}-R{}R-{}P-{}W",
        trim_num(ratings.resistance_ohms),
        ratings.tolerance_pct,
        trim_num(ratings.power_w)
    )
}

fn parameters_map(ratings: &NetworkRatings) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("R".into(), format!("{}", ratings.resistance_ohms));
    m.insert("Tol".into(), format!("{}%", ratings.tolerance_pct));
    m.insert("P".into(), format!("{}W", ratings.power_w));
    m
}

fn trim_num(v: f64) -> String {
    let text = format!("{v}");
    let Some((int_part, frac_part)) = text.split_once('.') else {
        return text;
    };
    let frac = frac_part.trim_end_matches('0');
    if frac.is_empty() {
        int_part.to_owned()
    } else {
        format!("{int_part}.{frac}")
    }
}

/// Value text for the schematic.
pub fn network_value_text(style: NetworkStyle, ratings: &NetworkRatings) -> String {
    let r = trim_num(ratings.resistance_ohms);
    match style {
        NetworkStyle::Isolated => format!("4x {r} ohm isolated"),
        NetworkStyle::CommonPin => format!("4x {r} ohm bussed"),
    }
}

fn apply_pinout(symbol: &mut SymbolDefinition, choice: NetworkPinoutChoice) {
    match choice {
        NetworkPinoutChoice::Isolated(p) => apply_isolated_names(symbol, p),
        NetworkPinoutChoice::Bussed(p) => apply_bussed_names(symbol, p),
    }
}

fn name_token(choice: NetworkPinoutChoice) -> String {
    match choice {
        NetworkPinoutChoice::Isolated(p) => p.name_token(),
        NetworkPinoutChoice::Bussed(p) => p.name_token(),
    }
}

fn description_text(choice: NetworkPinoutChoice) -> String {
    match choice {
        NetworkPinoutChoice::Isolated(p) => p.description_text(),
        NetworkPinoutChoice::Bussed(p) => p.description_text(),
    }
}

fn ensure_pinout_valid(choice: NetworkPinoutChoice) -> Result<(), String> {
    match choice {
        NetworkPinoutChoice::Isolated(p) => {
            if p.is_valid() {
                Ok(())
            } else {
                Err("each terminal must use a different pad among 1 to 8".into())
            }
        }
        NetworkPinoutChoice::Bussed(p) => {
            if p.is_valid() {
                Ok(())
            } else {
                Err("each terminal must use a different pad among 1 to 5".into())
            }
        }
    }
}

/// Build footprint, symbol and metadata for one configuration.
///
/// # Rules
/// - Style must match the pinout variant.
/// - Returns a plain sentence when ratings or the map are out of range.
///
/// # Do not
/// - Call with a mismatched style and pinout choice.
pub fn generate_resistor_network(
    style: NetworkStyle,
    choice: NetworkPinoutChoice,
    ratings: &NetworkRatings,
) -> Result<GeneratedResistorNetwork, String> {
    validate_ratings(ratings)?;
    ensure_pinout_valid(choice)?;
    match (style, choice) {
        (NetworkStyle::Isolated, NetworkPinoutChoice::Isolated(_))
        | (NetworkStyle::CommonPin, NetworkPinoutChoice::Bussed(_)) => {}
        _ => return Err("network style does not match the pinout".into()),
    }
    let package = package_for_style(style);
    let name = catalog_name(style, &name_token(choice), ratings);
    let params = footprint_params(package, &name);
    let footprint = generate_footprint("header_single", LandPatternDensity::Nominal, &params)?;
    let mut symbol = generic_symbol_for(&footprint).map_err(|e| e.to_string())?;
    symbol.name.clone_from(&name);
    symbol.value = network_value_text(style, ratings);
    symbol.reference = "RN".into();
    symbol.footprint.clone_from(&footprint.name);
    symbol.description = format!(
        "generic {} resistor network, {}",
        package.token(),
        description_text(choice)
    );
    symbol.keywords = format!(
        "generic resistor network {}",
        match style {
            NetworkStyle::Isolated => "isolated",
            NetworkStyle::CommonPin => "bussed",
        }
    );
    apply_pinout(&mut symbol, choice);
    symbol.validate().map_err(|e| e.to_string())?;
    let parameters = parameters_map(ratings);
    Ok(GeneratedResistorNetwork {
        catalog_name: name,
        footprint,
        symbol,
        style,
        package,
        ratings: *ratings,
        parameters,
    })
}

/// Convenience wrapper for isolated pinouts.
pub fn generate_isolated_network(
    pinout: IsolatedPinout,
    ratings: &NetworkRatings,
) -> Result<GeneratedResistorNetwork, String> {
    generate_resistor_network(
        NetworkStyle::Isolated,
        NetworkPinoutChoice::Isolated(pinout),
        ratings,
    )
}

/// Convenience wrapper for bussed pinouts.
pub fn generate_bussed_network(
    pinout: BussedPinout,
    ratings: &NetworkRatings,
) -> Result<GeneratedResistorNetwork, String> {
    generate_resistor_network(
        NetworkStyle::CommonPin,
        NetworkPinoutChoice::Bussed(pinout),
        ratings,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resistor_network_pinout::isolated_pinouts;

    #[test]
    fn different_resistance_values_get_distinct_catalog_names() -> Result<(), String> {
        let pinout = isolated_pinouts()[0];
        let base = NetworkRatings {
            resistance_ohms: 10_000.0,
            tolerance_pct: 5,
            power_w: 0.125,
        };
        let other = NetworkRatings {
            resistance_ohms: 1_000.0,
            ..base
        };
        let ten_k = generate_isolated_network(pinout, &base)?;
        let one_k = generate_isolated_network(pinout, &other)?;
        if ten_k.catalog_name == one_k.catalog_name {
            return Err("10 k and 1 k networks must not share a library name".into());
        }
        Ok(())
    }

    #[test]
    fn sub_micro_ohm_differences_still_get_distinct_catalog_names() -> Result<(), String> {
        let pinout = isolated_pinouts()[0];
        let base = NetworkRatings {
            resistance_ohms: 1.000_000_1,
            tolerance_pct: 5,
            power_w: 0.125,
        };
        let other = NetworkRatings {
            resistance_ohms: 1.000_000_2,
            ..base
        };
        let a = generate_isolated_network(pinout, &base)?;
        let b = generate_isolated_network(pinout, &other)?;
        if a.catalog_name == b.catalog_name {
            return Err(format!(
                "names must differ below six decimal places: {} {}",
                a.catalog_name, b.catalog_name
            ));
        }
        Ok(())
    }
}
