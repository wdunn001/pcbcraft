//! Pointer cancellation: drags cancel with Escape and toolbar tools arm on release.

use super::super::*;
use super::modifiers::{centre_of, hover, press, sample, screen_of};
use super::support::*;
use egui::{Modifiers, Pos2, vec2};

fn session_undo_unchanged(app: &App, revision: u64, undoable: bool) -> Result<(), String> {
    let s = app.session.lock().map_err(|_| "session is busy")?;
    assert_eq!(s.revision, revision, "the design revision is unchanged");
    assert_eq!(s.can_undo(), undoable, "the undo history is unchanged");
    Ok(())
}

/// Press at `from`, move partway toward `to`, Escape, then release so a buggy
/// cancel cannot pass without clearing drag state before commit.
fn drag_then_escape(ctx: &egui::Context, app: &mut App, from: Pos2, to: Pos2) {
    hover(ctx, app, from, Modifiers::NONE);
    press(ctx, app, from, true, Modifiers::NONE);
    let mid = from + (to - from) * 0.5;
    hover(ctx, app, mid, Modifiers::NONE);
    key(ctx, app, egui::Key::Escape);
    frame(ctx, app, vec![], Modifiers::NONE);
    press(ctx, app, mid, false, Modifiers::NONE);
    frame(ctx, app, vec![], Modifiers::NONE);
}

#[test]
fn escape_during_a_drag_leaves_the_design_and_the_history_unchanged() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let id = 10;
    let before = app
        .project
        .footprint(id)
        .ok_or("the sample board should carry footprint 10")?
        .position;
    let (revision, undoable) = {
        let s = app.session.lock().map_err(|_| "session is busy")?;
        (s.revision, s.can_undo())
    };
    let from = centre_of(&app, id)?;
    let to = from + vec2(48.0, 32.0);
    drag_then_escape(&ctx, &mut app, from, to);
    assert_eq!(
        app.project
            .footprint(id)
            .ok_or("footprint should remain")?
            .position,
        before,
        "Escape during a move drag restores the part position"
    );
    assert!(
        app.edit.press.is_none() && app.drag.is_none(),
        "the move drag state is cleared"
    );
    session_undo_unchanged(&app, revision, undoable)?;

    app.tool = Tool::Route(None);
    let pad = app
        .project
        .footprint(id)
        .and_then(|f| f.pad_position("1"))
        .ok_or("footprint 10 should expose pad 1")?;
    let track_count = app.project.board.tracks.len();
    let (revision, undoable) = {
        let s = app.session.lock().map_err(|_| "session is busy")?;
        (s.revision, s.can_undo())
    };
    let from = screen_of(&app, pad);
    let to = from + vec2(60.0, 40.0);
    drag_then_escape(&ctx, &mut app, from, to);
    assert_eq!(
        app.project.board.tracks.len(),
        track_count,
        "Escape during a route drag must not add copper"
    );
    assert!(!app.route_drag.active(), "the route drag state is cleared");
    session_undo_unchanged(&app, revision, undoable)?;

    let net = app
        .project
        .footprint(id)
        .and_then(|f| f.pads.first())
        .and_then(|p| p.net)
        .ok_or("footprint 10 pad 1 should carry a net")?;
    app.run(
        "track.add",
        json!({
            "net": net,
            "start": {"x": pad.x, "y": pad.y},
            "end": {"x": pad.x + 5.0, "y": pad.y},
            "width": 0.25
        }),
    );
    let track_id = app
        .project
        .board
        .tracks
        .last()
        .ok_or("a track was added")?
        .id;
    let end_before = app.project.board.tracks.last().ok_or("track end")?.end;
    app.tool = Tool::Select;
    app.select(Some(track_id));
    let (revision, undoable) = {
        let s = app.session.lock().map_err(|_| "session is busy")?;
        (s.revision, s.can_undo())
    };
    // Properties now shows the track instead of the part, which can change the width of the
    // aside and refit the board. Let the canvas stop moving before aiming at the handle.
    for _ in 0..6 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    assert_eq!(app.selected, Some(track_id), "the new track stays selected");
    let from = screen_of(&app, end_before);
    assert!(
        app.canvas_rect.contains(from),
        "the track end is on screen: {from:?} in {:?}",
        app.canvas_rect
    );
    hover(&ctx, &mut app, from, Modifiers::NONE);
    press(&ctx, &mut app, from, true, Modifiers::NONE);
    let mut nudge = from;
    for dx in [3.0_f32, 6.0, 10.0, 14.0] {
        nudge = from + vec2(dx, 0.0);
        hover(&ctx, &mut app, nudge, Modifiers::NONE);
        if app.route_drag.active() {
            break;
        }
    }
    assert!(
        app.route_drag.active(),
        "the track end handle drag must start before Escape: aimed at {from:?}, the end is at {:?}, the press took {:?}",
        screen_of(&app, end_before),
        app.edit.press
    );
    key(&ctx, &mut app, egui::Key::Escape);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    press(&ctx, &mut app, nudge, false, Modifiers::NONE);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let track = app
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.id == track_id)
        .ok_or("the track should remain")?;
    assert_eq!(
        track.end, end_before,
        "Escape during a track end drag must not move the end"
    );
    assert!(
        !app.route_drag.active(),
        "the track end drag state is cleared"
    );
    session_undo_unchanged(&app, revision, undoable)?;
    Ok(())
}

