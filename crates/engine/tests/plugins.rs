use pcbcraft_doc::{Component, Net, Pin, Project};
use pcbcraft_engine::{Error, Session};
use pcbcraft_geom::Point;
use serde_json::json;
use std::path::{Path, PathBuf};

fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../plugin/tests/fixtures")
}

fn copy_example_registry(dir: &Path) -> Result<PathBuf, Error> {
    let registry = dir.join("registry");
    let plugin_dir = registry.join("example-pin-map");
    std::fs::create_dir_all(plugin_dir.join("templates"))
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let fixture = fixtures_root().join("example-pin-map");
    std::fs::copy(fixture.join("plugin.toml"), plugin_dir.join("plugin.toml"))
        .map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::copy(
        fixture.join("templates/pin-map.tsv.toml"),
        plugin_dir.join("templates/pin-map.tsv.toml"),
    )
    .map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(registry)
}

fn wired_project() -> Result<Project, Error> {
    let mut p = Project::default();
    for (id, name) in [(1_u64, "GND"), (2, "SIG")] {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
    }
    p.components.push(Component {
        sheet: 0,
        id: 10,
        reference: "R1".into(),
        value: "1k".into(),
        kind: "resistor".into(),
        position: Point::new(0.0, 0.0),
        rotation: 0.0,
        pins: vec![
            Pin {
                number: "1".into(),
                name: String::new(),
                offset: Point::new(-1.0, 0.0),
                net: Some(2),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
            Pin {
                number: "2".into(),
                name: String::new(),
                offset: Point::new(1.0, 0.0),
                net: Some(1),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
        ],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    });
    p.validate().map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(p)
}

#[test]
fn plugins_list_finds_the_example_manifest() -> Result<(), Error> {
    let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
    let registry = copy_example_registry(dir.path())?;
    let root_str = registry.to_string_lossy();
    let mut s = Session::default();
    let out = s.execute("plugins.list", json!({"root": root_str.as_ref()}), None)?;
    let plugins = out["result"]["plugins"]
        .as_array()
        .ok_or_else(|| Error::Invalid("plugins array".into()))?;
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["id"], "example-pin-map");
    assert_eq!(plugins[0]["approved"], false);
    assert!(
        plugins[0]["manifest_hash"]
            .as_str()
            .is_some_and(|h| h.starts_with("sha256:"))
    );
    Ok(())
}

#[test]
fn plugins_export_requires_approval_first() -> Result<(), Error> {
    let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
    let registry = copy_example_registry(dir.path())?;
    let root_str = registry.to_string_lossy();
    let mut s = Session::default();
    s.project = wired_project()?;
    let refused = s.execute(
        "plugins.export",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
            "template_id": "pin-map-tsv",
        }),
        None,
    );
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.to_string().contains("not approved")),
        "export must wait for approval: {refused:?}"
    );
    s.execute(
        "plugins.approve",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
        }),
        None,
    )?;
    let out = s.execute(
        "plugins.export",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
            "template_id": "pin-map-tsv",
        }),
        None,
    )?;
    assert!(
        out["result"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("SIG")),
        "approved export returns the pin map"
    );
    Ok(())
}

#[test]
fn plugins_export_requires_approval_again_after_manifest_change() -> Result<(), Error> {
    let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
    let registry = copy_example_registry(dir.path())?;
    let plugin_dir = registry.join("example-pin-map");
    let root_str = registry.to_string_lossy();
    let mut s = Session::default();
    s.project = wired_project()?;
    s.execute(
        "plugins.approve",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
        }),
        None,
    )?;
    let manifest_path = plugin_dir.join("plugin.toml");
    let mut text =
        std::fs::read_to_string(&manifest_path).map_err(|e| Error::Invalid(e.to_string()))?;
    text.push_str("\n# touched\n");
    std::fs::write(&manifest_path, text).map_err(|e| Error::Invalid(e.to_string()))?;
    let refused = s.execute(
        "plugins.export",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
            "template_id": "pin-map-tsv",
        }),
        None,
    );
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.to_string().contains("not approved")),
        "a changed manifest must be approved again: {refused:?}"
    );
    Ok(())
}

#[test]
fn plugins_export_requires_approval_again_after_template_change() -> Result<(), Error> {
    let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
    let registry = copy_example_registry(dir.path())?;
    let plugin_dir = registry.join("example-pin-map");
    let root_str = registry.to_string_lossy();
    let mut s = Session::default();
    s.project = wired_project()?;
    s.execute(
        "plugins.approve",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
        }),
        None,
    )?;
    let template_path = plugin_dir.join("templates/pin-map.tsv.toml");
    let mut text =
        std::fs::read_to_string(&template_path).map_err(|e| Error::Invalid(e.to_string()))?;
    text.push_str("\n# touched\n");
    std::fs::write(&template_path, text).map_err(|e| Error::Invalid(e.to_string()))?;
    let refused = s.execute(
        "plugins.export",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
            "template_id": "pin-map-tsv",
        }),
        None,
    );
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.to_string().contains("not approved")),
        "a changed export template must be approved again: {refused:?}"
    );
    Ok(())
}

#[test]
fn plugins_export_returns_text_without_changing_the_project() -> Result<(), Error> {
    let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
    let registry = copy_example_registry(dir.path())?;
    let root_str = registry.to_string_lossy();
    let mut s = Session::default();
    s.project = wired_project()?;
    s.execute(
        "plugins.approve",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
        }),
        None,
    )?;
    let rev = s.revision;
    let out = s.execute(
        "plugins.export",
        json!({
            "root": root_str.as_ref(),
            "plugin_id": "example-pin-map",
            "template_id": "pin-map-tsv",
        }),
        None,
    )?;
    assert_eq!(s.revision, rev);
    assert!(
        out["result"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("SIG"))
    );
    Ok(())
}
