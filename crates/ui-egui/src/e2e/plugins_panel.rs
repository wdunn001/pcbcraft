//! Stories for plugin approval before export on the Manufacture tab.
use super::super::*;
use super::support::*;
use pcbcraft_doc::{Component, Net, Pin, Project};
use pcbcraft_geom::Point;
use std::path::PathBuf;

fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../plugin/tests/fixtures")
}

fn isolated_registry() -> Result<(tempfile::TempDir, PathBuf), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let registry = dir.path().join("registry");
    let plugin_dir = registry.join("example-pin-map");
    std::fs::create_dir_all(plugin_dir.join("templates")).map_err(|e| e.to_string())?;
    let fixture = fixtures_root().join("example-pin-map");
    std::fs::copy(fixture.join("plugin.toml"), plugin_dir.join("plugin.toml"))
        .map_err(|e| e.to_string())?;
    std::fs::copy(
        fixture.join("templates/pin-map.tsv.toml"),
        plugin_dir.join("templates/pin-map.tsv.toml"),
    )
    .map_err(|e| e.to_string())?;
    Ok((dir, registry))
}

fn isolated_registry_two_templates() -> Result<(tempfile::TempDir, PathBuf), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let registry = dir.path().join("registry");
    let plugin_dir = registry.join("example-pin-map");
    std::fs::create_dir_all(plugin_dir.join("templates")).map_err(|e| e.to_string())?;
    let fixture = fixtures_root().join("example-pin-map");
    std::fs::copy(
        fixture.join("templates/pin-map.tsv.toml"),
        plugin_dir.join("templates/pin-map.tsv.toml"),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        plugin_dir.join("templates/pin-map.csv.toml"),
        "schema = 1\nkind = \"pin_map\"\nescape = \"csv\"\nheader = \"net,reference,pin\\n\"\nrow = \"{net},{reference},{pin}\\n\"\nsort = \"net_then_reference\"\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        plugin_dir.join("plugin.toml"),
        r#"schema = 1
id = "example-pin-map"
name = "Example pin map export"
version = "0.1.0"
license = "GPL-3.0-or-later"

[[export_templates]]
id = "pin-map-tsv"
path = "templates/pin-map.tsv.toml"
description = "Tab-separated pin map for tooling"
output_name = "pin-map.tsv"

[[export_templates]]
id = "pin-map-csv"
path = "templates/pin-map.csv.toml"
description = "Comma-separated pin map for spreadsheets"
output_name = "pin-map.csv"
"#,
    )
    .map_err(|e| e.to_string())?;
    Ok((dir, registry))
}

fn wired_project() -> Project {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 2,
        name: "SIG".into(),
        ..Default::default()
    });
    p.components.push(Component {
        sheet: 0,
        id: 10,
        reference: "R1".into(),
        value: "1k".into(),
        kind: "resistor".into(),
        position: Point::new(0.0, 0.0),
        rotation: 0.0,
        pins: vec![Pin {
            number: "1".into(),
            name: String::new(),
            offset: Point::new(0.0, 0.0),
            net: Some(2),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        }],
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
    p
}

#[test]
fn a_newcomer_approves_a_plugin_before_exporting_its_template() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = wired_project();
    app.refresh();
    let out_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    app.make_dir = out_dir.path().to_string_lossy().into_owned();
    let (_registry_dir, registry) = isolated_registry()?;
    app.preferences.plugin_root = registry.to_string_lossy().into_owned();
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Plugin export")?,
        "the outputs list names plugin export"
    );
    authoring::tests::tap(&ctx, &mut app, "Refresh list")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Example pin map export")?,
        "the example plugin title is listed"
    );
    authoring::tests::tap(&ctx, &mut app, "Export template")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !out_dir.path().join("pin-map.tsv").exists(),
        "export without approval must not write a file"
    );
    authoring::tests::tap(&ctx, &mut app, "Approve plugin")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Approved for export")?,
        "approval is shown on the row"
    );
    authoring::tests::tap(&ctx, &mut app, "Export template")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        out_dir.path().join("pin-map.tsv").exists(),
        "after approval the template file is written: {}",
        app.message
    );
    Ok(())
}

fn plugin_export_button_center(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
) -> Result<egui::Pos2, String> {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == label
            {
                let center = text.pos + text.galley.size() / 2.0;
                if shape.clip_rect.contains(center) {
                    return Ok(center);
                }
            }
        }
    }
    Err(format!("the export button {label} is not visible"))
}

#[test]
fn a_newcomer_reads_why_plugin_export_is_disabled() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = wired_project();
    app.refresh();
    let (_registry_dir, registry) = isolated_registry()?;
    app.preferences.plugin_root = registry.to_string_lossy().into_owned();
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Refresh list")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let at = plugin_export_button_center(&ctx, &mut app, "Export template")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, at, "export stays off")?,
        "hovering the disabled export button explains that approval is required first"
    );
    Ok(())
}

/// Matches `description` in `crates/plugin/tests/fixtures/example-pin-map/plugin.toml`.
const EXAMPLE_PIN_MAP_TEMPLATE_DESCRIPTION: &str = "Tab-separated pin map for tooling";