/// Escape puts back a pin, a whole shape and a shape corner in the symbol editor, off-grid
/// positions included, and a drag that is let go normally survives a later Escape.
#[test]
fn escape_during_a_library_drag_puts_the_symbol_back_as_it_was() -> Result<(), String> {
    use crate::authoring::{Draft, tests as library};
    use pcbcraft_library::Graphic;
    let (_shared, mut app, ctx) = library::editor("symbol-editor")?;
    library::tap(&ctx, &mut app, "Fit")?;
    library::tap(&ctx, &mut app, "Select")?;
    let Some(Draft::Symbol(def)) = app.library.editor.draft.as_mut() else {
        return Err("the symbol editor should hold a symbol".into());
    };
    let pin = Point::new(-4.8, 0.2);
    let corner = Point::new(3.2, 2.2);
    def.pins
        .first_mut()
        .ok_or("a new symbol should have a pin")?
        .position = pin;
    let Some(Graphic::Rectangle { start, end, .. }) =
        def.graphics.first_mut().map(|g| &mut g.primitive)
    else {
        return Err("a new symbol should have a rectangle".into());
    };
    *start = Point::new(-2.8, -1.8);
    *end = corner;
    let before = library::draft_symbol(&app)?;

    // The last spot is empty canvas: dragging there moves the shape that is still picked.
    for (what, from) in [
        ("a pin", pin),
        ("a whole shape", Point::new(0.0, -1.8)),
        ("a shape corner", corner),
        ("the picked shape from empty canvas", Point::new(0.0, 1.0)),
    ] {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
        let rect = app
            .library
            .editor
            .canvas_rect
            .ok_or("the library canvas should be on screen")?;
        let camera = app.library.editor.camera;
        let at = camera.screen(from, rect);
        let to = camera.screen(from.offset(Point::new(1.0, 1.0)), rect);
        hover(&ctx, &mut app, at, Modifiers::NONE);
        press(&ctx, &mut app, at, true, Modifiers::NONE);
        hover(&ctx, &mut app, to, Modifiers::NONE);
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
        assert_ne!(
            library::draft_symbol(&app)?,
            before,
            "dragging {what} moves it before Escape"
        );
        key(&ctx, &mut app, egui::Key::Escape);
        assert_eq!(
            library::draft_symbol(&app)?,
            before,
            "Escape puts {what} back exactly where it was"
        );
        let on = to + vec2(20.0, 0.0);
        hover(&ctx, &mut app, on, Modifiers::NONE);
        press(&ctx, &mut app, on, false, Modifiers::NONE);
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
        assert_eq!(
            library::draft_symbol(&app)?,
            before,
            "letting go after Escape does not move {what}"
        );
    }

    library::library_world_drag(&ctx, &mut app, pin, pin.offset(Point::new(1.0, 1.0)))?;
    let moved = library::draft_symbol(&app)?;
    assert_ne!(moved, before, "a drag that is let go moves the pin");
    key(&ctx, &mut app, egui::Key::Escape);
    assert_eq!(
        library::draft_symbol(&app)?,
        moved,
        "Escape after a finished drag leaves the pin where it was put"
    );
    Ok(())
}

