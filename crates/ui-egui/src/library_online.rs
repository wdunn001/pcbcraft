//! Builds `library.place_online` parameters from an online card.
//!
//! # Rules
//! - Run on a worker. A frame never waits.
//! - Read a symbol with the file it inherits pins from.
//! - Place the symbol when a footprint or model is missing. Record what was read.
//! - Open-library parts use a `Library/Name` sku. A lone footprint uses `footprint:Library/Name`.
//!
//! # Dependencies
//! - crates/library/src/online_import.rs (import helpers)
//! - crates/library/src/open_library.rs (`FOOTPRINT_SKU_PREFIX`)
//! - crates/engine/src/online.rs
//! - `library.place_online`

use pcbcraft_library::binary_library::is_binary_library;
use pcbcraft_library::cad::{CadKind, CadRef, CadSource};
use pcbcraft_library::online_import::{
    generic_symbol_for, import_footprint_only, import_part, pin_every_pad, read_footprint_file,
};
use pcbcraft_library::open_library::FOOTPRINT_SKU_PREFIX;
use pcbcraft_library::symbol_inherit::read_symbol_with_parents;
use serde_json::Value;
use serde_json::json;

/// Fetch one open-library part named by its `Library/Name` sku and shape it
/// for the engine.
///
/// # Rules
/// - When `fetch_3d` is true, tries symbol + footprint + model, then without the
///   model, then the symbol alone; when false, the model is never fetched.
///
/// # Do not
/// - Write to the project; the caller runs `library.place_online` with the result.
pub(crate) fn import_open(
    source: &dyn CadSource,
    sku: &str,
    fetch_3d: bool,
) -> Result<Value, String> {
    if let Some(rest) = sku.strip_prefix(FOOTPRINT_SKU_PREFIX) {
        return import_footprint(source, rest, fetch_3d);
    }
    let (library, name) = sku
        .split_once('/')
        .ok_or_else(|| "this part has no library path to open".to_owned())?;
    let symbol = CadRef::new(CadKind::Symbol, library, name).map_err(|e| e.to_string())?;
    let (definition, _) = read_symbol_with_parents(source, &symbol).map_err(|e| e.to_string())?;
    // A library that did not answer is an error to retry, not a part without a footprint.
    let footprint = source
        .footprint_of(&definition)
        .map_err(|e| e.to_string())?;
    let model = footprint
        .as_ref()
        .and_then(|f| CadRef::new(CadKind::Model, &f.library, &f.name).ok());
    let with_model = (footprint.as_ref(), model.as_ref());
    let symbol_footprint = (footprint.as_ref(), None);
    let symbol_only = (None, None);
    let attempts: &[(_, _)] = if fetch_3d {
        &[with_model, symbol_footprint, symbol_only]
    } else {
        &[symbol_footprint, symbol_only]
    };
    let mut last = String::new();
    for (fp, m) in attempts {
        match import_part(source, &symbol, *fp, *m) {
            Ok(part) => return Ok(part.to_params()),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

/// Read just the symbol of an open-library part, and the footprint it names
/// when one can be had, for the card thumbnail and description.
///
/// # Rules
/// - Goes through the source's cache; a missing footprint is not an error.
/// - A library that did not answer is an error, so the card does not say that the part has no
///   footprint.
/// - The symbol gets the same plain pins as in [`import_part`], so the card can tell that the
///   project already holds the part.
///
/// # Do not
/// - Fetch a 3D model; that happens only when the part is placed.
pub(crate) fn peek_open(source: &dyn CadSource, sku: &str) -> Result<Value, String> {
    if let Some(rest) = sku.strip_prefix(FOOTPRINT_SKU_PREFIX) {
        let footprint = footprint_cad_ref(rest)?;
        let file = source
            .fetch_footprint(&footprint)
            .map_err(|e| e.to_string())?;
        let def = read_footprint_file(source, &file).map_err(|e| e.to_string())?;
        let symbol = generic_symbol_for(&def).map_err(|e| e.to_string())?;
        return Ok(json!({"symbol": symbol, "footprint": def}));
    }
    let (library, name) = sku
        .split_once('/')
        .ok_or_else(|| "this part has no library path to open".to_owned())?;
    let symbol = CadRef::new(CadKind::Symbol, library, name).map_err(|e| e.to_string())?;
    let (mut def, _) = read_symbol_with_parents(source, &symbol).map_err(|e| e.to_string())?;
    let linked = source.footprint_of(&def).map_err(|e| e.to_string())?;
    let footprint = linked.and_then(|f| {
        let file = source.fetch_footprint(&f).ok()?;
        let found = read_footprint_file(source, &file).ok()?;
        if is_binary_library(&file.bytes) {
            pin_every_pad(&mut def, &found).ok()?;
        }
        Some(found)
    });
    if let Some(found) = footprint.as_ref().filter(|_| def.footprint.is_empty()) {
        def.footprint = found.name.clone();
    }
    Ok(json!({"symbol": def, "footprint": footprint}))
}

fn footprint_cad_ref(rest: &str) -> Result<CadRef, String> {
    let (library, name) = rest
        .split_once('/')
        .ok_or_else(|| "this footprint has no library path to open".to_owned())?;
    CadRef::new(CadKind::Footprint, library, name).map_err(|e| e.to_string())
}

/// A footprint found on its own, with a generic symbol and its 3D model when one can be had.
///
/// # Rules
/// - Tries with the model, then without it; the footprint file itself must be readable.
///
/// # Do not
/// - Write to the project; the caller runs `library.place_online` with the result.
fn import_footprint(source: &dyn CadSource, rest: &str, fetch_3d: bool) -> Result<Value, String> {
    let footprint = footprint_cad_ref(rest)?;
    let model = CadRef::new(CadKind::Model, &footprint.library, &footprint.name).ok();
    let mut last = String::new();
    let tries: &[Option<&CadRef>] = if fetch_3d {
        &[model.as_ref(), None]
    } else {
        &[None]
    };
    for m in tries {
        match import_footprint_only(source, &footprint, *m) {
            Ok(part) => return Ok(part.to_params()),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}
