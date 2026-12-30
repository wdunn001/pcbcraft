//! Build symbol and footprint for a cited built-in part package.
//!
//! # Rules
//! - Pads come from the package's own land pattern in the part file.
//! - Symbol pins follow part file order on a 2.54 mm grid.
//!
//! # Dependencies
//! - crates/library/src/builtin_part/parse.rs
//! - crates/library/src/builtin_part/land.rs
use crate::builtin_part::land::footprint_for_package;
use crate::builtin_part::parse::{PackagePin, PackageVariant, PartFile};
use crate::pin_kind::pin_electrical_type_for_kind;
use crate::pin_pad_map::{PadRole, PinPadMap, auto_fill};
use crate::{FootprintDefinition, Graphic, SymbolDefinition, SymbolPin, UnitGraphic};
use pcbcraft_geom::Point;

/// Generated symbol, footprint and catalog fields for one package choice.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedBuiltinPart {
    /// Manufacturer part number from the cited file.
    pub mpn: String,
    /// Land pattern for the chosen package.
    pub footprint: FootprintDefinition,
    /// Symbol with pins aligned to footprint pad order.
    pub symbol: SymbolDefinition,
    /// Package variant id from the part file.
    pub package_id: String,
    /// Datasheet URL copied from the cited file.
    pub datasheet_url: String,
}

/// Build one package variant from a validated part file.
pub fn generate_builtin_part(
    file: &PartFile,
    package_id: &str,
) -> Result<GeneratedBuiltinPart, String> {
    let pkg = file
        .package
        .iter()
        .find(|p| p.id == package_id)
        .ok_or_else(|| format!("unknown package {package_id}"))?;
    let footprint_name = format!("{}_{}", file.part.mpn, pkg.id);
    let footprint = footprint_for_package(&footprint_name, pkg)?;
    let symbol = symbol_for_package(file, pkg, &footprint)?;
    Ok(GeneratedBuiltinPart {
        mpn: file.part.mpn.clone(),
        footprint,
        symbol,
        package_id: package_id.to_owned(),
        datasheet_url: file.datasheet.url.clone(),
    })
}

fn symbol_for_package(
    file: &PartFile,
    pkg: &PackageVariant,
    footprint: &FootprintDefinition,
) -> Result<SymbolDefinition, String> {
    const GRID: f64 = 2.54;
    const HALF_WIDTH: f64 = 12.7;
    let left = pkg.pin.len().div_ceil(2);
    let rows = left.max(1);
    let mut pins = Vec::with_capacity(pkg.pin.len());
    for (i, row) in pkg.pin.iter().enumerate() {
        let (x, angle, slot) = if i < left {
            (-(HALF_WIDTH + GRID), 0.0, i)
        } else {
            (HALF_WIDTH + GRID, 180.0, i - left)
        };
        pins.push(symbol_pin(row, x, slot as f64 * GRID, angle));
    }
    let description = if file.part.description.is_empty() {
        format!("{} {}", file.part.manufacturer, file.part.mpn)
    } else {
        file.part.description.clone()
    };
    let symbol = SymbolDefinition {
        name: footprint.name.clone(),
        reference: "U".into(),
        value: file.part.mpn.clone(),
        description,
        keywords: symbol_keywords(file),
        footprint: footprint.name.clone(),
        set: String::new(),
        pins,
        graphics: vec![UnitGraphic {
            unit: 1,
            body_style: 1,
            primitive: Graphic::Rectangle {
                start: Point::new(-HALF_WIDTH, -GRID),
                end: Point::new(HALF_WIDTH, rows as f64 * GRID),
                width: 0.254,
                fill: "background".into(),
                layer: String::new(),
            },
        }],
        extends: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    symbol.validate().map_err(|e| e.to_string())?;
    Ok(symbol)
}

/// Build the pin pad map for validation, marking exposed pads as thermal.
pub fn pin_pad_map_for(symbol: &SymbolDefinition, footprint: &FootprintDefinition) -> PinPadMap {
    let mut map = auto_fill(symbol, footprint);
    let labels = crate::pin_pad_map::footprint_pad_labels(footprint);
    for (pad, label) in footprint.pads.iter().zip(labels.iter()) {
        if pad.number == "EP" {
            map.set_pad_role(label, PadRole::Thermal);
        }
    }
    map
}

/// Returns true when every file pin has a matching pad and the map validates.
pub fn builtin_part_pin_pad_valid(file: &PartFile, package_id: &str) -> Result<(), String> {
    let generated = generate_builtin_part(file, package_id)?;
    let pad_numbers: std::collections::BTreeSet<_> = generated
        .footprint
        .pads
        .iter()
        .map(|p| p.number.as_str())
        .collect();
    let pkg = file
        .package
        .iter()
        .find(|p| p.id == package_id)
        .ok_or_else(|| format!("unknown package {package_id}"))?;
    for pin in &pkg.pin {
        if !pad_numbers.contains(pin.number.as_str()) {
            return Err(format!(
                "pin {} has no pad on package {package_id}",
                pin.number
            ));
        }
    }
    let map = pin_pad_map_for(&generated.symbol, &generated.footprint);
    let findings =
        crate::pin_pad_map::validate_pin_pad_map(&generated.symbol, &generated.footprint, &map);
    if findings.is_empty() {
        Ok(())
    } else {
        Err(findings
            .into_iter()
            .map(|f| f.message)
            .collect::<Vec<_>>()
            .join("; "))
    }
}

/// The keywords a placed symbol carries, ending with its kind.
///
/// # Rules
/// - A project card takes its dock kind from these words, so the part file's kind is written out.
fn symbol_keywords(file: &PartFile) -> String {
    let kind = match file.part.dock_category.as_str() {
        "ic_mcu" => "microcontroller",
        "ic_regulator" => "regulator",
        "led" => "led",
        "ic_logic" => "logic",
        "connector" => "connector",
        _ => "",
    };
    [file.part.keywords.as_str(), file.part.mpn.as_str(), kind]
        .iter()
        .filter(|word| !word.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

fn symbol_pin(row: &PackagePin, x: f64, y: f64, angle: f64) -> SymbolPin {
    SymbolPin {
        number: row.number.clone(),
        name: row.name.clone(),
        position: Point::new(x, y),
        angle,
        length: 2.54,
        electrical_type: pin_electrical_type_for_kind(row.kind).into(),
        unit: 1,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    }
}
