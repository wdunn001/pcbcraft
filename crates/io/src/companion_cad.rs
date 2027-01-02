//! Companion CAD project files as a 3D model source and sink until the shared
//! container format lands everywhere. Geometry rides on STEP sidecars; the
//! `.solidcraft` stub carries stable body ids and the pad-plane frame in
//! [`COMPANION_METADATA_KEY`].
//!
//! # Rules
//! - Units are millimetres, Z up, the same frame as [`crate::board_mesh`].
//! - A model load resolves a STEP byte stream, then uses [`crate::step_read`].
//! - Cache keys use stub integrity, STEP sidecar content, and CAD-owned document fields.
//!
//! # Dependencies
//! - crates/io/src/step_read.rs
//! - crates/io/src/model_load.rs
//!
//! # Do not
//! - Do not link the CAD app's crates; exchange is documented data only.

use pcbcraft_doc::Project;
use pcbcraft_library::{FootprintDefinition, Model3D};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Metadata key shared with the interop note.
pub const COMPANION_METADATA_KEY: &str = "org.pcbcraft";
/// Schema stamp under [`COMPANION_METADATA_KEY`].
pub const COMPANION_SCHEMA: &str = "pcbcraft-interop/1";
/// Oldest companion project format number used in stubs.
#[cfg(test)]
pub const COMPANION_FORMAT: u32 = 22;
/// File format stamp written into companion project stubs.
pub const COMPANION_FORMAT_STAMP: &str = "solidcraft/22";

/// True when `path` names a companion CAD project file.
pub fn is_companion_project_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("solidcraft"))
}

/// True when `bytes` are the JSON interop stub, not a native SolidCraft design.
///
/// Native board exports share [`COMPANION_SCHEMA`] but use `kind: footprint_body` only on stubs.
///
/// A stub holds no geometry of its own beyond the import PCBCraft wrote, so its STEP sidecar is
/// the source. Once the CAD app saves other display geometry into the project file, treat it as a
/// native design instead. Root components or parameters alone do not count.
pub fn is_companion_interop_stub(bytes: &[u8]) -> bool {
    if !companion_footprint_body_marker(bytes) {
        return false;
    }
    is_untouched_export_import(bytes) || !companion_project_has_saved_geometry(bytes)
}

/// True when the only geometry is the STEP import exactly as PCBCraft exported it.
///
/// The CAD app needs that import to open the file and show the body.
fn is_untouched_export_import(bytes: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    let Some([feature]) = value
        .get("features")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    else {
        return false;
    };
    let only_written_keys = feature.as_object().is_some_and(|f| {
        f.keys()
            .all(|k| ["id", "name", "type", "file", "step"].contains(&k.as_str()))
    });
    if !only_written_keys || feature.get("type").and_then(Value::as_str) != Some("import") {
        return false;
    }
    let exported = value
        .get("metadata")
        .and_then(|m| m.get(COMPANION_METADATA_KEY))
        .and_then(|m| m.get("export_step_sha256"))
        .and_then(Value::as_str);
    feature
        .get("step")
        .and_then(Value::as_str)
        .is_some_and(|step| exported == Some(content_sha256_hex(step.as_bytes()).as_str()))
}

fn companion_footprint_body_marker(bytes: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return bytes.starts_with(b"PK\x03\x04")
            && crate::solidcraft_format::read_solidcraft(bytes)
                .ok()
                .is_some_and(|design| {
                    design
                        .metadata
                        .get(COMPANION_METADATA_KEY)
                        .and_then(Value::as_object)
                        .and_then(|meta| meta.get("kind"))
                        .and_then(Value::as_str)
                        == Some("footprint_body")
                });
    };
    value
        .get("metadata")
        .and_then(|m| m.get(COMPANION_METADATA_KEY))
        .and_then(Value::as_object)
        .and_then(|meta| meta.get("kind"))
        .and_then(Value::as_str)
        .is_some_and(|k| k == "footprint_body")
}

/// True when the companion project file already holds mesh or STEP geometry for display.
fn companion_project_has_saved_geometry(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"PK\x03\x04") {
        return crate::solidcraft_model::load_solidcraft_model(bytes, None)
            .ok()
            .is_some_and(|loaded| !loaded.indices.is_empty());
    }
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    let Some(features) = value.get("features").and_then(Value::as_array) else {
        return false;
    };
    features.iter().any(companion_feature_has_display_geometry)
}

/// True when the stub still relies on a STEP sidecar but the CAD app saved parametric features only.
fn companion_stub_has_parametric_features_only(bytes: &[u8]) -> Result<bool, String> {
    if !is_companion_interop_stub(bytes) {
        return Ok(false);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        let design = crate::solidcraft_format::read_solidcraft(bytes).map_err(|_| {
            "This companion project has CAD features but no display geometry yet. \
             Save display geometry from the CAD app, then reimport."
                .to_string()
        })?;
        return Ok(!design.features.is_empty()
            && !design
                .features
                .iter()
                .any(companion_feature_has_display_geometry));
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| "The companion project file is not valid JSON.".to_string())?;
    let Some(features) = value.get("features").and_then(Value::as_array) else {
        return Ok(false);
    };
    Ok(!features.is_empty() && !features.iter().any(companion_feature_has_display_geometry))
}

fn companion_feature_has_display_geometry(feature: &Value) -> bool {
    let kind = feature.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "mesh_import" => feature
            .get("meshes")
            .and_then(Value::as_array)
            .is_some_and(|meshes| {
                meshes.iter().any(|mesh| {
                    mesh.get("positions")
                        .and_then(Value::as_array)
                        .is_some_and(|p| !p.is_empty())
                        && mesh
                            .get("triangles")
                            .and_then(Value::as_array)
                            .is_some_and(|t| !t.is_empty())
                })
            }),
        "import" => feature
            .get("step")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty()),
        _ => false,
    }
}

/// Hex SHA-256 of `bytes`.
pub fn content_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push(nibble(byte >> 4));
        hex.push(nibble(byte & 0x0f));
    }
    hex
}

const INTEGRITY_META_KEYS: &[&str] = &[
    "schema",
    "kind",
    "frame",
    "body_id",
    "step_sidecar",
    "cad_part",
    "step_sha256",
    "export_step_sha256",
];

const STUB_ALLOWED_TOP_LEVEL: &[&str] = &[
    "format",
    "name",
    "units",
    "metadata",
    "next_id",
    "features",
    "components",
    "params",
];

/// True when an interop stub carries document fields PCBCraft did not write.
fn companion_stub_has_foreign_fields(bytes: &[u8]) -> Result<bool, String> {
    if !is_companion_interop_stub(bytes) {
        return Ok(false);
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| "The companion project file is not valid JSON.".to_string())?;
    let Some(root) = value.as_object() else {
        return Ok(true);
    };
    for key in root.keys() {
        if !STUB_ALLOWED_TOP_LEVEL.contains(&key.as_str()) {
            return Ok(true);
        }
    }
    let exported_import = is_untouched_export_import(bytes);
    for key in ["features", "components", "params"] {
        if let Some(items) = root.get(key).and_then(Value::as_array)
            && !items.is_empty()
            && !(key == "features" && exported_import)
        {
            return Ok(true);
        }
    }
    let Some(meta_root) = root.get("metadata").and_then(Value::as_object) else {
        return Ok(false);
    };
    for key in meta_root.keys() {
        if key != COMPANION_METADATA_KEY {
            return Ok(true);
        }
    }
    let Some(pcbcraft) = meta_root
        .get(COMPANION_METADATA_KEY)
        .and_then(Value::as_object)
    else {
        return Ok(false);
    };
    for key in pcbcraft.keys() {
        let allowed = INTEGRITY_META_KEYS.contains(&key.as_str()) || key == "content_sha256";
        if !allowed {
            return Ok(true);
        }
    }
    Ok(false)
}

/// True when the stub matches the pre-UI exporter on `main`: numeric `format`, no `name`.
fn is_legacy_main_exporter_stub(root: &Map<String, Value>) -> bool {
    root.get("name").is_none() && root.get("format").is_some_and(|format| format.is_number())
}

/// JSON document whose hash becomes `content_sha256` on companion stubs.
///
/// Only PCBCraft-owned top-level fields and [`COMPANION_METADATA_KEY`] entries are included so a
/// harmless CAD save that adds `next_id` or other design fields does not break loading.
fn companion_integrity_document(value: &Value) -> Result<Value, String> {
    let root = value
        .as_object()
        .ok_or_else(|| "The companion project file is not valid JSON.".to_string())?;
    if is_legacy_main_exporter_stub(root) {
        let format = root
            .get("format")
            .cloned()
            .ok_or_else(|| "The companion project stub is missing its format.".to_string())?;
        let units = root
            .get("units")
            .cloned()
            .unwrap_or_else(|| Value::String("mm".into()));
        let mut metadata = root.get("metadata").cloned().unwrap_or_else(|| json!({}));
        if let Some(pcbcraft) = metadata
            .get_mut(COMPANION_METADATA_KEY)
            .and_then(Value::as_object_mut)
        {
            pcbcraft.remove("content_sha256");
        }
        return Ok(json!({
            "format": format,
            "units": units,
            "metadata": metadata,
        }));
    }
    let units = root
        .get("units")
        .cloned()
        .unwrap_or_else(|| Value::String("mm".into()));
    let mut meta = Map::new();
    if let Some(existing) = root
        .get("metadata")
        .and_then(|m| m.get(COMPANION_METADATA_KEY))
        .and_then(Value::as_object)
    {
        for key in INTEGRITY_META_KEYS {
            if let Some(v) = existing.get(*key) {
                meta.insert((*key).into(), v.clone());
            }
        }
    }
    Ok(json!({
        "units": units,
        "metadata": { COMPANION_METADATA_KEY: meta },
    }))
}

/// Digest of a companion project file for `content_sha256`, ignoring that field.
///
/// The hash covers the PCBCraft-owned stub fields in [`companion_integrity_document`], not every
/// JSON key the CAD app may add on save.
pub fn companion_integrity_hash(project_bytes: &[u8]) -> Result<String, String> {
    let value = companion_stub_root_value(project_bytes)?;
    let bytes = serde_json::to_vec(&companion_integrity_document(&value)?)
        .map_err(|_| "The companion project stub could not be encoded.".to_string())?;
    Ok(content_sha256_hex(&bytes))
}

