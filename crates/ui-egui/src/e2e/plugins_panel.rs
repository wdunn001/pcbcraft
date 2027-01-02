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

/// Two export templates whose descriptions sit just under the 256 byte manifest limit.
fn isolated_registry_long_descriptions()
-> Result<(tempfile::TempDir, PathBuf, String, String), String> {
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
    let long_a = description_bytes_near_limit("Tab-separated", "tsv tooling");
    let long_b = description_bytes_near_limit("Comma-separated", "csv spreadsheets");
    std::fs::write(
        plugin_dir.join("plugin.toml"),
        format!(
            r#"schema = 1
id = "example-pin-map"
name = "Example pin map export"
version = "0.1.0"
license = "GPL-3.0-or-later"

[[export_templates]]
id = "pin-map-tsv"
path = "templates/pin-map.tsv.toml"
description = "{long_a}"
output_name = "pin-map.tsv"

[[export_templates]]
id = "pin-map-csv"
path = "templates/pin-map.csv.toml"
description = "{long_b}"
output_name = "pin-map.csv"
"#
        ),
    )
    .map_err(|e| e.to_string())?;
    Ok((dir, registry, long_a, long_b))
}

fn description_bytes_near_limit(kind: &str, tag: &str) -> String {
    let mut line = format!("{kind} pin map for {tag}: ");
    while line.len() < 248 {
        line.push('x');
    }
    assert!(
        line.len() <= 256,
        "test description must stay within the manifest byte limit"
    );
    line
}

const NARROW_MANUFACTURE_VIEW: egui::Vec2 = egui::Vec2::new(800.0, 900.0);
const NARROW_LEFT_ASIDE: f32 = 240.0;

struct NarrowManufactureViewport;

impl NarrowManufactureViewport {
    fn lock() -> Self {
        REPLAY_SCREEN.with(|cell| {
            cell.set(Some((NARROW_MANUFACTURE_VIEW.x, NARROW_MANUFACTURE_VIEW.y)));
        });
        Self
    }
}

impl Drop for NarrowManufactureViewport {
    fn drop(&mut self) {
        REPLAY_SCREEN.with(|cell| cell.set(None));
    }
}

fn set_narrow_manufacture_aside(ctx: &egui::Context) {
    let saved = egui::containers::panel::PanelState {
        outer_rect: egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(NARROW_LEFT_ASIDE, NARROW_MANUFACTURE_VIEW.y),
        ),
    };
    ctx.data_mut(|d| d.insert_persisted(egui::Id::new("left-aside"), saved));
}

fn left_aside_rect(ctx: &egui::Context) -> Result<egui::Rect, String> {
    egui::containers::panel::PanelState::load(ctx, egui::Id::new("left-aside"))
        .map(|state| state.outer_rect)
        .ok_or_else(|| "the Manufacture left aside never opened".to_string())
}

fn export_label_shapes(out: &egui::FullOutput) -> Vec<(egui::Rect, bool, String)> {
    out.shapes
        .iter()
        .filter_map(|shape| {
            let egui::Shape::Text(text) = &shape.shape else {
                return None;
            };
            if !text.galley.text().starts_with("Export ") {
                return None;
            }
            let bounds = text.galley.rect.translate(text.pos.to_vec2());
            Some((bounds, text.galley.elided, text.galley.text().to_owned()))
        })
        .collect()
}

fn narrow_manufacture_plugins_ready(
    registry: &std::path::Path,
    approved: bool,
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
    show_tooltips_immediately(&ctx);
    set_narrow_manufacture_aside(&ctx);
    let _viewport = NarrowManufactureViewport::lock();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Refresh list")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    if approved {
        authoring::tests::tap(&ctx, &mut app, "Approve plugin")?;
        for _ in 0..4 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
    }
    Ok((ctx, app))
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

