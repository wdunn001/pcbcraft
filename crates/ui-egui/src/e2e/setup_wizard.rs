//! Stories for the design setup wizard copper defaults step.

use super::super::*;
use super::support::{frame, paints_text, tap_id, type_into};
use super::workbench::{fresh, settled};

fn open_wizard_from_settings(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    app.change_tab(Tab::Settings);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    tap_id(ctx, app, "button:Open design setup wizard")?;
    settled(ctx, app);
    assert!(
        app.setup_wizard.open,
        "the wizard should open from settings: {}",
        app.message
    );
    Ok(())
}

fn wizard_next(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    authoring::tests::tap(ctx, app, "Next")?;
    settled(ctx, app);
    Ok(())
}

fn wizard_to_defaults(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    for _ in 0..3 {
        wizard_next(ctx, app)?;
    }
    Ok(())
}

fn wizard_to_summary(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    wizard_to_defaults(ctx, app)?;
    for _ in 0..2 {
        wizard_next(ctx, app)?;
    }
    Ok(())
}

#[test]
fn a_newcomer_finishes_the_wizard_with_one_thousandth_mm_clearance_from_the_board()
-> Result<(), String> {
    let mut app = fresh();
    app.project.board.clearance = 0.001;
    app.project.board.track_width = 0.25;
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    open_wizard_from_settings(&ctx, &mut app)?;
    wizard_to_summary(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "0.001")?,
        "the defaults step should show three decimals for 0.001 mm clearance"
    );
    authoring::tests::tap(&ctx, &mut app, "Finish")?;
    settled(&ctx, &mut app);
    assert!(
        (app.project.board.clearance - 0.001).abs() < 1e-9,
        "finish should keep 0.001 mm clearance: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_finishes_the_wizard_with_one_hundred_mm_track_width_from_the_board()
-> Result<(), String> {
    let mut app = fresh();
    app.project.board.clearance = 0.2;
    app.project.board.track_width = 100.0;
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    open_wizard_from_settings(&ctx, &mut app)?;
    wizard_to_summary(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "100.000")? || paints_text(&ctx, &mut app, "100")?,
        "the summary should show the 100 mm track width unchanged"
    );
    authoring::tests::tap(&ctx, &mut app, "Finish")?;
    settled(&ctx, &mut app);
    assert!(
        (app.project.board.track_width - 100.0).abs() < 1e-6,
        "finish should keep 100 mm track width: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_clearance_clamped_to_the_engine_minimum_when_typing_below_it()
-> Result<(), String> {
    let mut app = fresh();
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    open_wizard_from_settings(&ctx, &mut app)?;
    wizard_to_defaults(&ctx, &mut app)?;
    type_into(&ctx, &mut app, "spinbutton:Clearance", "0.0005")?;
    assert!(
        paints_text(&ctx, &mut app, "0.001")?,
        "clearance below 0.001 mm should clamp to the field minimum"
    );
    wizard_next(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "Starter net classes")?,
        "Next should advance after the clearance field clamps: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_track_width_clamped_to_the_engine_maximum_when_typing_above_it()
-> Result<(), String> {
    let mut app = fresh();
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    open_wizard_from_settings(&ctx, &mut app)?;
    wizard_to_defaults(&ctx, &mut app)?;
    type_into(&ctx, &mut app, "spinbutton:Track width", "100.5")?;
    assert!(
        paints_text(&ctx, &mut app, "100.00")? || paints_text(&ctx, &mut app, "100.000")?,
        "track width above 100 mm should clamp to the field maximum"
    );
    wizard_next(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "Starter net classes")?,
        "Next should advance after the track width field clamps: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_three_decimal_places_for_one_thousandth_mm_clearance() -> Result<(), String> {
    let mut app = fresh();
    app.project.board.clearance = 0.001;
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    open_wizard_from_settings(&ctx, &mut app)?;
    wizard_to_defaults(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "0.001")?,
        "the clearance field should paint 0.001 with three decimal places"
    );
    Ok(())
}