#[test]
fn a_toolbar_button_acts_on_release_not_on_press() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    assert!(matches!(app.tool, Tool::Select));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let pos = control_center_within(&ctx, &mut app, "icon:tool-route", 0.0, TOOL_BAR_BOTTOM)?;
    hover(&ctx, &mut app, pos, Modifiers::NONE);
    press(&ctx, &mut app, pos, true, Modifiers::NONE);
    assert!(
        matches!(app.tool, Tool::Select),
        "holding Route down must not arm the tool yet"
    );
    press(&ctx, &mut app, pos, false, Modifiers::NONE);
    assert!(
        matches!(app.tool, Tool::Route(_)),
        "releasing on Route arms the tool"
    );
    Ok(())
}

/// One panel section shown on its own.
type Section = fn(&mut App, &mut egui::Ui);

fn show(ctx: &egui::Context, app: &mut App, section: Section, events: Vec<egui::Event>) {
    show_output(ctx, app, section, events)
        .textures_delta
        .clear();
}

fn show_output(
    ctx: &egui::Context,
    app: &mut App,
    section: Section,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let screen = egui::Rect::from_min_size(Pos2::ZERO, vec2(900.0, 2400.0));
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| section(app, ui));
        },
    )
}

/// The middle of the number field called `name`.
fn field_centre(
    ctx: &egui::Context,
    app: &mut App,
    section: Section,
    name: &str,
) -> Result<Pos2, String> {
    show(ctx, app, section, vec![egui::Event::PointerGone]);
    let mut output = show_output(ctx, app, section, vec![]);
    output.textures_delta.clear();
    output
        .platform_output
        .accesskit_update
        .iter()
        .flat_map(|update| &update.nodes)
        .filter(|(_, node)| {
            node.role() == egui::accesskit::Role::SpinButton && node.label() == Some(name)
        })
        .find_map(|(_, node)| node.bounds())
        .map(|b| Pos2::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
        .ok_or_else(|| format!("no number field called {name}"))
}

fn button_at(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// One key pressed and let go.
fn key_stroke(key: egui::Key, modifiers: Modifiers) -> Vec<egui::Event> {
    [true, false]
        .map(|pressed| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        })
        .to_vec()
}

/// Drag the field at `at` to the right, press Escape halfway when asked, keep moving, let go.
fn scrub(ctx: &egui::Context, app: &mut App, section: Section, at: Pos2, escape: bool) {
    show(ctx, app, section, vec![egui::Event::PointerMoved(at)]);
    show(ctx, app, section, vec![button_at(at, true)]);
    let step = |n: f32| at + vec2(8.0 * n, 0.0);
    for n in [1.0, 2.0] {
        show(ctx, app, section, vec![egui::Event::PointerMoved(step(n))]);
    }
    if escape {
        show(
            ctx,
            app,
            section,
            key_stroke(egui::Key::Escape, Modifiers::NONE),
        );
    }
    for n in [3.0, 4.0] {
        show(ctx, app, section, vec![egui::Event::PointerMoved(step(n))]);
    }
    show(ctx, app, section, vec![button_at(step(4.0), false)]);
    show(ctx, app, section, vec![]);
}

/// Click into the field at `at`, replace its number with `text` and press `last`.
fn type_number(
    ctx: &egui::Context,
    app: &mut App,
    section: Section,
    at: Pos2,
    text: &str,
    last: egui::Key,
) {
    show(ctx, app, section, vec![egui::Event::PointerMoved(at)]);
    show(ctx, app, section, vec![button_at(at, true)]);
    show(ctx, app, section, vec![button_at(at, false)]);
    show(ctx, app, section, vec![]);
    let all = key_stroke(egui::Key::A, Modifiers::COMMAND);
    show(ctx, app, section, all);
    show(ctx, app, section, vec![egui::Event::Text(text.to_owned())]);
    show(ctx, app, section, key_stroke(last, Modifiers::NONE));
    show(ctx, app, section, vec![]);
}

/// Escape in one number field: a drag or a typed number it ends is dropped, and every edit
/// after it is saved as one step, whether or not anything was being edited at the time.
fn escape_drops_only_the_edit_it_ends(
    app: &mut App,
    section: Section,
    name: &str,
    value: fn(&App) -> Option<f64>,
) -> Result<(), String> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::fonts::install(&ctx);
    let at = field_centre(&ctx, app, section, name)?;
    let revision = |app: &App| app.session.lock().map(|s| s.revision).unwrap_or_default();

    let (saved, steps) = (value(app), revision(app));
    scrub(&ctx, app, section, at, true);
    assert_eq!(value(app), saved, "{name}: Escape drops the dragged number");
    type_number(&ctx, app, section, at, "0.9", egui::Key::Escape);
    assert_eq!(value(app), saved, "{name}: Escape drops the typed number");
    show(
        &ctx,
        app,
        section,
        key_stroke(egui::Key::Escape, Modifiers::NONE),
    );
    assert_eq!(revision(app), steps, "{name}: a cancelled edit is no step");

    type_number(&ctx, app, section, at, "0.7", egui::Key::Enter);
    assert_eq!(
        value(app),
        Some(0.7),
        "{name}: a number typed after Escape is saved: {}",
        app.message
    );
    assert_eq!(revision(app), steps + 1, "{name}: typing is one step");

    show(
        &ctx,
        app,
        section,
        key_stroke(egui::Key::Escape, Modifiers::NONE),
    );
    scrub(&ctx, app, section, at, false);
    assert!(
        value(app).is_some_and(|v| v > 0.7),
        "{name}: a drag after Escape is saved, got {:?}: {}",
        value(app),
        app.message
    );
    assert_eq!(revision(app), steps + 2, "{name}: a drag is one step");
    Ok(())
}

