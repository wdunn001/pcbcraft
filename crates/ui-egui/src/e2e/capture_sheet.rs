//! Stories for picking a schematic page before a `--capture` image.

use super::super::*;
use super::support::*;

fn design_with_named_pages(shared: &pcbcraft_mcp::SharedSession) -> Result<(Id, String), String> {
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.tab = Tab::Schematic;
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","reference":"R_MAIN","position":{"x":10.0,"y":10.0}}),
    );
    let before = app.project.sheets.len();
    app.tool_call("schematic.new_sheet", json!({"name":"Extra"}));
    let page = app.project.sheets.get(before).ok_or("new page missing")?.id;
    app.show_page(page);
    app.tool_call(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_EXTRA",
            "position": {"x": 40.0, "y": 10.0},
            "sheet": page
        }),
    );
    app.rename_page(page, "Analog");
    let name = app.page_name(page);
    Ok((page, name))
}

fn capture_with_sheet(
    shared: pcbcraft_mcp::SharedSession,
    token: String,
) -> Result<(App, egui::Context), String> {
    let path = std::env::temp_dir().join(format!(
        "pcbcraft-cap-{}-{}.png",
        std::process::id(),
        token.replace('/', "_")
    ));
    let app = App::create(
        shared,
        Preferences::default(),
        Some(path.to_string_lossy().into_owned()),
        Some("schematic"),
    )
    .with_capture_schematic_page(Some(token));
    let ctx = egui::Context::default();
    Ok((app, ctx))
}

#[test]
fn a_newcomer_captures_a_specific_sheet() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let (page, name) = design_with_named_pages(&shared)?;
    let (mut app, ctx) = capture_with_sheet(shared, name.clone())?;
    app.tab = Tab::Schematic;
    assert!(
        waits_until(&ctx, &mut app, |a| a.schematic_page() == page),
        "the named page should show before capture"
    );
    assert_eq!(app.page_name(app.schematic_page()), name);
    Ok(())
}

#[test]
fn a_newcomer_captures_all_sheets_in_sequence() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let (page, name) = design_with_named_pages(&shared)?;
    for token in [name, page.to_string(), "0".to_string()] {
        let (mut app, ctx) = capture_with_sheet(shared.clone(), token.clone())?;
        app.tab = Tab::Schematic;
        let expected = app
            .resolve_page_token(&token)
            .ok_or_else(|| format!("token {token} should resolve"))?;
        assert!(
            waits_until(&ctx, &mut app, |a| a.schematic_page() == expected),
            "token {token} should show page {expected}"
        );
    }
    Ok(())
}

#[test]
fn unknown_schematic_page_aborts_capture() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    design_with_named_pages(&shared)?;
    let token = "not_a_real_page_for_capture".into();
    let (mut app, ctx) = capture_with_sheet(shared, token)?;
    app.tab = Tab::Schematic;
    let before = app.schematic_page();
    for _ in 0..4 {
        app.capture(&ctx);
    }
    assert!(
        app.capture.is_none(),
        "a typo page name should stop capture without writing an image"
    );
    assert_eq!(
        app.schematic_page(),
        before,
        "the view should stay on the page that was already open"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_fitted_view_in_capture() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let (mut app, ctx) = capture_with_sheet(shared, "0".into())?;
    app.tool_call("sample_design", json!({}));
    app.schematic.zoom = 80.0;
    app.needs_fit = false;
    let zoomed = app.schematic.zoom;
    assert!(
        waits_until(&ctx, &mut app, |a| !a.needs_fit
            && a.schematic.zoom < zoomed),
        "capture should fit the whole schematic page in view"
    );
    Ok(())
}