fn export_template_button_center(ctx: &egui::Context, app: &mut App) -> Result<egui::Pos2, String> {
    const LABEL: &str = "Export template";
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == LABEL
            {
                let center = text.pos + text.galley.size() / 2.0;
                if shape.clip_rect.contains(center) {
                    return Ok(center);
                }
            }
        }
    }
    Err("the export template button is not visible".to_string())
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
    let at = export_template_button_center(&ctx, &mut app)?;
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
    let at = export_template_button_center(&ctx, &mut app)?;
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
    let tsv_at = multi_template_export_button_center(
        &ctx,
        &mut app,
        "Export Tab-separated pin map for tooling",
    )?;
    assert!(
        paints_while_hovering(&ctx, &mut app, tsv_at, "pin-map.tsv")?,
        "hovering the first export button names the template output file in its tooltip"
    );
    let csv_at = multi_template_export_button_center(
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

fn multi_template_export_button_center(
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
    let at = multi_template_export_button_center(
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

#[test]
fn two_templates_near_description_limit_show_in_narrow_manufacture_panel() -> Result<(), String> {
    let (_dir, registry, long_a, long_b) = isolated_registry_long_descriptions()?;
    let (ctx, mut app) = narrow_manufacture_plugins_ready(&registry, true)?;
    let _viewport = NarrowManufactureViewport::lock();
    assert!(
        paints_text(&ctx, &mut app, "Example pin map export")?,
        "the plugin row is listed in the narrow Manufacture aside"
    );
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let exports: Vec<_> = export_label_shapes(&out)
        .into_iter()
        .map(|(_, _, label)| label)
        .collect();
    assert_eq!(
        exports.len(),
        2,
        "two multi-template export buttons should be visible: {exports:?}"
    );
    assert!(
        exports.iter().any(|label| label.contains(&long_a[..24])),
        "the first long template description should still read as an export button"
    );
    assert!(
        exports.iter().any(|label| label.contains(&long_b[..24])),
        "the second long template description should still read as an export button"
    );
    Ok(())
}

#[test]
fn export_buttons_stay_inside_the_narrow_panel() -> Result<(), String> {
    let (_dir, registry, _, _) = isolated_registry_long_descriptions()?;
    let (ctx, mut app) = narrow_manufacture_plugins_ready(&registry, true)?;
    let _viewport = NarrowManufactureViewport::lock();
    let aside = left_aside_rect(&ctx)?;
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let shapes = export_label_shapes(&out);
    assert_eq!(
        shapes.len(),
        2,
        "two multi-template export buttons should be visible: {:?}",
        shapes
            .iter()
            .map(|(_, _, label)| label.as_str())
            .collect::<Vec<_>>()
    );
    for (bounds, _, label) in shapes {
        assert!(
            aside.contains_rect(bounds),
            "export button {label} spilled outside the left aside at {bounds:?} (panel {aside:?})"
        );
    }
    Ok(())
}

#[test]
fn long_labels_use_ellipsis_not_hard_clip() -> Result<(), String> {
    let (_dir, registry, _, _) = isolated_registry_long_descriptions()?;
    let (ctx, mut app) = narrow_manufacture_plugins_ready(&registry, true)?;
    let _viewport = NarrowManufactureViewport::lock();
    let aside = left_aside_rect(&ctx)?;
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let shapes = export_label_shapes(&out);
    assert_eq!(
        shapes.len(),
        2,
        "two multi-template export buttons should be visible: {:?}",
        shapes
            .iter()
            .map(|(_, _, label)| label.as_str())
            .collect::<Vec<_>>()
    );
    for (bounds, elided, label) in &shapes {
        assert!(
            *elided,
            "export label {label} should end with an ellipsis in the narrow aside"
        );
        assert!(
            aside.contains_rect(*bounds),
            "export label {label} spilled outside the left aside at {bounds:?} (panel {aside:?})"
        );
    }
    Ok(())
}

#[test]
fn shortened_label_shows_full_description_in_tooltip() -> Result<(), String> {
    let (_dir, registry, long_a, _) = isolated_registry_long_descriptions()?;
    let (ctx, mut app) = narrow_manufacture_plugins_ready(&registry, true)?;
    let _viewport = NarrowManufactureViewport::lock();
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (bounds, elided, label) = export_label_shapes(&out)
        .into_iter()
        .find(|(_, elided, text)| *elided && text.contains(&long_a[..20]))
        .ok_or_else(|| "no shortened export button matched the long TSV description".to_string())?;
    assert!(
        elided,
        "the tooltip test needs a shortened export label, not {label}"
    );
    let center = bounds.center();
    assert!(
        paints_exact_while_hovering(&ctx, &mut app, center, &long_a)?,
        "hovering a shortened export button should show the full template description in a tooltip"
    );
    Ok(())
}

#[test]
fn shortened_disabled_export_shows_full_description_in_tooltip() -> Result<(), String> {
    let (_dir, registry, long_a, _) = isolated_registry_long_descriptions()?;
    let (ctx, mut app) = narrow_manufacture_plugins_ready(&registry, false)?;
    let _viewport = NarrowManufactureViewport::lock();
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (bounds, elided, label) = export_label_shapes(&out)
        .into_iter()
        .find(|(_, elided, text)| *elided && text.contains(&long_a[..20]))
        .ok_or_else(|| {
            "no shortened disabled export button matched the long TSV description".to_string()
        })?;
    assert!(
        elided,
        "the disabled tooltip test needs a shortened export label, not {label}"
    );
    let disabled_tooltip = format!("{}\n{long_a}", t!("plugins.panel.export_blocked.tip"));
    assert!(
        paints_while_hovering(&ctx, &mut app, bounds.center(), &disabled_tooltip)?,
        "hovering a shortened disabled export button should show approval text and the full template description"
    );
    Ok(())
}
