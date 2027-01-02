//! Deserialize and validate cited built-in part TOML.
//!
//! # Rules
//! - `schema` must be 1.
//! - Datasheet `url` and `revision` are required.
//! - A non-empty `[part].lifecycle` needs a `lifecycle_source_url` that is a web address
//!   (`http://` or `https://`), not a placeholder such as `n/a`.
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
    /// File format version; must be 1.
    pub schema: u32,
    /// Datasheet citation required on every cited part.
    pub datasheet: DatasheetProvenance,
    /// Identity and catalog fields for the family.
    pub part: PartMeta,
    /// Optional electrical limits when cited in the datasheet.
    #[serde(default)]
    pub limits: PartLimitsToml,
    /// Package variants, each with its own pin list.
    pub package: Vec<PackageVariant>,
}

/// Datasheet citation on the part.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasheetProvenance {
    /// Public datasheet URL for the part family.
    pub url: String,
    /// Datasheet revision or document id string.
    pub revision: String,
    /// ISO date when the file was retrieved for citation.
    pub retrieved: String,
}

/// Identity row for the part family.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartMeta {
    /// Stable id shared with the catalog and filenames.
    pub id: String,
    /// Manufacturer name shown in the library.
    pub manufacturer: String,
    /// Manufacturer part number for the family.
    pub mpn: String,
    /// Short description for search.
    #[serde(default)]
    pub description: String,
    /// Extra search keywords from the cited file.
    #[serde(default)]
    pub keywords: String,
    /// Library dock kind filter (`ic_mcu`, `ic_regulator`, and similar).
    #[serde(default = "default_dock_category")]
    pub dock_category: String,
    /// Lifecycle phrase when cited from a distributor or maker page.
    #[serde(default)]
    pub lifecycle: String,
    /// Public page URL where the lifecycle phrase was read.
    #[serde(default)]
    pub lifecycle_source_url: String,
}

fn default_dock_category() -> String {
    "ic_mcu".into()
}

/// Optional cited electrical limits (strings stay empty when unknown).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartLimitsToml {
    /// Minimum supply voltage when cited.
    #[serde(default)]
    pub vdd_min: String,
    /// Maximum supply voltage when cited.
    #[serde(default)]
    pub vdd_max: String,
    /// Minimum input high level when cited.
    #[serde(default)]
    pub vih_min: String,
    /// Maximum input low level when cited.
    #[serde(default)]
    pub vil_max: String,
    /// Supply current per LED at full white when cited.
    #[serde(default)]
    pub idd_white_max: String,
}

/// One package choice with its own pin list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageVariant {
    /// Stable id for this variant within the part file.
    pub id: String,
    /// Label shown when picking a package.
    pub label: String,
    /// Number of pins on this package.
    pub pin_count: u32,
    /// Nominal body length for the land pattern calculator.
    pub body_length_mm: f64,
    /// Nominal body width for the land pattern calculator.
    pub body_width_mm: f64,
    /// Body centre y from the pad origin, y down; only for `module_u` and `explicit` lands.
    #[serde(default)]
    pub body_offset_y_mm: f64,
    /// Datasheet figure or table and page the pin list was read from.
    pub pinout: String,
    /// Datasheet package drawing and page the dimensions were read from.
    pub drawing: String,
    /// Pad arrangement and sizes.
    pub land: LandPattern,
    /// Pin names and kinds for this variant only.
    pub pin: Vec<PackagePin>,
    /// Maker land pattern pad centres when `land.style` is `explicit`.
    #[serde(default)]
    pub land_pad: Vec<ExplicitLandPad>,
    /// On-board antenna keep-out from the module datasheet drawing.
    #[serde(default)]
    pub antenna_keepout: Option<AntennaKeepout>,
}

/// One surface-mount pad position from a maker land pattern figure.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplicitLandPad {
    /// Pad number matching the pin list.
    pub number: String,
    /// Pad centre x in millimetres, footprint coordinates (y down).
    pub x_mm: f64,
    /// Pad centre y in millimetres.
    pub y_mm: f64,
    /// Pad width in millimetres.
    pub width_mm: f64,
    /// Pad length in millimetres.
    pub length_mm: f64,
}

