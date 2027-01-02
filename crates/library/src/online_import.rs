//! Turns online CAD files into validated definitions and provenance notices for
//! `library.import_online` and `library.place_online` in crates/engine/src/online.rs.
//!
//! # Rules
//! - Pick the symbol by name from the fetched file; do not guess.
//! - Keep a footprint 3D reference only when the model file was fetched and cached.
//!   It then points at the cached file and keeps its transform.
//! - Open-library callers use [`crate::open_import::import_open`] and `fetch_3d` for models.
//! - Validate every definition here so bad files fail before the engine runs.
//! - Footprint-only import uses [`generic_symbol_for`] so pads and pins stay aligned.
//!
//! # Dependencies
//! - crates/library/src/cad.rs
//! - crates/library/src/reader.rs
//! - crates/engine/src/online.rs
use crate::binary_library::{is_binary_library, pick, say_left_out};
use crate::cad::{CadFile, CadKind, CadRef, CadSource};
use crate::open_pool::{OpenPoolPackageRecord, OpenPoolPartRecord};
use crate::pcblib::{PcbLibOptions, read_pcblib};
use crate::sources::SourceError;
use crate::symbol_inherit::read_symbol_with_parents;
use crate::symbol_sourcing::sourcing_fields;
use crate::{
    FootprintDefinition, Graphic, Model3D, SymbolDefinition, SymbolPin, UnitGraphic, read_footprint,
};
use pcbcraft_geom::Point;
use serde_json::{Value, json};
use std::path::PathBuf;

/// One part ready for the engine.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedPart {
    /// The symbol, validated.
    pub symbol: SymbolDefinition,
    /// The footprint, validated, with its 3D model reference pointing at the cached file.
    pub footprint: Option<FootprintDefinition>,
    /// The cached 3D model file on this computer, when one was fetched and
    /// the source keeps files on disk.
    pub model_path: Option<PathBuf>,
    /// One notice per fetched file, in symbol, footprint, model order.
    pub notices: Vec<String>,
}

fn invalid(text: String) -> SourceError {
    SourceError::Invalid(text)
}

/// Read one footprint out of a fetched file, text or `.PcbLib`.
///
/// # Rules
/// - A `.PcbLib` footprint takes the name it was asked for, and its description ends with
///   what was left out.
///
/// # Dependencies
/// - crates/library/src/pcblib.rs
///
/// # Do not
/// - Read its 3D model here; that is a fetch of the source's model file. A model that cannot
///   be unpacked must not cost the person the footprint.
pub fn read_footprint_file(
    source: &dyn CadSource,
    file: &CadFile,
) -> Result<FootprintDefinition, SourceError> {
    let unreadable = |e: String| invalid(format!("the footprint file could not be read: {e}"));
    if !is_binary_library(&file.bytes) {
        return read_footprint(file.text()?).map_err(|e| unreadable(e.to_string()));
    }
    let options = PcbLibOptions {
        mechanical: source.mechanical_layers(),
        models: false,
    };
    let read = read_pcblib(&file.bytes, &options).map_err(|e| unreadable(e.to_string()))?;
    let names: Vec<&str> = read
        .iter()
        .map(|f| f.read.definition.name.as_str())
        .collect();
    let at = pick(&names, &file.cad_ref.name)?;
    let mut found = read
        .into_iter()
        .nth(at)
        .ok_or_else(|| SourceError::NotFound(file.cad_ref.name.clone()))?
        .read;
    found.definition.name = file.cad_ref.name.clone();
    say_left_out(&mut found.definition.description, &found.notes);
    Ok(found.definition)
}

