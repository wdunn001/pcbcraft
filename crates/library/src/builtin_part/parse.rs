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
    /// Cited part file format version.
    pub schema: u32,
    /// Datasheet citation for provenance.
    pub datasheet: DatasheetProvenance,
    /// Part identity and search text.
    pub part: PartMeta,
    #[serde(default)]
    /// Optional cited electrical limits.
    pub limits: PartLimitsToml,
    /// Package variants with per-package pin lists.
    pub package: Vec<PackageVariant>,
}

/// Datasheet citation on the part.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasheetProvenance {
    /// Public datasheet URL.
    pub url: String,
    /// Datasheet revision or errata id cited for pins.
    pub revision: String,
    /// Date the citation was last checked.
    pub retrieved: String,
}

/// Identity row for the part family.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartMeta {
    /// Stable id for this cited part family.
    pub id: String,
    /// Manufacturer name.
    pub manufacturer: String,
    /// Manufacturer part number.
    pub mpn: String,
    #[serde(default)]
    /// Short catalog description.
    pub description: String,
    #[serde(default)]
    /// Extra search keywords.
    pub keywords: String,
}

/// Optional cited electrical limits (strings stay empty when unknown).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartLimitsToml {
    #[serde(default)]
    /// Minimum supply voltage when cited.
    pub vdd_min: String,
    #[serde(default)]
    /// Maximum supply voltage when cited.
    pub vdd_max: String,
    #[serde(default)]
    /// Minimum input high when cited.
    pub vih_min: String,
    #[serde(default)]
    /// Maximum input low when cited.
    pub vil_max: String,
}

/// One package choice with its own pin list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageVariant {
    /// Stable id for this package choice.
    pub id: String,
    /// Label shown in the library dock.
    pub label: String,
    /// IPC land-pattern family name passed to generation.
    pub land_pattern_family: String,
    /// Nominal pitch in millimetres.
    pub pitch_mm: f64,
    /// Number of pins on this package.
    pub pin_count: u32,
    #[serde(default)]
    /// Row spacing for dual-row packages.
    pub row_spacing_mm: f64,
    #[serde(default)]
    /// Body length for land-pattern bounds.
    pub body_length_mm: f64,
    #[serde(default)]
    /// Body width for land-pattern bounds.
    pub body_width_mm: f64,
    #[serde(default)]
    /// Lead width for SMD families.
    pub lead_width_mm: f64,
    #[serde(default)]
    /// Lead diameter for through-hole round leads.
    pub lead_diameter_mm: f64,
    /// Pins on this package variant.
    pub pin: Vec<PackagePin>,
}

/// One pin on a package variant.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackagePin {
    /// Pin number on the package.
    pub number: String,
    /// Pin name on the symbol.
    pub name: String,
    /// Electrical kind for symbol generation.
    pub kind: PinKind,
    #[serde(default)]
    /// Datasheet page that cites this pin.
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