/// Rectangle keep-out over the module antenna area on the carrier board.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AntennaKeepout {
    /// Datasheet figure and page for the keep-out outline.
    pub drawing: String,
    /// Minimum x of the keep-out rectangle in millimetres.
    pub x_min_mm: f64,
    /// Maximum x.
    pub x_max_mm: f64,
    /// Minimum y.
    pub y_min_mm: f64,
    /// Maximum y.
    pub y_max_mm: f64,
}

/// Pad arrangement, seen from the top of the made board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandStyle {
    /// Through-hole, two rows, numbered counterclockwise from top left.
    Dip,
    /// Surface mount, two rows, numbered counterclockwise from top left.
    Dual,
    /// Surface mount, four sides, pin 1 at the top of the left side.
    Quad,
    /// Through-hole, one row, numbered left to right.
    Single,
    /// Three leads on the left and the tab (pad 4) on the right.
    Sot223,
    /// Three leads on the left, two on the right; pin 4 sits across from pin 3.
    Sot25,
    /// Four corner pads; pin 1 top left, then 2 bottom left, 3 bottom right, 4 top right.
    CornerQuad,
    /// Module perimeter: left column, bottom row, right column, then optional thermal pad.
    ModuleU,
    /// Surface-mount pad centres copied from the maker land pattern figure.
    Explicit,
    /// Pads of any kind, slot drills and locating holes copied from the maker drawing.
    Cited,
}

/// Where the pad sizes come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandBasis {
    /// The maker's recommended land pattern.
    Maker,
    /// Computed from the maker's lead dimensions; the datasheet gives no land pattern.
    Derived,
}

/// Pad sizes and spacing in millimetres.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandPattern {
    /// Pad arrangement.
    pub style: LandStyle,
    /// Distance between neighbouring pads.
    #[serde(default)]
    pub pitch_mm: f64,
    /// Centre to centre distance of opposite pad rows; zero for one row.
    #[serde(default)]
    pub span_mm: f64,
    /// Pad size along the pin row (the pad diameter for through-hole).
    #[serde(default)]
    pub pad_width_mm: f64,
    /// Pad size away from the body; surface mount only.
    #[serde(default)]
    pub pad_length_mm: f64,
    /// Hole diameter for through-hole pads.
    #[serde(default)]
    pub drill_mm: f64,
    /// Tab pad size along the row, or the width of a centre exposed pad.
    #[serde(default)]
    pub tab_width_mm: f64,
    /// Tab pad size away from the body, or the length of a centre exposed pad.
    #[serde(default)]
    pub tab_length_mm: f64,
    /// Exposed-pad centre x on `module_u` parts when the drawing offset is not the pad origin.
    #[serde(default)]
    pub tab_x_mm: f64,
    /// Exposed-pad centre y on `module_u` parts when the drawing offset is not the pad origin.
    #[serde(default)]
    pub tab_y_mm: f64,
    /// Side of the square exposed pad numbered `EP` on `quad` packages; zero when none.
    #[serde(default)]
    pub thermal_size_mm: f64,
    /// Pads on the left side of a `module_u` land pattern.
    #[serde(default)]
    pub module_left: u32,
    /// Pads along the bottom edge before the right column.
    #[serde(default)]
    pub module_bottom: u32,
    /// Pads on the right side, after the bottom row.
    #[serde(default)]
    pub module_right: u32,
    /// Bottom-row pad centre on `module_u` parts, when not one pitch below the left column.
    #[serde(default)]
    pub module_bottom_row_y_mm: f64,
    /// Where the pad sizes come from.
    pub basis: LandBasis,
    /// Maker land pattern pad list when `style` is `cited`.
    #[serde(default)]
    pub pad: Vec<CitedPad>,
    /// Unnumbered mounting holes when `style` is `cited`.
    #[serde(default)]
    pub hole: Vec<CitedHole>,
}

/// A non-plated mounting hole on a cited land pattern, in footprint millimetres (y down).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CitedHole {
    /// Hole centre x from the package origin.
    pub x_mm: f64,
    /// Hole centre y from the package origin.
    pub y_mm: f64,
    /// Round hole diameter.
    pub drill_mm: f64,
}

