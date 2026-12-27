//! Deserialize and validate cited built-in part TOML.
//!
//! # Rules
//! - `schema` must be 1.
//! - Datasheet `url` and `revision` are required.
//! - Each package must list every pin on that variant.
//!
//! # Dependencies
//! - crates/library/src/pin_kind.rs (`PinKind`)
use crate::pin_kind::PinKind;
use serde::Deserialize;

/// Top-level cited part file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartFile {
    pub schema: u32,
    pub datasheet: DatasheetProvenance,
    pub part: PartMeta,
    #[serde(default)]
    pub limits: PartLimitsToml,
    pub package: Vec<PackageVariant>,
}

/// Datasheet citation on the part.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasheetProvenance {
    pub url: String,
    pub revision: String,
    pub retrieved: String,
}

/// Identity row for the part family.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartMeta {
    pub id: String,
    pub manufacturer: String,
    pub mpn: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub keywords: String,
}

/// Optional cited electrical limits (strings stay empty when unknown).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartLimitsToml {
    #[serde(default)]
    pub vdd_min: String,
    #[serde(default)]
    pub vdd_max: String,
    #[serde(default)]
    pub vih_min: String,
    #[serde(default)]
    pub vil_max: String,
}

/// One package choice with its own pin list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageVariant {
    pub id: String,
    pub label: String,
    pub land_pattern_family: String,
    pub pitch_mm: f64,
    pub pin_count: u32,
    #[serde(default)]
    pub row_spacing_mm: f64,
    #[serde(default)]
    pub body_length_mm: f64,
    #[serde(default)]
    pub body_width_mm: f64,
    #[serde(default)]
    pub lead_width_mm: f64,
    #[serde(default)]
    pub lead_diameter_mm: f64,
    pub pin: Vec<PackagePin>,
}

/// One pin on a package variant.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackagePin {
    pub number: String,
    pub name: String,
    pub kind: PinKind,
    #[serde(default)]
    pub datasheet_page: String,
}

fn bad(message: impl Into<String>) -> String {
    message.into()
}

/// Parse TOML and run structural validation.
pub fn parse_part_file(text: &str) -> Result<PartFile, String> {
    let file: PartFile = toml::from_str(text).map_err(|e| bad(format!("part file TOML: {e}")))?;
    validate_part_file(&file)?;
    Ok(file)
}

/// Refuse invalid or incomplete cited part files.
pub fn validate_part_file(file: &PartFile) -> Result<(), String> {
    if file.schema != 1 {
        return Err(bad("part file schema must be 1"));
    }
    if file.datasheet.url.trim().is_empty() {
        return Err(bad("part file needs a datasheet url"));
    }
    if file.datasheet.revision.trim().is_empty() {
        return Err(bad("part file needs a datasheet revision"));
    }
    if file.part.id.is_empty() || file.part.mpn.is_empty() || file.part.manufacturer.is_empty() {
        return Err(bad("part needs id, manufacturer and mpn"));
    }
    if file.package.is_empty() {
        return Err(bad("part needs at least one package"));
    }
    for pkg in &file.package {
        if pkg.id.is_empty() || pkg.label.is_empty() {
            return Err(bad("package needs id and label"));
        }
        if pkg.pin.len() != pkg.pin_count as usize {
            return Err(bad(format!(
                "package {} lists {} pins but pin_count is {}",
                pkg.id,
                pkg.pin.len(),
                pkg.pin_count
            )));
        }
        let mut numbers = std::collections::BTreeSet::new();
        for p in &pkg.pin {
            if p.number.trim().is_empty() {
                return Err(bad(format!("package {} has a pin with no number", pkg.id)));
            }
            if !numbers.insert(p.number.clone()) {
                return Err(bad(format!(
                    "package {} repeats pin number {}",
                    pkg.id, p.number
                )));
            }
        }
    }
    Ok(())
}