fn companion_stub_root_value(project_bytes: &[u8]) -> Result<Value, String> {
    if project_bytes.starts_with(b"PK\x03\x04") {
        let design = crate::solidcraft_format::read_solidcraft(project_bytes).map_err(|_| {
            "The companion project file is not a valid SolidCraft design.".to_string()
        })?;
        return serde_json::to_value(&design)
            .map_err(|_| "The companion project stub could not be encoded.".to_string());
    }
    serde_json::from_slice(project_bytes)
        .map_err(|_| "The companion project file is not valid JSON.".to_string())
}

fn nibble(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        10..=15 => (b'a' + (value - 10)) as char,
        _ => '0',
    }
}

/// Parsed stub metadata from a companion project file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompanionStub {
    pub step_sidecar: Option<String>,
    pub body_id: Option<String>,
    pub cad_part: Option<String>,
    pub content_sha256: Option<String>,
    pub step_sha256: Option<String>,
    /// STEP hash at the last PCBCraft export; reimport leaves this alone so edits stay guarded.
    pub export_step_sha256: Option<String>,
}

/// Read the sidecar hints from a companion project JSON stub.
pub fn parse_stub(bytes: &[u8]) -> Result<CompanionStub, String> {
    parse_stub_value(&companion_stub_root_value(bytes)?)
}

fn parse_stub_value(value: &Value) -> Result<CompanionStub, String> {
    let meta = value
        .get("metadata")
        .and_then(|m| m.get(COMPANION_METADATA_KEY));
    let Some(meta) = meta.and_then(Value::as_object) else {
        return Ok(CompanionStub {
            step_sidecar: None,
            body_id: None,
            cad_part: None,
            content_sha256: None,
            step_sha256: None,
            export_step_sha256: None,
        });
    };
    let text = |key: &str| meta.get(key).and_then(Value::as_str).map(str::to_owned);
    Ok(CompanionStub {
        step_sidecar: text("step_sidecar"),
        body_id: text("body_id"),
        cad_part: text("cad_part"),
        content_sha256: text("content_sha256"),
        step_sha256: text("step_sha256"),
        export_step_sha256: text("export_step_sha256"),
    })
}

fn relative_sidecar_name(name: &str) -> Option<&str> {
    let p = Path::new(name);
    if p.is_absolute() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return None;
    }
    Some(name)
}

fn read_sidecar_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let meta =
        std::fs::metadata(path).map_err(|_| "The STEP sidecar could not be read.".to_string())?;
    if meta.len() > crate::model_load::MAX_MODEL_BYTES as u64 {
        return Err(format!(
            "The STEP sidecar is over the {} MB limit.",
            crate::model_load::MAX_MODEL_BYTES / (1024 * 1024)
        ));
    }
    std::fs::read(path).map_err(|_| "The STEP sidecar could not be read.".to_string())
}

fn model_path_is_absolute(path: &str) -> bool {
    let p = Path::new(path);
    p.is_absolute()
        || (cfg!(windows)
            && path.as_bytes().get(1) == Some(&b':')
            && path
                .as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_alphabetic()))
}

fn canonicalize_existing_dir(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        std::fs::canonicalize(path).ok()
    } else {
        None
    }
}

fn design_parent_dir(design: &Path) -> Option<PathBuf> {
    let parent = match design.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    std::fs::canonicalize(parent)
        .ok()
        .or_else(|| Some(parent.to_path_buf()))
}

fn canonicalize_existing_file(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        std::fs::canonicalize(path).ok()
    } else {
        None
    }
}

/// True when two design paths sit in the same folder, including spelling and symlink cases.
fn relocated_save_same_design_folder(previous_design: &Path, new_design: &Path) -> bool {
    let (Some(old_parent), Some(new_parent)) = (
        design_parent_dir(previous_design),
        design_parent_dir(new_design),
    ) else {
        return true;
    };
    if old_parent == new_parent {
        return true;
    }
    if canonicalize_existing_file(previous_design).is_some_and(|old_file| {
        canonicalize_existing_file(new_design).is_some_and(|new_file| old_file == new_file)
    }) {
        return true;
    }
    matches!(
        (
            canonicalize_existing_dir(&old_parent.join("companion-cad")),
            canonicalize_existing_dir(&new_parent.join("companion-cad")),
        ),
        (Some(old_cad), Some(new_cad)) if old_cad == new_cad,
    )
}

/// Folder-relative companion model paths may spell the `companion-cad` folder with a `./` prefix.
fn normalize_companion_model_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let trimmed = normalized.trim();
    trimmed.strip_prefix("./").unwrap_or(trimmed).to_string()
}

fn companion_cad_relative_model_path(path: &str) -> bool {
    normalize_companion_model_path(path).starts_with("companion-cad/")
}

fn reject_unsafe_companion_cad_model_path(path: &str) -> Result<(), String> {
    let normalized = normalize_companion_model_path(path);
    if !normalized.starts_with("companion-cad/") {
        return Ok(());
    }
    let rest = &normalized["companion-cad/".len()..];
    for component in Path::new(rest).components() {
        match component {
            std::path::Component::Normal(_) => {}
            std::path::Component::Prefix(_) => {}
            _ => {
                return Err(
                    "A companion CAD model path must stay inside the companion-cad folder.".into(),
                );
            }
        }
    }
    Ok(())
}

fn companion_cad_inside_folder_error() -> String {
    "A companion CAD file must stay inside the companion-cad folder.".into()
}

/// Refuse when `file` resolves outside `design_dir/companion-cad` after symlinks.
fn reject_companion_cad_file_resolves_outside_folder(
    design_dir: &Path,
    file: &Path,
) -> Result<(), String> {
    if !file.is_file() {
        return Ok(());
    }
    let cad_root = design_dir.join("companion-cad");
    let cad_canon =
        std::fs::canonicalize(&cad_root).map_err(|_| companion_cad_inside_folder_error())?;
    let file_canon =
        std::fs::canonicalize(file).map_err(|_| companion_cad_inside_folder_error())?;
    if file_canon.strip_prefix(&cad_canon).is_err() {
        return Err(companion_cad_inside_folder_error());
    }
    Ok(())
}

fn push_unique_file(path: PathBuf, out: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>) {
    if !path.is_file() {
        return;
    }
    let key = std::fs::canonicalize(&path).unwrap_or(path.clone());
    if seen.insert(key) {
        out.push(path);
    }
}

fn sidecar_files_for_companion_project(project_file: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = std::fs::read(project_file) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Ok(stub) = parse_stub(&bytes)
        && let Some(dir) = project_file.parent()
        && let Some(name) = stub.step_sidecar.as_deref().and_then(relative_sidecar_name)
    {
        let sidecar = dir.join(name);
        if sidecar.is_file() {
            out.push(sidecar);
        }
    }
    for candidate in companion_default_step_sidecar_paths(project_file) {
        if candidate.is_file() && !out.contains(&candidate) {
            out.push(candidate);
        }
    }
    out
}

fn referenced_companion_files(
    project: &Project,
    old_design_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for footprint in &project.library.footprints {
        let Some(model) = &footprint.model else {
            continue;
        };
        let model_path = model.path.trim();
        if model_path.is_empty() || model_path_is_absolute(model_path) {
            continue;
        }
        if !companion_cad_relative_model_path(model_path) {
            continue;
        }
        let resolved = normalize_companion_model_path(model_path);
        reject_unsafe_companion_cad_model_path(&resolved)?;
        let project_file = old_design_dir.join(&resolved);
        reject_companion_cad_file_resolves_outside_folder(old_design_dir, &project_file)?;
        push_unique_file(project_file.clone(), &mut files, &mut seen);
        for sidecar in sidecar_files_for_companion_project(&project_file) {
            reject_companion_cad_file_resolves_outside_folder(old_design_dir, &sidecar)?;
            push_unique_file(sidecar, &mut files, &mut seen);
        }
    }
    Ok(files)
}

fn check_relocated_companion_file(source: &Path, destination: &Path) -> Result<(), String> {
    if !source.is_file() {
        return Ok(());
    }
    if let (Some(src_canon), Some(dst_canon)) = (
        canonicalize_existing_file(source),
        canonicalize_existing_file(destination),
    ) && src_canon == dst_canon
    {
        return Ok(());
    }
    if destination.is_file() {
        let existing = std::fs::read(destination).map_err(|_| {
            "A companion CAD file in the destination could not be read.".to_string()
        })?;
        let proposed = std::fs::read(source).map_err(|_| {
            "A companion CAD file beside the previous design could not be read.".to_string()
        })?;
        if existing != proposed {
            return Err(
                "Save would replace a companion CAD file in the destination that already differs. \
                 Move or rename the destination copy first."
                    .into(),
            );
        }
    } else {
        std::fs::read(source).map_err(|_| {
            "A companion CAD file beside the previous design could not be read.".to_string()
        })?;
    }
    Ok(())
}

struct RelocatedCompanionCopyLedger {
    design_dir: PathBuf,
    pre_existing_files: HashSet<PathBuf>,
    pre_existing_dirs: HashSet<PathBuf>,
    created_files: Vec<PathBuf>,
    created_dirs: Vec<PathBuf>,
}

impl RelocatedCompanionCopyLedger {
    fn new(design_dir: PathBuf, destinations: &[PathBuf]) -> Self {
        let mut pre_existing_files = HashSet::new();
        let mut pre_existing_dirs = HashSet::from([design_dir.clone()]);
        for destination in destinations {
            if destination.is_file() {
                pre_existing_files.insert(destination.clone());
            }
            let mut parent = destination.parent();
            while let Some(path) = parent {
                if path == design_dir.as_path() {
                    if path.is_dir() {
                        pre_existing_dirs.insert(path.to_path_buf());
                    }
                    break;
                }
                if !path.starts_with(&design_dir) {
                    break;
                }
                if path.is_dir() {
                    pre_existing_dirs.insert(path.to_path_buf());
                }
                parent = path.parent();
            }
        }
        Self {
            design_dir,
            pre_existing_files,
            pre_existing_dirs,
            created_files: Vec::new(),
            created_dirs: Vec::new(),
        }
    }

    fn record_dirs_before_create(&mut self, parent: &Path) {
        let mut chain = Vec::new();
        let mut current = Some(parent);
        while let Some(path) = current {
            if path == self.design_dir.as_path() {
                chain.push(path.to_path_buf());
                break;
            }
            if !path.starts_with(&self.design_dir) {
                break;
            }
            chain.push(path.to_path_buf());
            current = path.parent();
        }
        chain.reverse();
        for path in chain {
            if self.pre_existing_dirs.contains(&path) {
                continue;
            }
            if path.exists() {
                self.pre_existing_dirs.insert(path);
                continue;
            }
            if !self.created_dirs.contains(&path) {
                self.created_dirs.push(path);
            }
        }
    }