/// One pad on a maker land pattern, in footprint millimetres (y down).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CitedPad {
    /// Footprint pad number matching the symbol pin.
    pub number: String,
    /// `smd`, `tht` or `npth`.
    pub pad_type: String,
    /// `rect`, `oval` or `circle`.
    #[serde(default = "default_rect_shape")]
    pub shape: String,
    /// Pad centre x from the package origin.
    pub x_mm: f64,
    /// Pad centre y from the package origin.
    pub y_mm: f64,
    /// Pad width or diameter.
    pub width_mm: f64,
    /// Pad height for rectangles; defaults to width for circles.
    #[serde(default)]
    pub height_mm: f64,
    /// Drill diameter for plated through-hole pads.
    #[serde(default)]
    pub drill_mm: f64,
    /// Slot length for oval drills; equals `drill_mm` when omitted.
    #[serde(default)]
    pub drill_height_mm: f64,
}

fn default_rect_shape() -> String {
    "rect".into()
}

/// One pin on a package variant.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackagePin {
    /// Pad number matching the generated footprint.
    pub number: String,
    /// Pin name placed on the symbol.
    pub name: String,
    /// Electrical kind used when filling symbol pin types.
    pub kind: PinKind,
}

fn bad(message: impl Into<String>) -> String {
    message.into()
}

