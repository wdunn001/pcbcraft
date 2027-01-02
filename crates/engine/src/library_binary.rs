//! Adds the parts of a `.SchLib`, `.PcbLib` or PartModel file to the project library.
//!
//! # Rules
//! - Runs inside the caller's `Session::batch` step, so one undo takes the whole file back.
//! - A STEP model inside a footprint file is converted and stored with the footprint. When it
//!   cannot be, the footprint still arrives and the notes say the model did not.
//! - Every note of the readers goes back to the caller with the name of its definition.
//! - PartModel imports list rename notes before reader notes, keep renames when the list is
//!   capped, keep unlike geometry under a new name with a note, link symbols to the footprint
//!   this import stored, and add or change no library entry when identical content is imported again
//!   under the same name or a numbered copy (`name_2`, and so on) that already matches.
//!   Revision and undo still advance with the caller's batch step.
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
use pcbcraft_library::{FootprintDefinition, SymbolDefinition};
use std::collections::BTreeMap;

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
/// - Footprints are stored before symbols. A name already held by different geometry is kept
///   under a new name and the notes say so; identical geometry is left unchanged.
/// - Each symbol links to the footprint instance this import produced, not an older same-named
///   footprint.
/// - Identical content imported again adds no library row and changes no stored definition;
///   revision and undo still advance with the caller's batch step.
///
/// # Dependencies
/// - crates/library/src/part_model.rs
///
/// # Do not
/// - Fill in what the file does not state.
/// - Replace a library footprint or symbol when the name matches unlike content.
pub(super) fn add_part_model(p: &mut Project, xml: &str) -> Result<Added, Error> {
    let found = read_part_model(xml).map_err(invalid)?;
    if found.symbols.is_empty() && found.footprints.is_empty() {
        return Err(Error::Invalid(format!(
            "the file holds no part to add. {}",
            found.missing.join(" ")
        )));
    }
    let mut written_symbol_names = Vec::new();
    let mut written_footprint_names = Vec::new();
    let reader_notes = found.missing;
    let mut rename_notes = Vec::new();
    let mut footprint_alias: BTreeMap<String, String> = BTreeMap::new();
    for mut footprint in found.footprints {
        let from_file = footprint.name.clone();
        let plan = plan_footprint_import(p, &footprint)?;
        footprint.name = plan.stored_name.clone();
        footprint_alias.insert(from_file, footprint.name.clone());
        if let Some(note) = plan.note {
            rename_notes.push(note);
        }
        if plan.write {
            written_footprint_names.push(footprint.name.clone());
            import_footprint(p, footprint);
        }
    }
    for mut symbol in found.symbols {
        if let Some(link) = footprint_alias.get(symbol.footprint.trim()) {
            symbol.footprint = link.clone();
        }
        let plan = plan_symbol_import(p, &symbol)?;
        if let Some(note) = plan.note {
            rename_notes.push(note);
        }
        if plan.write {
            symbol.name = plan.stored_name.clone();
            symbol.value = plan.stored_name.clone();
            written_symbol_names.push(symbol.name.clone());
            import_symbol(p, symbol);
        }
    }
    let mut names = written_symbol_names;
    names.extend(written_footprint_names);
    let notes = part_model_notes(rename_notes, reader_notes);
    Ok(Added { names, notes })
}

/// Merge rename and reader notes for a PartModel import, capped at [`MAX_NOTES`].
///
/// # Rules
/// - Rename notes are listed before reader notes.
/// - When the list is cut, reader notes drop first so at least one rename note stays when present.
fn part_model_notes(mut rename_notes: Vec<String>, mut reader_notes: Vec<String>) -> Vec<String> {
    rename_notes.truncate(MAX_NOTES);
    let room = MAX_NOTES.saturating_sub(rename_notes.len());
    reader_notes.truncate(room);
    let mut notes = rename_notes;
    notes.extend(reader_notes);
    notes
}

/// Whether a footprint from a PartModel file should be written and under which name.
struct FootprintImportPlan {
    stored_name: String,
    write: bool,
    note: Option<String>,
}

/// Whether a symbol from a PartModel file should be written and under which name.
struct SymbolImportPlan {
    stored_name: String,
    write: bool,
    note: Option<String>,
}

