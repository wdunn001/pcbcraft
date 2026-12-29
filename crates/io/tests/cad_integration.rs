//! Companion CAD import, export and cache behaviour for issue #375.
use pcbcraft_doc::{Component, Footprint, Layer, LibraryFootprint, Pad, Pin, Project};
use pcbcraft_geom::Point;
use pcbcraft_io::{
    ImportCache, MeshLayers, ModelLookup, SolidcraftLayers, board_mesh, companion_model_cache_key,
    load_model_with_part, model_cache_key_solidcraft_path, model_reference, solidcraft_board,
    source_digest, write_footprint_body,
};
use pcbcraft_library::{FootprintDefinition, FootprintPad};
use serde_json::Value;
use std::path::Path;

type Check = Result<(), String>;

fn model_cache_ready(
    cache: &pcbcraft_io::ModelCache,
    path: &str,
    cad_part: Option<&str>,
) -> Result<std::sync::Arc<pcbcraft_io::LoadedModel>, String> {
    use std::thread;
    use std::time::Duration;
    for _ in 0..2000 {
        match cache.lookup(path, cad_part) {
            ModelLookup::Ready(mesh) => return Ok(mesh),
            ModelLookup::Failed(reason) => return Err(reason),
            ModelLookup::Loading => thread::sleep(Duration::from_millis(5)),
        }
    }
    Err("model cache lookup did not finish in time".into())
}

