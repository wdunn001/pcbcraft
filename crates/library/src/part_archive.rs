//! The archive a part service hands out for one part: symbol files, footprint
//! files and a STEP model, in whatever folders the service uses.
//!
//! # Rules
//! - Files are chosen by their ending, so every service's folder layout reads.
//! - Older symbol and footprint forms beside the current ones are ignored.
//! - A file that does not read or validate is reported by name; the rest still import.
//! - A symbol is linked to the footprint it names, or to the only footprint there is.
//!
//! # Dependencies
//! - crates/library/src/zip_read.rs
//! - crates/library/src/reader.rs
use crate::zip_read::read_zip;
use crate::{FootprintDefinition, SymbolDefinition, read_footprint, read_symbols};

/// Most symbols or footprints taken from one archive.
const MAX_DEFINITIONS: usize = 64;

/// What an archive held.
#[derive(Debug, Default)]
pub struct PartArchive {
    /// Validated symbols, linked to their footprint.
    pub symbols: Vec<SymbolDefinition>,
    /// Validated footprints.
    pub footprints: Vec<FootprintDefinition>,
    /// The first STEP file in name order: file name without folders, and bytes.
    pub model: Option<(String, Vec<u8>)>,
    /// One line per file that could not be used.
    pub problems: Vec<String>,
}

#[derive(Clone, Copy)]
enum Kind {
    Symbol,
    Footprint,
    Model,
}

/// What a file in an archive is, from its ending.
fn kind(name: &str) -> Option<Kind> {
    let lower = name.to_ascii_lowercase();
    // Archives made on some computers carry hidden resource copies of each file.
    if lower.starts_with("__macosx/") {
        None
    } else if lower.ends_with(".kicad_sym") {
        Some(Kind::Symbol)
    } else if lower.ends_with(".kicad_mod") {
        Some(Kind::Footprint)
    } else if lower.ends_with(".step") || lower.ends_with(".stp") {
        Some(Kind::Model)
    } else {
        None
    }
}

/// The part of `name` after its last folder.
fn file_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// Read every usable definition in a part archive.
///
/// # Rules
/// - Fails when the archive holds neither a symbol nor a footprint that reads.
pub fn read_part_archive(bytes: &[u8]) -> Result<PartArchive, String> {
    let mut entries = read_zip(bytes, |name| kind(name).is_some())?;
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    let mut out = PartArchive::default();
    for entry in entries {
        let short = file_name(&entry.name).to_owned();
        match kind(&entry.name) {
            Some(Kind::Model) => {
                if out.model.is_none() {
                    out.model = Some((short, entry.data));
                }
            }
            Some(Kind::Symbol) => match symbols_of(&entry.data) {
                Ok(found) => out.symbols.extend(found),
                Err(why) => out.problems.push(format!("{short}: {why}")),
            },
            Some(Kind::Footprint) => match footprint_of(&entry.data) {
                Ok(found) => out.footprints.push(found),
                Err(why) => out.problems.push(format!("{short}: {why}")),
            },
            None => {}
        }
    }
    if out.symbols.len() > MAX_DEFINITIONS || out.footprints.len() > MAX_DEFINITIONS {
        return Err("the archive holds more parts than one download should".into());
    }
    if out.symbols.is_empty() && out.footprints.is_empty() {
        return Err(match out.problems.first() {
            Some(why) => format!("nothing in the archive could be read ({why})"),
            None => "the archive holds no symbol or footprint file this app reads".into(),
        });
    }
    link(&mut out);
    Ok(out)
}

fn symbols_of(data: &[u8]) -> Result<Vec<SymbolDefinition>, String> {
    let text = std::str::from_utf8(data).map_err(|_| "the file is not text".to_string())?;
    let found = read_symbols(text).map_err(|e| e.to_string())?;
    for symbol in &found {
        symbol.validate().map_err(|e| e.to_string())?;
    }
    Ok(found)
}

fn footprint_of(data: &[u8]) -> Result<FootprintDefinition, String> {
    let text = std::str::from_utf8(data).map_err(|_| "the file is not text".to_string())?;
    let found = read_footprint(text).map_err(|e| e.to_string())?;
    found.validate().map_err(|e| e.to_string())?;
    Ok(found)
}

/// Point each symbol at a footprint from the same archive.
fn link(out: &mut PartArchive) {
    let only = match out.footprints.as_slice() {
        [one] => Some(one.name.clone()),
        _ => None,
    };
    for symbol in &mut out.symbols {
        let named = symbol.footprint.rsplit(':').next().unwrap_or("");
        if out.footprints.iter().any(|f| f.name == named) {
            symbol.footprint = named.to_owned();
        } else if let Some(name) = &only {
            symbol.footprint.clone_from(name);
        }
    }
}
