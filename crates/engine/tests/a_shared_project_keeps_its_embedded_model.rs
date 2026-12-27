//! A project-library footprint keeps its embedded 3D model when the source file is gone.
//!
//! Exercises `library.footprint.embed_model`: convert once, store compact data on the
//! footprint, survive save and reopen, and still load in the mesh pass without the file.
//!
//! Rules:
//! - Use the shared STEP box fixture under `crates/io/tests/fixtures`.
//! - Refused commands must not advance revision or change the footprint model.
//!
//! Dependencies:
//! - `crates/engine/src/authoring.rs` - `library.footprint.embed_model`
//! - `crates/io/src/model_compact.rs` - compact encode and decode
//! - `crates/io/src/board_mesh.rs` - mesh build with preloaded embedded models

use pcbcraft_engine::{Error, Session};
use pcbcraft_io::{
    MeshLayers, ModelLookup, ModelStatus, board_mesh, decode_compact_base64, with_models,
};
use serde_json::json;
use std::path::PathBuf;

const FOOTPRINT: &str = "Embed_Box_FP";

fn box_step_bytes() -> &'static [u8] {
    include_bytes!("../../io/tests/fixtures/box.step")
}

fn write_temp_step() -> Result<(tempfile::TempDir, PathBuf), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("box.step");
    std::fs::write(&path, box_step_bytes()).map_err(|e| e.to_string())?;
    Ok((dir, path))
}

fn smd_pad(number: &str, x: f64) -> serde_json::Value {
    json!({
        "number": number,
        "pad_type": "smd",
        "shape": "rect",
        "position": {"x": x, "y": 0.0},
        "rotation": 0.0,
        "size": {"x": 1.0, "y": 1.2},
        "layers": ["F.Cu", "F.Mask", "F.Paste"],
        "drill": null,
        "roundrect_ratio": null,
        "raw_source": ""
    })
}

/// A two-pad footprint, so it can be assigned to a resistor.
fn upsert_footprint(s: &mut Session, name: &str) -> Result<(), Error> {
    s.execute(
        "library.footprint.upsert",
        json!({"definition": {
            "name": name,
            "description": "",
            "keywords": "",
            "pads": [smd_pad("1", -1.0), smd_pad("2", 1.0)],
            "graphics": [],
            "raw_source": "",
            "unsupported": [],
            "retained": []
        }}),
        None,
    )?;
    Ok(())
}

fn embedded_text(s: &Session, name: &str) -> Result<String, String> {
    s.project
        .library
        .footprints
        .iter()
        .find(|f| f.name == name)
        .and_then(|f| f.model.as_ref())
        .map(|m| m.embedded.clone())
        .filter(|e| !e.is_empty())
        .ok_or_else(|| format!("footprint {name} has no embedded model"))
}

#[test]
fn a_shared_project_keeps_its_embedded_model() -> Result<(), String> {
    let (_dir, model_path) = write_temp_step()?;
    let path = model_path.to_string_lossy().into_owned();

    let mut s = Session::default();
    upsert_footprint(&mut s, FOOTPRINT).map_err(|e| e.to_string())?;
    s.execute(
        "library.footprint.set_model",
        json!({"name": FOOTPRINT, "path": path}),
        None,
    )
    .map_err(|e| e.to_string())?;

    s.execute(
        "library.footprint.embed_model",
        json!({"name": FOOTPRINT}),
        None,
    )
    .map_err(|e| e.to_string())?;
    let embedded = embedded_text(&s, FOOTPRINT)?;
    let decoded = decode_compact_base64(&embedded).map_err(|e| e.0)?;
    assert!(
        decoded.indices.len() >= 36,
        "the box fixture should yield a solid mesh"
    );

    s.undo().map_err(|e| e.to_string())?;
    let after_undo = s
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == FOOTPRINT)
        .and_then(|f| f.model.as_ref())
        .map(|m| m.embedded.clone())
        .unwrap_or_default();
    assert!(
        after_undo.is_empty(),
        "one undo right after embed should clear the embedded compact model"
    );

    s.execute(
        "library.footprint.embed_model",
        json!({"name": FOOTPRINT}),
        None,
    )
    .map_err(|e| e.to_string())?;
    let embedded = embedded_text(&s, FOOTPRINT)?;
    assert_eq!(
        decode_compact_base64(&embedded).map_err(|e| e.0)?.indices,
        decoded.indices,
        "re-embed after undo should yield the same mesh"
    );

    let id = s
        .execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":10.0,"y":10.0}}),
            None,
        )
        .map_err(|e| e.to_string())?["result"]["id"]
        .as_u64()
        .ok_or("component id missing")?;
    s.execute("board.sync", json!({}), None)
        .map_err(|e| e.to_string())?;
    s.execute(
        "footprint.assign_custom",
        json!({"id": id, "name": FOOTPRINT}),
        None,
    )
    .map_err(|e| e.to_string())?;

    let saved = serde_json::to_string(&s.project).map_err(|e| e.to_string())?;
    std::fs::remove_file(&model_path).map_err(|e| e.to_string())?;
    assert!(
        !model_path.is_file(),
        "the source model file should be gone before reopen"
    );

    let reopened = pcbcraft_io::read_project(&saved)?;
    let again = reopened
        .library
        .footprints
        .iter()
        .find(|f| f.name == FOOTPRINT)
        .and_then(|f| f.model.as_ref())
        .and_then(|m| (!m.embedded.is_empty()).then(|| m.embedded.clone()))
        .ok_or("embedded model missing after reopen")?;
    assert_eq!(again, embedded, "embedded payload changed across save");

    let mut mesh = board_mesh(&reopened, MeshLayers::default())?;
    let lookup_ran = std::cell::Cell::new(false);
    let notes = with_models(&mut mesh, |_| {
        lookup_ran.set(true);
        ModelLookup::Failed("disk lookup must not run".into())
    });
    if lookup_ran.get() {
        return Err("embedded model should not hit disk lookup".into());
    }
    assert!(
        notes.iter().any(|(_, st)| *st == ModelStatus::Loaded),
        "the mesh pass should load the embedded model: {notes:?}"
    );
    Ok(())
}

#[test]
fn embed_model_refuses_a_missing_file() -> Result<(), String> {
    let mut s = Session::default();
    upsert_footprint(&mut s, FOOTPRINT).map_err(|e| e.to_string())?;

    let rev = s.revision;
    let err = s
        .execute(
            "library.footprint.embed_model",
            json!({"name": "No_such_footprint"}),
            None,
        )
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(err.contains("object not found"), "{err}");
    assert_eq!(
        s.revision, rev,
        "unknown footprint must not change revision"
    );

    s.execute(
        "library.footprint.set_model",
        json!({"name": FOOTPRINT, "path": "/no/such/box.step"}),
        None,
    )
    .map_err(|e| e.to_string())?;
    let rev = s.revision;
    let err = s
        .execute(
            "library.footprint.embed_model",
            json!({"name": FOOTPRINT}),
            None,
        )
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(err.contains("not found"), "{err}");
    assert_eq!(s.revision, rev, "missing file must not change revision");
    assert!(
        embedded_text(&s, FOOTPRINT).is_err(),
        "missing file must not write embedded data"
    );

    let long_path = format!("/x/{}.step", "a".repeat(1020));
    assert!(long_path.len() > 1024);
    let err = s
        .execute(
            "library.footprint.embed_model",
            json!({"name": FOOTPRINT, "path": long_path}),
            None,
        )
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(err.contains("1024"), "{err}");
    assert_eq!(s.revision, rev, "long path must not change revision");
    Ok(())
}
