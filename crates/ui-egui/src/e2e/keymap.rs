use super::super::*;
use super::support::frame;
use crate::authoring;
use crate::keymap::KeyAction;
use egui::Key;
use serde_json::json;

fn sample() -> App {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app
}

fn shortcut_rows_from_dialog(
    ctx: &egui::Context,
    app: &mut App,
) -> Result<Vec<(String, String)>, String> {
    authoring::tests::tap(ctx, app, "Help")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(ctx, app, "Shortcuts")?;
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    if !app.shortcuts_open {
        return Err("the Help menu should open the keyboard shortcuts list".into());
    }
    let over = frame(ctx, app, vec![], egui::Modifiers::NONE)
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(t) if t.galley.text() == "Undo the last action" => Some(t.pos),
            _ => None,
        })
        .ok_or_else(|| "the shortcuts list should open on its first row".to_string())?;
    let mut rows = Vec::new();
    for _ in 0..50 {
        let output = frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(over),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
        let cells: Vec<(f32, String)> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) => Some((t.pos.y, t.galley.text().to_owned())),
                _ => None,
            })
            .collect();
        for (y, key) in &cells {
            for (other, action) in &cells {
                if (y - other).abs() < 4.0 {
                    rows.push((key.clone(), action.clone()));
                }
            }
        }
    }
    Ok(rows)
}

#[test]
fn a_newcomer_finds_the_l_key_and_shift_arrows_in_the_shortcuts() -> Result<(), String> {
    let mut app = sample();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let rows = shortcut_rows_from_dialog(&ctx, &mut app)?;
    for (key, action) in [
        ("K", "Turn the keyboard cursor on and off"),
        ("L", "Switch the route layer between front and back"),
        ("Shift+arrows", "Move the keyboard cursor ten grid steps"),
    ] {
        assert!(
            rows.iter().any(|(k, a)| k == key && a == action),
            "the shortcuts list should name {key}: {action}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_with_single_key_shortcuts_off_does_not_see_l_in_the_shortcuts() -> Result<(), String>
{
    let mut app = sample();
    app.preferences.single_key_shortcuts = false;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let rows = shortcut_rows_from_dialog(&ctx, &mut app)?;
    assert!(
        !rows
            .iter()
            .any(|(k, a)| { k == "L" && a == "Switch the route layer between front and back" }),
        "the shortcuts list should omit L when single-key shortcuts are off"
    );
    assert!(
        rows.iter().any(|(k, a)| {
            k == "Shift+arrows" && a == "Move the keyboard cursor ten grid steps"
        }),
        "the shortcuts list should still name Shift+arrows when single-key shortcuts are off"
    );
    Ok(())
}

#[test]
fn a_newcomer_rebinds_rotate_to_another_key() -> Result<(), String> {
    let session =
        pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
    let mut app = App::create(session, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.select(Some(11));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.open_preferences(crate::preferences::TAB_KEYS);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // Search for the row, so its Change button is the only one on the list.
    super::support::type_into(&ctx, &mut app, "textinput:Search shortcuts", "Rotate")?;
    super::support::tap_id(&ctx, &mut app, "button:Change")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.binding_capture,
        Some(KeyAction::Rotate),
        "Clicking Change on the Rotate row should start capture for Rotate"
    );
    let key = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(
        &ctx,
        &mut app,
        vec![key(Key::T, egui::Modifiers::NONE)],
        egui::Modifiers::NONE,
    );
    assert!(
        app.binding_capture.is_none(),
        "Capture should end after a key press"
    );
    // The person lets go of the key, as a hand does.
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: Key::T,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        egui::Modifiers::NONE,
    );
    super::support::tap_id(&ctx, &mut app, "button:Done")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.prefs_ui.open,
        "Preferences should be closed after Done"
    );
    frame(
        &ctx,
        &mut app,
        vec![key(Key::T, egui::Modifiers::NONE)],
        egui::Modifiers::NONE,
    );
    assert_eq!(
        app.project.footprint(11).map(|f| f.rotation),
        Some(90.0),
        "T should rotate the footprint: {}",
        app.message
    );
    frame(
        &ctx,
        &mut app,
        vec![key(Key::R, egui::Modifiers::NONE)],
        egui::Modifiers::NONE,
    );
    assert_eq!(
        app.project.footprint(11).map(|f| f.rotation),
        Some(90.0),
        "R should no longer rotate after the rebind: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_automatic_board_sync_off_from_the_keyboard() -> Result<(), String> {
    let session = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(session, Preferences::default(), None, None);
    app.refresh();
    assert!(app.project.auto_sync, "new designs start with sync on");
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: Key::B,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        }],
        egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
    );
    app.refresh();
    assert!(
        !app.project.auto_sync,
        "Ctrl+Shift+B should turn automatic sync off: {}",
        app.message
    );
    Ok(())
}
