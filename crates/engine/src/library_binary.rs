//! Adds the parts of a `.SchLib`, `.PcbLib` or PartModel file to the project library.
//!
//! # Rules
//! - Runs inside the caller's `Session::batch` step, so one undo takes the whole file back.
//! - A STEP model inside a footprint file is converted and stored with the footprint. When it
//!   cannot be, the footprint still arrives and the notes say the model did not.
//! - Every note of the readers goes back to the caller with the name of its definition.
//!
//! # Dependencies
//! - crates/library/src/schlib.rs
//! - crates/library/src/pcblib.rs
//! - crates/library/src/part_model.rs
//! - crates/engine/src/authoring.rs (`import_symbol`, `import_footprint`)
//! - crates/io/src/import_cache.rs (reads the STEP model)
//!
//! # Do not
//! - Read files here; the caller hands over the bytes.
use super::authoring::{import_footprint, import_symbol};
use super::*;
use pcbcraft_library::part_model::read_part_model;
use pcbcraft_library::pcblib::{PcbLibOptions, read_pcblib};
use pcbcraft_library::schlib::read_schlib;

/// Most definitions one file may add in one step.
const MAX_DEFINITIONS: usize = 512;
/// Most notes sent back for one file.
const MAX_NOTES: usize = 64;

/// What a file added.
pub(super) struct Added {
    /// Names of the definitions, in file order.
    pub names: Vec<String>,
    /// What was left out or simplified, each with the name it is about.
    pub notes: Vec<String>,
}

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Invalid(e.to_string())
}

fn check_count(count: usize) -> Result<(), Error> {
    if count > MAX_DEFINITIONS {
        return Err(Error::Invalid(format!(
            "the file holds {count} definitions; at most {MAX_DEFINITIONS} can be added at once"
        )));
    }
    Ok(())
}

/// Add the symbols and footprints of a PartModel file.
///
/// # Rules
/// - A file that gives neither is refused, and the error says what it lacks.
///
/// # Dependencies
/// - crates/library/src/part_model.rs
///
/// # Do not
/// - Fill in what the file does not state.
pub(super) fn add_part_model(p: &mut Project, xml: &str) -> Result<Added, Error> {
    let found = read_part_model(xml).map_err(invalid)?;
    if found.symbols.is_empty() && found.footprints.is_empty() {
        return Err(Error::Invalid(format!(
            "the file holds no part to add. {}",
            found.missing.join(" ")
        )));
    }
    let mut names = Vec::new();
    for symbol in found.symbols {
        names.push(symbol.name.clone());
        import_symbol(p, symbol);
    }
    for footprint in found.footprints {
        names.push(footprint.name.clone());
        import_footprint(p, footprint);
    }
    Ok(Added {
        names,
        notes: found.missing,
    })
}

/// Add every symbol of a `.SchLib` file.
pub(super) fn add_symbols(p: &mut Project, bytes: &[u8]) -> Result<Added, Error> {
    let found = read_schlib(bytes).map_err(invalid)?;
    check_count(found.len())?;
    let mut added = Added {
        names: Vec::new(),
        notes: Vec::new(),
    };
    for s in found {
        let name = s.definition.name.clone();
        added
            .notes
            .extend(s.notes.iter().map(|n| format!("{name}: {n}")));
        import_symbol(p, s.definition);
        added.names.push(name);
    }
    added.notes.truncate(MAX_NOTES);
    Ok(added)
}

/// Add every footprint of a `.PcbLib` file, each with its 3D model when it carries one.
pub(super) fn add_footprints(p: &mut Project, bytes: &[u8]) -> Result<Added, Error> {
    let options = PcbLibOptions {
        mechanical: &[],
        models: cfg!(not(target_arch = "wasm32")),
    };
    let found = read_pcblib(bytes, &options).map_err(invalid)?;
    check_count(found.len())?;
    let mut added = Added {
        names: Vec::new(),
        notes: Vec::new(),
    };
    for f in found {
        let mut def = f.read.definition;
        let name = def.name.clone();
        added
            .notes
            .extend(f.read.notes.iter().map(|n| format!("{name}: {n}")));
        if let Some(model) = def.model.as_mut() {
            match f.step.as_deref().map(|step| compact(&model.path, step)) {
                Some(Ok(embedded)) => model.embedded = embedded,
                Some(Err(why)) => {
                    added
                        .notes
                        .push(format!("{name}: The 3D model could not be read. {why}"));
                    def.model = None;
                }
                None => {
                    added.notes.push(format!(
                        "{name}: The 3D model was left out. The desktop app can read it."
                    ));
                    def.model = None;
                }
            }
        }
        import_footprint(p, def);
        added.names.push(name);
    }
    added.notes.truncate(MAX_NOTES);
    Ok(added)
}