#[test]
fn escape_drops_a_rule_edit_and_the_next_one_is_saved() -> Result<(), String> {
    let (mut app, _) = sample(Tab::Pcb);
    escape_drops_only_the_edit_it_ends(
        &mut app,
        |app, ui| app.fab_rules_section(ui),
        "Narrowest track",
        |app| app.project.board.rules.as_ref().and_then(|r| r.min_track),
    )
}

#[test]
fn escape_drops_a_layer_thickness_edit_and_the_next_one_is_saved() -> Result<(), String> {
    let (mut app, _) = sample(Tab::Pcb);
    app.run("board.stackup_add_pair", json!({"after": "F.Cu"}));
    escape_drops_only_the_edit_it_ends(
        &mut app,
        |app, ui| app.stack_properties(ui, "side:top"),
        "Thickness",
        |app| {
            let copper = |r: &&pcbcraft_doc::LayerRecord| r.kind == "copper";
            let records = &app.project.board.layer_records;
            records.iter().find(copper).map(|r| r.thickness)
        },
    )
}

#[test]
fn escape_drops_a_reference_picture_edit_and_the_next_one_is_saved() -> Result<(), String> {
    use base64::Engine as _;
    const LOGO: &[u8] = include_bytes!("../../../io/tests/fixtures/logo-64x64-two-color.png");
    let (mut app, _) = sample(Tab::Pcb);
    let data = base64::engine::general_purpose::STANDARD.encode(LOGO);
    app.run(
        "file.attach_binary",
        json!({"name": "logo.png", "data": data}),
    );
    app.run(
        "reference_image.add",
        json!({"file": "logo.png", "view": "pcb", "x": 5, "y": 5, "scale": 0.2, "opacity": 0.5}),
    );
    escape_drops_only_the_edit_it_ends(
        &mut app,
        |app, ui| app.reference_image_section(ui),
        "Picture opacity",
        |app| app.project.reference_images.first().map(|r| r.opacity),
    )
}