/// Add a plain pin for each numbered pad the symbol does not draw.
///
/// The board takes a part only when pins and pads agree. Binary libraries often leave
/// unconnected pads out of the symbol.
///
/// # Rules
/// - The new pins are named by their pad number, because nothing else is known about them,
///   and the description says which they are.
///
/// # Dependencies
/// - crates/library/src/lib.rs (the symbol and footprint types)
///
/// # Do not
/// - Mark them as not connected; the files do not say so.
pub fn pin_every_pad(
    symbol: &mut SymbolDefinition,
    footprint: &FootprintDefinition,
) -> Result<(), SourceError> {
    const GRID: f64 = 2.54;
    let mut bare: Vec<&str> = Vec::new();
    for pad in &footprint.pads {
        let n = pad.number.trim();
        if !n.is_empty() && !bare.contains(&n) && !symbol.pins.iter().any(|p| p.number == n) {
            bare.push(n);
        }
    }
    if bare.is_empty() {
        return Ok(());
    }
    if bare.len() > MAX_GENERIC_PINS {
        return Err(invalid("the footprint has too many pads".into()));
    }
    let left = symbol
        .pins
        .iter()
        .map(|p| p.position.x)
        .fold(f64::INFINITY, f64::min);
    let lowest = symbol
        .pins
        .iter()
        .map(|p| p.position.y)
        .fold(f64::NEG_INFINITY, f64::max);
    if !left.is_finite() || !lowest.is_finite() {
        return Err(invalid("the symbol has no pins".into()));
    }
    for (row, n) in bare.iter().enumerate() {
        symbol.pins.push(SymbolPin {
            number: (*n).to_owned(),
            name: (*n).to_owned(),
            position: Point::new(left, lowest + GRID * (row + 1) as f64),
            angle: 0.0,
            length: GRID,
            electrical_type: "unspecified".into(),
            unit: 1,
            body_style: 1,
            graphical_style: "line".into(),
            visible: true,
        });
    }
    say_left_out(
        &mut symbol.description,
        &[format!(
            "The symbol does not draw these pads, so they have plain pins: {}.",
            bare.join(", ")
        )],
    );
    Ok(())
}

/// Fetch and read one part: a symbol, and optionally its footprint and 3D model.
///
/// # Rules
/// - Each reference must have the matching kind; [`CadSource::fetch_symbol`] and its siblings check it.
///
/// # Dependencies
/// - crates/library/src/cad.rs
///
/// # Do not
/// - Write to a project; hand the result to the engine commands instead.
pub fn import_part(
    source: &dyn CadSource,
    symbol: &CadRef,
    footprint: Option<&CadRef>,
    model: Option<&CadRef>,
) -> Result<ImportedPart, SourceError> {
    let (mut symbol_def, provenance) = read_symbol_with_parents(source, symbol)?;
    symbol_def
        .validate()
        .map_err(|e| invalid(format!("the symbol is not usable: {e}")))?;
    let mut notices: Vec<String> = provenance.iter().map(|p| p.notice()).collect();

    let mut footprint_def = None;
    if let Some(fref) = footprint {
        let ffile = source.fetch_footprint(fref)?;
        let def = read_footprint_file(source, &ffile)?;
        if is_binary_library(&ffile.bytes) {
            pin_every_pad(&mut symbol_def, &def)?;
        }
        def.validate()
            .map_err(|e| invalid(format!("the footprint is not usable: {e}")))?;
        notices.push(ffile.provenance.notice());
        if symbol_def.footprint.is_empty() {
            symbol_def.footprint = def.name.clone();
        }
        footprint_def = Some(def);
    }

    let mut model_path = None;
    if let Some(mref) = model {
        if footprint_def.is_none() {
            return Err(invalid("a 3D model needs a footprint to attach to".into()));
        }
        let mfile = source.fetch_model(mref)?;
        notices.push(mfile.provenance.notice());
        model_path = source.cached_path(mref);
    }
    if let Some(def) = footprint_def.as_mut() {
        def.model = match (def.model.take(), &model_path) {
            (Some(m), Some(path)) => Some(Model3D {
                path: path.to_string_lossy().into_owned(),
                ..m
            }),
            (None, Some(path)) => Some(Model3D {
                path: path.to_string_lossy().into_owned(),
                offset: [0.0; 3],
                scale: [1.0; 3],
                rotate: [0.0; 3],
                cad_part: None,
                body_id: None,
                embedded: String::new(),
                raw_source: String::new(),
            }),
            (_, None) => None,
        };
    }
    notices.dedup();
    Ok(ImportedPart {
        symbol: symbol_def,
        footprint: footprint_def,
        model_path,
        notices,
    })
}