fn footprint_same_content(stored: &FootprintDefinition, incoming: &FootprintDefinition) -> bool {
    let mut normalized = incoming.clone();
    normalized.name.clone_from(&stored.name);
    stored == &normalized
}

fn symbol_same_content(stored: &SymbolDefinition, incoming: &SymbolDefinition) -> bool {
    let mut normalized = incoming.clone();
    normalized.name.clone_from(&stored.name);
    normalized.value.clone_from(&stored.name);
    stored == &normalized
}

/// True when `candidate` is `base_2`, `base_3`, or another suffix from [`free_library_name`].
fn is_numbered_copy_of(base: &str, candidate: &str) -> bool {
    let Some(tail) = candidate.strip_prefix(base) else {
        return false;
    };
    let Some(num_str) = tail.strip_prefix('_') else {
        return false;
    };
    if num_str.is_empty() || !num_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Ok(n) = num_str.parse::<u32>() else {
        return false;
    };
    (2..=99).contains(&n)
}

fn plan_footprint_import(
    p: &Project,
    footprint: &FootprintDefinition,
) -> Result<FootprintImportPlan, Error> {
    match p
        .library
        .footprints
        .iter()
        .find(|f| f.name == footprint.name)
    {
        None => Ok(FootprintImportPlan {
            stored_name: footprint.name.clone(),
            write: true,
            note: None,
        }),
        Some(existing) if existing == footprint => Ok(FootprintImportPlan {
            stored_name: footprint.name.clone(),
            write: false,
            note: None,
        }),
        Some(_) => {
            if let Some(existing) = p.library.footprints.iter().find(|f| {
                footprint_same_content(f, footprint)
                    && is_numbered_copy_of(&footprint.name, &f.name)
            }) {
                return Ok(FootprintImportPlan {
                    stored_name: existing.name.clone(),
                    write: false,
                    note: None,
                });
            }
            let stored_name = free_library_name(&footprint.name, |n| {
                p.library.footprints.iter().any(|f| f.name == n)
            })?;
            Ok(FootprintImportPlan {
                stored_name: stored_name.clone(),
                write: true,
                note: Some(format!(
                    "{}: A different footprint already had this name; the import was stored as {}.",
                    footprint.name, stored_name
                )),
            })
        }
    }
}

fn plan_symbol_import(p: &Project, symbol: &SymbolDefinition) -> Result<SymbolImportPlan, Error> {
    match p.library.symbols.iter().find(|s| s.name == symbol.name) {
        None => Ok(SymbolImportPlan {
            stored_name: symbol.name.clone(),
            write: true,
            note: None,
        }),
        Some(existing) if existing == symbol => Ok(SymbolImportPlan {
            stored_name: symbol.name.clone(),
            write: false,
            note: None,
        }),
        Some(_) => {
            if let Some(existing) = p.library.symbols.iter().find(|s| {
                symbol_same_content(s, symbol) && is_numbered_copy_of(&symbol.name, &s.name)
            }) {
                return Ok(SymbolImportPlan {
                    stored_name: existing.name.clone(),
                    write: false,
                    note: None,
                });
            }
            let stored_name = free_library_name(&symbol.name, |n| {
                p.library.symbols.iter().any(|s| s.name == n)
            })?;
            Ok(SymbolImportPlan {
                stored_name: stored_name.clone(),
                write: true,
                note: Some(format!(
                    "{}: A different symbol already had this name; the import was stored as {}.",
                    symbol.name, stored_name
                )),
            })
        }
    }
}

