//! Engine command `library.footprint.export_body_step` (issue #104).
use pcbcraft_engine::{Error, Session};
use serde_json::json;
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "pcbcraft-export-body-step-{tag}-{}",
        std::process::id()
    ))
}

fn generate_chip(s: &mut Session, name: &str) -> Result<(), Error> {
    s.execute(
        "library.footprint.generate",
        json!({
            "family": "chip_2terminal",
            "name": name,
            "pitch": 1.0,
            "pin_count": 2,
            "body_x": 2.0,
            "body_y": 1.25,
            "body_z": 0.5
        }),
        None,
    )?;
    Ok(())
}

fn generate_qfn(s: &mut Session, name: &str) -> Result<(), Error> {
    s.execute(
        "library.footprint.generate",
        json!({
            "family": "qfn",
            "name": name,
            "pitch": 0.5,
            "pin_count": 16,
            "body_x": 3.0,
            "body_y": 3.0,
            "body_z": 0.9,
            "thermal": true
        }),
        None,
    )?;
    Ok(())
}

#[test]
fn exports_a_parametric_body_as_step() -> Result<(), Error> {
    let mut s = Session::default();
    let directory = scratch("ok");
    std::fs::create_dir_all(&directory).map_err(|e| Error::Invalid(e.to_string()))?;
    generate_chip(&mut s, "R_0603_step")?;
    generate_qfn(&mut s, "QFN16_EP_step")?;
    let revision = s.revision;
    let history = s.inspect()["history"]["undo"]
        .as_u64()
        .ok_or_else(|| Error::Invalid("undo count missing".into()))?;
    let project_before = s.project.clone();
    for name in ["R_0603_step", "QFN16_EP_step"] {
        let result = s.execute(
            "library.footprint.export_body_step",
            json!({"name": name, "directory": directory.to_string_lossy()}),
            None,
        )?["result"]
            .clone();
        let file = result["file"]
            .as_str()
            .ok_or_else(|| Error::Invalid("file name missing".into()))?;
        let path = directory.join(file);
        assert!(path.exists(), "STEP file missing for {name}");
        let text = std::fs::read_to_string(&path).map_err(|e| Error::Invalid(e.to_string()))?;
        assert!(!text.is_empty(), "STEP file empty for {name}");
        assert!(
            text.starts_with("ISO-10303-21;"),
            "STEP header missing for {name}"
        );
    }
    assert_eq!(s.revision, revision);
    assert_eq!(
        s.inspect()["history"]["undo"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("undo count missing".into()))?,
        history
    );
    assert_eq!(s.project, project_before);
    std::fs::remove_dir_all(&directory).map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(())
}

#[test]
fn export_body_step_refuses_an_unknown_footprint() -> Result<(), Error> {
    let mut s = Session::default();
    let directory = scratch("refuse");
    std::fs::create_dir_all(&directory).map_err(|e| Error::Invalid(e.to_string()))?;
    let revision = s.revision;
    let refused = s.execute(
        "library.footprint.export_body_step",
        json!({"name": "NoSuchFootprint", "directory": directory.to_string_lossy()}),
        None,
    );
    assert!(refused.is_err(), "unknown footprint must be refused");
    assert!(
        std::fs::read_dir(&directory)
            .map_err(|e| Error::Invalid(e.to_string()))?
            .next()
            .is_none(),
        "refused export must write nothing"
    );
    assert_eq!(s.revision, revision);
    std::fs::remove_dir_all(&directory).map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(())
}
