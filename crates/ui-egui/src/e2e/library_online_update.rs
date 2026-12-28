//! Stories for the update badge on project-library parts imported from online sources.
use super::super::*;
use super::support::*;
use pcbcraft_geom::Point;

#[test]
fn a_newcomer_sees_an_update_badge_and_keeps_placed_parts_until_confirming() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![], none);
    app.change_tab(Tab::Schematic);
    use_recorded_library(&mut app, "real-part-update")?;
    let source = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?;
    let found = pcbcraft_library::sources::PartSource::search(source.as_ref(), "resistor")
        .map_err(|e| e.to_string())?;
    let part = found
        .iter()
        .find(|p| p.mpn == "R")
        .ok_or("the library should know the part R")?;
    app.place_online_for_test(&ctx, part, "schematic", Point::new(25.0, 25.0));
    assert!(
        waits_until(&ctx, &mut app, |app| app.project.components.len() == 1),
        "placing the part adds it to the schematic"
    );
    let before = shared.lock().map_err(|_| "session")?.project.components[0]
        .library_symbol
        .as_ref()
        .map(|s| s.definition.description.clone())
        .unwrap_or_default();
    assert!(
        waits_until(&ctx, &mut app, |app| app.online_update_settled()),
        "the online update check finishes before the badge story continues"
    );
    app.online_update_force_available("R", "Device/R");
    assert!(
        waits_for_text(&ctx, &mut app, "Update available")?,
        "the project-library card shows the update badge"
    );
    app.start_online_part_update(&ctx, "R", None);
    assert!(
        waits_until(&ctx, &mut app, |app| !app.dock_worker_busy()),
        "the worker finishes fetching the upstream copy"
    );
    frame(&ctx, &mut app, vec![], none);
    assert!(
        paints_text(&ctx, &mut app, "Refresh placed parts?")?,
        "after the replace, the app asks before refreshing placed copies"
    );
    authoring::tests::tap(&ctx, &mut app, "Keep placed parts")?;
    frame(&ctx, &mut app, vec![], none);
    assert!(
        waits_until(&ctx, &mut app, |app| app.online_update_settled()
            && !app.symbol_has_online_update("R")),
        "the badge clears once the project copy is current"
    );
    let after = shared.lock().map_err(|_| "session")?.project.components[0]
        .library_symbol
        .as_ref()
        .map(|s| s.definition.description.clone())
        .unwrap_or_default();
    assert_eq!(
        after, before,
        "declining the refresh leaves the placed symbol exactly as it was"
    );
    Ok(())
}

#[test]
fn a_newcomer_refreshes_placed_parts_in_one_undo_step() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![], none);
    app.change_tab(Tab::Schematic);
    use_recorded_library(&mut app, "real-part-update-refresh")?;
    let source = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?;
    let found = pcbcraft_library::sources::PartSource::search(source.as_ref(), "resistor")
        .map_err(|e| e.to_string())?;
    let part = found
        .iter()
        .find(|p| p.mpn == "R")
        .ok_or("the library should know the part R")?;
    app.place_online_for_test(&ctx, part, "schematic", Point::new(25.0, 25.0));
    assert!(
        waits_until(&ctx, &mut app, |app| app.project.components.len() == 1),
        "placing the part adds it to the schematic"
    );
    let before = placed_r_description(&shared)?;
    let fp_name = placed_r_footprint_name(&shared)?;
    assert!(
        waits_until(&ctx, &mut app, |app| app.online_update_settled()),
        "the online update check finishes before the refresh story continues"
    );
    app.online_update_force_available("R", "Device/R");
    app.start_online_part_update(&ctx, "R", None);
    assert!(
        waits_until(&ctx, &mut app, |app| !app.dock_worker_busy()),
        "the worker finishes fetching the upstream copy"
    );
    frame(&ctx, &mut app, vec![], none);
    assert!(
        paints_text(&ctx, &mut app, "Refresh placed parts?")?,
        "after the replace, the app asks before refreshing placed copies"
    );
    app.run(
        "library.symbol.set_properties",
        serde_json::json!({"name": "R", "description": "Updated at source"}),
    );
    app.run(
        "library.footprint.set_properties",
        serde_json::json!({"name": fp_name, "description": "Footprint updated at source"}),
    );
    app.refresh();
    assert_ne!(
        placed_r_description(&shared)?,
        "Updated at source",
        "the project library changed but the placed copy did not yet"
    );
    assert_ne!(
        placed_r_footprint_description(&shared)?,
        "Footprint updated at source",
        "the project footprint changed but the placed package did not yet"
    );
    authoring::tests::tap(&ctx, &mut app, "Refresh placed parts")?;
    frame(&ctx, &mut app, vec![], none);
    assert_eq!(
        placed_r_description(&shared)?,
        "Updated at source",
        "confirming refresh copies the project library onto the schematic part"
    );
    assert_eq!(
        placed_r_footprint_description(&shared)?,
        "Footprint updated at source",
        "confirming refresh copies the project footprint onto the placed package"
    );
    assert!(
        app.tool_call("undo", serde_json::json!({})),
        "undo is available after the refresh batch: {}",
        app.message
    );
    assert_eq!(
        placed_r_description(&shared)?,
        before,
        "one undo puts the placed symbol back before the refresh"
    );
    Ok(())
}