/// Most pins a generated symbol gets; larger footprints are refused.
pub const MAX_GENERIC_PINS: usize = 1024;

/// A plain rectangular symbol with one passive pin per distinct pad number of
/// `footprint`, so the part can be placed on the schematic and the board.
///
/// # Rules
/// - Pins keep the pad order of the footprint; a number used by several pads (a thermal pad cut in pieces) gets one pin.
/// - Pads with no number are not wired parts of the package and get no pin.
/// - Pins sit on a 2.54 mm grid, half on each side; the symbol links to the footprint by name.
///
/// # Dependencies
/// - crates/library/src/lib.rs (the symbol and footprint types)
///
/// # Do not
/// - Name pins after signals; the footprint file does not know them.
pub fn generic_symbol_for(
    footprint: &FootprintDefinition,
) -> Result<SymbolDefinition, SourceError> {
    let mut numbers: Vec<&str> = Vec::new();
    for pad in &footprint.pads {
        let n = pad.number.trim();
        if !n.is_empty() && !numbers.contains(&n) {
            numbers.push(n);
        }
    }
    if numbers.is_empty() {
        return Err(invalid(
            "this footprint has no numbered pads to wire".into(),
        ));
    }
    if numbers.len() > MAX_GENERIC_PINS {
        return Err(invalid(
            "this footprint has too many pads for a generic symbol".into(),
        ));
    }
    const GRID: f64 = 2.54;
    const HALF_WIDTH: f64 = 6.35;
    let left = numbers.len().div_ceil(2);
    let right = numbers.len() - left;
    let rows = left.max(1);
    let pin = |number: &str, x: f64, y: f64, angle: f64| SymbolPin {
        number: number.to_owned(),
        name: number.to_owned(),
        position: Point::new(x, y),
        angle,
        length: GRID,
        electrical_type: "passive".into(),
        unit: 1,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    };
    let mut pins = Vec::with_capacity(numbers.len());
    for (i, n) in numbers.iter().take(left).enumerate() {
        pins.push(pin(n, -(HALF_WIDTH + GRID), i as f64 * GRID, 0.0));
    }
    for (i, n) in numbers.iter().skip(left).take(right).enumerate() {
        pins.push(pin(n, HALF_WIDTH + GRID, i as f64 * GRID, 180.0));
    }
    let graphics = vec![UnitGraphic {
        unit: 1,
        body_style: 1,
        primitive: Graphic::Rectangle {
            start: Point::new(-HALF_WIDTH, -GRID),
            end: Point::new(HALF_WIDTH, rows as f64 * GRID),
            width: 0.254,
            fill: "background".into(),
            layer: String::new(),
        },
    }];
    let symbol = SymbolDefinition {
        name: footprint.name.clone(),
        reference: "U".into(),
        value: footprint.name.clone(),
        description: footprint.description.clone(),
        keywords: footprint.keywords.clone(),
        footprint: footprint.name.clone(),
        set: String::new(),
        pins,
        graphics,
        extends: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    symbol
        .validate()
        .map_err(|e| invalid(format!("the generated symbol is not usable: {e}")))?;
    Ok(symbol)
}

/// Fetch one footprint and shape it for the engine with a generic symbol.
///
/// # Rules
/// - Same validation, notices and model handling as [`import_part`].
///
/// # Dependencies
/// - crates/library/src/cad.rs
///
/// # Do not
/// - Write to a project; hand the result to the engine commands instead.
pub fn import_footprint_only(
    source: &dyn CadSource,
    footprint: &CadRef,
    model: Option<&CadRef>,
) -> Result<ImportedPart, SourceError> {
    let ffile = source.fetch_footprint(footprint)?;
    let mut def = read_footprint_file(source, &ffile)?;
    def.validate()
        .map_err(|e| invalid(format!("the footprint is not usable: {e}")))?;
    let symbol = generic_symbol_for(&def)?;
    let mut notices = vec![ffile.provenance.notice()];
    let mut model_path = None;
    if let Some(mref) = model {
        let mfile = source.fetch_model(mref)?;
        notices.push(mfile.provenance.notice());
        model_path = source.cached_path(mref);
    }
    def.model = match (def.model.take(), &model_path) {
        (Some(m), Some(path)) => Some(Model3D {
            path: path.to_string_lossy().into_owned(),
            ..m
        }),
        _ => None,
    };
    notices.dedup();
    Ok(ImportedPart {
        symbol,
        footprint: Some(def),
        model_path,
        notices,
    })
}

/// The reference a symbol's own linked-footprint field names, such as
/// `Resistor_SMD:R_0603_1608Metric`. `None` when the field is empty or not in
/// `Library:Name` form.
pub fn footprint_ref_from_field(field: &str) -> Option<CadRef> {
    let (library, name) = field.trim().split_once(':')?;
    CadRef::new(CadKind::Footprint, library, name).ok()
}

/// STEP path when a part record points at a package that names a default model.
///
/// # Rules
/// - Returns nothing when the package id on the part does not match the package record.
///
/// # Do not
/// - Load or draw the model; callers cache the path on import.
pub fn open_pool_step_path(
    part: &OpenPoolPartRecord,
    package: &OpenPoolPackageRecord,
) -> Option<String> {
    if part.package_id != package.uuid {
        return None;
    }
    package.default_step_path().map(str::to_owned)
}

/// Build a footprint model reference from a cached file and the package default entry.
///
/// # Rules
/// - Offset values from the pool file are converted from nanometres to millimetres.
/// - Returns nothing when the package names no default model id.
///
/// # Dependencies
/// - crates/library/src/open_pool.rs
///
/// # Do not
/// - Read the STEP file; pass the path already stored in the import cache.
pub fn open_pool_model3d(cached_path: &str, package: &OpenPoolPackageRecord) -> Option<Model3D> {
    if package.default_model_id.is_empty() {
        return None;
    }
    let mref = package.models.get(&package.default_model_id)?;
    let nm_to_mm = |n: i64| n as f64 / 1_000_000.0;
    Some(Model3D {
        path: cached_path.to_owned(),
        offset: [
            nm_to_mm(mref.offset_nm[0]),
            nm_to_mm(mref.offset_nm[1]),
            nm_to_mm(mref.offset_nm[2]),
        ],
        scale: [1.0, 1.0, 1.0],
        rotate: mref.rotate_deg,
        cad_part: None,
        body_id: None,
        embedded: String::new(),
        raw_source: String::new(),
    })
}

impl ImportedPart {
    /// Parameters for the engine command `library.import_online`; add
    /// `target`, `position` and the rest to place it with `library.place_online`.
    ///
    /// # Rules
    /// - A `fields` list (maker, part number, datasheet, description) is included when the
    ///   symbol states any; only `library.place_online` takes it, so drop it for an import.
    ///
    /// # Dependencies
    /// - crates/engine/src/online.rs
    pub fn to_params(&self) -> Value {
        let mut v = json!({
            "symbol": self.symbol,
            "notices": self.notices,
        });
        let fields: Vec<Value> = sourcing_fields(&self.symbol)
            .into_iter()
            .map(|(key, value)| json!({"key": key, "value": value}))
            .collect();
        if !fields.is_empty()
            && let Some(map) = v.as_object_mut()
        {
            map.insert("fields".into(), Value::Array(fields));
        }
        if let Some(map) = v.as_object_mut()
            && let Some(fp) = &self.footprint
        {
            let mut fp_value = serde_json::to_value(fp).unwrap_or(Value::Null);
            if let Some(model) = fp.model.as_ref() {
                map.insert(
                    "model".into(),
                    json!({
                        "path": model.path,
                        "offset": model.offset,
                        "scale": model.scale,
                        "rotate": model.rotate,
                    }),
                );
                if let Some(obj) = fp_value.as_object_mut() {
                    obj.remove("model");
                }
            }
            map.insert("footprint".into(), fp_value);
        }
        v
    }
}
