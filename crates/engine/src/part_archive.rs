//! `library.import_part_archive`: take the archive a person downloaded from a
//! part service and add its symbol, footprint and 3D model in one step.
//!
//! # Rules
//! - One command, so one undo takes the whole download back.
//! - The engine fetches nothing: it reads a file path or the bytes it was given.
//! - Names already in the project library are replaced, as for a single library file.
//! - A model that does not read is reported and leaves the symbol and footprint in.
//! - The notice records the service and that the person downloaded the file.
//!
//! # Dependencies
//! - crates/library/src/part_archive.rs
//! - crates/library/src/part_services.rs
//! - crates/engine/src/authoring.rs
use super::authoring::{self, ModelParams};
use super::*;
use base64::Engine as _;
use pcbcraft_library::part_archive::read_part_archive;
use pcbcraft_library::part_services::{PART_SERVICES, part_service};
use pcbcraft_library::zip_read::MAX_ARCHIVE_BYTES;

pub(super) fn commands() -> Vec<CommandSpec> {
    let services: Vec<&str> = PART_SERVICES.iter().map(|s| s.id).collect();
    vec![CommandSpec {
        id: "library.import_part_archive",
        description: "Add the symbol, footprint and 3D model from a part archive (ZIP) downloaded from a part service, given as a path on disk or as base64 data, as one undoable step with a source notice; nothing is fetched",
        input_schema: schema(
            json!({
                "path":{"type":"string","minLength":1,"maxLength":1024},
                "data":{"type":"string","minLength":1,"description":"the archive as base64; give this or path"},
                "service":{"type":"string","enum":services,"description":"where the archive was downloaded"},
                "part_number":{"type":"string","minLength":1,"maxLength":128},
                "notice":{"type":"string","minLength":1,"maxLength":1024,"description":"licence note to keep instead of the default one"}
            }),
            &[] as &[&str],
        ),
    }]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchiveParams {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    data: Option<String>,
    #[serde(default)]
    service: Option<String>,
    #[serde(default)]
    part_number: Option<String>,
    #[serde(default)]
    notice: Option<String>,
}

pub(super) fn run(p: &mut Project, command: &str, params: &Value) -> Option<Result<Value, Error>> {
    (command == "library.import_part_archive").then(|| import(p, params))
}

fn invalid(why: &str) -> Error {
    Error::Invalid(why.into())
}

fn bytes_of(a: &ArchiveParams) -> Result<Vec<u8>, Error> {
    match (&a.path, &a.data) {
        (Some(path), None) => {
            let file = std::fs::File::open(path)
                .map_err(|_| invalid("no downloaded file was found at that path"))?;
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(
                &mut std::io::Read::take(file, MAX_ARCHIVE_BYTES as u64 + 1),
                &mut bytes,
            )
            .map_err(|_| invalid("the downloaded file could not be read"))?;
            Ok(bytes)
        }
        (None, Some(data)) if data.len() <= MAX_ARCHIVE_BYTES / 3 * 4 + 4 => {
            base64::engine::general_purpose::STANDARD
                .decode(data)
                .map_err(|_| invalid("the data is not valid base64"))
        }
        (None, Some(_)) => Err(invalid("the archive is over the size limit")),
        _ => Err(invalid("give exactly one of path and data")),
    }
}

fn default_notice(a: &ArchiveParams, what: &str) -> Result<String, Error> {
    let from = match &a.service {
        Some(id) => {
            part_service(id)
                .ok_or_else(|| invalid("that part service is not known"))?
                .name
        }
        None => "a part service",
    };
    let part = a.part_number.as_deref().unwrap_or(what).trim();
    let part: String = part.chars().filter(|c| !c.is_control()).take(128).collect();
    Ok(format!(
        "{part}: downloaded by hand from {from}. Check the service's terms before sharing its files."
    ))
}

fn notice(a: &ArchiveParams, what: &str) -> Result<String, Error> {
    if let Some(raw) = a.notice.as_deref() {
        let typed = raw.trim();
        if typed.is_empty() || typed.len() > 1024 {
            return Err(invalid("notice must be 1 to 1024 bytes"));
        }
        if a.service.is_some() {
            let base = default_notice(a, what)?;
            let combined = format!("{base} {typed}");
            if combined.len() > 1024 {
                return Err(invalid("notice must be 1 to 1024 bytes"));
            }
            Ok(combined)
        } else {
            Ok(typed.to_owned())
        }
    } else {
        default_notice(a, what)
    }
}

/// The STEP file as the compact model a footprint carries.
fn embedded_model(name: &str, bytes: &[u8]) -> Result<String, String> {
    let loaded = pcbcraft_io::ImportCache::in_memory()
        .load_or_convert(name, bytes)
        .map_err(|e| e.0)?;
    pcbcraft_io::encode_compact_base64(
        &loaded,
        pcbcraft_io::LOADER_VERSION,
        pcbcraft_io::STEP_TOLERANCE_MM,
        &pcbcraft_io::source_digest(bytes),
    )
    .map_err(|e| e.0)
}

fn import(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: ArchiveParams = parse(params)?;
    let mut found = read_part_archive(&bytes_of(&a)?).map_err(Error::Invalid)?;
    let first = found
        .symbols
        .first()
        .map(|s| s.name.clone())
        .or_else(|| found.footprints.first().map(|f| f.name.clone()))
        .unwrap_or_default();
    let notice = notice(&a, &first)?;
    let mut with_model = false;
    if let Some((name, bytes)) = found.model.take()
        && !found.footprints.is_empty()
    {
        match embedded_model(&name, &bytes) {
            Ok(embedded) => {
                for footprint in &mut found.footprints {
                    // The footprint's own placement of the body is kept.
                    let mut model = match footprint.model.take() {
                        Some(model) => model,
                        None => authoring::build_model(&ModelParams {
                            name: footprint.name.clone(),
                            path: name.clone(),
                            offset: None,
                            scale: None,
                            rotate: None,
                            body_id: Default::default(),
                            cad_part: Default::default(),
                        })?,
                    };
                    model.path.clone_from(&name);
                    model.embedded.clone_from(&embedded);
                    footprint.model = Some(model);
                    footprint
                        .validate()
                        .map_err(|e| Error::Invalid(e.to_string()))?;
                }
                with_model = true;
            }
            Err(why) => found.problems.push(format!("{name}: {why}")),
        }
    }
    let symbols: Vec<String> = found.symbols.iter().map(|s| s.name.clone()).collect();
    let footprints: Vec<String> = found.footprints.iter().map(|f| f.name.clone()).collect();
    for symbol in found.symbols {
        authoring::import_symbol(p, symbol);
    }
    for footprint in found.footprints {
        authoring::import_footprint(p, footprint);
    }
    if !p.library.notices.contains(&notice) {
        p.library.notices.push(notice);
    }
    p.library.validate()?;
    Ok(json!({
        "symbols": symbols,
        "footprints": footprints,
        "model": with_model,
        "problems": found.problems,
    }))
}
