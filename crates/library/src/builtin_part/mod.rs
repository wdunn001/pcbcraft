//! Cited built-in parts: parse embedded TOML and generate symbol and footprint.
//!
//! # Rules
//! - Data lives under `crates/library/data/parts/` and loads in the browser build.
//! - Each package variant keeps its own pin list.
//!
//! # Dependencies
//! - crates/library/data/parts/SCHEMA.md
mod builtins;
mod generate;
mod parse;

pub use builtins::{builtin_ids, load_builtin};
pub use generate::{GeneratedBuiltinPart, generate_builtin_part};
pub use parse::{PackageVariant, PartFile, parse_part_file, validate_part_file};

/// Summary row for library search and the dock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltinPartListing {
    pub id: String,
    pub manufacturer: String,
    pub mpn: String,
    pub description: String,
    pub package_labels: Vec<String>,
}

/// Every embedded part the catalog exposes.
pub fn catalog_listings() -> Result<Vec<BuiltinPartListing>, String> {
    let mut rows = Vec::new();
    for id in builtin_ids() {
        rows.push(listing_for(id)?);
    }
    Ok(rows)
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
        package_labels,
    })
}