    fn record_created_file(&mut self, path: PathBuf) {
        if !self.pre_existing_files.contains(&path) {
            self.created_files.push(path);
        }
    }

    fn rollback(&self) {
        for path in &self.created_files {
            if path.is_file() {
                let _ = std::fs::remove_file(path);
            }
        }
        let mut dirs = self.created_dirs.clone();
        dirs.sort_by_key(|p| p.components().count());
        dirs.reverse();
        for path in dirs {
            if self.pre_existing_dirs.contains(&path) {
                continue;
            }
            if path.is_dir() {
                let _ = std::fs::remove_dir(&path);
            }
        }
    }
}

fn copy_relocated_companion_file(
    source: &Path,
    destination: &Path,
    ledger: &mut RelocatedCompanionCopyLedger,
) -> Result<(), String> {
    if !source.is_file() {
        return Ok(());
    }
    if let (Some(src_canon), Some(dst_canon)) = (
        canonicalize_existing_file(source),
        canonicalize_existing_file(destination),
    ) && src_canon == dst_canon
    {
        return Ok(());
    }
    if destination.is_file() {
        let existing = std::fs::read(destination).map_err(|_| {
            "A companion CAD file in the destination could not be read.".to_string()
        })?;
        let proposed = std::fs::read(source).map_err(|_| {
            "A companion CAD file beside the previous design could not be read.".to_string()
        })?;
        if existing == proposed {
            return Ok(());
        }
        return Err(
            "Save would replace a companion CAD file in the destination that already differs. \
             Move or rename the destination copy first."
                .into(),
        );
    }
    if let Some(parent) = destination.parent() {
        ledger.record_dirs_before_create(parent);
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    ledger.record_created_file(destination.to_path_buf());
    std::fs::copy(source, destination).map_err(|e| e.to_string())?;
    Ok(())
}

/// Copy companion CAD files referenced by `project` when the design is saved to a new folder.
///
/// Folder-relative companion model paths stay unchanged; only files those paths name are copied.
/// When a copy fails after earlier copies succeeded, files and empty folders created in this call
/// are removed before the error is returned. Pre-existing destination paths are left unchanged.
#[cfg(not(target_arch = "wasm32"))]
pub fn copy_companion_folder_for_relocated_save(
    project: &Project,
    previous_design: &Path,
    new_design: &Path,
) -> Result<(), String> {
    if relocated_save_same_design_folder(previous_design, new_design) {
        return Ok(());
    }
    let Some(old_dir) = design_parent_dir(previous_design) else {
        return Ok(());
    };
    let Some(new_dir) = design_parent_dir(new_design) else {
        return Ok(());
    };
    let mut copies = Vec::new();
    for source in referenced_companion_files(project, &old_dir)? {
        let relative = source
            .strip_prefix(&old_dir)
            .map_err(|_| {
                "A companion CAD path did not sit beside the previous design.".to_string()
            })?
            .to_path_buf();
        copies.push((source, new_dir.join(relative)));
    }
    for (source, destination) in &copies {
        check_relocated_companion_file(source, destination)?;
    }
    let destinations: Vec<PathBuf> = copies.iter().map(|(_, d)| d.clone()).collect();
    let mut ledger = RelocatedCompanionCopyLedger::new(new_dir.to_path_buf(), &destinations);
    for (source, destination) in &copies {
        if let Err(error) = copy_relocated_companion_file(source, destination, &mut ledger) {
            ledger.rollback();
            return Err(error);
        }
    }
    Ok(())
}

/// Read a companion project file from disk with the same size limit as model loading.
pub fn read_companion_project_file(path: &str) -> Result<Vec<u8>, String> {
    let path = Path::new(path);
    let meta = std::fs::metadata(path)
        .map_err(|_| "The companion project file could not be read.".to_string())?;
    if meta.len() > crate::model_load::MAX_MODEL_BYTES as u64 {
        return Err(format!(
            "The companion project file is over the {} MB limit.",
            crate::model_load::MAX_MODEL_BYTES / (1024 * 1024)
        ));
    }
    std::fs::read(path).map_err(|_| "The companion project file could not be read.".to_string())
}

/// Default STEP filenames beside a companion project when the stub has no `step_sidecar`.
pub fn companion_default_step_sidecar_paths(project_path: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let (Some(dir), Some(stem)) = (project_path.parent(), project_path.file_stem()) {
        let stem = stem.to_string_lossy();
        out.push(dir.join(format!("{stem}.step")));
        out.push(dir.join(format!("{stem}.solidcraft.step")));
    }
    out
}

fn sidecar_candidates(project_path: &Path, stub: &CompanionStub) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(name) = stub.step_sidecar.as_deref().and_then(relative_sidecar_name)
        && let Some(dir) = project_path.parent()
    {
        out.push(dir.join(name));
    }
    if let Some(stem) = project_path.file_stem().and_then(|s| s.to_str())
        && let Some(dir) = project_path.parent()
    {
        out.push(dir.join(format!("{stem}.step")));
        out.push(dir.join(format!("{stem}.solidcraft.step")));
    }
    out
}

fn cache_step_path(cache_root: Option<&Path>, hash: &str) -> Option<PathBuf> {
    cache_root.map(|root| root.join("cad-cache").join(format!("{hash}.step")))
}

/// Resolve STEP bytes for a companion project path.
///
/// `project_bytes` are the on-disk `.solidcraft` contents when already read.
/// `cache_root` is usually the project's `.pcbcraft` folder.
pub fn resolve_step_bytes(
    project_path: &str,
    project_bytes: &[u8],
    cad_part: Option<&str>,
    cache_root: Option<&Path>,
) -> Result<Vec<u8>, String> {
    if project_bytes.is_empty() {
        return Err("The companion project file is empty.".into());
    }
    if project_bytes.len() > crate::model_load::MAX_MODEL_BYTES {
        return Err(format!(
            "The companion project file is over the {} MB limit.",
            crate::model_load::MAX_MODEL_BYTES / (1024 * 1024)
        ));
    }
    let stub = parse_stub(project_bytes)?;
    let hash = companion_integrity_hash(project_bytes)?;
    if stub
        .content_sha256
        .as_ref()
        .is_some_and(|want| want != &hash)
    {
        return Err(
            "The companion project file changed since its STEP sidecar was written.".into(),
        );
    }
    if companion_stub_has_parametric_features_only(project_bytes)? {
        return Err(
            "This companion project has CAD features but no display geometry yet. \
             Save display geometry from the CAD app, then reimport."
                .into(),
        );
    }
    let _part = cad_part.or(stub.cad_part.as_deref());
    let path = Path::new(project_path);
    for candidate in sidecar_candidates(path, &stub) {
        if let Ok(bytes) = read_sidecar_bytes(&candidate)
            && !bytes.is_empty()
        {
            return Ok(bytes);
        }
    }
    if let Some(cached) = cache_step_path(cache_root, &hash)
        && let Ok(bytes) = std::fs::read(&cached)
        && !bytes.is_empty()
    {
        return Ok(bytes);
    }
    Err(
        "This companion project has no STEP sidecar yet. Export or reimport from the Library tab."
            .into(),
    )
}

/// Load triangles from a companion project stub by reading its STEP sidecar.
pub fn load_companion_stub_model(
    project_path: &str,
    project_bytes: &[u8],
    cad_part: Option<&str>,
    cache_root: Option<&Path>,
) -> Result<crate::model_load::LoadedModel, crate::model_load::ModelError> {
    let step_bytes = resolve_step_bytes(project_path, project_bytes, cad_part, cache_root)
        .map_err(crate::model_load::ModelError)?;
    crate::step_read::read_step(&step_bytes)
}

/// Digest of stub document fields that change loading but not [`companion_integrity_hash`].
pub fn companion_stub_lookup_extra_digest(project_bytes: &[u8]) -> Result<String, String> {
    if !is_companion_interop_stub(project_bytes) {
        return Ok(String::new());
    }
    let value: Value = serde_json::from_slice(project_bytes)
        .map_err(|_| "The companion project file is not valid JSON.".to_string())?;
    let root = value
        .as_object()
        .ok_or_else(|| "The companion project file is not valid JSON.".to_string())?;
    let mut extra = Map::new();
    for key in ["features", "components", "params"] {
        if let Some(v) = root.get(key) {
            extra.insert(key.into(), v.clone());
        }
    }
    let bytes = serde_json::to_vec(&Value::Object(extra))
        .map_err(|_| "The companion project stub could not be encoded.".to_string())?;
    Ok(content_sha256_hex(&bytes))
}

/// Cache key fragment for a companion project file from its content hash.
pub fn companion_cache_token(content_hash: &str, cad_part: Option<&str>) -> String {
    match cad_part.filter(|p| !p.is_empty()) {
        Some(part) => format!("{content_hash}::{part}"),
        None => content_hash.to_string(),
    }
}

/// STEP sidecar digest for model cache keys; uses content, not mtime alone.
pub fn companion_step_sidecar_digest(
    project_path: &str,
    project_bytes: &[u8],
) -> Result<String, String> {
    let stub = parse_stub(project_bytes)?;
    let path = Path::new(project_path);
    for candidate in sidecar_candidates(path, &stub) {
        if let Ok(bytes) = read_sidecar_bytes(&candidate)
            && !bytes.is_empty()
        {
            return Ok(content_sha256_hex(&bytes));
        }
    }
    Ok("no-step".into())
}

/// Resolved path of the STEP sidecar beside a companion stub, when it exists.
pub fn companion_step_sidecar_path(project_path: &str, project_bytes: &[u8]) -> Option<PathBuf> {
    let stub = parse_stub(project_bytes).ok()?;
    let path = Path::new(project_path);
    sidecar_candidates(path, &stub)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// STEP sidecar paths to recheck when the stub had no sidecar on the first lookup.
pub fn companion_step_sidecar_recheck_paths(
    project_path: &str,
    project_bytes: &[u8],
) -> Vec<PathBuf> {
    let Ok(stub) = parse_stub(project_bytes) else {
        return Vec::new();
    };
    sidecar_candidates(Path::new(project_path), &stub)
}

/// Size and modification time of the resolved STEP sidecar, when present.
pub fn companion_step_sidecar_file_stat(
    project_path: &str,
    project_bytes: &[u8],
) -> Option<(u128, u64)> {
    let stub = parse_stub(project_bytes).ok()?;
    let path = Path::new(project_path);
    for candidate in sidecar_candidates(path, &stub) {
        if let Ok(meta) = std::fs::metadata(&candidate) {
            let mtime = meta.modified().ok().and_then(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|d| d.as_nanos())
            });
            return mtime.map(|mtime_nanos| (mtime_nanos, meta.len()));
        }
    }
    None
}

