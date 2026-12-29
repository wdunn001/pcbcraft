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
use crate::{FootprintDefinition, Graphic, PinKind, SymbolDefinition, SymbolPin, UnitGraphic};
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

/// The keywords a placed symbol carries, ending with its kind.
///
/// # Rules
/// - A project card takes its dock kind from these words, so the part file's kind is written out.
fn symbol_keywords(file: &PartFile) -> String {
    let kind = match file.part.dock_category.as_str() {
        "ic_mcu" => "microcontroller",
        "ic_regulator" => "regulator",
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
        electrical_type: electrical_type(row.kind).into(),
        unit: 1,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    }
}

/// The pin type name a placed schematic accepts for a part file pin kind.
///
/// # Rules
/// - A schematic has no analog, mechanical or thermal type, so those pins are passive.
/// - An open drain output is checked like an open collector.
fn electrical_type(kind: PinKind) -> &'static str {
    match kind {
        PinKind::NoConnect => "no_connect",
        PinKind::OpenDrain => "open_collector",
        PinKind::Analog | PinKind::Mechanical | PinKind::Thermal => "passive",
        PinKind::PowerIn
        | PinKind::PowerOut
        | PinKind::Input
        | PinKind::Output
        | PinKind::Bidirectional
        | PinKind::OpenCollector
        | PinKind::TriState
        | PinKind::Passive => kind.as_str(),
    }
}
