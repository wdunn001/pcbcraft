//! Stories for the library footprint generator wizard.

use super::super::*;
use super::support::*;

#[test]
fn moulded_tantalum_form_hides_pitch_and_pin_count() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared,
        Preferences::default(),
        None,
        Some("footprint-editor"),
    );
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Generate footprint")?;
    choose_combo_option(
        &ctx,
        &mut app,
        "combobox:Package family",
        "Moulded tantalum",
    )?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.library.editor.wizard.family, "tantalum_molded",
        "picking moulded tantalum should change the package family"
    );
    if paints_text(&ctx, &mut app, "Pitch")? {
        return Err("moulded tantalum should not show pitch".into());
    }
    if paints_text(&ctx, &mut app, "Pins")? {
        return Err("moulded tantalum should not show pin count".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_builds_tantalum_footprint_through_the_wizard() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences::default(),
        None,
        Some("footprint-editor"),
    );
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Generate footprint")?;
    choose_combo_option(
        &ctx,
        &mut app,
        "combobox:Package family",
        "Moulded tantalum",
    )?;
    app.library.editor.wizard.name = "TANT_CASE_B".into();
    app.library.editor.wizard.body_length = 3.5;
    app.library.editor.wizard.body_width = 2.8;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "2 pads")?,
        "the preview should count two pads for moulded tantalum"
    );
    type_into(&ctx, &mut app, "textinput:Footprint name", "TANT_CASE_B")?;
    authoring::tests::tap(&ctx, &mut app, "Create footprint")?;
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    let session = shared.lock().map_err(|_| "session unavailable")?;
    let saved = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "TANT_CASE_B")
        .ok_or("the library does not hold the new tantalum footprint")?;
    if saved.pads.len() != 2 {
        return Err("moulded tantalum should have two pads".into());
    }
    Ok(())
}