fn lifecycle_source_is_web_address(source: &str) -> bool {
    if source.eq_ignore_ascii_case("n/a") {
        return false;
    }
    source.starts_with("http://") || source.starts_with("https://")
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
    if !file.part.lifecycle.trim().is_empty() {
        let source = file.part.lifecycle_source_url.trim();
        if source.is_empty() {
            return Err(bad(
                "part needs a lifecycle source url when lifecycle is set",
            ));
        }
        if !lifecycle_source_is_web_address(source) {
            return Err(bad(
                "lifecycle source must be a web address (http:// or https://)",
            ));
        }
    }
    if file.package.is_empty() {
        return Err(bad("part needs at least one package"));
    }
    for pkg in &file.package {
        if pkg.id.is_empty() || pkg.label.is_empty() {
            return Err(bad("package needs id and label"));
        }
        if pkg.pinout.trim().is_empty() || pkg.drawing.trim().is_empty() {
            return Err(bad(format!(
                "package {} needs its pinout and drawing citations",
                pkg.id
            )));
        }
        if pkg.pin.len() != pkg.pin_count as usize {
            return Err(bad(format!(
                "package {} lists {} pins but pin_count is {}",
                pkg.id,
                pkg.pin.len(),
                pkg.pin_count
            )));
        }
        if !pkg.body_offset_y_mm.is_finite() {
            return Err(bad(format!(
                "package {} needs a finite body_offset_y_mm",
                pkg.id
            )));
        }
        if pkg.body_offset_y_mm != 0.0
            && !matches!(pkg.land.style, LandStyle::ModuleU | LandStyle::Explicit)
        {
            return Err(bad(format!(
                "package {} may set body_offset_y_mm only with module_u or explicit pads",
                pkg.id
            )));
        }
        if matches!(pkg.land.style, LandStyle::Explicit)
            && pkg.land_pad.len() != pkg.pin_count as usize
        {
            return Err(bad(format!(
                "package {} lists {} explicit pads but pin_count is {}",
                pkg.id,
                pkg.land_pad.len(),
                pkg.pin_count
            )));
        }
        if pkg.land.style == LandStyle::ModuleU {
            let land = &pkg.land;
            let perimeter = land.module_left + land.module_bottom + land.module_right;
            let thermal = (land.tab_width_mm > 0.0 && land.tab_length_mm > 0.0) as u32;
            if perimeter == 0 || perimeter + thermal != pkg.pin_count {
                return Err(bad(format!(
                    "package {} module_u pad counts do not add up to pin_count",
                    pkg.id
                )));
            }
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
        validate_land_pattern(pkg)?;
    }
    Ok(())
}

fn validate_land_pattern(pkg: &PackageVariant) -> Result<(), String> {
    let land = &pkg.land;
    if land.style == LandStyle::Explicit {
        if pkg.land_pad.is_empty() {
            return Err(bad(format!(
                "package {} explicit land pattern needs land_pad rows",
                pkg.id
            )));
        }
        let mut pad_numbers = std::collections::BTreeSet::new();
        for lp in &pkg.land_pad {
            if lp.number.trim().is_empty() {
                return Err(bad(format!(
                    "package {} has an explicit land pad with no number",
                    pkg.id
                )));
            }
            if !pad_numbers.insert(lp.number.clone()) {
                return Err(bad(format!(
                    "package {} repeats explicit land pad number {}",
                    pkg.id, lp.number
                )));
            }
            if !lp.width_mm.is_finite()
                || !lp.length_mm.is_finite()
                || lp.width_mm <= 0.0
                || lp.length_mm <= 0.0
            {
                return Err(bad(format!(
                    "package {} explicit pad {} needs positive width and length",
                    pkg.id, lp.number
                )));
            }
            if !lp.x_mm.is_finite() || !lp.y_mm.is_finite() {
                return Err(bad(format!(
                    "package {} explicit pad {} needs finite coordinates",
                    pkg.id, lp.number
                )));
            }
        }
        for pin in &pkg.pin {
            if !pad_numbers.contains(&pin.number) {
                return Err(bad(format!(
                    "package {} pin {} has no explicit land pad",
                    pkg.id, pin.number
                )));
            }
        }
        return Ok(());
    }
    if land.style == LandStyle::Cited {
        if land.pad.is_empty() {
            return Err(bad(format!(
                "package {} cited land pattern needs pads",
                pkg.id
            )));
        }
        if land.pad.len() != pkg.pin.len() {
            return Err(bad(format!(
                "package {} cited pads count must match its pin list",
                pkg.id
            )));
        }
        let mut pad_numbers = std::collections::BTreeSet::new();
        for cited in &land.pad {
            if cited.number.trim().is_empty() {
                return Err(bad(format!(
                    "package {} has a cited pad with no number",
                    pkg.id
                )));
            }
            if !pad_numbers.insert(cited.number.clone()) {
                return Err(bad(format!(
                    "package {} repeats cited pad number {}",
                    pkg.id, cited.number
                )));
            }
            if !cited.width_mm.is_finite() || cited.width_mm <= 0.0 {
                return Err(bad(format!(
                    "package {} pad {} needs a positive width",
                    pkg.id, cited.number
                )));
            }
        }
        for pin in &pkg.pin {
            if !pad_numbers.contains(&pin.number) {
                return Err(bad(format!(
                    "package {} pin {} has no cited pad",
                    pkg.id, pin.number
                )));
            }
        }
        for hole in &land.hole {
            if !hole.drill_mm.is_finite() || hole.drill_mm <= 0.0 {
                return Err(bad(format!(
                    "package {} has a cited hole with no drill diameter",
                    pkg.id
                )));
            }
            if !hole.x_mm.is_finite() || !hole.y_mm.is_finite() {
                return Err(bad(format!(
                    "package {} has a cited hole with non-finite coordinates",
                    pkg.id
                )));
            }
        }
        return Ok(());
    }
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let through = matches!(land.style, LandStyle::Dip | LandStyle::Single);
    if !positive(land.pitch_mm) || !positive(land.pad_width_mm) {
        return Err(bad(format!(
            "package {} has an incomplete land pattern",
            pkg.id
        )));
    }
    if through && (!positive(land.drill_mm) || land.drill_mm >= land.pad_width_mm) {
        return Err(bad(format!(
            "package {} has an incomplete land pattern",
            pkg.id
        )));
    }
    if !through && !positive(land.pad_length_mm) {
        return Err(bad(format!(
            "package {} has an incomplete land pattern",
            pkg.id
        )));
    }
    if land.style != LandStyle::Single && !positive(land.span_mm) {
        return Err(bad(format!(
            "package {} has an incomplete land pattern",
            pkg.id
        )));
    }
    Ok(())
}