fn smd_pad(number: &str, x: f64, y: f64, width: f64, height: f64) -> FootprintPad {
    FootprintPad {
        number: number.into(),
        pad_type: "smd".into(),
        shape: "rect".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(width, height),
        layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn resistor_footprint() -> FootprintDefinition {
    FootprintDefinition {
        name: "R0603".into(),
        pads: vec![
            smd_pad("1", -0.45, 0.0, 0.55, 0.6),
            smd_pad("2", 0.45, 0.0, 0.55, 0.6),
        ],
        ..Default::default()
    }
}

fn footprint_pads(def: &FootprintDefinition) -> Vec<Pad> {
    def.pads
        .iter()
        .map(|p| Pad {
            number: p.number.clone(),
            offset: p.position,
            diameter: p.size.x.min(p.size.y),
            net: None,
            castellated: None,
            geometry: Some(p.clone()),
        })
        .collect()
}

fn mini_board_project() -> Result<Project, String> {
    let def = resistor_footprint();
    def.validate().map_err(|e| e.to_string())?;
    let pads = footprint_pads(&def);
    let mut project = Project {
        name: "mini".into(),
        ..Project::default()
    };
    project.components.push(Component {
        sheet: 0,
        id: 1,
        reference: "R1".into(),
        value: "1k".into(),
        kind: "library".into(),
        position: Point::new(20.0, 20.0),
        rotation: 0.0,
        pins: ["1", "2"]
            .iter()
            .map(|number| Pin {
                number: (*number).into(),
                ..Default::default()
            })
            .collect(),
        units: vec![],
        library_symbol: None,
        library_footprint: Some(LibraryFootprint {
            library: "Test".into(),
            definition: def,
        }),
        fields: vec![],
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    });
    project.board.footprints.push(Footprint {
        id: 2,
        component: 1,
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        locked: None,
        side: Some(Layer::Front),
        pads,
        preserved: Default::default(),
    });
    Ok(project)
}

#[test]
fn a_newcomer_imports_a_cad_part_as_3d_model() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let def = resistor_footprint();
    def.validate().map_err(|e| e.to_string())?;
    let body_id = "import-body";
    let (project, _step) =
        write_footprint_body(&def, dir.path(), "pkg", body_id, 1.0).map_err(|e| e.to_string())?;
    let bytes = std::fs::read(&project).map_err(|e| e.to_string())?;
    let path = project.to_str().ok_or("path")?;
    let model = load_model_with_part(path, &bytes, None).map_err(|e| e.0)?;
    let integrity = pcbcraft_io::companion_integrity_hash(&bytes).map_err(|e| e.to_string())?;
    let stub = pcbcraft_io::parse_stub(&bytes).map_err(|e| e.to_string())?;
    assert_eq!(
        stub.content_sha256.as_deref(),
        Some(integrity.as_str()),
        "exported stub integrity matches on disk"
    );
    assert!(
        !model.indices.is_empty(),
        "companion stub loads STEP geometry"
    );
    assert_eq!(
        model.triangle_materials.len(),
        model.indices.len() / 3,
        "triangles carry material ids"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_a_component_to_cad_app() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_export".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let directory = dir.path().to_str().ok_or("dir")?;
    let out = session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_export",
                "directory": directory,
                "base_name": "pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let path = out
        .pointer("/result/path")
        .and_then(Value::as_str)
        .ok_or("export path")?;
    let stub_text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let design = pcbcraft_io::read_solidcraft_json(&stub_text).map_err(|e| e.to_string())?;
    assert_eq!(
        design.format,
        pcbcraft_io::COMPANION_FORMAT_STAMP,
        "export writes a SolidCraft-format stamp"
    );
    assert_eq!(design.name, "pkg");
    let doc: Value = serde_json::from_str(&stub_text).map_err(|e| e.to_string())?;
    let frame = doc["metadata"]["org.pcbcraft"]["frame"]
        .as_str()
        .ok_or("pad-plane frame missing")?;
    assert_eq!(frame, "footprint_pad_plane");
    let step = dir.path().join("pkg.step");
    assert!(step.is_file(), "STEP sidecar is written beside the stub");
    let bytes = stub_text.as_bytes();
    assert!(
        pcbcraft_io::is_companion_interop_stub(bytes),
        "fresh export remains an interop stub until the CAD app adds geometry"
    );
    let model = load_model_with_part(path, bytes, Some("pkg")).map_err(|e| e.0)?;
    assert!(
        !model.indices.is_empty(),
        "export command attaches loadable companion geometry"
    );
    Ok(())
}

// Board hand-off here exercises the existing native `solidcraft_board` export; this PR wires
// footprint companion projects in the Library UI rather than a new board command.
#[test]
fn a_newcomer_exports_board_artifact_to_cad_app() -> Check {
    let project = mini_board_project()?;
    let mesh = board_mesh(&project, MeshLayers::default()).map_err(|e| e.to_string())?;
    let text = solidcraft_board(&project, &mesh, SolidcraftLayers::default())
        .map_err(|e| e.to_string())?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let components = doc["components"].as_array().ok_or("components missing")?;
    let occurrences = doc["occurrences"].as_array().ok_or("occurrences missing")?;
    assert!(
        !components.is_empty() && !occurrences.is_empty(),
        "board export lists part definitions and placements"
    );
    assert_eq!(
        components.len(),
        occurrences.len(),
        "each component has a placement"
    );
    Ok(())
}

#[test]
fn a_newcomer_loads_board_export_as_native_solidcraft() -> Check {
    let project = mini_board_project()?;
    let mesh = board_mesh(&project, MeshLayers::default()).map_err(|e| e.to_string())?;
    let text = solidcraft_board(&project, &mesh, SolidcraftLayers::default())
        .map_err(|e| e.to_string())?;
    let bytes = text.as_bytes();
    assert!(
        !pcbcraft_io::is_companion_interop_stub(bytes),
        "board export is a native design, not a footprint stub"
    );
    let loaded = load_model_with_part("board.solidcraft", bytes, None).map_err(|e| e.0)?;
    assert!(
        !loaded.indices.is_empty(),
        "board export loads through the native SolidCraft reader"
    );
    Ok(())
}

#[test]
fn a_newcomer_reimports_part_keeps_alignment() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut def = resistor_footprint();
    def.validate().map_err(|e| e.to_string())?;
    let body_id = "stable-body";
    let (project, _) =
        write_footprint_body(&def, dir.path(), "pkg", body_id, 1.0).map_err(|e| e.to_string())?;
    let path = project.to_str().ok_or("path")?;
    let mut model = model_reference(path, body_id, Some("pkg"));
    model.offset = [1.5, -0.5, 0.25];
    model.rotate = [0.0, 0.0, 90.0];
    let bytes = std::fs::read(&project).map_err(|e| e.to_string())?;
    let body_id_on_disk = pcbcraft_io::parse_stub(&bytes)
        .map_err(|e| e.to_string())?
        .body_id
        .ok_or("export writes a body id into the stub")?;
    assert_eq!(body_id_on_disk, body_id, "stub body id matches the export");
    let before_edit = load_model_with_part(path, &bytes, Some("pkg")).map_err(|e| e.0)?;
    let key_a = companion_model_cache_key(path, &bytes, None);
    let step_path = dir.path().join("pkg.step");
    std::fs::write(
        &step_path,
        include_bytes!("../tests/fixtures/offset_box.step"),
    )
    .map_err(|e| e.to_string())?;
    let bytes_b = std::fs::read(&project).map_err(|e| e.to_string())?;
    let key_b = companion_model_cache_key(path, &bytes_b, None);
    assert_ne!(
        key_a, key_b,
        "changing the STEP sidecar changes the model cache key"
    );
    let mut session = pcbcraft_engine::Session::default();
    def.name = "R_align".into();
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.set_model",
            serde_json::json!({
                "name": "R_align",
                "path": path,
                "offset": model.offset,
                "rotate": model.rotate,
                "scale": model.scale,
                "body_id": body_id_on_disk,
                "cad_part": "pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let reload = session
        .execute(
            "library.footprint.reimport_companion_cad",
            serde_json::json!({"name": "R_align"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    assert_eq!(
        reload.pointer("/result/reload").and_then(Value::as_bool),
        Some(true),
        "reimport asks the 3D view to reload geometry"
    );
    let bytes_after = std::fs::read(&project).map_err(|e| e.to_string())?;
    let integrity_after =
        pcbcraft_io::companion_integrity_hash(&bytes_after).map_err(|e| e.to_string())?;
    let stub_after = pcbcraft_io::parse_stub(&bytes_after).map_err(|e| e.to_string())?;
    assert_eq!(
        stub_after.content_sha256.as_deref(),
        Some(integrity_after.as_str()),
        "reimport restamps companion integrity after a STEP edit"
    );
    let stub_before_edit = pcbcraft_io::parse_stub(&bytes).map_err(|e| e.to_string())?;
    let body_id_before_edit = stub_before_edit
        .body_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .ok_or("export writes a body id into the stub before any STEP edit")?;
    assert_eq!(
        stub_after.body_id.as_deref(),
        Some(body_id_before_edit),
        "reimport keeps the stable body id in the on-disk stub"
    );
    let stored = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_align")
        .and_then(|f| f.model.as_ref())
        .ok_or("model kept after reimport")?;
    assert_eq!(
        stored.body_id.as_deref(),
        stub_after.body_id.as_deref(),
        "project model body id matches the restamped stub"
    );
    assert_eq!(stored.offset, [1.5, -0.5, 0.25]);
    assert_eq!(stored.rotate[2], 90.0);
    let reloaded = load_model_with_part(path, &bytes_after, Some("pkg")).map_err(|e| e.0)?;
    let stub_after_reimport = pcbcraft_io::parse_stub(&bytes_after).map_err(|e| e.to_string())?;
    let want_step = stub_after_reimport
        .step_sha256
        .ok_or("step hash after restamp")?;
    let on_disk_step =
        pcbcraft_io::content_sha256_hex(&std::fs::read(&step_path).map_err(|e| e.to_string())?);
    assert_eq!(
        want_step, on_disk_step,
        "reimport records the edited STEP digest in the stub"
    );
    assert_ne!(
        before_edit.positions, reloaded.positions,
        "reimport loads geometry from the edited STEP sidecar"
    );
    Ok(())
}

#[test]
fn a_newcomer_reimport_keeps_embedded_mesh_when_the_sidecar_is_missing() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut def = resistor_footprint();
    def.validate().map_err(|e| e.to_string())?;
    let (project, _) =
        write_footprint_body(&def, dir.path(), "pkg", "body", 1.0).map_err(|e| e.to_string())?;
    let path = project.to_str().ok_or("path")?;
    let step_path = dir.path().join("pkg.step");
    let mut session = pcbcraft_engine::Session::default();
    def.name = "R_sidecar".into();
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.set_model",
            serde_json::json!({
                "name": "R_sidecar",
                "path": path,
                "body_id": "body",
                "cad_part": "pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.embed_model",
            serde_json::json!({"name": "R_sidecar"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    std::fs::remove_file(&step_path).map_err(|e| e.to_string())?;
    let err = session
        .execute(
            "library.footprint.reimport_companion_cad",
            serde_json::json!({"name": "R_sidecar"}),
            None,
        )
        .map_err(|e| e.to_string())
        .err()
        .ok_or("reimport should fail without a STEP sidecar")?;
    assert!(
        err.contains("could not be loaded"),
        "reimport reports the missing geometry: {err}"
    );
    let stored = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_sidecar")
        .and_then(|f| f.model.as_ref())
        .ok_or("model missing after failed reimport")?;
    assert!(
        !stored.embedded.is_empty(),
        "a failed reimport keeps the embedded copy on the footprint"
    );
    Ok(())
}

#[test]
fn a_newcomer_reimport_refreshes_embedded_companion_mesh() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut def = resistor_footprint();
    def.validate().map_err(|e| e.to_string())?;
    let (project, _) =
        write_footprint_body(&def, dir.path(), "pkg", "body", 1.0).map_err(|e| e.to_string())?;
    let path = project.to_str().ok_or("path")?;
    let step_path = dir.path().join("pkg.step");
    let before_embed = load_model_with_part(
        path,
        &std::fs::read(&project).map_err(|e| e.to_string())?,
        Some("pkg"),
    )
    .map_err(|e| e.0)?;
    let mut session = pcbcraft_engine::Session::default();
    def.name = "R_embed".into();
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.set_model",
            serde_json::json!({
                "name": "R_embed",
                "path": path,
                "body_id": "body",
                "cad_part": "pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.embed_model",
            serde_json::json!({"name": "R_embed"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let embedded = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_embed")
        .and_then(|f| f.model.as_ref())
        .ok_or("model missing after embed")?;
    assert!(
        !embedded.embedded.is_empty(),
        "embed stores a compact copy on the footprint"
    );
    std::fs::write(
        &step_path,
        include_bytes!("../tests/fixtures/offset_box.step"),
    )
    .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.reimport_companion_cad",
            serde_json::json!({"name": "R_embed"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let stored = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_embed")
        .and_then(|f| f.model.as_ref())
        .ok_or("model missing after reimport")?;
    assert!(
        !stored.embedded.is_empty(),
        "reimport re-embeds geometry from the edited STEP sidecar"
    );
    let bytes_after = std::fs::read(&project).map_err(|e| e.to_string())?;
    let reloaded = load_model_with_part(path, &bytes_after, Some("pkg")).map_err(|e| e.0)?;
    assert_ne!(
        before_embed.positions, reloaded.positions,
        "reimport picks up geometry from the edited STEP sidecar"
    );
    let decoded = pcbcraft_io::decode_compact_base64(&stored.embedded).map_err(|e| e.0)?;
    assert_eq!(
        decoded.positions, reloaded.positions,
        "the embedded copy matches the fresh sidecar geometry"
    );
    Ok(())
}

#[test]
fn a_newcomer_model_cache_loads_geometry_when_a_sidecar_appears() -> Check {
    use pcbcraft_io::{
        COMPANION_FORMAT_STAMP, COMPANION_METADATA_KEY, COMPANION_SCHEMA, ModelCache,
    };
    use serde_json::json;

    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let project_path = dir.path().join("wait.step.solidcraft");
    let stub = json!({
        "format": COMPANION_FORMAT_STAMP,
        "name": "wait",
        "units": "mm",
        "metadata": {
            COMPANION_METADATA_KEY: {
                "schema": COMPANION_SCHEMA,
                "kind": "footprint_body",
                "step_sidecar": "wait.step",
                "body_id": "body-1",
                "frame": "footprint_pad_plane",
            }
        }
    });
    let bytes = serde_json::to_vec(&stub).map_err(|e| e.to_string())?;
    std::fs::write(&project_path, &bytes).map_err(|e| e.to_string())?;
    let path = project_path.to_str().ok_or("path")?;
    let cache = ModelCache::default();
    match model_cache_ready(&cache, path, None) {
        Ok(_) => return Err("lookup should fail before the STEP sidecar exists".into()),
        Err(reason) => {
            assert!(
                reason.contains("STEP") || reason.contains("sidecar"),
                "missing sidecar explains the failure: {reason}"
            );
        }
    }
    std::fs::write(
        dir.path().join("wait.step"),
        include_bytes!("../tests/fixtures/box.step"),
    )
    .map_err(|e| e.to_string())?;
    let mesh = model_cache_ready(&cache, path, None)?;
    assert!(
        !mesh.positions.is_empty(),
        "once the sidecar appears the cache loads triangles"
    );
    Ok(())
}

#[test]
fn a_newcomer_model_cache_reloads_after_a_step_sidecar_change() -> Check {
    use pcbcraft_io::ModelCache;

    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let def = resistor_footprint();
    def.validate().map_err(|e| e.to_string())?;
    let (project, _) =
        write_footprint_body(&def, dir.path(), "pkg", "body", 1.0).map_err(|e| e.to_string())?;
    let path = project.to_str().ok_or("path")?;
    let cache = ModelCache::default();
    let first = model_cache_ready(&cache, path, Some("pkg"))?;
    let step_path = dir.path().join("pkg.step");
    std::fs::write(
        &step_path,
        include_bytes!("../tests/fixtures/offset_box.step"),
    )
    .map_err(|e| e.to_string())?;
    let second = model_cache_ready(&cache, path, Some("pkg"))?;
    assert_ne!(
        first.positions, second.positions,
        "the model cache returns fresh geometry after a STEP sidecar edit"
    );
    Ok(())
}

#[test]
fn a_newcomer_reimports_native_solidcraft_without_restamping() -> Check {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/solidcraft/container_mesh.solidcraft");
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path_buf = dir.path().join("mesh.solidcraft");
    std::fs::copy(&fixture, &path_buf).map_err(|e| e.to_string())?;
    let path = path_buf.to_str().ok_or("path")?;
    let bytes = std::fs::read(&path_buf).map_err(|e| e.to_string())?;
    assert!(
        !pcbcraft_io::is_companion_interop_stub(&bytes),
        "the fixture is a native design, not an export stub"
    );
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_native".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.set_model",
            serde_json::json!({
                "name": "R_native",
                "path": path,
                "body_id": "native-body",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let before = std::fs::read(&path_buf).map_err(|e| e.to_string())?;
    let reload = session
        .execute(
            "library.footprint.reimport_companion_cad",
            serde_json::json!({"name": "R_native"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    assert_eq!(
        reload.pointer("/result/reload").and_then(Value::as_bool),
        Some(true),
        "native companion path still asks for reload"
    );
    let after = std::fs::read(&path_buf).map_err(|e| e.to_string())?;
    assert_eq!(
        before, after,
        "reimport does not rewrite a native design file"
    );
    Ok(())
}

#[test]
fn a_newcomer_reimports_embedded_native_solidcraft_without_a_step_sidecar() -> Check {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/solidcraft/container_mesh.solidcraft");
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path_buf = dir.path().join("mesh.solidcraft");
    std::fs::copy(&fixture, &path_buf).map_err(|e| e.to_string())?;
    let path = path_buf.to_str().ok_or("path")?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_native_embed".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.set_model",
            serde_json::json!({
                "name": "R_native_embed",
                "path": path,
                "body_id": "native-body",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.embed_model",
            serde_json::json!({"name": "R_native_embed"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let before = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_native_embed")
        .and_then(|f| f.model.as_ref())
        .ok_or("model missing after embed")?;
    assert!(
        !before.embedded.is_empty(),
        "embed stores a compact copy on the footprint"
    );
    let before_positions = pcbcraft_io::decode_compact_base64(&before.embedded)
        .map_err(|e| e.0)?
        .positions;
    let other_fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/solidcraft/assembly_two_occurrences.solidcraft");
    std::fs::copy(&other_fixture, &path_buf).map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.reimport_companion_cad",
            serde_json::json!({"name": "R_native_embed"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let after = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_native_embed")
        .and_then(|f| f.model.as_ref())
        .ok_or("model missing after reimport")?;
    let bytes_after = std::fs::read(&path_buf).map_err(|e| e.to_string())?;
    let reloaded = pcbcraft_io::load_model_with_part(path, &bytes_after, None).map_err(|e| e.0)?;
    assert_ne!(
        before_positions, reloaded.positions,
        "reimport picks up geometry from the edited native design file"
    );
    let decoded = pcbcraft_io::decode_compact_base64(&after.embedded).map_err(|e| e.0)?;
    assert_eq!(
        decoded.positions, reloaded.positions,
        "the embedded copy matches the refreshed native geometry"
    );
    Ok(())
}

#[test]
fn a_newcomer_reimports_companion_cad_using_a_relative_path_and_design_folder() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let design_path = dir.path().join("design.pcbcraft");
    let design = design_path.to_str().ok_or("design path")?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_rel".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_rel",
                "directory": dir.path().to_str().ok_or("dir")?,
                "base_name": "R_rel_pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let absolute = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_rel")
        .and_then(|f| f.model.as_ref())
        .map(|m| m.path.clone())
        .ok_or("export attaches a model")?;
    let relative = Path::new(&absolute)
        .strip_prefix(dir.path())
        .map_err(|e| e.to_string())?
        .to_str()
        .ok_or("relative path")?
        .to_owned();
    session
        .execute(
            "library.footprint.link_companion_cad",
            serde_json::json!({
                "name": "R_rel",
                "path": relative,
                "body_id": "R_rel-body",
                "cad_part": "R_rel_pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let step_path = dir.path().join("R_rel_pkg.step");
    std::fs::write(
        &step_path,
        include_bytes!("../tests/fixtures/offset_box.step"),
    )
    .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.reimport_companion_cad",
            serde_json::json!({"name": "R_rel", "design_path": design}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let stub_bytes =
        std::fs::read(dir.path().join("R_rel_pkg.solidcraft")).map_err(|e| e.to_string())?;
    let stub = pcbcraft_io::parse_stub(&stub_bytes)?;
    let on_disk_step =
        pcbcraft_io::content_sha256_hex(&std::fs::read(&step_path).map_err(|e| e.to_string())?);
    assert_eq!(
        stub.step_sha256.as_deref(),
        Some(on_disk_step.as_str()),
        "reimport with a relative model path restamps the STEP digest"
    );
    Ok(())
}

#[test]
fn a_newcomer_embed_model_reads_a_folder_relative_companion_path() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let design_path = dir.path().join("design.pcbcraft");
    let design = design_path.to_str().ok_or("design path")?;
    std::fs::write(&design_path, b"{}").map_err(|e| e.to_string())?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_embed_rel".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let export_dir = dir
        .path()
        .join("companion-cad")
        .join("design")
        .join("R_embed_rel_pkg");
    std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_embed_rel",
                "directory": export_dir.to_str().ok_or("export dir")?,
                "base_name": "R_embed_rel_pkg",
                "design_path": design,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.embed_model",
            serde_json::json!({"name": "R_embed_rel", "design_path": design}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let stored = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_embed_rel")
        .and_then(|f| f.model.as_ref())
        .ok_or("export attaches a model")?;
    assert!(
        !stored.embedded.is_empty(),
        "embed_model resolves a folder-relative companion path against the saved design"
    );
    let relative = stored.path.clone();
    assert!(
        std::path::Path::new(&relative).is_relative(),
        "export stores a folder-relative path: {relative}"
    );
    session
        .execute(
            "library.footprint.embed_model",
            serde_json::json!({
                "name": "R_embed_rel", "path": relative, "design_path": design
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let after = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_embed_rel")
        .and_then(|f| f.model.as_ref())
        .ok_or("embed keeps the model")?;
    assert_eq!(
        after.path, relative,
        "embed_model must not replace a relative path with a local absolute one"
    );
    Ok(())
}

#[test]
fn a_newcomer_save_as_elsewhere_keeps_folder_relative_companion_models() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let design_path = dir.path().join("design.pcbcraft");
    let design = design_path.to_str().ok_or("design path")?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_save_as".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let export_dir = dir
        .path()
        .join("companion-cad")
        .join("design")
        .join("R_save_as_pkg");
    std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_save_as",
                "directory": export_dir.to_str().ok_or("export dir")?,
                "base_name": "R_save_as_pkg",
                "design_path": design,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    pcbcraft_io::save_project(&session.project, &design_path, None)?;
    let elsewhere = tempfile::tempdir().map_err(|e| e.to_string())?;
    let moved_path = elsewhere.path().join("moved.pcbcraft");
    pcbcraft_io::save_project(&session.project, &moved_path, Some(design_path.as_path()))?;
    let loaded = pcbcraft_io::load_for_open(&moved_path).map_err(|e| e.to_string())?;
    let model = loaded
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_save_as")
        .and_then(|f| f.model.as_ref())
        .ok_or("export keeps the companion model on the footprint")?;
    assert!(
        Path::new(&model.path).is_relative(),
        "save as keeps a folder-relative companion path: {}",
        model.path
    );
    let design_dir = moved_path.parent();
    let resolved = pcbcraft_io::resolve_model_path(&loaded, &model.path, None, design_dir);
    let bytes = std::fs::read(&resolved).map_err(|e| e.to_string())?;
    let mesh =
        load_model_with_part(&resolved, &bytes, model.cad_part.as_deref()).map_err(|e| e.0)?;
    assert!(
        !mesh.indices.is_empty(),
        "the companion model loads from the copied folder after save as"
    );
    Ok(())
}

#[test]
fn a_newcomer_companion_export_survives_moving_the_design_folder() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let design_path = dir.path().join("design.pcbcraft");
    let design = design_path.to_str().ok_or("design path")?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_move".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let export_dir = dir
        .path()
        .join("companion-cad")
        .join("design")
        .join("R_move_pkg");
    std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_move",
                "directory": export_dir.to_str().ok_or("export dir")?,
                "base_name": "R_move_pkg",
                "design_path": design,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let stored = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_move")
        .and_then(|f| f.model.as_ref())
        .ok_or("export attaches a model")?;
    assert!(
        !Path::new(&stored.path).is_absolute(),
        "export with a design path stores a folder-relative companion model path"
    );
    let moved = tempfile::tempdir().map_err(|e| e.to_string())?;
    let companion_src = dir.path().join("companion-cad");
    let companion_dst = moved.path().join("companion-cad");
    copy_dir_all(&companion_src, &companion_dst)?;
    let moved_design_path = moved.path().join("design.pcbcraft");
    std::fs::write(&moved_design_path, b"{}").map_err(|e| e.to_string())?;
    let moved_design = moved_design_path.to_str().ok_or("moved design path")?;
    session
        .execute(
            "library.footprint.reimport_companion_cad",
            serde_json::json!({"name": "R_move", "design_path": moved_design}),
            None,
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn copy_dir_all(from: &Path, to: &Path) -> Check {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(from).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_disk_cache_sees_a_changed_step_sidecar() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let def = resistor_footprint();
    def.validate().map_err(|e| e.to_string())?;
    let (project, _) =
        write_footprint_body(&def, dir.path(), "pkg", "body", 1.0).map_err(|e| e.to_string())?;
    let path = project.to_str().ok_or("path")?;
    let stub = std::fs::read(&project).map_err(|e| e.to_string())?;
    let cache = ImportCache::open(dir.path().join("models"));
    let before = model_cache_key_solidcraft_path(path, &stub, None);
    let first_mesh = cache
        .load_or_convert_part(path, &stub, None)
        .map_err(|e| e.0)?;
    let step_path = dir.path().join("pkg.step");
    std::fs::write(
        &step_path,
        include_bytes!("../tests/fixtures/offset_box.step"),
    )
    .map_err(|e| e.to_string())?;
    let after = model_cache_key_solidcraft_path(path, &stub, None);
    assert_ne!(
        before.content_digest, after.content_digest,
        "STEP edits change the import-cache lookup key"
    );
    let digest_before = source_digest(before.content_digest.unwrap_or_default().as_bytes());
    let digest_after = source_digest(after.content_digest.unwrap_or_default().as_bytes());
    assert_ne!(digest_before, digest_after);
    let second_mesh = cache
        .load_or_convert_part(path, &stub, None)
        .map_err(|e| e.0)?;
    assert_ne!(
        first_mesh.positions, second_mesh.positions,
        "the import cache returns fresh geometry after a STEP sidecar change"
    );
    Ok(())
}

#[test]
fn a_newcomer_replaces_model_with_cad_part() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_test".into();
    def.validate().map_err(|e| e.to_string())?;
    def.model = Some(pcbcraft_library::Model3D {
        path: "box.step".into(),
        offset: [2.0, 0.0, 0.0],
        scale: [1.0; 3],
        rotate: [0.0, 0.0, 45.0],
        raw_source: String::new(),
        embedded: String::new(),
        cad_part: None,
        body_id: None,
    });
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let directory = dir.path().to_str().ok_or("dir")?;
    let out = session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_test",
                "directory": directory,
                "base_name": "R_test_pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let path = out
        .pointer("/result/path")
        .and_then(Value::as_str)
        .ok_or("export path")?;
    assert!(Path::new(path).is_file());
    let stored = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_test")
        .and_then(|f| f.model.as_ref())
        .ok_or("model attached")?;
    assert!(pcbcraft_io::is_companion_project_path(&stored.path));
    assert!(stored.body_id.as_ref().is_some_and(|id| !id.is_empty()));
    assert_eq!(
        stored.offset, [0.0; 3],
        "replacing a plain file resets offset"
    );
    assert_eq!(
        stored.rotate, [0.0; 3],
        "replacing a plain file resets rotation"
    );
    let bytes = std::fs::read(&stored.path).map_err(|e| e.to_string())?;
    let loaded =
        load_model_with_part(&stored.path, &bytes, stored.cad_part.as_deref()).map_err(|e| e.0)?;
    assert!(
        !loaded.indices.is_empty(),
        "replace flow loads exported companion geometry"
    );
    Ok(())
}

#[test]
fn a_newcomer_links_an_attached_companion_stub_with_transform() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let def = resistor_footprint();
    def.validate().map_err(|e| e.to_string())?;
    let (project, _) = write_footprint_body(&def, dir.path(), "pkg", "link-body", 1.0)
        .map_err(|e| e.to_string())?;
    let path = project.to_str().ok_or("path")?;
    let mut session = pcbcraft_engine::Session::default();
    let mut fp = def.clone();
    fp.name = "R_link".into();
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": fp}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let want_offset = [0.25, -1.0, 0.5];
    let want_rotate = [0.0, 0.0, 45.0];
    session
        .execute(
            "library.footprint.link_companion_cad",
            serde_json::json!({
                "name": "R_link",
                "path": path,
                "body_id": "link-body",
                "cad_part": "pkg",
                "offset": want_offset,
                "rotate": want_rotate,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let stored = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_link")
        .and_then(|f| f.model.as_ref())
        .ok_or("link stores the model")?;
    assert_eq!(stored.offset, want_offset);
    assert_eq!(stored.rotate, want_rotate);
    let bytes = std::fs::read(&project).map_err(|e| e.to_string())?;
    let loaded = load_model_with_part(path, &bytes, Some("pkg")).map_err(|e| e.0)?;
    assert!(
        !loaded.indices.is_empty(),
        "link companion path loads STEP geometry"
    );
    Ok(())
}

#[test]
fn a_newcomer_reexporting_regenerates_step_when_pads_change() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_regen".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let directory = dir.path().to_str().ok_or("dir")?;
    session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_regen",
                "directory": directory,
                "base_name": "R_regen_pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let step_path = dir.path().join("R_regen_pkg.step");
    let step_before = std::fs::read(&step_path).map_err(|e| e.to_string())?;
    def.pads[0].position.x = 0.0;
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_regen",
                "directory": directory,
                "base_name": "R_regen_pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let step_after = std::fs::read(&step_path).map_err(|e| e.to_string())?;
    assert_ne!(
        step_before, step_after,
        "a footprint edit must regenerate the STEP sidecar without treating it as a CAD edit"
    );
    Ok(())
}

#[test]
fn a_newcomer_replace_refuses_when_export_files_survive_a_cad_stub_edit() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_guard".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let directory = dir.path().to_str().ok_or("dir")?;
    let base_name = "R_guard_pkg";
    let out = session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_guard",
                "directory": directory,
                "base_name": base_name,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let project_path = out
        .pointer("/result/path")
        .and_then(Value::as_str)
        .ok_or("export path")?;
    let mut value: Value =
        serde_json::from_slice(&std::fs::read(project_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    value
        .get_mut("metadata")
        .and_then(|m| m.get_mut(pcbcraft_io::COMPANION_METADATA_KEY))
        .and_then(Value::as_object_mut)
        .map(|meta| meta.insert("cad_part".into(), Value::String("edited".into())));
    std::fs::write(
        project_path,
        serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.clear_model",
            serde_json::json!({"name": "R_guard"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let err = session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_guard",
                "directory": directory,
                "base_name": base_name,
            }),
            None,
        )
        .err()
        .ok_or("replace must refuse when the stub was edited in the CAD app")?;
    let message = err.to_string();
    assert!(
        message.contains("edited in the CAD app"),
        "export guard message mentions the CAD edit: {message}"
    );
    Ok(())
}

#[test]
fn a_newcomer_reexporting_companion_keeps_alignment() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_keep".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let directory = dir.path().to_str().ok_or("dir")?;
    let base_name = "R_keep_pkg";
    let first = session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_keep",
                "directory": directory,
                "base_name": base_name,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let project_path = first
        .pointer("/result/path")
        .and_then(Value::as_str)
        .ok_or("export path")?;
    let first_stub =
        pcbcraft_io::parse_stub(&std::fs::read(project_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let body_id_first = first_stub
        .body_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .ok_or("first export stamps a body id in the stub")?;
    let attached = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_keep")
        .and_then(|f| f.model.as_ref())
        .ok_or("model attached")?;
    let want_offset = [1.0, -2.0, 0.5];
    let want_scale = [1.0, 1.0, 1.0];
    let want_rotate = [0.0, 0.0, 30.0];
    session
        .execute(
            "library.footprint.set_model",
            serde_json::json!({
                "name": "R_keep",
                "path": project_path,
                "offset": want_offset,
                "scale": want_scale,
                "rotate": want_rotate,
                "body_id": attached.body_id,
                "cad_part": attached.cad_part,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_keep",
                "directory": directory,
                "base_name": base_name,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let stored = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "R_keep")
        .and_then(|f| f.model.as_ref())
        .ok_or("model still attached")?;
    assert_eq!(
        stored.offset, want_offset,
        "re-export keeps companion offset"
    );
    assert_eq!(stored.scale, want_scale, "re-export keeps companion scale");
    assert_eq!(
        stored.rotate, want_rotate,
        "re-export keeps companion rotation"
    );
    let second_stub =
        pcbcraft_io::parse_stub(&std::fs::read(project_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    assert_eq!(
        second_stub.body_id.as_deref(),
        Some(body_id_first),
        "re-export keeps the stable body id in the on-disk stub"
    );
    assert_eq!(
        stored.body_id.as_deref(),
        Some(body_id_first),
        "re-export keeps the stable body id on the footprint model"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_companion_project_through_the_engine_command() -> Check {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut session = pcbcraft_engine::Session::default();
    let mut def = resistor_footprint();
    def.name = "R_open".into();
    def.validate().map_err(|e| e.to_string())?;
    session
        .execute(
            "library.footprint.upsert",
            serde_json::json!({"definition": def}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let directory = dir.path().to_str().ok_or("dir")?;
    let out = session
        .execute(
            "library.footprint.export_companion_cad",
            serde_json::json!({
                "name": "R_open",
                "directory": directory,
                "base_name": "R_open_pkg",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let absolute = out
        .pointer("/result/path")
        .and_then(Value::as_str)
        .ok_or("export path")?;
    let design_path = dir.path().join("design.pcbcraft");
    let design = design_path.to_str().ok_or("design path")?;
    let relative = Path::new(absolute)
        .strip_prefix(dir.path())
        .map_err(|e| e.to_string())?
        .to_str()
        .ok_or("relative companion path")?
        .to_owned();
    let marker = dir.path().join("companion-open-marker.txt");
    let launcher = dir.path().join("companion-open-launcher.sh");
    let marker_text = marker.to_string_lossy();
    std::fs::write(
        &launcher,
        format!("#!/bin/sh\nprintf '%s' \"$1\" > '{marker_text}'\n"),
    )
    .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let launcher_text = launcher.to_string_lossy().into_owned();
    struct LauncherGuard;
    impl Drop for LauncherGuard {
        fn drop(&mut self) {
            pcbcraft_engine::set_companion_cad_launcher_override(None);
        }
    }
    pcbcraft_engine::set_companion_cad_launcher_override(Some(launcher_text));
    let _launcher_guard = LauncherGuard;
    let revision = session.revision;
    let opened = session.execute(
        "library.companion.open_project",
        serde_json::json!({"path": relative, "design_path": design}),
        None,
    );
    let opened = opened.map_err(|e| e.to_string())?;
    assert_eq!(
        session.revision, revision,
        "opening a project in another app is not a design edit"
    );
    let resolved = opened
        .pointer("/result/path")
        .and_then(Value::as_str)
        .ok_or("open result path")?;
    assert_eq!(
        resolved, absolute,
        "open resolves a relative companion path against the saved design folder"
    );
    let mut recorded = String::new();
    for _ in 0..100 {
        if let Ok(text) = std::fs::read_to_string(&marker)
            && text == absolute
        {
            recorded = text;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert_eq!(
        recorded, absolute,
        "the companion launcher receives the resolved companion project path"
    );
    Ok(())
}