/// First `name_2`, `name_3`, ... that is not taken.
fn free_library_name(name: &str, taken: impl Fn(&str) -> bool) -> Result<String, Error> {
    for n in 2..=99 {
        let candidate = format!("{name}_{n}");
        if !taken(&candidate) {
            return Ok(candidate);
        }
    }
    Err(Error::Invalid(format!(
        "no free name found for {name} in the project library"
    )))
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
    fn rename_notes_come_before_reader_notes_in_import_result() -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let mut decoy = file
            .footprints
            .first()
            .ok_or("fixture part model has no footprint")?
            .clone();
        decoy
            .pads
            .get_mut(0)
            .ok_or("fixture footprint has no pads")?
            .position
            .x = 999.0;
        let mut s = Session::default();
        s.project.library.footprints.push(decoy);
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        let notes = out["result"]["notes"]
            .as_array()
            .ok_or("import result should list notes as an array")?;
        let first = notes
            .first()
            .and_then(Value::as_str)
            .ok_or("import with a rename should return at least one note")?;
        assert!(
            first.contains("stored as DR5_2"),
            "expected the first note to be the rename, got {first}"
        );
        let joined = notes
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            joined.contains("power pins"),
            "expected reader notes after the rename note, got {joined}"
        );
        Ok(())
    }

    #[test]
    fn rename_note_kept_when_notes_cut_to_limit() {
        let rename = vec!["DR5: stored as DR5_2.".to_owned()];
        let reader = (0..MAX_NOTES)
            .map(|n| format!("reader note {n}"))
            .collect::<Vec<_>>();
        let notes = part_model_notes(rename, reader);
        assert_eq!(notes.len(), MAX_NOTES);
        assert!(
            notes[0].contains("DR5_2"),
            "rename note should stay when reader notes are cut: {:?}",
            notes
        );
    }

    #[test]
    fn importing_matching_name_different_footprint_does_not_silently_overwrite()
    -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let mut decoy = file
            .footprints
            .first()
            .ok_or("fixture part model has no footprint")?
            .clone();
        decoy
            .pads
            .get_mut(0)
            .ok_or("fixture footprint has no pads")?
            .position
            .x = 999.0;
        let mut s = Session::default();
        s.project.library.footprints.push(decoy.clone());
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        let kept = s
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == "DR5")
            .ok_or("original DR5 footprint is missing")?;
        assert_eq!(kept.pads[0].position.x, 999.0);
        let notes = out["result"]["notes"].to_string();
        assert!(
            notes.contains("stored as DR5_2"),
            "expected a rename note, got {notes}"
        );
        Ok(())
    }

    #[test]
    fn numbered_copy_of_clashing_name_with_same_content_is_reused_for_symbol() -> Result<(), String>
    {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let incoming = file
            .symbols
            .first()
            .ok_or("fixture part model has no symbol")?
            .clone();
        let mut decoy = incoming.clone();
        decoy
            .pins
            .get_mut(0)
            .ok_or("fixture symbol has no pins")?
            .position
            .x = 999.0;
        let mut numbered = incoming.clone();
        numbered.name = "TEST100_2".to_owned();
        numbered.value = "TEST100_2".to_owned();
        let mut s = Session::default();
        s.project.library.symbols.push(decoy);
        s.project.library.symbols.push(numbered);
        let before = s.project.library.symbols.len();
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(s.project.library.symbols.len(), before);
        let names = out["result"]["names"].as_array().ok_or("names missing")?;
        assert!(
            names.iter().all(|n| n != "TEST100" && n != "TEST100_2"),
            "import must not add another symbol row, got {names:?}"
        );
        let linked = s
            .project
            .library
            .symbols
            .iter()
            .find(|sym| sym.name == "TEST100_2")
            .ok_or("numbered copy is missing")?;
        assert_eq!(linked.footprint.trim(), "DR5");
        Ok(())
    }

    #[test]
    fn unrelated_symbol_with_same_content_still_creates_name_2_and_returns_rename_note()
    -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let incoming = file
            .symbols
            .first()
            .ok_or("fixture part model has no symbol")?
            .clone();
        let mut decoy = incoming.clone();
        decoy
            .pins
            .get_mut(0)
            .ok_or("fixture symbol has no pins")?
            .position
            .x = 999.0;
        let mut unrelated = incoming.clone();
        unrelated.name = "ALT_SYM".to_owned();
        unrelated.value = "ALT_SYM".to_owned();
        let mut s = Session::default();
        s.project.library.symbols.push(decoy);
        s.project.library.symbols.push(unrelated.clone());
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert!(
            s.project
                .library
                .symbols
                .iter()
                .any(|sym| sym.name == "TEST100_2"),
            "expected TEST100_2 to be added"
        );
        let kept = s
            .project
            .library
            .symbols
            .iter()
            .find(|sym| sym.name == "ALT_SYM")
            .ok_or("unrelated symbol is missing")?;
        assert_eq!(kept, &unrelated);
        let notes = out["result"]["notes"].to_string();
        assert!(
            notes.contains("stored as TEST100_2"),
            "expected a rename note, got {notes}"
        );
        Ok(())
    }

    #[test]
    fn second_import_after_rename_adds_no_new_symbol() -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let mut decoy = file
            .symbols
            .first()
            .ok_or("fixture part model has no symbol")?
            .clone();
        decoy
            .pins
            .get_mut(0)
            .ok_or("fixture symbol has no pins")?
            .position
            .x = 999.0;
        let mut s = Session::default();
        s.project.library.symbols.push(decoy);
        s.execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        let symbols = s.project.library.symbols.len();
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(s.project.library.symbols.len(), symbols);
        assert_eq!(out["result"]["names"], json!([]));
        Ok(())
    }

    #[test]
    fn numbered_copy_of_clashing_name_with_same_content_is_reused_for_footprint()
    -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let incoming = file
            .footprints
            .first()
            .ok_or("fixture part model has no footprint")?
            .clone();
        let mut decoy = incoming.clone();
        decoy
            .pads
            .get_mut(0)
            .ok_or("fixture footprint has no pads")?
            .position
            .x = 999.0;
        let mut numbered = incoming.clone();
        numbered.name = "DR5_2".to_owned();
        let mut s = Session::default();
        s.project.library.footprints.push(decoy);
        s.project.library.footprints.push(numbered);
        let before = s.project.library.footprints.len();
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(s.project.library.footprints.len(), before);
        assert!(
            out["result"]["names"]
                .as_array()
                .is_some_and(|names| names.iter().any(|n| n == "TEST100"))
        );
        Ok(())
    }

    #[test]
    fn unrelated_footprint_with_same_content_still_creates_name_2_and_returns_rename_note()
    -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let incoming = file
            .footprints
            .first()
            .ok_or("fixture part model has no footprint")?
            .clone();
        let mut decoy = incoming.clone();
        decoy
            .pads
            .get_mut(0)
            .ok_or("fixture footprint has no pads")?
            .position
            .x = 999.0;
        let mut unrelated = incoming.clone();
        unrelated.name = "ALT_FOOT".to_owned();
        let mut s = Session::default();
        s.project.library.footprints.push(decoy);
        s.project.library.footprints.push(unrelated.clone());
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert!(
            s.project
                .library
                .footprints
                .iter()
                .any(|f| f.name == "DR5_2"),
            "expected DR5_2 to be added"
        );
        let kept = s
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == "ALT_FOOT")
            .ok_or("unrelated footprint is missing")?;
        assert_eq!(kept, &unrelated);
        let notes = out["result"]["notes"].to_string();
        assert!(
            notes.contains("stored as DR5_2"),
            "expected a rename note, got {notes}"
        );
        Ok(())
    }

    #[test]
    fn second_import_after_rename_adds_no_new_footprint() -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let mut decoy = file
            .footprints
            .first()
            .ok_or("fixture part model has no footprint")?
            .clone();
        decoy
            .pads
            .get_mut(0)
            .ok_or("fixture footprint has no pads")?
            .position
            .x = 999.0;
        let mut s = Session::default();
        s.project.library.footprints.push(decoy);
        s.execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        let footprints = s.project.library.footprints.len();
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(s.project.library.footprints.len(), footprints);
        assert_eq!(out["result"]["names"], json!([]));
        Ok(())
    }

    #[test]
    fn symbols_from_same_part_model_file_link_to_imported_footprint() -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let incoming = file
            .footprints
            .first()
            .ok_or("fixture part model has no footprint")?
            .clone();
        let mut decoy = incoming.clone();
        decoy
            .pads
            .get_mut(0)
            .ok_or("fixture footprint has no pads")?
            .position
            .x = 999.0;
        let mut s = Session::default();
        s.project.library.footprints.push(decoy);
        s.execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        let symbol = s
            .project
            .library
            .symbols
            .iter()
            .find(|sym| sym.name == "TEST100")
            .ok_or("imported symbol is missing")?;
        assert_ne!(
            symbol.footprint, "DR5",
            "the symbol must not point at the pre-existing footprint name"
        );
        let linked = s
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == symbol.footprint)
            .ok_or("linked footprint is missing")?;
        let mut expected = incoming;
        expected.name.clone_from(&symbol.footprint);
        assert_eq!(linked, &expected);
        Ok(())
    }

    #[test]
    fn importing_identical_part_model_again_does_not_create_second_copy() -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let mut s = Session::default();
        s.execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        let footprints = s.project.library.footprints.len();
        let symbols = s.project.library.symbols.len();
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(s.project.library.footprints.len(), footprints);
        assert_eq!(s.project.library.symbols.len(), symbols);
        assert_eq!(out["result"]["names"], json!([]));
        Ok(())
    }

    #[test]
    fn importing_identical_part_model_after_footprint_rename_does_not_add_rows()
    -> Result<(), String> {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let mut decoy = file
            .footprints
            .first()
            .ok_or("fixture part model has no footprint")?
            .clone();
        decoy
            .pads
            .get_mut(0)
            .ok_or("fixture footprint has no pads")?
            .position
            .x = 999.0;
        let mut s = Session::default();
        s.project.library.footprints.push(decoy);
        s.execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        let footprints = s.project.library.footprints.len();
        let symbols = s.project.library.symbols.len();
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(s.project.library.footprints.len(), footprints);
        assert_eq!(s.project.library.symbols.len(), symbols);
        assert_eq!(out["result"]["names"], json!([]));
        Ok(())
    }

    #[test]
    fn importing_identical_part_model_after_symbol_rename_does_not_add_rows() -> Result<(), String>
    {
        const FULL: &str = include_str!("../../library/tests/fixtures/part_model/current.xml");
        let file = read_part_model(FULL).map_err(|e| e.to_string())?;
        let mut decoy = file
            .symbols
            .first()
            .ok_or("fixture part model has no symbol")?
            .clone();
        decoy
            .pins
            .get_mut(0)
            .ok_or("fixture symbol has no pins")?
            .position
            .x = 999.0;
        let mut s = Session::default();
        s.project.library.symbols.push(decoy);
        s.execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        let footprints = s.project.library.footprints.len();
        let symbols = s.project.library.symbols.len();
        let out = s
            .execute("library.import_part_model", json!({"text": FULL}), None)
            .map_err(|e| e.to_string())?;
        assert_eq!(s.project.library.footprints.len(), footprints);
        assert_eq!(s.project.library.symbols.len(), symbols);
        assert_eq!(out["result"]["names"], json!([]));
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
        let dr5 = s
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == "DR5")
            .ok_or("no DR5 footprint")?;
        assert!(dr5.box_body.is_some(), "{:?}", dr5.unsupported);
        let no_height = FULL.replacen("<PartHeight><Maximum>1450</Maximum></PartHeight>", "", 1);
        s.undo().map_err(|e| e.to_string())?;
        let out = s
            .execute(
                "library.import_part_model",
                json!({"text": no_height}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let notes = out["result"]["notes"].to_string();
        assert!(notes.contains("3D body was left out"), "{notes}");
        assert!(notes.contains("DR5"), "{notes}");
        let dr5 = s
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == "DR5")
            .ok_or("no DR5 footprint")?;
        assert!(dr5.box_body.is_none());
        assert!(
            dr5.unsupported
                .iter()
                .all(|n| !n.contains("3D body was left out")),
            "{:?}",
            dr5.unsupported
        );
        s.execute(
            "component.place_custom",
            json!({"name":"TEST100","position":{"x":10,"y":10},"reference":"U1"}),
            None,
        )
        .map_err(|e| e.to_string())?;
        let id = s.project.components[0].id;
        s.execute("board.sync", json!({}), None)
            .map_err(|e| e.to_string())?;
        s.execute(
            "footprint.assign_custom",
            json!({"id": id, "name": "DR5"}),
            None,
        )
        .map_err(|e| e.to_string())?;
        for _ in 0..4 {
            s.undo().map_err(|e| e.to_string())?;
        }
        assert!(s.project.library.symbols.is_empty());
        assert!(s.project.library.footprints.is_empty());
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
