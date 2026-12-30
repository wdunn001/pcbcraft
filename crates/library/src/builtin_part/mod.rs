//! Cited built-in parts: parse embedded TOML and generate symbol and footprint.
//!
//! # Rules
//! - Data lives under `crates/library/data/parts/` and loads in the browser build.
//! - Footprint pads come from each package land table, not the generic generator.
//! - Each package variant keeps its own pin list.
//!
//! # Dependencies
//! - crates/library/data/parts/SCHEMA.md
mod builtins;
mod generate;
mod land;
mod parse;

pub use builtins::{builtin_ids, load_builtin};
pub use generate::{
    GeneratedBuiltinPart, builtin_part_pin_pad_valid, generate_builtin_part, pin_pad_map_for,
};
pub use parse::{
    CitedHole, CitedPad, LandBasis, LandPattern, LandStyle, PackagePin, PackageVariant, PartFile,
    PartLimitsToml, parse_part_file, validate_part_file,
};

use crate::listing::{Category, Lifecycle, ListingSource, PartListing};
use std::sync::OnceLock;

/// Summary row for library search and the dock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltinPartListing {
    /// Part family id.
    pub id: String,
    /// Manufacturer name from the cited file.
    pub manufacturer: String,
    /// Manufacturer part number.
    pub mpn: String,
    /// Short description for search.
    pub description: String,
    /// Library dock kind filter for this family.
    pub dock_category: String,
    /// Extra search keywords from the cited file.
    pub keywords: String,
    /// Datasheet URL copied from the cited file.
    pub datasheet_url: String,
    /// Human labels for each package variant.
    pub package_labels: Vec<String>,
}

/// Every embedded part the catalog exposes.
///
/// The part files are parsed once per run: the library dock reads this list on every frame.
pub fn catalog_listings() -> Result<&'static [BuiltinPartListing], String> {
    static CACHE: OnceLock<Result<Vec<BuiltinPartListing>, String>> = OnceLock::new();
    match CACHE.get_or_init(|| builtin_ids().iter().map(|id| listing_for(id)).collect()) {
        Ok(rows) => Ok(rows),
        Err(message) => Err(message.clone()),
    }
}

/// One part summary for `id`.
pub fn listing_for(id: &str) -> Result<BuiltinPartListing, String> {
    let file = load_builtin(id)?;
    let package_labels = file.package.iter().map(|p| p.label.clone()).collect();
    Ok(BuiltinPartListing {
        id: file.part.id,
        manufacturer: file.part.manufacturer,
        mpn: file.part.mpn,
        description: file.part.description,
        dock_category: file.part.dock_category,
        keywords: file.part.keywords,
        datasheet_url: file.datasheet.url,
        package_labels,
    })
}

/// Library listings for `library.list` and search.
pub fn library_listings() -> Result<Vec<PartListing>, String> {
    catalog_listings()?
        .iter()
        .cloned()
        .map(part_listing)
        .collect()
}

fn part_listing(row: BuiltinPartListing) -> Result<PartListing, String> {
    let file = load_builtin(&row.id)?;
    let (lifecycle, lifecycle_raw) = lifecycle_from_cited(&file);
    let (category, source_category) = match row.dock_category.as_str() {
        "ic_regulator" => (Category::IcRegulator, "regulator"),
        "ic_analog" => (Category::IcAnalog, "analog"),
        "led" => (Category::Led, "led"),
        "ic_logic" => (Category::IcLogic, "logic"),
        "connector" => (Category::Connector, "connector"),
        _ => (Category::IcMcu, "microcontroller"),
    };
    Ok(PartListing {
        source: ListingSource::Generated,
        source_id: "builtin-part".into(),
        source_ref: row.id,
        manufacturer: row.manufacturer,
        mpn: row.mpn,
        description: row.description,
        category,
        source_category: source_category.into(),
        package_key: String::new(),
        package_text: row.package_labels.join(", "),
        value: None,
        value_unit: None,
        tolerance_pct: None,
        rated_voltage_v: None,
        temp_min_c: None,
        temp_max_c: None,
        power_w: None,
        stock: None,
        stock_at: None,
        price_breaks: vec![],
        min_order_qty: None,
        order_multiple: None,
        packaging: None,
        lifecycle,
        lifecycle_raw,
        rohs: None,
        reach: None,
        halogen_free: None,
        moisture_level: None,
        datasheet_url: Some(row.datasheet_url),
        symbol: None,
        footprint: None,
        model3d: None,
        attribution: None,
    })
}

fn lifecycle_from_cited(file: &PartFile) -> (Lifecycle, String) {
    let raw = file.part.lifecycle.trim();
    if raw.is_empty() {
        return (Lifecycle::Unknown, String::new());
    }
    (crate::listing::lifecycle_from(raw), raw.to_string())
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use crate::listing::Lifecycle;

    #[test]
    fn lifecycle_stays_unknown_when_part_data_omits_it() -> Result<(), String> {
        let file = load_builtin("cp2102n")?;
        assert_eq!(
            lifecycle_from_cited(&file),
            (Lifecycle::Unknown, String::new())
        );
        Ok(())
    }

    #[test]
    fn lifecycle_maps_when_part_data_cites_a_phrase() -> Result<(), String> {
        let mut file = load_builtin("cp2102n")?;
        file.part.lifecycle = "Not recommended for new designs".into();
        let (lifecycle, raw) = lifecycle_from_cited(&file);
        assert_eq!(lifecycle, Lifecycle::Nrnd);
        assert_eq!(raw, "Not recommended for new designs");
        Ok(())
    }
}
