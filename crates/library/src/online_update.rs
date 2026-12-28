//! Compares stored online-import revisions with the source's current file ids.
//!
//! # Rules
//! - A notice with an empty stored blob id is treated as having no update.
//! - Only the open-library source id is checked here; other sources are skipped.
//!
//! # Dependencies
//! - crates/library/src/cad.rs
//! - crates/library/src/open_library.rs (`OpenLibrarySource`, `SOURCE_ID`)
use crate::cad::{CadKind, CadRef, CadSource, ParsedProvenanceNotice};
use crate::open_library::SOURCE_ID;
use crate::sources::SourceError;

fn invalid(text: &str) -> SourceError {
    SourceError::Invalid(text.to_owned())
}

struct Layout {
    suffix: &'static str,
    extensions: &'static [&'static str],
}

fn layout(kind: CadKind) -> Layout {
    match kind {
        CadKind::Symbol => Layout {
            suffix: ".kicad_symdir",
            extensions: &[".kicad_sym"],
        },
        CadKind::Footprint => Layout {
            suffix: ".pretty",
            extensions: &[".kicad_mod"],
        },
        CadKind::Model => Layout {
            suffix: ".3dshapes",
            extensions: &[".step", ".stp"],
        },
    }
}

/// The open-library sku (`Library/Name`) for one upstream path, when it is known.
pub fn open_sku_from_upstream(kind: CadKind, upstream_path: &str) -> Option<String> {
    let l = layout(kind);
    let (folder, file) = upstream_path.rsplit_once('/')?;
    let library = folder.strip_suffix(l.suffix)?;
    let name = l.extensions.iter().find_map(|ext| file.strip_suffix(ext))?;
    if kind == CadKind::Footprint {
        return Some(format!(
            "{}{}/{}",
            crate::open_library::FOOTPRINT_SKU_PREFIX,
            library,
            name
        ));
    }
    Some(format!("{library}/{name}"))
}

/// Builds the reference the open library uses for one parsed notice.
pub fn cad_ref_from_upstream(parsed: &ParsedProvenanceNotice) -> Result<CadRef, SourceError> {
    let l = layout(parsed.kind);
    let (folder, file) = parsed
        .upstream_path
        .rsplit_once('/')
        .ok_or_else(|| invalid("the upstream path must name a folder and a file"))?;
    let library = folder
        .strip_suffix(l.suffix)
        .ok_or_else(|| invalid("the upstream folder does not match the file kind"))?;
    let name = l
        .extensions
        .iter()
        .find_map(|ext| file.strip_suffix(ext))
        .ok_or_else(|| invalid("the upstream file name does not match the file kind"))?;
    CadRef::new(parsed.kind, library, name)
}

/// True when a stored blob id and a live one both exist and differ.
pub fn blob_revision_changed(stored: &str, current: &str) -> bool {
    !stored.is_empty() && !current.is_empty() && stored != current
}

/// Reads the current file revision for one notice from `source`.
///
/// # Rules
/// - Notices from other sources return an empty current id without error.
///
/// # Do not
/// - Write to a project; callers compare ids and run import themselves.
pub fn current_blob_id(
    source: &dyn CadSource,
    parsed: &ParsedProvenanceNotice,
) -> Result<String, SourceError> {
    if parsed.source_id != SOURCE_ID && !parsed.source_id.is_empty() {
        return Ok(String::new());
    }
    if parsed.source_id.is_empty() && !parsed.source_name.eq_ignore_ascii_case("open library") {
        return Ok(String::new());
    }
    let cad_ref = cad_ref_from_upstream(parsed)?;
    let entries = source.list_entries(parsed.kind, &cad_ref.library)?;
    Ok(entries
        .iter()
        .find(|r| r.name == cad_ref.name)
        .map(|r| r.revision.clone())
        .unwrap_or_default())
}
