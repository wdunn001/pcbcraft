//! Build symbol and footprint for a cited built-in part package.
//!
//! # Rules
//! - Footprints use nominal IPC land patterns from `generate_footprint`.
//! - Symbol pins follow footprint pad order on a 2.54 mm grid.
//!
//! # Dependencies
//! - crates/library/src/builtin_part/parse.rs
//! - crates/library/src/footprint_generate.rs
use crate::builtin_part::parse::{PackageVariant, PartFile};
use crate::footprint_generate::{LandPatternDensity, LandPatternParams, generate_footprint};
use crate::{FootprintDefinition, Graphic, SymbolDefinition, SymbolPin, UnitGraphic};
use pcbcraft_geom::Point;

/// Generated symbol, footprint and catalog fields for one package choice.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedBuiltinPart {
    /// Manufacturer part number for placement value text.
    pub mpn: String,
    /// Generated footprint for the chosen package.
    pub footprint: FootprintDefinition,
    /// Generated symbol with pins from the cited list.
    pub symbol: SymbolDefinition,
    /// Package id that was built.
    pub package_id: String,
    /// Datasheet URL copied from the part file.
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
    let footprint_name = format!("{}-{}", file.part.mpn, pkg.label.replace(' ', ""));
    let params = land_params(&footprint_name, pkg)?;
    let mut footprint = generate_footprint(
        pkg.land_pattern_family.as_str(),
        LandPatternDensity::Nominal,
        &params,
    )?;
    if pkg.land_pattern_family == "dip" {
        renumber_dip_pads(&mut footprint, pkg.pin_count)?;
    }
    let symbol = symbol_for_package(file, pkg, &footprint)?;
    Ok(GeneratedBuiltinPart {
        mpn: file.part.mpn.clone(),
        footprint,
        symbol,
        package_id: package_id.to_owned(),
        datasheet_url: file.datasheet.url.clone(),
    })
}

fn land_params(name: &str, pkg: &PackageVariant) -> Result<LandPatternParams, String> {
    if pkg.pitch_mm <= 0.0 || !pkg.pitch_mm.is_finite() {
        return Err("package pitch_mm must be positive".into());
    }
    Ok(LandPatternParams {
        name: name.to_owned(),
        description: String::new(),
        keywords: String::new(),
        pitch: pkg.pitch_mm,
        pin_count: pkg.pin_count,
        body_length: pkg.body_length_mm,
        body_width: pkg.body_width_mm,
        row_spacing: pkg.row_spacing_mm,
        lead_width: pkg.lead_width_mm,
        lead_diameter: pkg.lead_diameter_mm,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 0.0,
    })
}

fn symbol_for_package(
    file: &PartFile,
    pkg: &PackageVariant,
    footprint: &FootprintDefinition,
) -> Result<SymbolDefinition, String> {
    let mut by_number: std::collections::BTreeMap<&str, &crate::builtin_part::parse::PackagePin> =
        std::collections::BTreeMap::new();
    for pin in &pkg.pin {
        by_number.insert(pin.number.as_str(), pin);
    }
    let mut numbers: Vec<&str> = Vec::new();
    for pad in &footprint.pads {
        let n = pad.number.trim();
        if n.is_empty() || numbers.contains(&n) {
            continue;
        }
        numbers.push(n);
    }
    if numbers.is_empty() {
        return Err("footprint has no numbered pads".into());
    }
    const GRID: f64 = 2.54;
    const HALF_WIDTH: f64 = 6.35;
    let left = numbers.len().div_ceil(2);
    let right = numbers.len() - left;
    let rows = left.max(1);
    let mut pins = Vec::with_capacity(numbers.len());
    for (i, n) in numbers.iter().take(left).enumerate() {
        pins.push(symbol_pin(
            &by_number,
            pkg.id.as_str(),
            n,
            -(HALF_WIDTH + GRID),
            i as f64 * GRID,
            0.0,
        )?);
    }
    for (i, n) in numbers.iter().skip(left).take(right).enumerate() {
        pins.push(symbol_pin(
            &by_number,
            pkg.id.as_str(),
            n,
            HALF_WIDTH + GRID,
            i as f64 * GRID,
            180.0,
        )?);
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
        keywords: format!(
            "{} microcontroller mcu {}",
            file.part.keywords, file.part.mpn
        ),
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

/// DIP land patterns label pads 1,3,5 on the left and 18,16,14 on the right; rename to 1..N.
fn renumber_dip_pads(footprint: &mut FootprintDefinition, pin_count: u32) -> Result<(), String> {
    if pin_count < 4 || !pin_count.is_multiple_of(2) {
        return Err("DIP renumber needs an even pin count of at least 4".into());
    }
    let per_row = pin_count / 2;
    if footprint.pads.len() != pin_count as usize {
        return Err("DIP pad count does not match pin_count".into());
    }
    for (index, pad) in footprint.pads.iter_mut().enumerate() {
        let row = (index % per_row as usize) as u32;
        let number = if index < per_row as usize {
            row + 1
        } else {
            pin_count - row
        };
        pad.number = number.to_string();
    }
    Ok(())
}

fn symbol_pin(
    by_number: &std::collections::BTreeMap<&str, &crate::builtin_part::parse::PackagePin>,
    package_id: &str,
    number: &str,
    x: f64,
    y: f64,
    angle: f64,
) -> Result<SymbolPin, String> {
    const GRID: f64 = 2.54;
    let row = by_number
        .get(number)
        .copied()
        .ok_or_else(|| format!("package {package_id} has no pin {number}"))?;
    Ok(SymbolPin {
        number: number.to_owned(),
        name: row.name.clone(),
        position: Point::new(x, y),
        angle,
        length: GRID,
        electrical_type: row.kind.as_str().into(),
        unit: 1,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    })
}
