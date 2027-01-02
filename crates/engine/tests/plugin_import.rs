//! Engine import path and the test import plugin share the SDK contract checks.
use pcbcraft_doc::Project;
use pcbcraft_engine::{Error, Session};
use pcbcraft_plugin_sdk::{
    ImportOutcome, ImportPlugin, ImportResultItem, PluginImportKind, PluginManifest,
    ProposedChange, check_import_plugin,
};
use serde_json::json;

static TEST_MANIFEST: PluginManifest = PluginManifest {
    id: "test-import",
    name: "Test import",
    version: "0.0.0",
    license: "MIT",
    description: "Contract harness only",
};

static TEST_KINDS: [PluginImportKind; 1] = [PluginImportKind {
    id: "demo",
    title: "Demo",
    summary: "Test harness",
    contract_truncated: b"{",
    contract_valid: br#"{"marker":"ok"}"#,
}];

struct TestImportPlugin;

impl ImportPlugin for TestImportPlugin {
    fn manifest(&self) -> &PluginManifest {
        &TEST_MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &TEST_KINDS
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "demo" {
            return Err(format!("unknown import kind {kind}"));
        }
        if bytes.len() > pcbcraft_plugin_sdk::MAX_IMPORT_INPUT_BYTES {
            return Err("input is too large".into());
        }
        if bytes.is_empty() || bytes == b"{" {
            return Err("input is too short to parse".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
        if text.contains("refuse") {
            return Ok(ImportOutcome::Changes(vec![
                ProposedChange {
                    command: "net.create".into(),
                    params_json: r#"{"name":"GOOD"}"#.into(),
                },
                ProposedChange {
                    command: "project.rename".into(),
                    params_json: r#"{"name":"Renamed"}"#.into(),
                },
            ]));
        }
        if text.contains("changes") {
            return Ok(ImportOutcome::Changes(vec![
                ProposedChange {
                    command: "net.create".into(),
                    params_json: r#"{"name":"A"}"#.into(),
                },
                ProposedChange {
                    command: "net.create".into(),
                    params_json: r#"{"name":"B"}"#.into(),
                },
            ]));
        }
        Ok(ImportOutcome::Results(vec![ImportResultItem {
            key: "echo".into(),
            value: text.into(),
        }]))
    }
}

#[test]
fn test_import_plugin_passes_contract() -> Result<(), String> {
    check_import_plugin(&TestImportPlugin, &Project::default())
}

#[test]
fn a_proposed_change_set_is_one_undo_step() -> Result<(), Error> {
    let plugin = TestImportPlugin;
    let outcome = plugin
        .import("demo", br#"{"mode":"changes"}"#, &Project::default())
        .map_err(Error::Invalid)?;
    let ImportOutcome::Changes(changes) = outcome else {
        return Err(Error::Invalid("expected proposed changes".into()));
    };
    let mut session = Session::default();
    session.apply_plugin_proposed_changes(&changes, None)?;
    assert_eq!(session.project.nets.len(), 2);
    session.undo()?;
    assert!(session.project.nets.is_empty());
    Ok(())
}

#[test]
fn one_refused_change_applies_nothing() -> Result<(), Error> {
    let plugin = TestImportPlugin;
    let outcome = plugin
        .import("demo", br#"{"mode":"refuse"}"#, &Project::default())
        .map_err(Error::Invalid)?;
    let ImportOutcome::Changes(changes) = outcome else {
        return Err(Error::Invalid("expected proposed changes".into()));
    };
    let mut session = Session::default();
    let initial_name = session.project.name.clone();
    let err = match session.apply_plugin_proposed_changes(&changes, None) {
        Ok(_) => {
            return Err(Error::Invalid(
                "disallowed engine command was accepted".into(),
            ));
        }
        Err(err) => err,
    };
    assert!(
        matches!(err, Error::Invalid(ref msg) if msg.contains("is not allowed")),
        "unexpected error: {err:?}"
    );
    assert!(session.project.nets.is_empty());
    assert_eq!(session.project.name, initial_name);
    // Confirm the refused command is a real engine command that succeeds outside the allow list.
    session.execute("project.rename", json!({"name": "Renamed"}), None)?;
    assert_eq!(session.project.name, "Renamed");
    Ok(())
}
