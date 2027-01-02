//! Layout checks for Manufacture output machine pickers with long names.
//!
//! The pickers in the fiber laser and pick and place output rows cap combo width so a long
//! machine name does not widen the left aside.
use super::super::*;
use super::support::*;

const WINDOW: egui::Vec2 = egui::Vec2::new(1280.0, 900.0);
const LEFT_SCROLL_X: f32 = 150.0;
/// Same cap as `fiber_laser_ui` and `placement_machine_ui` output machine pickers.
const PICKER_COMBO_MAX_WIDTH: f32 = 260.0;

fn very_long_machine_name() -> String {
    "Workshop floor unit with an extra long label that must not widen the Manufacture aside "
        .repeat(5)
}

fn manufacture_app() -> Result<(egui::Context, App, std::path::PathBuf), String> {
    let (config, folder) = private_config("mfg-picker-layout")?;
    let mut app = App::create(session_with(&config), Preferences::default(), None, None);
    app.refresh();
    if !app.open_showcase() {
        return Err(format!("the showcase did not open: {}", app.message));
    }
    app.home_open = false;
    Ok((egui::Context::default(), app, folder))
}

fn settle_manufacture_outputs(ctx: &egui::Context, app: &mut App) {
    app.change_tab(Tab::PlotFiles);
    for _ in 0..6 {
        frame_at(ctx, app, WINDOW, vec![], egui::Modifiers::NONE);
    }
}

fn widen_manufacture_left_aside(ctx: &egui::Context, app: &mut App) {
    let window = WINDOW.x;
    let widths = crate::aside::aside_widths(window, false);
    crate::aside::set_left_aside_width(ctx, window, false, widths.left_max);
    for _ in 0..4 {
        frame_at(ctx, app, WINDOW, vec![], egui::Modifiers::NONE);
    }
}

fn left_aside_width(ctx: &egui::Context) -> Result<f32, String> {
    crate::aside::loaded_panel_width(ctx, crate::aside::LEFT_ASIDE_ID)
        .ok_or_else(|| "the left aside should have a width after the window settles".into())
}

fn add_short_and_long_copies(
    app: &mut App,
    source_id: &str,
    short_name: &str,
    short_id: &str,
    long_id: &str,
) -> Result<(String, String), String> {
    let long_name = very_long_machine_name();
    app.run(
        "machine.duplicate",
        json!({
            "id": source_id,
            "name": short_name,
            "new_id": short_id,
            "keep_in_my_machines": true,
        }),
    );
    app.run(
        "machine.duplicate",
        json!({
            "id": source_id,
            "name": long_name,
            "new_id": long_id,
            "keep_in_my_machines": true,
        }),
    );
    app.libws.machines.stale = true;
    app.machine_lib_refresh();
    for id in [short_id, long_id] {
        if !app.project.machine_profiles.iter().any(|m| m.id == id) {
            return Err(format!(
                "machine {id} should be on the project: {}",
                app.message
            ));
        }
    }
    Ok((short_name.to_owned(), long_name))
}

fn pick_output_machine(
    ctx: &egui::Context,
    app: &mut App,
    combo_id: &str,
    machine_name: &str,
) -> Result<(), String> {
    choose_combo_option(ctx, app, combo_id, machine_name)?;
    for _ in 0..4 {
        frame_at(ctx, app, WINDOW, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

fn assert_aside_width_capped(
    ctx: &egui::Context,
    short_width: f32,
    machine_label: &str,
) -> Result<(), String> {
    let width = left_aside_width(ctx)?;
    assert!(
        width <= short_width + 0.5,
        "the left aside should stay at most {short_width} wide with the long {machine_label} name, got {width}"
    );
    Ok(())
}

fn combo_rect(ctx: &egui::Context, app: &App, combo_id: &str) -> Result<egui::Rect, String> {
    super::audit::controls(ctx, app)
        .into_iter()
        .find(|c| c.id.as_deref() == Some(combo_id))
        .map(|c| c.rect)
        .ok_or_else(|| format!("{combo_id} should be on screen after the long name is selected"))
}

fn assert_combo_width_capped(ctx: &egui::Context, app: &App, combo_id: &str) -> Result<(), String> {
    let width = combo_rect(ctx, app, combo_id)?.width();
    assert!(
        width <= PICKER_COMBO_MAX_WIDTH + 0.5,
        "the {combo_id} picker should stay at most {PICKER_COMBO_MAX_WIDTH} wide, got {width}"
    );
    Ok(())
}

#[test]
fn fiber_laser_long_machine_name_side_panel_width_capped() -> Result<(), String> {
    let (ctx, mut app, folder) = manufacture_app()?;
    let (short_name, long_name) = add_short_and_long_copies(
        &mut app,
        "commarker-b6-mopa",
        "B6",
        "laser-short",
        "laser-long",
    )?;
    settle_manufacture_outputs(&ctx, &mut app);
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Fiber laser", LEFT_SCROLL_X, WINDOW)?,
        "Manufacture outputs list includes the fiber laser row"
    );
    widen_manufacture_left_aside(&ctx, &mut app);
    pick_output_machine(&ctx, &mut app, "combobox:Laser", &short_name)?;
    let short_width = left_aside_width(&ctx)?;
    pick_output_machine(&ctx, &mut app, "combobox:Laser", &long_name)?;
    assert_aside_width_capped(&ctx, short_width, "fiber laser")?;
    assert_combo_width_capped(&ctx, &app, "combobox:Laser")?;
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn placement_long_machine_name_side_panel_width_capped() -> Result<(), String> {
    let (ctx, mut app, folder) = manufacture_app()?;
    let (short_name, long_name) =
        add_short_and_long_copies(&mut app, "neoden-yy1", "YY1", "pnp-short", "pnp-long")?;
    settle_manufacture_outputs(&ctx, &mut app);
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Pick and place file", LEFT_SCROLL_X, WINDOW,)?,
        "Manufacture outputs list includes the pick and place row"
    );
    widen_manufacture_left_aside(&ctx, &mut app);
    pick_output_machine(&ctx, &mut app, "combobox:Machine", &short_name)?;
    let short_width = left_aside_width(&ctx)?;
    pick_output_machine(&ctx, &mut app, "combobox:Machine", &long_name)?;
    assert_aside_width_capped(&ctx, short_width, "pick and place")?;
    assert_combo_width_capped(&ctx, &app, "combobox:Machine")?;
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}