#[test]
fn a_newcomer_keeps_the_update_badge_when_a_replace_import_fails() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![], none);
    app.change_tab(Tab::Schematic);
    use_recorded_library(&mut app, "real-part-update")?;
    let source = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?;
    let found = pcbcraft_library::sources::PartSource::search(source.as_ref(), "resistor")
        .map_err(|e| e.to_string())?;
    let part = found
        .iter()
        .find(|p| p.mpn == "R")
        .ok_or("the library should know the part R")?;
    app.place_online_for_test(&ctx, part, "schematic", Point::new(25.0, 25.0));
    assert!(
        waits_until(&ctx, &mut app, |app| app.project.components.len() == 1),
        "placing the part adds it to the schematic"
    );
    assert!(
        waits_until(&ctx, &mut app, |app| app.online_update_settled()),
        "the online update check finishes before the replace story continues"
    );
    app.online_update_force_available("R", "Device/R");
    assert!(
        waits_for_text(&ctx, &mut app, "Update available")?,
        "the project-library card shows the update badge"
    );
    app.replace_online_import_for_test(serde_json::json!({}), "R", None);
    frame(&ctx, &mut app, vec![], none);
    assert!(
        app.symbol_has_online_update("R"),
        "a failed replace leaves the update badge on the card"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Refresh placed parts?")?,
        "a failed replace must not open the refresh dialog"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_one_offline_note_not_per_card() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    use_recorded_library(&mut app, "offline-update-note")?;
    app.run(
        "library.import_online",
        serde_json::json!({
            "symbol": load_symbol_r()?,
            "notices": [stale_notice()]
        }),
    );
    app.refresh();
    assert!(
        !app.project.library.notices.is_empty(),
        "the import records where the part came from: {}",
        app.message
    );
    app.sync_online_import_entries();
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    app.part_sources_offline_for_test(flag);
    assert!(
        waits_for_text(&ctx, &mut app, "Needs a connection to check")?,
        "offline mode shows one plain note about update checks"
    );
    Ok(())
}

fn load_symbol_r() -> Result<pcbcraft_library::SymbolDefinition, String> {
    const DEVICE: &str = include_str!("../../../library/tests/fixtures/device.kicad_sym");
    pcbcraft_library::read_symbols(DEVICE)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|s| s.name == "R")
        .ok_or_else(|| "fixture has no R symbol".to_owned())
}

fn stale_notice() -> String {
    "Imported symbol from Open library (open-library): Device.kicad_symdir/R.kicad_sym, file revision stale. Licence CC-BY-SA 4.0 (https://creativecommons.org/licenses/by-sa/4.0/).".to_owned()
}

fn placed_part(shared: &pcbcraft_mcp::SharedSession) -> Result<pcbcraft_doc::Component, String> {
    shared
        .lock()
        .map_err(|_| "session".to_owned())?
        .project
        .components
        .first()
        .cloned()
        .ok_or_else(|| "the schematic should have one placed resistor".to_owned())
}

fn placed_r_description(shared: &pcbcraft_mcp::SharedSession) -> Result<String, String> {
    placed_part(shared)?
        .library_symbol
        .as_ref()
        .map(|s| s.definition.description.clone())
        .ok_or_else(|| "the placed part should carry its symbol".to_owned())
}

fn placed_r_footprint_name(shared: &pcbcraft_mcp::SharedSession) -> Result<String, String> {
    placed_part(shared)?
        .library_footprint
        .as_ref()
        .map(|f| f.definition.name.clone())
        .ok_or_else(|| "the placed resistor should carry its footprint".to_owned())
}

fn placed_r_footprint_description(shared: &pcbcraft_mcp::SharedSession) -> Result<String, String> {
    placed_part(shared)?
        .library_footprint
        .as_ref()
        .map(|f| f.definition.description.clone())
        .ok_or_else(|| "the placed part should carry its footprint".to_owned())
}