/// The STEP model in the form a footprint keeps it in.
fn compact(path: &str, step: &[u8]) -> Result<String, String> {
    let loaded = pcbcraft_io::ImportCache::in_memory()
        .load_or_convert(path, step)
        .map_err(|e| e.0)?;
    pcbcraft_io::encode_compact_base64(
        &loaded,
        pcbcraft_io::LOADER_VERSION,
        pcbcraft_io::STEP_TOLERANCE_MM,
        &pcbcraft_io::source_digest(step),
    )
    .map_err(|e| e.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    const SYMBOLS: &[u8] =
        include_bytes!("../../library/tests/fixtures/binary_library/IC_16PIN.SchLib");
    const FOOTPRINTS: &[u8] =
        include_bytes!("../../library/tests/fixtures/binary_library/BODY_3D_STEP.PcbLib");

    fn text(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn a_symbol_file_adds_its_symbols_in_one_undo_step() -> Result<(), String> {
        let mut s = Session::default();
        let out = s
            .execute(
                "library.import_symbol_file",
                json!({"data": text(SYMBOLS), "notice": "My download"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        assert_eq!(out["result"]["names"], json!(["IC_16PIN"]));
        assert_eq!(s.project.library.symbols.len(), 1);
        assert_eq!(s.project.library.symbols[0].pins.len(), 16);
        assert_eq!(s.project.library.notices, vec!["My download".to_owned()]);
        s.undo().map_err(|e| e.to_string())?;
        assert!(s.project.library.symbols.is_empty());
        Ok(())
    }

    #[test]
    fn a_footprint_file_brings_its_3d_model_along() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        // The ending on disk is often upper case.
        let path = dir.path().join("BODY.PCBLIB");
        std::fs::write(&path, FOOTPRINTS).map_err(|e| e.to_string())?;
        let mut s = Session::default();
        let out = s
            .execute("library.import_footprint_file", json!({"path": path}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(out["result"]["names"], json!(["BODY_3D_STEP"]));
        let footprint = &s.project.library.footprints[0];
        let model = footprint
            .model
            .as_ref()
            .ok_or_else(|| format!("no model: {}", out["result"]["notes"]))?;
        assert!(!model.embedded.is_empty());
        Ok(())
    }

    #[test]
    fn a_part_model_adds_its_symbol_and_footprint_and_says_what_it_lacks() -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        const OLD: &str = include_str!("../../library/tests/fixtures/part_model/first_edition.xml");
        let mut s = Session::default();
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(out["result"]["names"], json!(["TEST100", "DR5"]));
        assert!(out["result"]["notes"].to_string().contains("power pins"));
        s.undo().map_err(|e| e.to_string())?;
        assert!(s.project.library.symbols.is_empty());
        let out = s
            .execute("library.import_part_model", json!({"text": OLD}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(out["result"]["names"], json!(["OLD7"]));
        let notes = out["result"]["notes"].to_string();
        assert!(notes.contains("no recommended land pattern"), "{notes}");
        let refused = s.execute("library.import_part_model", json!({"text": "<a/>"}), None);
        assert!(refused.is_err());
        Ok(())
    }

    #[test]
    fn the_wrong_kind_of_file_is_refused_and_changes_nothing() {
        let mut s = Session::default();
        for (command, bytes) in [
            ("library.import_symbol_file", FOOTPRINTS),
            ("library.import_footprint_file", SYMBOLS),
            ("library.import_symbol_file", &SYMBOLS[..700]),
        ] {
            assert!(
                s.execute(command, json!({"data": text(bytes)}), None)
                    .is_err()
            );
        }
        assert!(
            s.execute("library.import_symbol_file", json!({"data": "%%%"}), None)
                .is_err()
        );
        assert!(s.project.library.symbols.is_empty());
        assert!(s.project.library.footprints.is_empty());
    }
}
