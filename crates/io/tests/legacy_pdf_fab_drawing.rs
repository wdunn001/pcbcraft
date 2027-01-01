//! Legacy pdf output records at `board.pdf` upgrade once; user-chosen ones on format 5 stay.

use pcbcraft_doc::{Artifact, FORMAT_VERSION, OutputJob, Project};
use pcbcraft_io::{load_text_for_open, migrate_loaded_project, read_project};

#[test]
fn user_fab_drawing_at_board_pdf_survives_save_and_reload() -> Result<(), String> {
    let mut project = Project::default();
    project.output_jobs.push(OutputJob {
        name: "look".into(),
        kinds: vec!["pdf".into()],
    });
    project.artifacts.push(Artifact {
        id: 1,
        name: "Fab board pdf".into(),
        kind: "fab_drawing".into(),
        layers: vec![],
        settings: serde_json::json!({"view": "pcb"}),
        machine: None,
        path: "board.pdf".into(),
        generated_at_revision: None,
        generated_hash: None,
        job: Some("look".into()),
    });
    let text = serde_json::to_string(&project).map_err(|e| e.to_string())?;
    let reloaded = load_text_for_open(&text)?;
    assert_eq!(reloaded.artifacts.len(), 1);
    assert_eq!(reloaded.artifacts[0].kind, "fab_drawing");
    assert_eq!(reloaded.artifacts[0].path, "board.pdf");
    assert_eq!(reloaded.version, FORMAT_VERSION);
    reloaded.validate()?;
    Ok(())
}

#[test]
fn legacy_fab_drawing_at_board_pdf_migrates_to_package_on_v3_load() -> Result<(), String> {
    let mut project = Project {
        version: 3,
        ..Default::default()
    };
    project.output_jobs.push(OutputJob {
        name: "look".into(),
        kinds: vec!["pdf".into()],
    });
    project.artifacts.push(Artifact {
        id: 1,
        name: "look".into(),
        kind: "fab_drawing".into(),
        layers: vec![],
        settings: serde_json::Value::Object(Default::default()),
        machine: None,
        path: "board.pdf".into(),
        generated_at_revision: None,
        generated_hash: None,
        job: Some("look".into()),
    });
    let text = serde_json::to_string(&project).map_err(|e| e.to_string())?;
    let loaded = load_text_for_open(&text)?;
    assert_eq!(loaded.artifacts[0].kind, "package");
    assert_eq!(loaded.version, FORMAT_VERSION);
    loaded.validate()?;
    Ok(())
}

#[test]
fn legacy_fab_drawing_at_board_pdf_migrates_to_package_on_read_project() -> Result<(), String> {
    let mut project = Project {
        version: 3,
        ..Default::default()
    };
    project.output_jobs.push(OutputJob {
        name: "look".into(),
        kinds: vec!["pdf".into()],
    });
    project.artifacts.push(Artifact {
        id: 1,
        name: "look".into(),
        kind: "fab_drawing".into(),
        layers: vec![],
        settings: serde_json::Value::Object(Default::default()),
        machine: None,
        path: "board.pdf".into(),
        generated_at_revision: None,
        generated_hash: None,
        job: Some("look".into()),
    });
    // Format 4 files can still hold the legacy record: recovery raised old
    // designs to format 4 without rewriting it.
    for version in [3, 4] {
        project.version = version;
        let text = serde_json::to_string(&project).map_err(|e| e.to_string())?;
        for loaded in [read_project(&text)?, load_text_for_open(&text)?] {
            assert_eq!(loaded.artifacts[0].kind, "package", "format {version}");
            assert_eq!(loaded.version, FORMAT_VERSION);
        }
    }
    Ok(())
}

#[test]
fn migrate_loaded_project_at_v3_still_rewrites_fab_drawing_at_board_pdf() -> Result<(), String> {
    let mut project = Project {
        version: 3,
        ..Default::default()
    };
    project.output_jobs.push(OutputJob {
        name: "look".into(),
        kinds: vec!["pdf".into()],
    });
    project.artifacts.push(Artifact {
        id: 1,
        name: "look".into(),
        kind: "fab_drawing".into(),
        layers: vec![],
        settings: serde_json::Value::Object(Default::default()),
        machine: None,
        path: "board.pdf".into(),
        generated_at_revision: None,
        generated_hash: None,
        job: Some("look".into()),
    });
    migrate_loaded_project(&mut project, Some(3))?;
    assert_eq!(project.artifacts[0].kind, "package");
    Ok(())
}