#[test]
fn a_newcomer_reads_the_enabled_single_template_export_tooltip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = wired_project();
    app.refresh();
    let (_registry_dir, registry) = isolated_registry()?;
    app.preferences.plugin_root = registry.to_string_lossy().into_owned();
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Refresh list")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Approve plugin")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let at = plugin_export_button_center(&ctx, &mut app, "Export template")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, at, EXAMPLE_PIN_MAP_TEMPLATE_DESCRIPTION,)?,
        "hovering the enabled export button shows the template description from the manifest"
    );
    assert!(
        !paints_while_hovering(&ctx, &mut app, at, "export stays off")?,
        "the enabled single template export button must not show the blocked export tooltip"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_the_second_template_of_a_plugin() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = wired_project();
    app.refresh();
    let out_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    app.make_dir = out_dir.path().to_string_lossy().into_owned();
    let (_registry_dir, registry) = isolated_registry_two_templates()?;
    app.preferences.plugin_root = registry.to_string_lossy().into_owned();
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Refresh list")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Approve plugin")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Export Tab-separated pin map for tooling")?,
        "each multi-template export button says export and names the template"
    );
    assert!(
        paints_text(
            &ctx,
            &mut app,
            "Export Comma-separated pin map for spreadsheets"
        )?,
        "each multi-template export button says export and names the template"
    );
    let tsv_at = plugin_export_button_center(
        &ctx,
        &mut app,
        "Export Tab-separated pin map for tooling",
    )?;
    assert!(
        paints_while_hovering(&ctx, &mut app, tsv_at, "pin-map.tsv")?,
        "hovering the first export button names the template output file in its tooltip"
    );
    let csv_at = plugin_export_button_center(
        &ctx,
        &mut app,
        "Export Comma-separated pin map for spreadsheets",
    )?;
    assert!(
        paints_while_hovering(&ctx, &mut app, csv_at, "pin-map.csv")?,
        "hovering the second export button names the template output file in its tooltip"
    );
    authoring::tests::tap(
        &ctx,
        &mut app,
        "Export Comma-separated pin map for spreadsheets",
    )?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        out_dir.path().join("pin-map.csv").exists(),
        "the second template output is written: {}",
        app.message
    );
    assert!(
        !out_dir.path().join("pin-map.tsv").exists(),
        "the first template file must not be written when only the second is exported"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_what_a_named_export_button_writes() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = wired_project();
    app.refresh();
    let (_registry_dir, registry) = isolated_registry_two_templates()?;
    app.preferences.plugin_root = registry.to_string_lossy().into_owned();
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Refresh list")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Approve plugin")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let at = plugin_export_button_center(
        &ctx,
        &mut app,
        "Export Comma-separated pin map for spreadsheets",
    )?;
    assert!(
        paints_while_hovering(&ctx, &mut app, at, "pin-map.csv")?,
        "hovering a multi-template export button must name the output file, not repeat the label"
    );
    Ok(())
}

fn manufacture_plugins_panel_with_registry(
    registry: PathBuf,
) -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = wired_project();
    app.refresh();
    app.preferences.plugin_root = registry.to_string_lossy().into_owned();
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Refresh list")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    Ok((ctx, app))
}

#[test]
fn export_helper_accepts_button_label_argument() -> Result<(), String> {
    let (_registry_dir, registry) = isolated_registry()?;
    let (ctx, mut app) = manufacture_plugins_panel_with_registry(registry)?;
    let missing = plugin_export_button_center(&ctx, &mut app, "Export missing label");
    assert_eq!(
        missing,
        Err("the export button Export missing label is not visible".to_string()),
        "a wrong label must name that label in the error"
    );
    plugin_export_button_center(&ctx, &mut app, "Export template")?;
    Ok(())
}

#[test]
fn single_template_story_uses_shared_export_helper() -> Result<(), String> {
    let (_registry_dir, registry) = isolated_registry()?;
    let (ctx, mut app) = manufacture_plugins_panel_with_registry(registry)?;
    let at = plugin_export_button_center(&ctx, &mut app, "Export template")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, at, "export stays off")?,
        "the shared helper must find the single template export control"
    );
    Ok(())
}

#[test]
fn named_export_button_story_uses_shared_export_helper() -> Result<(), String> {
    let (_registry_dir, registry) = isolated_registry_two_templates()?;
    let (ctx, mut app) = manufacture_plugins_panel_with_registry(registry)?;
    authoring::tests::tap(&ctx, &mut app, "Approve plugin")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let label = "Export Comma-separated pin map for spreadsheets";
    let at = plugin_export_button_center(&ctx, &mut app, label)?;
    assert!(
        paints_while_hovering(&ctx, &mut app, at, "pin-map.csv")?,
        "the shared helper must find a named template export control"
    );
    Ok(())
}

#[test]
fn existing_plugins_panel_stories_still_pass() -> Result<(), String> {
    let (_one_dir, one_registry) = isolated_registry()?;
    let (ctx, mut app) = manufacture_plugins_panel_with_registry(one_registry)?;
    plugin_export_button_center(&ctx, &mut app, "Export template")?;
    authoring::tests::tap(&ctx, &mut app, "Approve plugin")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    plugin_export_button_center(&ctx, &mut app, "Export template")?;

    let (_two_dir, two_registry) = isolated_registry_two_templates()?;
    let (ctx, mut app) = manufacture_plugins_panel_with_registry(two_registry)?;
    authoring::tests::tap(&ctx, &mut app, "Approve plugin")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    plugin_export_button_center(
        &ctx,
        &mut app,
        "Export Tab-separated pin map for tooling",
    )?;
    plugin_export_button_center(
        &ctx,
        &mut app,
        "Export Comma-separated pin map for spreadsheets",
    )?;
    Ok(())
}