/// Write a footprint package body as STEP plus a companion project stub.
///
/// `body_id` stays stable across reimports so alignment transforms survive edits
/// in the CAD app.
pub fn write_footprint_body(
    def: &FootprintDefinition,
    directory: &Path,
    base_name: &str,
    body_id: &str,
    height_mm: f64,
) -> Result<(PathBuf, PathBuf), String> {
    if base_name.is_empty() || base_name.len() > 128 {
        return Err("The export name must be 1 to 128 characters.".into());
    }
    if body_id.is_empty() || body_id.len() > 128 {
        return Err("The body id must be 1 to 128 characters.".into());
    }
    std::fs::create_dir_all(directory)
        .map_err(|_| "The export folder could not be created.".to_string())?;
    let step_name = format!("{base_name}.step");
    let project_name = format!("{base_name}.solidcraft");
    let step_path = directory.join(&step_name);
    let project_path = directory.join(&project_name);
    let step_text = crate::step_footprint_package(def, height_mm)?;
    let new_step_hash = content_sha256_hex(step_text.as_bytes());
    if project_path.is_file() || step_path.is_file() {
        if project_path.is_file() {
            let existing = std::fs::read(&project_path)
                .map_err(|_| "The companion project file could not be read.".to_string())?;
            if !is_companion_interop_stub(&existing) {
                return Err(
                    "This folder already has a companion CAD project that is not a PCBCraft export stub. \
                     Remove or move those files before replacing."
                        .into(),
                );
            }
            let integrity = companion_integrity_hash(&existing)?;
            let stub = parse_stub(&existing)?;
            if stub.body_id.as_deref().is_some_and(|got| got != body_id) {
                return Err(
                    "This folder already has a companion CAD export for another body. \
                     Remove or move those files before replacing."
                        .into(),
                );
            }
            let hash_ok = stub
                .content_sha256
                .as_ref()
                .is_some_and(|want| want == &integrity);
            if !hash_ok {
                return Err(
                    "This folder already has a companion CAD project that was edited in the CAD app. \
                     Reimport or remove those files before replacing."
                        .into(),
                );
            }
            if companion_stub_has_foreign_fields(&existing)? {
                return Err(
                    "This folder already has a companion CAD project that was edited in the CAD app. \
                     Reimport or remove those files before replacing."
                        .into(),
                );
            }
            if step_path.is_file() {
                let old_step = std::fs::read(&step_path)
                    .map_err(|_| "The STEP sidecar could not be read.".to_string())?;
                let old_step_hash = content_sha256_hex(&old_step);
                let step_edited_in_cad = match stub.export_step_sha256.as_deref() {
                    Some(export_baseline) => old_step_hash != export_baseline,
                    None => old_step_hash != new_step_hash,
                };
                if step_edited_in_cad {
                    return Err(
                        "This folder already has a companion CAD project with an edited STEP sidecar. \
                         Open it in the CAD app or remove those files before replacing."
                            .into(),
                    );
                }
            }
        } else {
            return Err(
                "This folder already has a STEP sidecar from a companion CAD export. \
                 Remove those files before replacing."
                    .into(),
            );
        }
    }
    crate::atomic_write(&step_path, step_text.as_bytes())
        .map_err(|_| "The STEP sidecar could not be written.".to_string())?;
    let stamped_meta = json!({
        "schema": COMPANION_SCHEMA,
        "kind": "footprint_body",
        "frame": "footprint_pad_plane",
        "body_id": body_id,
        "step_sidecar": step_name,
        "cad_part": base_name,
        "step_sha256": new_step_hash,
        "export_step_sha256": new_step_hash,
    });
    let body = json!({
        "format": COMPANION_FORMAT_STAMP,
        "name": base_name,
        "units": "mm",
        "metadata": { COMPANION_METADATA_KEY: stamped_meta },
    });
    let hash = companion_integrity_hash(
        &serde_json::to_vec(&body)
            .map_err(|_| "The companion project stub could not be encoded.".to_string())?,
    )?;
    let mut meta_obj = body["metadata"][COMPANION_METADATA_KEY]
        .as_object()
        .cloned()
        .ok_or_else(|| "The companion project metadata is missing.".to_string())?;
    meta_obj.insert("content_sha256".into(), Value::String(hash));
    // The CAD app requires `params` and `features`, and shows only what `features` builds.
    let doc = json!({
        "format": COMPANION_FORMAT_STAMP,
        "name": base_name,
        "units": "mm",
        "metadata": { COMPANION_METADATA_KEY: meta_obj },
        "params": [],
        "features": [{
            "id": 1,
            "name": base_name,
            "type": "import",
            "file": step_name,
            "step": step_text,
        }],
        "next_id": 2,
    });
    let project_bytes = serde_json::to_vec_pretty(&doc)
        .map_err(|_| "The companion project stub could not be encoded.".to_string())?;
    crate::atomic_write(&project_path, &project_bytes)
        .map_err(|_| "The companion project file could not be written.".to_string())?;
    Ok((project_path, step_path))
}

fn reimport_may_refresh_integrity(bytes: &[u8], disk_step_hash: &str) -> Result<(), String> {
    let integrity = companion_integrity_hash(bytes)?;
    let stub = parse_stub(bytes)?;
    if stub.content_sha256.as_deref() == Some(integrity.as_str()) {
        return Ok(());
    }
    let Some(stored) = stub.content_sha256.as_deref() else {
        return Err(
            "The companion project was edited in the CAD app. Remove those files or export again from PCBCraft."
                .into(),
        );
    };
    let mut value: Value = serde_json::from_slice(bytes)
        .map_err(|_| "The companion project file is not valid JSON.".to_string())?;
    let meta = value
        .get_mut("metadata")
        .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
        .and_then(Value::as_object_mut)
        .ok_or("The companion project metadata is missing.".to_string())?;
    meta.insert("step_sha256".into(), Value::String(disk_step_hash.into()));
    meta.remove("content_sha256");
    let probe_bytes = serde_json::to_vec(&value)
        .map_err(|_| "The companion project stub could not be encoded.".to_string())?;
    let probe = companion_integrity_hash(&probe_bytes)?;
    if probe == stored {
        Ok(())
    } else {
        Err(
            "The companion project was edited in the CAD app. Remove those files or export again from PCBCraft."
                .into(),
        )
    }
}

/// Rewrite `content_sha256` and `step_sha256` from the on-disk stub and STEP sidecar.
///
/// `export_step_sha256` is left unchanged so export guards still detect STEP edits in the CAD app.
/// When that field is missing, `pcbcraft_export_step_hash` must supply the last PCBCraft STEP
/// export hash so export guards can tell CAD edits apart from a footprint geometry refresh.
pub fn restamp_companion_integrity(
    project_path: &str,
    pcbcraft_export_step_hash: Option<&str>,
) -> Result<(), String> {
    let bytes = read_companion_project_file(project_path)?;
    if !is_companion_interop_stub(&bytes) {
        return Err("The file is not a companion CAD project stub.".into());
    }
    let stub = parse_stub(&bytes)?;
    let export_stamp = stub.export_step_sha256.clone();
    let mut step_hash = stub.step_sha256.clone().unwrap_or_else(|| "no-step".into());
    let path = Path::new(project_path);
    for candidate in sidecar_candidates(path, &stub) {
        if let Ok(sidecar) = read_sidecar_bytes(&candidate) {
            step_hash = content_sha256_hex(&sidecar);
            break;
        }
    }
    reimport_may_refresh_integrity(&bytes, &step_hash)?;
    if bytes.starts_with(b"PK\x03\x04") {
        return Err(
            "This companion project is stored as a design container. Save it as JSON from the CAD app, then reimport."
                .into(),
        );
    }
    let mut value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| "The companion project file is not valid JSON.".to_string())?;
    let meta = value
        .get_mut("metadata")
        .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
        .and_then(Value::as_object_mut)
        .ok_or("The companion project metadata is missing.".to_string())?;
    meta.insert("step_sha256".into(), Value::String(step_hash));
    if let Some(export_stamp) = export_stamp {
        meta.insert("export_step_sha256".into(), Value::String(export_stamp));
    } else if let Some(baseline) = pcbcraft_export_step_hash {
        meta.insert(
            "export_step_sha256".into(),
            Value::String(baseline.to_string()),
        );
    }
    meta.remove("content_sha256");
    let probe = serde_json::to_vec(&value)
        .map_err(|_| "The companion project stub could not be encoded.".to_string())?;
    let integrity = companion_integrity_hash(&probe)?;
    value
        .get_mut("metadata")
        .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
        .and_then(Value::as_object_mut)
        .ok_or("The companion project metadata is missing.".to_string())?
        .insert("content_sha256".into(), Value::String(integrity));
    let out = serde_json::to_vec_pretty(&value)
        .map_err(|_| "The companion project stub could not be encoded.".to_string())?;
    crate::atomic_write(path, &out)
        .map_err(|_| "The companion project file could not be written.".to_string())
}

/// Build a [`Model3D`] that points at a companion project and optional part name.
pub fn model_reference(project_path: &str, body_id: &str, cad_part: Option<&str>) -> Model3D {
    let part = cad_part.unwrap_or("");
    let raw_source = if part.is_empty() {
        format!(
            "(model \"{}\" (companion_body \"{}\"))",
            project_path, body_id
        )
    } else {
        format!(
            "(model \"{}\" (companion_body \"{}\") (cad_part \"{}\"))",
            project_path, body_id, part
        )
    };
    Model3D {
        path: project_path.to_string(),
        offset: [0.0; 3],
        scale: [1.0; 3],
        rotate: [0.0; 3],
        raw_source,
        cad_part: cad_part.filter(|p| !p.is_empty()).map(str::to_owned),
        body_id: Some(body_id.to_string()),
        embedded: Default::default(),
    }
}

