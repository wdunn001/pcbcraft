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
    parse_part_file, validate_part_file,
};

use crate::listing::{Category, Lifecycle, ListingSource, PartListing, package_key};
use std::sync::OnceLock;

const BUILTIN_LISTING_SOURCE_ID: &str = "builtin-part";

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
    /// Lifecycle from the cited file, Unknown when the field is absent.
    pub lifecycle: Lifecycle,
    /// Raw lifecycle text from the cited file.
    pub lifecycle_raw: String,
    /// Canonical package key for the first package variant.
    pub package_key: String,
    /// Generated symbol name for the first package variant.
    pub symbol_name: String,
    /// Generated footprint name for the first package variant.
    pub footprint_name: String,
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
    let package = file
        .package
        .first()
        .ok_or_else(|| format!("{} has no package", id))?;
    let generated = generate_builtin_part(&file, &package.id)?;
    let (lifecycle, lifecycle_raw) = lifecycle_from_cited(&file);
    Ok(BuiltinPartListing {
        id: file.part.id,
        manufacturer: file.part.manufacturer,
        mpn: file.part.mpn,
        description: file.part.description,
        dock_category: file.part.dock_category,
        keywords: file.part.keywords,
        datasheet_url: file.datasheet.url,
        package_labels,
        lifecycle,
        lifecycle_raw,
        package_key: package_key(&package.label).key,
        symbol_name: generated.symbol.name,
        footprint_name: generated.footprint.name,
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
    let (category, source_category) = match row.dock_category.as_str() {
        "ic_regulator" => (Category::IcRegulator, "regulator"),
        "ic_analog" => (Category::IcAnalog, "analog"),
        "ic_logic" => (Category::IcLogic, "logic"),
        "connector" => (Category::Connector, "connector"),
        _ => (Category::IcMcu, "microcontroller"),
    };
    Ok(PartListing {
        source: ListingSource::Generated,
        source_id: BUILTIN_LISTING_SOURCE_ID.into(),
        source_ref: row.id,
        manufacturer: row.manufacturer,
        mpn: row.mpn,
        description: row.description,
        category,
        source_category: source_category.into(),
        package_key: row.package_key,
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
        lifecycle: row.lifecycle,
        lifecycle_raw: row.lifecycle_raw,
        rohs: None,
        reach: None,
        halogen_free: None,
        moisture_level: None,
        datasheet_url: Some(row.datasheet_url),
        symbol: Some(row.symbol_name),
        footprint: Some(row.footprint_name),
        model3d: None,
        attribution: None,
    })
}

/// Build symbol and footprint for a `library.list` row from the embedded catalog.
///
/// # Rules
/// - The listing must be `generated` with source id `builtin-part`.
/// - `package_key` is the canonical key from the listing; it picks the variant whose
///   label maps to that key, otherwise the first package is used.
///
/// # Dependencies
/// - crates/library/src/builtin_part/generate.rs `generate_builtin_part`
///
/// # Do not
/// - Accept project or installed listings; callers must check the source first.
pub fn generate_builtin_from_listing(
    listing: &PartListing,
) -> Result<GeneratedBuiltinPart, String> {
    if listing.source != ListingSource::Generated || listing.source_id != BUILTIN_LISTING_SOURCE_ID
    {
        return Err("not a built-in part listing".into());
    }
    let file = load_builtin(&listing.source_ref)?;
    let key = if listing.package_key.is_empty() {
        None
    } else {
        Some(listing.package_key.as_str())
    };
    let package_id = package_id_for_canonical_key(&file, key)?;
    generate_builtin_part(&file, &package_id)
}

fn package_id_for_canonical_key(
    file: &PartFile,
    canonical_key: Option<&str>,
) -> Result<String, String> {
    if let Some(key) = canonical_key.filter(|k| !k.is_empty())
        && let Some(pkg) = file
            .package
            .iter()
            .find(|p| package_key(&p.label).key == key)
    {
        return Ok(pkg.id.clone());
    }
    file.package
        .first()
        .ok_or_else(|| format!("{} has no package", file.part.id))
        .map(|p| p.id.clone())
}

/// Build one cited part for a catalog id and optional package variant.
pub fn generate_builtin_catalog_part(
    part_id: &str,
    package_id: Option<&str>,
) -> Result<GeneratedBuiltinPart, String> {
    let file = load_builtin(part_id)?;
    let package_id = match package_id.filter(|id| !id.is_empty()) {
        None => package_id_for_canonical_key(&file, None)?,
        Some(id) if file.package.iter().any(|p| p.id == id) => id.to_string(),
        Some(key) => package_id_for_canonical_key(&file, Some(key))?,
    };
    generate_builtin_part(&file, &package_id)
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

#[cfg(test)]
mod part_listing_tests {
    use super::*;
    use crate::listing::Lifecycle;

    #[test]
    fn part_listing_maps_cached_row_fields_without_reparsing() -> Result<(), String> {
        let row = BuiltinPartListing {
            id: "synthetic-not-in-embedded-catalog".into(),
            manufacturer: "Test Mfg".into(),
            mpn: "SYN-001".into(),
            description: "Hand-built catalog row".into(),
            dock_category: "ic_logic".into(),
            keywords: String::new(),
            datasheet_url: "https://example.com/datasheet".into(),
            package_labels: vec!["Made Up Package".into()],
            lifecycle: Lifecycle::Obsolete,
            lifecycle_raw: "Obsolete".into(),
            package_key: "made-up-package-key".into(),
            symbol_name: "SyntheticSymbolName".into(),
            footprint_name: "SyntheticFootprintName".into(),
        };
        let listing = part_listing(row)?;
        assert_eq!(listing.source_ref, "synthetic-not-in-embedded-catalog");
        assert_eq!(listing.lifecycle, Lifecycle::Obsolete);
        assert_eq!(listing.lifecycle_raw, "Obsolete");
        assert_eq!(listing.package_key, "made-up-package-key");
        assert_eq!(listing.symbol, Some("SyntheticSymbolName".into()));
        assert_eq!(listing.footprint, Some("SyntheticFootprintName".into()));
        Ok(())
    }
}