/// Write a board-level STEP export and a companion stub that points at it.
pub fn write_board_sink(
    project: &pcbcraft_doc::Project,
    directory: &Path,
    base_name: &str,
) -> Result<(PathBuf, PathBuf), String> {
    if base_name.is_empty() || base_name.len() > 128 {
        return Err("The export name must be 1 to 128 characters.".into());
    }
    std::fs::create_dir_all(directory)
        .map_err(|_| "The export folder could not be created.".to_string())?;
    let step_name = format!("{base_name}.step");
    let project_name = format!("{base_name}.solidcraft");
    let step_path = directory.join(&step_name);
    let project_path = directory.join(&project_name);
    let step_text = crate::step_board(project)?;
    std::fs::write(&step_path, step_text.as_bytes())
        .map_err(|_| "The board STEP file could not be written.".to_string())?;
    let mut bodies: Map<String, Value> = Map::new();
    bodies.insert("Board".into(), json!({"kind": "board", "body_id": "board"}));
    for fp in &project.board.footprints {
        let reference = project
            .component(fp.component)
            .map(|c| c.reference.clone())
            .unwrap_or_else(|| format!("footprint {}", fp.id));
        bodies.insert(
            reference.clone(),
            json!({"kind": "component", "body_id": reference}),
        );
    }
    let doc = json!({
        "format": COMPANION_FORMAT_STAMP,
        "name": base_name,
        "units": "mm",
        "metadata": {
            COMPANION_METADATA_KEY: {
                "schema": COMPANION_SCHEMA,
                "kind": "board_assembly",
                "step_sidecar": step_name,
                "bodies": bodies,
            },
        },
    });
    let hash = companion_integrity_hash(
        &serde_json::to_vec(&doc)
            .map_err(|_| "The companion project stub could not be encoded.".to_string())?,
    )?;
    let doc = json!({
        "format": COMPANION_FORMAT_STAMP,
        "name": base_name,
        "units": "mm",
        "metadata": {
            COMPANION_METADATA_KEY: {
                "schema": COMPANION_SCHEMA,
                "kind": "board_assembly",
                "step_sidecar": step_name,
                "content_sha256": hash,
                "bodies": bodies,
            },
        },
    });
    let project_bytes = serde_json::to_vec_pretty(&doc)
        .map_err(|_| "The companion project stub could not be encoded.".to_string())?;
    std::fs::write(&project_path, &project_bytes)
        .map_err(|_| "The companion project file could not be written.".to_string())?;
    Ok((project_path, step_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    type Check = Result<(), String>;

    static WORKING_DIRECTORY_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Restores the process working directory when dropped.
    struct RestoreWorkingDirectory(PathBuf);

    impl Drop for RestoreWorkingDirectory {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.0);
        }
    }

    /// Run `body` after `set_current_dir(dir)`; the previous directory is restored when `body` returns.
    fn with_working_directory<R>(
        dir: &Path,
        body: impl FnOnce() -> Result<R, String>,
    ) -> Result<R, String> {
        let saved = std::env::current_dir().map_err(|e| e.to_string())?;
        std::env::set_current_dir(dir).map_err(|e| e.to_string())?;
        let _restore = RestoreWorkingDirectory(saved);
        body()
    }

    /// Stubs written before the export carried its body have no `features` list.
    fn drop_exported_import(value: &mut Value) -> Result<(), String> {
        let root = value.as_object_mut().ok_or("stub is not an object")?;
        root.remove("features").ok_or("features missing")?;
        Ok(())
    }

    fn rewrite_stub_integrity(value: &mut Value) -> Result<(), String> {
        let meta = value
            .get_mut("metadata")
            .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
            .and_then(Value::as_object_mut)
            .ok_or("metadata missing")?;
        meta.remove("content_sha256");
        let hash =
            companion_integrity_hash(&serde_json::to_vec(value).map_err(|e| e.to_string())?)?;
        value
            .get_mut("metadata")
            .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
            .and_then(Value::as_object_mut)
            .ok_or("metadata missing")?
            .insert("content_sha256".into(), Value::String(hash));
        Ok(())
    }

    #[test]
    fn stub_sidecar_loads_triangles_in_millimetres() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let step_path = dir.path().join("part.step");
        std::fs::write(&step_path, include_bytes!("../tests/fixtures/box.step"))
            .map_err(|e| e.to_string())?;
        let project_path = dir.path().join("part.solidcraft");
        let stub = json!({
            "format": COMPANION_FORMAT_STAMP,
            "name": "part",
            "units": "mm",
            "metadata": {
                COMPANION_METADATA_KEY: {
                    "schema": COMPANION_SCHEMA,
                    "kind": "footprint_body",
                    "step_sidecar": "part.step",
                    "body_id": "body-1",
                    "frame": "footprint_pad_plane",
                }
            }
        });
        let bytes = serde_json::to_vec(&stub).map_err(|e| e.to_string())?;
        std::fs::write(&project_path, &bytes).map_err(|e| e.to_string())?;
        let path = project_path.to_str().ok_or("path")?;
        let model = load_companion_stub_model(path, &bytes, None, None).map_err(|e| e.0)?;
        assert!(!model.indices.is_empty(), "STEP sidecar triangles load");
        assert_eq!(
            model.triangle_materials.len(),
            model.indices.len() / 3,
            "each triangle has a material id"
        );
        Ok(())
    }

    #[test]
    fn export_regenerates_step_when_footprint_geometry_changes() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let step_before = std::fs::read(dir.path().join("pkg.step")).map_err(|e| e.to_string())?;
        def.pads[0].position.x = 0.5;
        def.validate().map_err(|e| e.to_string())?;
        write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let step_after = std::fs::read(dir.path().join("pkg.step")).map_err(|e| e.to_string())?;
        assert_ne!(
            step_before, step_after,
            "footprint geometry changes regenerate the STEP sidecar"
        );
        Ok(())
    }

    #[test]
    fn exported_project_carries_the_body_the_cad_app_opens() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let (project, step) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let bytes = std::fs::read(project).map_err(|e| e.to_string())?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        // The CAD app refuses a design without these two lists.
        assert_eq!(value["params"], json!([]), "params list");
        assert_eq!(value["features"][0]["type"], "import", "a body to show");
        let sidecar = std::fs::read_to_string(step).map_err(|e| e.to_string())?;
        assert_eq!(value["features"][0]["step"], sidecar.as_str(), "same body");
        assert!(
            is_companion_interop_stub(&bytes),
            "sidecar stays the source"
        );

        let mut edited = value.clone();
        edited["features"][0]["step"] = json!(format!("{sidecar}\n"));
        let edited = serde_json::to_vec(&edited).map_err(|e| e.to_string())?;
        assert!(
            !is_companion_interop_stub(&edited),
            "geometry the CAD app changed is read from the project file"
        );
        Ok(())
    }

    #[test]
    fn export_refuses_to_overwrite_an_edited_companion_sidecar() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let step_path = dir.path().join("pkg.step");
        let mut step = std::fs::read(&step_path).map_err(|e| e.to_string())?;
        step.push(b'\n');
        std::fs::write(&step_path, &step).map_err(|e| e.to_string())?;
        match write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited STEP sidecar"),
                    "overwrite guard fired: {message}"
                );
            }
            Ok(_) => return Err("expected overwrite refusal".into()),
        }
        Ok(())
    }

    #[test]
    fn export_refuses_when_the_stub_lost_its_integrity_field() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value
            .get_mut("metadata")
            .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
            .and_then(Value::as_object_mut)
            .map(|meta| meta.remove("content_sha256"));
        let out = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &out).map_err(|e| e.to_string())?;
        match write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited in the CAD app"),
                    "missing integrity field blocks replace: {message}"
                );
            }
            Ok(_) => return Err("expected replace refusal when integrity is missing".into()),
        }
        Ok(())
    }

    #[test]
    fn export_refuses_when_the_stub_was_edited_in_the_cad_app() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value
            .get_mut("metadata")
            .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
            .and_then(Value::as_object_mut)
            .map(|meta| meta.insert("cad_part".into(), Value::String("edited".into())));
        let out = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &out).map_err(|e| e.to_string())?;
        match write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited in the CAD app"),
                    "project edit guard fired: {message}"
                );
            }
            Ok(_) => return Err("expected project edit refusal".into()),
        }
        Ok(())
    }

    #[test]
    fn export_refuses_after_reimport_when_the_step_was_edited_in_cad() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let step_path = dir.path().join("pkg.step");
        let mut step = std::fs::read(&step_path).map_err(|e| e.to_string())?;
        step.push(b'\n');
        std::fs::write(&step_path, &step).map_err(|e| e.to_string())?;
        let project = dir.path().join("pkg.solidcraft");
        let path = project.to_str().ok_or("path")?;
        restamp_companion_integrity(path, None)?;
        match write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited STEP sidecar"),
                    "reimport must not clear export step protection: {message}"
                );
            }
            Ok(_) => return Err("expected replace refusal after a CAD step edit".into()),
        }
        let stub = parse_stub(&std::fs::read(&project).map_err(|e| e.to_string())?)?;
        let export = stub.export_step_sha256.ok_or("export stamp")?;
        let on_disk = content_sha256_hex(&std::fs::read(&step_path).map_err(|e| e.to_string())?);
        assert_ne!(
            export, on_disk,
            "export stamp still records the PCBCraft export, not the CAD edit"
        );
        Ok(())
    }

    #[test]
    fn exported_footprint_stub_reads_as_a_solidcraft_design() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let text = std::fs::read_to_string(&project).map_err(|e| e.to_string())?;
        let design = crate::solidcraft_format::read_solidcraft_json(&text)?;
        assert_eq!(design.format, COMPANION_FORMAT_STAMP);
        assert_eq!(design.name, "pkg");
        assert_eq!(design.units, "mm");
        Ok(())
    }

    #[test]
    fn export_refuses_stub_with_foreign_top_level_fields() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value
            .as_object_mut()
            .ok_or("object")?
            .insert("user_materials".into(), json!([]));
        let out = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &out).map_err(|e| e.to_string())?;
        match write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited in the CAD app"),
                    "foreign stub fields block replace: {message}"
                );
            }
            Ok(_) => {
                return Err("expected replace refusal when the stub gained foreign fields".into());
            }
        }
        Ok(())
    }

    #[test]
    fn cad_saved_design_with_geometry_loads_with_the_export_slug() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value.as_object_mut().ok_or("object")?.insert(
            "features".into(),
            json!([{
                "id": 1,
                "name": "Body",
                "type": "mesh_import",
                "file": "test",
                "meshes": [{
                    "name": "Body",
                    "positions": [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                    "triangles": [0, 1, 2]
                }]
            }]),
        );
        value.as_object_mut().ok_or("object")?.insert(
            "components".into(),
            json!([{"id": 0, "name": "Part", "parent": 0}]),
        );
        let out = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &out).map_err(|e| e.to_string())?;
        let path = project.to_str().ok_or("path")?;
        let bytes = std::fs::read(&project).map_err(|e| e.to_string())?;
        assert!(
            !is_companion_interop_stub(&bytes),
            "geometry in the project file is treated as a native design"
        );
        let loaded =
            crate::model_load::load_model_with_part(path, &bytes, Some("pkg")).map_err(|e| e.0)?;
        assert!(
            !loaded.indices.is_empty(),
            "a CAD-saved companion body still loads with the export slug part name"
        );
        Ok(())
    }

    #[test]
    fn cad_saved_design_with_components_only_is_still_an_interop_stub() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value.as_object_mut().ok_or("object")?.insert(
            "components".into(),
            json!([{"id": 0, "name": "Part", "parent": 0}]),
        );
        rewrite_stub_integrity(&mut value)?;
        let edited = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        assert!(
            is_companion_interop_stub(&edited),
            "a root component without mesh geometry keeps using the STEP sidecar"
        );
        Ok(())
    }

    #[test]
    fn cad_saved_design_with_params_only_is_still_an_interop_stub() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value
            .as_object_mut()
            .ok_or("object")?
            .insert("params".into(), json!([{"name": "height", "value": 1.0}]));
        rewrite_stub_integrity(&mut value)?;
        let edited = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        assert!(
            is_companion_interop_stub(&edited),
            "parameters without mesh geometry keep using the STEP sidecar"
        );
        Ok(())
    }

    #[test]
    fn cad_saved_design_with_geometry_is_not_an_interop_stub() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value.as_object_mut().ok_or("object")?.insert(
            "features".into(),
            json!([{
                "id": 1,
                "type": "mesh_import",
                "meshes": [{
                    "positions": [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                    "triangles": [0, 1, 2],
                }],
            }]),
        );
        rewrite_stub_integrity(&mut value)?;
        let edited = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        assert!(
            !is_companion_interop_stub(&edited),
            "geometry saved into the project file stops treating it as a stub"
        );
        Ok(())
    }

    #[test]
    fn stub_survives_solidcraft_json_round_trip() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _step) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let before = std::fs::read(&project).map_err(|e| e.to_string())?;
        let stub_before = parse_stub(&before)?;
        let text = std::str::from_utf8(&before)
            .map_err(|_| "The companion project stub is not UTF-8.".to_string())?;
        let design = crate::solidcraft_format::read_solidcraft_json(text)?;
        let round = crate::solidcraft_format::write_solidcraft_json(&design)?;
        std::fs::write(&project, &round).map_err(|e| e.to_string())?;
        let after = std::fs::read(&project).map_err(|e| e.to_string())?;
        let integrity = companion_integrity_hash(&after)?;
        assert_eq!(
            stub_before.content_sha256.as_deref(),
            Some(integrity.as_str()),
            "a harmless CAD save must keep the stored integrity hash"
        );
        let path = project.to_str().ok_or("path")?;
        resolve_step_bytes(path, &after, Some("pkg"), None)?;
        restamp_companion_integrity(path, None)?;
        Ok(())
    }

    #[test]
    fn stub_survives_cad_owned_name_and_format_changes() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _step) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let before = std::fs::read(&project).map_err(|e| e.to_string())?;
        let stored = parse_stub(&before)?
            .content_sha256
            .clone()
            .ok_or("export wrote a content_sha256 field")?;
        let mut value: Value = serde_json::from_slice(&before).map_err(|e| e.to_string())?;
        if let Some(root) = value.as_object_mut() {
            root.insert("name".into(), Value::String("renamed-in-cad".into()));
            root.insert("format".into(), Value::String("solidcraft/99".into()));
        }
        let edited = serde_json::to_vec(&value).map_err(|e| e.to_string())?;
        assert_eq!(
            companion_integrity_hash(&edited)?,
            stored,
            "CAD-owned top-level name and format stamps must not break integrity"
        );
        let path = project.to_str().ok_or("path")?;
        resolve_step_bytes(path, &edited, Some("pkg"), None)?;
        std::fs::write(&project, &edited).map_err(|e| e.to_string())?;
        restamp_companion_integrity(path, None)?;
        Ok(())
    }

    #[test]
    fn main_exporter_stub_loads_reimports_and_accepts_replace() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let base_name = "pkg";
        let body_id = "body-1";
        let step_text = crate::step_footprint_package(&def, 1.0).map_err(|e| e.to_string())?;
        let step_path = dir.path().join(format!("{base_name}.step"));
        let project_path = dir.path().join(format!("{base_name}.solidcraft"));
        std::fs::write(&step_path, step_text.as_bytes()).map_err(|e| e.to_string())?;
        let meta = json!({
            "schema": COMPANION_SCHEMA,
            "kind": "footprint_body",
            "frame": "footprint_pad_plane",
            "body_id": body_id,
            "step_sidecar": format!("{base_name}.step"),
            "cad_part": base_name,
        });
        let hash = content_sha256_hex(
            serde_json::to_vec(&json!({
                "format": COMPANION_FORMAT,
                "units": "mm",
                "metadata": { COMPANION_METADATA_KEY: meta.clone() },
            }))
            .map_err(|e| e.to_string())?
            .as_slice(),
        );
        let doc = json!({
            "format": COMPANION_FORMAT,
            "units": "mm",
            "metadata": {
                COMPANION_METADATA_KEY: {
                    "schema": COMPANION_SCHEMA,
                    "kind": "footprint_body",
                    "frame": "footprint_pad_plane",
                    "body_id": body_id,
                    "step_sidecar": format!("{base_name}.step"),
                    "cad_part": base_name,
                    "content_sha256": hash,
                },
            },
        });
        let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
        std::fs::write(&project_path, &bytes).map_err(|e| e.to_string())?;
        let path = project_path.to_str().ok_or("path")?;
        assert_eq!(
            companion_integrity_hash(&bytes)?,
            hash,
            "legacy integrity matches the exporter on main"
        );
        resolve_step_bytes(path, &bytes, Some(base_name), None)?;
        restamp_companion_integrity(path, None)?;
        write_footprint_body(&def, dir.path(), base_name, body_id, 1.0)?;
        Ok(())
    }

    #[test]
    fn exported_footprint_stub_matches_its_integrity_field() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _step) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let bytes = std::fs::read(&project).map_err(|e| e.to_string())?;
        let want = companion_integrity_hash(&bytes)?;
        let stub = parse_stub(&bytes)?;
        assert_eq!(stub.content_sha256.as_deref(), Some(want.as_str()));
        let path = project.to_str().ok_or("path")?;
        resolve_step_bytes(path, &bytes, Some("pkg"), None)?;
        Ok(())
    }

    #[test]
    fn export_regenerates_step_for_legacy_stub_when_footprint_geometry_changes() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if let Some(meta) = value
            .get_mut("metadata")
            .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
            .and_then(Value::as_object_mut)
        {
            meta.remove("export_step_sha256");
        }
        drop_exported_import(&mut value)?;
        rewrite_stub_integrity(&mut value)?;
        let out = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &out).map_err(|e| e.to_string())?;
        let path = project.to_str().ok_or("path")?;
        let baseline = content_sha256_hex(
            crate::step_footprint_package(&def, 1.0)
                .map_err(|e| e.to_string())?
                .as_bytes(),
        );
        restamp_companion_integrity(path, Some(&baseline))?;
        let step_before = std::fs::read(dir.path().join("pkg.step")).map_err(|e| e.to_string())?;
        def.pads[0].position.x = 0.5;
        def.validate().map_err(|e| e.to_string())?;
        write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let step_after = std::fs::read(dir.path().join("pkg.step")).map_err(|e| e.to_string())?;
        assert_ne!(
            step_before, step_after,
            "a reimport baseline still allows a PCBCraft geometry refresh"
        );
        Ok(())
    }

    #[test]
    fn export_refuses_main_exporter_stub_without_hashes_when_step_was_edited() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let base_name = "pkg";
        let body_id = "body-1";
        let step_text = crate::step_footprint_package(&def, 1.0).map_err(|e| e.to_string())?;
        let step_path = dir.path().join(format!("{base_name}.step"));
        let project_path = dir.path().join(format!("{base_name}.solidcraft"));
        std::fs::write(&step_path, step_text.as_bytes()).map_err(|e| e.to_string())?;
        let meta = json!({
            "schema": COMPANION_SCHEMA,
            "kind": "footprint_body",
            "frame": "footprint_pad_plane",
            "body_id": body_id,
            "step_sidecar": format!("{base_name}.step"),
            "cad_part": base_name,
        });
        let hash = content_sha256_hex(
            serde_json::to_vec(&json!({
                "format": COMPANION_FORMAT,
                "units": "mm",
                "metadata": { COMPANION_METADATA_KEY: meta.clone() },
            }))
            .map_err(|e| e.to_string())?
            .as_slice(),
        );
        let doc = json!({
            "format": COMPANION_FORMAT,
            "units": "mm",
            "metadata": {
                COMPANION_METADATA_KEY: {
                    "schema": COMPANION_SCHEMA,
                    "kind": "footprint_body",
                    "frame": "footprint_pad_plane",
                    "body_id": body_id,
                    "step_sidecar": format!("{base_name}.step"),
                    "cad_part": base_name,
                    "content_sha256": hash,
                },
            },
        });
        let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
        std::fs::write(&project_path, &bytes).map_err(|e| e.to_string())?;
        let mut step = std::fs::read(&step_path).map_err(|e| e.to_string())?;
        step.push(b'\n');
        std::fs::write(&step_path, &step).map_err(|e| e.to_string())?;
        match write_footprint_body(&def, dir.path(), base_name, body_id, 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited STEP sidecar"),
                    "legacy stubs without an export baseline refuse CAD sidecar edits: {message}"
                );
            }
            Ok(_) => return Err("expected STEP guard after a CAD sidecar edit".into()),
        }
        Ok(())
    }

    #[test]
    fn export_refuses_main_exporter_stub_without_hashes_when_footprint_geometry_changes() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let base_name = "pkg";
        let body_id = "body-1";
        let step_text = crate::step_footprint_package(&def, 1.0).map_err(|e| e.to_string())?;
        let step_path = dir.path().join(format!("{base_name}.step"));
        let project_path = dir.path().join(format!("{base_name}.solidcraft"));
        std::fs::write(&step_path, step_text.as_bytes()).map_err(|e| e.to_string())?;
        let meta = json!({
            "schema": COMPANION_SCHEMA,
            "kind": "footprint_body",
            "frame": "footprint_pad_plane",
            "body_id": body_id,
            "step_sidecar": format!("{base_name}.step"),
            "cad_part": base_name,
        });
        let hash = content_sha256_hex(
            serde_json::to_vec(&json!({
                "format": COMPANION_FORMAT,
                "units": "mm",
                "metadata": { COMPANION_METADATA_KEY: meta.clone() },
            }))
            .map_err(|e| e.to_string())?
            .as_slice(),
        );
        let doc = json!({
            "format": COMPANION_FORMAT,
            "units": "mm",
            "metadata": {
                COMPANION_METADATA_KEY: {
                    "schema": COMPANION_SCHEMA,
                    "kind": "footprint_body",
                    "frame": "footprint_pad_plane",
                    "body_id": body_id,
                    "step_sidecar": format!("{base_name}.step"),
                    "cad_part": base_name,
                    "content_sha256": hash,
                },
            },
        });
        let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
        std::fs::write(&project_path, &bytes).map_err(|e| e.to_string())?;
        def.pads[0].position.x = 0.5;
        def.validate().map_err(|e| e.to_string())?;
        match write_footprint_body(&def, dir.path(), base_name, body_id, 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited STEP sidecar"),
                    "legacy stubs without an export baseline refuse ambiguous STEP changes: {message}"
                );
            }
            Ok(_) => {
                return Err("expected refusal when a legacy stub has no export baseline".into());
            }
        }
        Ok(())
    }

    #[test]
    fn load_refuses_parametric_features_without_display_geometry() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value.as_object_mut().ok_or("object")?.insert(
            "features".into(),
            json!([{"id": 1, "type": "sketch", "plane": "xy"}]),
        );
        rewrite_stub_integrity(&mut value)?;
        let bytes = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &bytes).map_err(|e| e.to_string())?;
        let path = project.to_str().ok_or("path")?;
        match resolve_step_bytes(path, &bytes, Some("pkg"), None) {
            Err(message) => {
                assert!(
                    message.contains("no display geometry"),
                    "parametric-only CAD saves are reported clearly: {message}"
                );
            }
            Ok(_) => return Err("expected refusal when only parametric features exist".into()),
        }
        Ok(())
    }

    #[test]
    fn export_refuses_legacy_stub_when_step_was_edited() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if let Some(meta) = value
            .get_mut("metadata")
            .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
            .and_then(Value::as_object_mut)
        {
            meta.remove("export_step_sha256");
        }
        drop_exported_import(&mut value)?;
        rewrite_stub_integrity(&mut value)?;
        let out = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &out).map_err(|e| e.to_string())?;
        let step_path = dir.path().join("pkg.step");
        let mut step = std::fs::read(&step_path).map_err(|e| e.to_string())?;
        step.push(b'\n');
        std::fs::write(&step_path, &step).map_err(|e| e.to_string())?;
        match write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited STEP sidecar"),
                    "legacy stub still guards STEP edits: {message}"
                );
            }
            Ok(_) => return Err("expected legacy STEP guard".into()),
        }
        Ok(())
    }

    #[test]
    fn export_refuses_legacy_stub_after_reimport_when_step_was_edited() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if let Some(meta) = value
            .get_mut("metadata")
            .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
            .and_then(Value::as_object_mut)
        {
            meta.remove("step_sha256");
            meta.remove("export_step_sha256");
        }
        drop_exported_import(&mut value)?;
        rewrite_stub_integrity(&mut value)?;
        let out = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &out).map_err(|e| e.to_string())?;
        let step_path = dir.path().join("pkg.step");
        let mut step = std::fs::read(&step_path).map_err(|e| e.to_string())?;
        step.push(b'\n');
        std::fs::write(&step_path, &step).map_err(|e| e.to_string())?;
        let path = project.to_str().ok_or("path")?;
        restamp_companion_integrity(path, None)?;
        match write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0) {
            Err(message) => {
                assert!(
                    message.contains("edited STEP sidecar"),
                    "reimport without a PCBCraft export baseline still refuses CAD STEP edits: {message}"
                );
            }
            Ok(_) => return Err("expected export refusal after legacy reimport".into()),
        }
        Ok(())
    }

    #[test]
    fn reimport_refuses_when_stub_metadata_was_edited_in_cad() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "body-1", 1.0)?;
        let path = project.to_str().ok_or("path")?;
        restamp_companion_integrity(path, None)?;
        let mut value: Value =
            serde_json::from_slice(&std::fs::read(&project).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value
            .get_mut("metadata")
            .and_then(|m| m.get_mut(COMPANION_METADATA_KEY))
            .and_then(Value::as_object_mut)
            .map(|meta| meta.insert("cad_part".into(), Value::String("edited".into())));
        let out = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&project, &out).map_err(|e| e.to_string())?;
        match restamp_companion_integrity(path, None) {
            Err(message) => {
                assert!(
                    message.contains("edited in the CAD app"),
                    "CAD stub edit blocks restamp: {message}"
                );
            }
            Ok(_) => return Err("expected restamp refusal after stub edit".into()),
        }
        Ok(())
    }

    fn footprint_with_companion_model(
        name: &str,
        path: &str,
    ) -> Result<FootprintDefinition, String> {
        let def = FootprintDefinition {
            name: name.into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            model: Some(Model3D {
                path: path.into(),
                offset: [0.0; 3],
                scale: [1.0; 3],
                rotate: [0.0; 3],
                raw_source: String::new(),
                cad_part: None,
                body_id: None,
                embedded: Default::default(),
            }),
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        Ok(def)
    }

    fn project_with_companion_model_path(path: &str) -> Result<Project, String> {
        let mut project = Project::default();
        project
            .library
            .footprints
            .push(footprint_with_companion_model("pkg", path)?);
        Ok(project)
    }

    fn project_with_two_companion_model_paths(
        path_a: &str,
        path_b: &str,
    ) -> Result<Project, String> {
        let mut project = Project::default();
        project
            .library
            .footprints
            .push(footprint_with_companion_model("pkg_a", path_a)?);
        project
            .library
            .footprints
            .push(footprint_with_companion_model("pkg_b", path_b)?);
        Ok(project)
    }

    #[test]
    fn relocated_save_does_not_copy_onto_itself_with_a_different_path_spelling() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let model_rel = "companion-cad/design/pkg/pkg.solidcraft";
        let model_dir = work.join("companion-cad").join("design").join("pkg");
        std::fs::create_dir_all(&model_dir).map_err(|e| e.to_string())?;
        let marker = b"sidecar-must-survive-same-folder-save";
        std::fs::write(model_dir.join("pkg.solidcraft"), marker).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(work.join("sub")).map_err(|e| e.to_string())?;
        let previous = work.join("sub").join("..").join("design.pcbcraft");
        let new_path = work.join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        copy_companion_folder_for_relocated_save(&project, &previous, &new_path)?;
        let after = std::fs::read(model_dir.join("pkg.solidcraft")).map_err(|e| e.to_string())?;
        assert_eq!(
            after.as_slice(),
            marker,
            "same-folder save must not truncate sidecars"
        );
        Ok(())
    }

    #[test]
    fn relocated_save_copies_dot_slash_prefixed_companion_model_path() -> Check {
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let model_rel = "./companion-cad/design/pkg/pkg.solidcraft";
        let model_dir = source_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&model_dir).map_err(|e| e.to_string())?;
        std::fs::write(model_dir.join("pkg.solidcraft"), b"dot-slash-model")
            .map_err(|e| e.to_string())?;
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        copy_companion_folder_for_relocated_save(&project, &previous, &new_design)?;
        let copied = dest_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg")
            .join("pkg.solidcraft");
        let bytes = std::fs::read(&copied).map_err(|e| e.to_string())?;
        assert_eq!(
            bytes.as_slice(),
            b"dot-slash-model",
            "./companion-cad paths must copy on Save As"
        );
        Ok(())
    }

    #[test]
    fn a_later_copy_fails_after_an_earlier_copy_succeeds() -> Check {
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path_a = "companion-cad/pkg-a/a.solidcraft";
        let path_b = "companion-cad/pkg-b/b.solidcraft";
        let src_a = source_root.path().join(path_a);
        let src_b = source_root.path().join(path_b);
        std::fs::create_dir_all(src_a.parent().ok_or("parent")?).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(src_b.parent().ok_or("parent")?).map_err(|e| e.to_string())?;
        std::fs::write(&src_a, b"model-a").map_err(|e| e.to_string())?;
        std::fs::write(&src_b, b"model-b").map_err(|e| e.to_string())?;
        let keeper = dest_root.path().join("keeper.txt");
        std::fs::write(&keeper, b"untouched").map_err(|e| e.to_string())?;
        let block = dest_root.path().join("companion-cad").join("pkg-b");
        std::fs::create_dir_all(block.parent().ok_or("parent")?).map_err(|e| e.to_string())?;
        std::fs::write(&block, b"blocks-second-copy").map_err(|e| e.to_string())?;
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_two_companion_model_paths(path_a, path_b)?;
        match copy_companion_folder_for_relocated_save(&project, &previous, &new_design) {
            Err(_) => {}
            Ok(_) => {
                return Err("expected companion copy to fail when a folder path is blocked".into());
            }
        }
        let copied_a = dest_root.path().join(path_a);
        assert!(
            !copied_a.exists(),
            "after_failed_save_destination_holds_none_of_this_save_created_files_or_folders"
        );
        let created_tree = dest_root.path().join("companion-cad").join("pkg-a");
        assert!(
            !created_tree.exists(),
            "after_failed_save_destination_holds_none_of_this_save_created_files_or_folders"
        );
        let keeper_after = std::fs::read(&keeper).map_err(|e| e.to_string())?;
        assert_eq!(
            keeper_after.as_slice(),
            b"untouched",
            "pre_existing_destination_files_and_folders_are_unchanged"
        );
        let block_after = std::fs::read(&block).map_err(|e| e.to_string())?;
        assert_eq!(
            block_after.as_slice(),
            b"blocks-second-copy",
            "pre_existing_destination_files_and_folders_are_unchanged"
        );
        Ok(())
    }

    #[test]
    fn working_directory_is_restored_when_a_companion_cad_test_fails_after_chdir() -> Check {
        let _cwd_guard = WORKING_DIRECTORY_TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let saved = std::env::current_dir().map_err(|e| e.to_string())?;
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let outcome = with_working_directory(temp.path(), || -> Check {
            Err("simulated failure before relocated save copy".into())
        });
        assert_eq!(
            outcome,
            Err("simulated failure before relocated save copy".into())
        );
        let after = std::env::current_dir().map_err(|e| e.to_string())?;
        assert_eq!(
            after, saved,
            "working directory must be restored when the test returns early"
        );
        Ok(())
    }

    #[test]
    fn relocated_save_copies_referenced_sidecars_when_previous_path_is_a_bare_filename() -> Check {
        let _cwd_guard = WORKING_DIRECTORY_TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        with_working_directory(dir.path(), || {
            let model_rel = "companion-cad/design/pkg/pkg.solidcraft";
            let model_dir = dir.path().join("companion-cad").join("design").join("pkg");
            std::fs::create_dir_all(&model_dir).map_err(|e| e.to_string())?;
            std::fs::write(model_dir.join("pkg.solidcraft"), b"from-bare-previous")
                .map_err(|e| e.to_string())?;
            let dest = dir.path().join("dest");
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            let previous = Path::new("design.pcbcraft");
            let new_design = dest.join("design.pcbcraft");
            let project = project_with_companion_model_path(model_rel)?;
            copy_companion_folder_for_relocated_save(&project, previous, &new_design)?;
            let copied = dest
                .join("companion-cad")
                .join("design")
                .join("pkg")
                .join("pkg.solidcraft");
            let bytes = std::fs::read(&copied).map_err(|e| e.to_string())?;
            assert_eq!(
                bytes.as_slice(),
                b"from-bare-previous",
                "bare previous path must still copy referenced sidecars into the new folder"
            );
            Ok(())
        })
    }

    #[test]
    fn relocated_save_skips_unreferenced_companion_files_in_the_tree() -> Check {
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let model_rel = "companion-cad/design/pkg/pkg.solidcraft";
        let model_dir = source_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&model_dir).map_err(|e| e.to_string())?;
        std::fs::write(model_dir.join("pkg.solidcraft"), b"referenced")
            .map_err(|e| e.to_string())?;
        let orphan_dir = source_root.path().join("companion-cad").join("orphan");
        std::fs::create_dir_all(&orphan_dir).map_err(|e| e.to_string())?;
        std::fs::write(orphan_dir.join("unused.solidcraft"), b"not-copied")
            .map_err(|e| e.to_string())?;
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        copy_companion_folder_for_relocated_save(&project, &previous, &new_design)?;
        assert!(
            dest_root
                .path()
                .join("companion-cad")
                .join("design")
                .join("pkg")
                .join("pkg.solidcraft")
                .is_file(),
            "referenced companion models must copy beside the new design"
        );
        assert!(
            !dest_root
                .path()
                .join("companion-cad")
                .join("orphan")
                .join("unused.solidcraft")
                .exists(),
            "save as must not copy every file under companion-cad"
        );
        Ok(())
    }

    #[test]
    fn relocated_save_copies_step_sidecar_named_in_model_step_sidecar_field() -> Check {
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let model_rel = "companion-cad/design/pkg/pkg.solidcraft";
        let model_dir = source_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&model_dir).map_err(|e| e.to_string())?;
        let step_name = "named-body.step";
        let step_bytes = b"step-bytes-from-named-sidecar-field";
        std::fs::write(model_dir.join(step_name), step_bytes).map_err(|e| e.to_string())?;
        let stub = json!({
            "format": COMPANION_FORMAT_STAMP,
            "name": "pkg",
            "units": "mm",
            "metadata": {
                COMPANION_METADATA_KEY: {
                    "schema": COMPANION_SCHEMA,
                    "kind": "footprint_body",
                    "step_sidecar": step_name,
                    "body_id": "body-1",
                }
            }
        });
        let stub_bytes = serde_json::to_vec(&stub).map_err(|e| e.to_string())?;
        std::fs::write(model_dir.join("pkg.solidcraft"), &stub_bytes).map_err(|e| e.to_string())?;
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        copy_companion_folder_for_relocated_save(&project, &previous, &new_design)?;
        let copied = dest_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg")
            .join(step_name);
        let bytes = std::fs::read(&copied).map_err(|e| e.to_string())?;
        assert_eq!(
            bytes.as_slice(),
            step_bytes,
            "Save As must copy a STEP sidecar named in step_sidecar metadata"
        );
        Ok(())
    }

    #[test]
    fn relocated_save_copies_default_named_step_sidecar() -> Check {
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let model_rel = "companion-cad/design/pkg/pkg.solidcraft";
        let model_dir = source_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&model_dir).map_err(|e| e.to_string())?;
        std::fs::write(
            model_dir.join("pkg.solidcraft"),
            b"stub-without-step-sidecar-metadata",
        )
        .map_err(|e| e.to_string())?;
        let step_bytes = b"step-bytes-from-default-pkg-step";
        std::fs::write(model_dir.join("pkg.step"), step_bytes).map_err(|e| e.to_string())?;
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        copy_companion_folder_for_relocated_save(&project, &previous, &new_design)?;
        let copied = dest_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg")
            .join("pkg.step");
        let bytes = std::fs::read(&copied).map_err(|e| e.to_string())?;
        assert_eq!(
            bytes.as_slice(),
            step_bytes,
            "Save As must copy the default stem.step sidecar beside a companion model"
        );
        Ok(())
    }

    #[test]
    fn relocated_save_refuses_companion_model_path_that_escapes_with_parent_dir() -> Check {
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let outside = source_root.path().join("outside.secret");
        std::fs::write(&outside, b"private").map_err(|e| e.to_string())?;
        let model_rel = "companion-cad/../outside.secret";
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        match copy_companion_folder_for_relocated_save(&project, &previous, &new_design) {
            Err(message) => {
                assert!(
                    message.contains("companion-cad folder"),
                    "escape guard fired: {message}"
                );
            }
            Ok(_) => return Err("expected refusal when a model path escapes companion-cad".into()),
        }
        assert!(
            !dest_root.path().join("outside.secret").exists(),
            "escape path must not create files outside the destination tree"
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn relocated_save_refuses_companion_file_that_symlinks_outside_the_folder() -> Check {
        use std::os::unix::fs::symlink;
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let outside = source_root.path().join("outside.secret");
        std::fs::write(&outside, b"private").map_err(|e| e.to_string())?;
        let model_rel = "companion-cad/design/pkg/pkg.solidcraft";
        let model_dir = source_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&model_dir).map_err(|e| e.to_string())?;
        symlink(
            source_root.path().join("outside.secret"),
            model_dir.join("pkg.solidcraft"),
        )
        .map_err(|e| e.to_string())?;
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        match copy_companion_folder_for_relocated_save(&project, &previous, &new_design) {
            Err(message) => {
                assert!(
                    message.contains("companion-cad folder"),
                    "symlink escape guard fired: {message}"
                );
            }
            Ok(_) => {
                return Err(
                    "expected refusal when a companion file symlinks outside companion-cad".into(),
                );
            }
        }
        assert!(
            !dest_root.path().join("outside.secret").exists(),
            "symlink escape must not copy files into the destination tree"
        );
        Ok(())
    }

    #[test]
    fn relocated_save_writes_nothing_when_any_destination_file_already_differs() -> Check {
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let model_rel = "companion-cad/design/pkg/pkg.solidcraft";
        let src_model_dir = source_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&src_model_dir).map_err(|e| e.to_string())?;
        std::fs::write(
            src_model_dir.join("pkg.solidcraft"),
            b"stub-from-old-design",
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(src_model_dir.join("pkg.step"), b"step-from-old-design")
            .map_err(|e| e.to_string())?;
        let dst_model_dir = dest_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&dst_model_dir).map_err(|e| e.to_string())?;
        std::fs::write(dst_model_dir.join("pkg.step"), b"edited-elsewhere")
            .map_err(|e| e.to_string())?;
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        match copy_companion_folder_for_relocated_save(&project, &previous, &new_design) {
            Err(message) => {
                assert!(
                    message.contains("already differs"),
                    "overwrite guard fired: {message}"
                );
            }
            Ok(_) => {
                return Err("expected refusal when any destination companion file differs".into());
            }
        }
        assert!(
            !dest_root
                .path()
                .join("companion-cad")
                .join("design")
                .join("pkg")
                .join("pkg.solidcraft")
                .exists(),
            "a refused copy must not leave earlier companion files in the destination"
        );
        Ok(())
    }

    #[test]
    fn relocated_save_refuses_when_destination_sidecar_already_differs() -> Check {
        let source_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dest_root = tempfile::tempdir().map_err(|e| e.to_string())?;
        let model_rel = "companion-cad/design/pkg/pkg.solidcraft";
        let src_model_dir = source_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&src_model_dir).map_err(|e| e.to_string())?;
        std::fs::write(src_model_dir.join("pkg.solidcraft"), b"from-old-design")
            .map_err(|e| e.to_string())?;
        let dst_model_dir = dest_root
            .path()
            .join("companion-cad")
            .join("design")
            .join("pkg");
        std::fs::create_dir_all(&dst_model_dir).map_err(|e| e.to_string())?;
        std::fs::write(dst_model_dir.join("pkg.solidcraft"), b"edited-elsewhere")
            .map_err(|e| e.to_string())?;
        let previous = source_root.path().join("design.pcbcraft");
        let new_design = dest_root.path().join("design.pcbcraft");
        let project = project_with_companion_model_path(model_rel)?;
        match copy_companion_folder_for_relocated_save(&project, &previous, &new_design) {
            Err(message) => {
                assert!(
                    message.contains("already differs"),
                    "overwrite guard fired: {message}"
                );
            }
            Ok(_) => return Err("expected refusal when the destination sidecar differs".into()),
        }
        Ok(())
    }

    #[test]
    fn stub_sidecar_is_found_next_to_the_project() -> Check {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let step_path = dir.path().join("part.step");
        std::fs::write(&step_path, include_bytes!("../tests/fixtures/box.step"))
            .map_err(|e| e.to_string())?;
        let project_path = dir.path().join("part.solidcraft");
        let stub = json!({
            "format": COMPANION_FORMAT_STAMP,
            "name": "part",
            "units": "mm",
            "metadata": {
                COMPANION_METADATA_KEY: {
                    "schema": COMPANION_SCHEMA,
                    "kind": "footprint_body",
                    "step_sidecar": "part.step",
                    "body_id": "body-1",
                }
            }
        });
        let bytes = serde_json::to_vec(&stub).map_err(|e| e.to_string())?;
        std::fs::write(&project_path, &bytes).map_err(|e| e.to_string())?;
        let path = project_path.to_str().ok_or("path")?;
        let resolved = resolve_step_bytes(path, &bytes, None, None)?;
        assert!(resolved.starts_with(b"ISO-10303-21"));
        Ok(())
    }
}
