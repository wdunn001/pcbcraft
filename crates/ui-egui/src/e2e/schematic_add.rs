//! Stories for the Schematic tool strip: wiring on the row, a Draw menu for sheet
//! shapes, one Add menu for labels, power, buses and ports, and placing that keeps going until Esc.

use super::super::*;
use super::board::right_click;
use super::modifiers::{centre_of, click, drag, hover as hover_to, press as press_button, sample};
use super::support::*;
use crate::authoring;
use egui::Modifiers;

/// A pin on screen that already sits on a net, as a world point.
fn pin_on_a_net(app: &App) -> Result<Point, String> {
    for comp in &app.project.components {
        for pin in &comp.pins {
            if pin.net.is_none() {
                continue;
            }
            if let Some(at) = comp.pin_position(&pin.number)
                && app.canvas_rect.contains(modifiers_screen(app, at))
            {
                return Ok(at);
            }
        }
    }
    Err("the sample has no wired pin on screen".to_owned())
}

fn modifiers_screen(app: &App, at: Point) -> egui::Pos2 {
    super::modifiers::screen_of(app, at)
}

/// Painted line or outline segments within `reach` pixels of a screen point.
fn marks_near(output: &egui::FullOutput, at: egui::Pos2, reach: f32) -> usize {
    fn walk(shape: &egui::Shape, at: egui::Pos2, reach: f32, n: &mut usize) {
        let close = |p: &egui::Pos2| p.distance(at) <= reach;
        match shape {
            egui::Shape::Vec(inner) => inner.iter().for_each(|s| walk(s, at, reach, n)),
            egui::Shape::Path(path) if path.points.iter().any(close) => *n += 1,
            egui::Shape::LineSegment { points, .. } if points.iter().any(close) => *n += 1,
            _ => {}
        }
    }
    let mut n = 0;
    for clipped in &output.shapes {
        walk(&clipped.shape, at, reach, &mut n);
    }
    n
}

fn schematic_preview_without(
    project: &pcbcraft_doc::Project,
    shape: &str,
) -> Result<Vec<u8>, String> {
    let mut clone = project.clone();
    clone
        .graphics
        .retain(|g| g.layer != "schematic" || g.shape != shape);
    pcbcraft_io::preview_png(&clone, "schematic").map_err(|e| format!("preview plot failed: {e}"))
}

/// Undo the last engine edit.
fn undo(app: &mut App) -> Result<(), String> {
    app.session
        .lock()
        .map_err(|_| "session is busy".to_owned())?
        .undo()
        .map_err(|e| e.to_string())?;
    app.refresh();
    Ok(())
}

#[test]
fn a_newcomer_finds_labels_and_flags_under_add() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    for gone in ["icon:tool-place-part", "icon:tool-label"] {
        assert!(
            !on_screen(&ctx, &mut app, gone),
            "{gone} is not a button on the Schematic strip"
        );
    }
    assert!(
        on_screen(&ctx, &mut app, "icon:tool-wire"),
        "Wire sits on the Schematic strip"
    );
    tap_strip(&ctx, &mut app, "icon:tool-add")?;
    for name in ["Label", "Power symbol", "Bus", "Port"] {
        assert!(
            paints_text(&ctx, &mut app, name)?,
            "the Add menu lists {name}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_adds_net_labels_until_esc() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    tap_strip(&ctx, &mut app, "icon:tool-label")?;
    assert!(
        matches!(
            app.tool,
            Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Local)
        ),
        "Add then Label arms the label tool: {}",
        app.message
    );
    let pin = pin_on_a_net(&app)?;
    let before = app.project.labels.len();
    let at = modifiers_screen(&app, pin);
    click(&ctx, &mut app, at, Modifiers::NONE);
    assert_eq!(
        app.project.labels.len(),
        before + 1,
        "the first click puts a label on the pin's net: {}",
        app.message
    );
    assert!(
        matches!(app.tool, Tool::SchematicLabel(_)),
        "the label tool stays armed for the next one"
    );
    click(&ctx, &mut app, at, Modifiers::NONE);
    assert_eq!(
        app.project.labels.len(),
        before + 2,
        "a second click places a second label"
    );
    key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        matches!(app.tool, Tool::Select),
        "Esc stops placing and goes back to Select"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_the_placing_hint() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    tap_strip(&ctx, &mut app, "icon:tool-power")?;
    assert!(
        paints_text(&ctx, &mut app, "Press Esc to stop")?,
        "the hint says what is armed and how to stop"
    );
    assert!(
        paints_text(&ctx, &mut app, "Power symbol:")?,
        "the hint names the armed kind"
    );
    Ok(())
}

#[test]
fn a_newcomer_flags_a_pin_no_connect_and_keeps_going() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    tap_strip(&ctx, &mut app, "icon:tool-noconnect")?;
    assert!(matches!(app.tool, Tool::NoConnect), "No connect is armed");
    assert!(
        paints_text(&ctx, &mut app, "Press Esc to stop")?,
        "the hint tells how to stop"
    );
    Ok(())
}

#[test]
fn a_newcomer_moves_a_part_by_dragging_it() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    assert!(
        on_screen(&ctx, &mut app, "icon:tool-move"),
        "Move sits on the Schematic strip"
    );
    let c = app.schematic.center;
    app.run(
        "component.add",
        json!({"kind": "resistor", "position": Point::new(c.x, c.y + 8.0)}),
    );
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let id = app
        .project
        .components
        .last()
        .map(|p| p.id)
        .ok_or("no part")?;
    let start = app.project.component(id).ok_or("no part")?.position;
    let from = centre_of(&app, id)?;
    drag(
        &ctx,
        &mut app,
        from,
        from + egui::vec2(60.0, 0.0),
        Modifiers::NONE,
    );
    let end = app.project.component(id).ok_or("part vanished")?.position;
    assert!(
        (end.x - start.x).abs() > 1.0,
        "dragging the part body moved it: {start:?} to {end:?} ({})",
        app.message
    );
    assert!(matches!(app.tool, Tool::Select), "no tool was needed");
    Ok(())
}

#[test]
fn a_newcomer_cancels_a_drag_with_escape_and_the_design_stays_as_it_was() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let c = app.schematic.center;
    app.run(
        "component.add",
        json!({"kind": "resistor", "position": Point::new(c.x, c.y + 8.0)}),
    );
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let id = app
        .project
        .components
        .last()
        .map(|p| p.id)
        .ok_or("no part")?;
    let start = app.project.component(id).ok_or("no part")?.position;
    let from = centre_of(&app, id)?;
    let away = from + egui::vec2(60.0, 0.0);
    let revision = |app: &App| -> Result<u64, String> {
        app.session
            .lock()
            .map(|s| s.revision)
            .map_err(|_| "session is busy".to_owned())
    };
    let before = revision(&app)?;

    // Grab the part, pull it away, then change your mind with Escape while
    // the button is still down.
    hover_to(&ctx, &mut app, from, Modifiers::NONE);
    hover_to(&ctx, &mut app, from, Modifiers::NONE);
    press_button(&ctx, &mut app, from, true, Modifiers::NONE);
    for step in 1..=6 {
        hover_to(
            &ctx,
            &mut app,
            from + (away - from) * (step as f32 / 6.0),
            Modifiers::NONE,
        );
    }
    assert!(app.drag.is_some(), "the part is being carried");
    key(&ctx, &mut app, egui::Key::Escape);
    assert!(app.drag.is_none(), "Escape put the part down");
    press_button(&ctx, &mut app, away, false, Modifiers::NONE);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let after = app.project.component(id).ok_or("part vanished")?.position;
    assert_eq!(
        after, start,
        "the part is back where it was ({})",
        app.message
    );
    assert_eq!(
        revision(&app)?,
        before,
        "the cancelled drag left no history entry"
    );

    // The same drag without Escape moves the part, as one edit.
    drag(&ctx, &mut app, from, away, Modifiers::NONE);
    let moved = app.project.component(id).ok_or("part vanished")?.position;
    assert!(
        (moved.x - start.x).abs() > 1.0,
        "the second drag moved the part: {start:?} to {moved:?}"
    );
    assert_eq!(revision(&app)?, before + 1, "the move is one edit");
    Ok(())
}

#[test]
fn a_newcomer_marks_a_pin_no_connect() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    // Add a resistor to get a fresh unconnected pin.
    let c = app.schematic.center;
    app.run(
        "component.add",
        json!({ "kind": "resistor", "position": Point::new(c.x, c.y + 8.0) }),
    );
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let id = app
        .project
        .components
        .last()
        .map(|p| p.id)
        .ok_or("no part")?;
    let part = app.project.component(id).ok_or("no part")?;
    let pin_num = part.pins.first().map(|p| &p.number).ok_or("no pin")?;
    let at = part.pin_position(pin_num).ok_or("pin has no position")?;
    let screen = super::modifiers::screen_of(&app, at);
    right_click(&ctx, &mut app, screen);
    authoring::tests::tap(&ctx, &mut app, "Mark no connect")?;
    assert_eq!(
        app.project.no_connects.len(),
        1,
        "the pin is flagged: {}",
        app.message
    );
    assert!(
        matches!(app.tool, Tool::Select),
        "the tool is still Select, not No connect: {}",
        app.message
    );
    // Toggle it off.
    let screen = super::modifiers::screen_of(&app, at);
    right_click(&ctx, &mut app, screen);
    authoring::tests::tap(&ctx, &mut app, "Mark no connect")?;
    assert!(
        app.project.no_connects.is_empty(),
        "the flag is cleared: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_is_told_why_a_wired_pin_cannot_be_no_connect() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    // Find a pin that is already on a wire.
    let pin = pin_on_a_net(&app)?;
    let screen = super::modifiers::screen_of(&app, pin);
    right_click(&ctx, &mut app, screen);
    authoring::tests::tap(&ctx, &mut app, "Mark no connect")?;
    assert!(
        app.project.no_connects.is_empty(),
        "no flag was added for a wired pin: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "This pin is wired to something")?,
        "the connected message is shown"
    );
    Ok(())
}

/// Where on the canvas a newcomer clicks to drop a note: an open patch near the top left.
fn open_patch(app: &App) -> egui::Pos2 {
    app.canvas_rect.left_top() + egui::vec2(160.0, 140.0)
}

#[test]
fn a_newcomer_adds_text_to_the_sheet() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let before = app.project.graphics.len();
    tap_strip(&ctx, &mut app, "icon:tool-text")?;
    assert!(
        matches!(app.tool, Tool::SheetText),
        "Add then Text arms the text tool: {}",
        app.message
    );
    let at = open_patch(&app);
    click(&ctx, &mut app, at, Modifiers::NONE);
    assert!(
        on_screen(&ctx, &mut app, "textinput:Sheet text"),
        "a click on the sheet opens the note field"
    );
    type_into(&ctx, &mut app, "textinput:Sheet text", "Power stage")?;
    let note = app
        .project
        .graphics
        .iter()
        .find(|g| g.shape == "text" && g.text == "Power stage")
        .ok_or_else(|| format!("no note on the sheet: {}", app.message))?;
    assert_eq!(note.layer, "schematic", "the note belongs to the schematic");
    assert!(
        (note.width - 2.5).abs() < 1e-9,
        "sheet text uses the readable default height, not the stroke default: {}",
        note.width
    );
    assert_eq!(app.project.graphics.len(), before + 1, "one note was added");
    assert!(
        matches!(app.tool, Tool::Select),
        "the tool goes back to Select after the note is placed"
    );
    assert!(
        !on_screen(&ctx, &mut app, "textinput:Sheet text"),
        "the note field closes once the note is placed"
    );
    Ok(())
}

#[test]
fn a_newcomer_drops_a_note_with_esc() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let before = app.project.graphics.len();
    tap_strip(&ctx, &mut app, "icon:tool-text")?;
    let at = open_patch(&app);
    click(&ctx, &mut app, at, Modifiers::NONE);
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Text("Never placed".to_owned())],
        Modifiers::NONE,
    );
    key(&ctx, &mut app, egui::Key::Escape);
    assert_eq!(
        app.project.graphics.len(),
        before,
        "Esc places nothing: {}",
        app.message
    );
    assert!(matches!(app.tool, Tool::Select), "Esc goes back to Select");
    assert!(
        !on_screen(&ctx, &mut app, "textinput:Sheet text"),
        "Esc closes the note field"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_nothing_for_an_empty_note() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let before = app.project.graphics.len();
    tap_strip(&ctx, &mut app, "icon:tool-text")?;
    let at = open_patch(&app);
    click(&ctx, &mut app, at, Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::Enter);
    assert_eq!(
        app.project.graphics.len(),
        before,
        "an empty note places nothing: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_draws_a_rectangle_on_the_sheet() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let before = app.project.graphics.len();
    tap_strip(&ctx, &mut app, "icon:tool-box")?;
    assert!(
        matches!(
            app.tool,
            Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Rect)
        ),
        "Box on the strip arms the rectangle tool: {}",
        app.message
    );
    let at1 = open_patch(&app);
    click(&ctx, &mut app, at1, Modifiers::NONE);
    assert!(
        app.sheet_shape_start.is_some(),
        "the first click stored the start point"
    );
    let at2 = at1 + egui::vec2(80.0, 60.0);
    click(&ctx, &mut app, at2, Modifiers::NONE);
    assert_eq!(
        app.project.graphics.len(),
        before + 1,
        "the second click placed a rectangle: {}",
        app.message
    );
    let graphic = app
        .project
        .graphics
        .last()
        .ok_or_else(|| format!("no graphic on the sheet: {}", app.message))?;
    assert_eq!(graphic.shape, "rect", "the placed graphic is a rectangle");
    assert_eq!(
        graphic.layer, "schematic",
        "the rectangle belongs to the schematic"
    );
    assert_eq!(
        graphic.points.len(),
        2,
        "the rectangle has two corner points"
    );
    assert!(
        matches!(
            app.tool,
            Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Rect)
        ),
        "the rectangle tool stays armed for the next one"
    );
    key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        matches!(app.tool, Tool::Select),
        "Esc stops placing and goes back to Select"
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.graphics.len(),
        before,
        "one undo removes the rectangle"
    );
    Ok(())
}

#[test]
fn a_newcomer_arms_the_arc_tool_from_the_schematic_strip() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    tap_strip(&ctx, &mut app, "icon:tool-arc")?;
    assert!(
        matches!(
            app.tool,
            Tool::SheetShape(crate::sheet_shape_tool::SheetShapeKind::Arc)
        ),
        "Arc arms the sheet arc tool: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_draws_a_box_from_the_draw_menu() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let before = app.project.graphics.len();
    tap_strip(&ctx, &mut app, "icon:tool-draw")?;
    authoring::tests::tap(&ctx, &mut app, "Box")?;
    assert!(
        matches!(
            app.tool,
            Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Rect)
        ),
        "Box in the Draw menu arms the rectangle tool: {}",
        app.message
    );
    let at1 = open_patch(&app);
    click(&ctx, &mut app, at1, Modifiers::NONE);
    let at2 = at1 + egui::vec2(80.0, 60.0);
    click(&ctx, &mut app, at2, Modifiers::NONE);
    assert_eq!(
        app.project.graphics.len(),
        before + 1,
        "two clicks on the sheet place one rectangle: {}",
        app.message
    );
    Ok(())
}

fn tab_key() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: Some(egui::Key::Tab),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn enter_key() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: Some(egui::Key::Enter),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Screen centre of the pressable control with this spoken label in `output`.
fn pressable_label_center(output: &egui::FullOutput, label: &str) -> Result<egui::Pos2, String> {
    use egui::accesskit::Role;
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .ok_or_else(|| {
            "the accessibility tree is missing while the Draw menu should be open".to_string()
        })?;
    for (_, node) in &update.nodes {
        if node.role() != Role::Button || node.label().unwrap_or_default().trim() != label {
            continue;
        }
        let Some(b) = node.bounds() else {
            continue;
        };
        return Ok(egui::pos2(
            ((b.x0 + b.x1) / 2.0) as f32,
            ((b.y0 + b.y1) / 2.0) as f32,
        ));
    }
    Err(format!("Draw menu row {label} is not on screen"))
}

/// The Draw shape submenu is open when its row labels are pressable buttons on screen.
fn draw_menu_is_open(output: &egui::FullOutput) -> bool {
    pressable_label_center(output, "Line").is_ok()
}

/// Press Tab until the named control holds focus.
fn tab_to_focus(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    for _ in 0..250 {
        let out = frame(ctx, app, vec![tab_key()], egui::Modifiers::NONE);
        if crate::a11y::audit::focused_name(ctx, &out).as_deref() == Some(name) {
            return Ok(());
        }
    }
    Err(format!("Tab never reached {name}"))
}

#[test]
fn a_newcomer_reaches_every_shape_tool_by_keyboard() -> Result<(), String> {
    use crate::a11y::audit;
    use crate::sheet_shape_tool::SheetShapeKind;
    let (mut app, ctx) = sample(Tab::Schematic);
    ctx.enable_accesskit();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let cases: [(&str, SheetShapeKind, &str); 5] = [
        ("Line", SheetShapeKind::Line, "two points"),
        ("Box", SheetShapeKind::Rect, "opposite corners"),
        ("Circle", SheetShapeKind::Circle, "radius"),
        ("Arc", SheetShapeKind::Arc, "three points"),
        ("Outline", SheetShapeKind::Polygon, "closed outline"),
    ];
    tab_to_focus(&ctx, &mut app, "Draw")?;
    frame(&ctx, &mut app, vec![enter_key()], egui::Modifiers::NONE);
    let open = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let tree_labels: Vec<_> = audit::nodes(&open)
        .into_iter()
        .map(|(_, _, label)| label)
        .collect();
    for (name, _, _) in cases {
        assert!(
            tree_labels.iter().any(|l| l == name),
            "the Draw menu lists {name}: {tree_labels:?}"
        );
    }
    key(&ctx, &mut app, egui::Key::Escape);
    let after_close = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !draw_menu_is_open(&after_close),
        "the Draw menu must be closed before the row loop so Enter on Draw opens it"
    );
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.tooltip_grace_time = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    for (name, _, tip_bit) in cases {
        tab_to_focus(&ctx, &mut app, "Draw")?;
        frame(&ctx, &mut app, vec![enter_key()], egui::Modifiers::NONE);
        let open = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let at = pressable_label_center(&open, name)?;
        for _ in 0..2 {
            frame(
                &ctx,
                &mut app,
                vec![egui::Event::PointerMoved(at)],
                egui::Modifiers::NONE,
            );
        }
        assert!(
            paints_text(&ctx, &mut app, tip_bit)?,
            "the {name} row has a tooltip that mentions {tip_bit}"
        );
        key(&ctx, &mut app, egui::Key::Escape);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    for (name, kind, _) in cases {
        tab_to_focus(&ctx, &mut app, "Draw")?;
        frame(&ctx, &mut app, vec![enter_key()], egui::Modifiers::NONE);
        tab_to_focus(&ctx, &mut app, name)?;
        frame(&ctx, &mut app, vec![enter_key()], egui::Modifiers::NONE);
        assert!(
            matches!(app.tool, Tool::SheetShape(active) if active == kind),
            "Enter on {name} arms the shape tool without the pointer: {:?}",
            app.tool
        );
        key(&ctx, &mut app, egui::Key::Escape);
        assert!(matches!(app.tool, Tool::Select), "Esc returns to Select");
    }
    Ok(())
}

#[test]
fn menu_closed_before_loop_so_enter_does_not_toggle_shut() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    ctx.enable_accesskit();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tab_to_focus(&ctx, &mut app, "Draw")?;
    frame(&ctx, &mut app, vec![enter_key()], egui::Modifiers::NONE);
    let open = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        draw_menu_is_open(&open),
        "Enter on Draw should open the shape menu"
    );
    tab_to_focus(&ctx, &mut app, "Draw")?;
    frame(&ctx, &mut app, vec![enter_key()], egui::Modifiers::NONE);
    let toggled = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !draw_menu_is_open(&toggled),
        "Enter on Draw while the menu is still open toggles it shut"
    );
    key(&ctx, &mut app, egui::Key::Escape);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tab_to_focus(&ctx, &mut app, "Draw")?;
    frame(&ctx, &mut app, vec![enter_key()], egui::Modifiers::NONE);
    let reopened = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        draw_menu_is_open(&reopened),
        "Esc then Enter on Draw should open the menu again for the row loop"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_schematic_dimension() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let groups_before = app.project.graphic_groups.len();
    tap_strip(&ctx, &mut app, "icon:tool-dimension")?;
    assert!(
        matches!(app.tool, Tool::SheetDimension),
        "Dimension arms the sheet dimension tool: {}",
        app.message
    );
    app.canvas_click(Point::new(60.0, 60.0), 10.0);
    app.canvas_click(Point::new(90.0, 60.0), 10.0);
    assert_eq!(
        app.project.graphic_groups.len(),
        groups_before + 1,
        "a dimension group was added: {}",
        app.message
    );
    assert!(
        app.project
            .graphics
            .iter()
            .any(|g| g.layer == "schematic" && g.shape == "text" && g.text.contains('.')),
        "the dimension reading is on the sheet: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_drops_a_part_table_on_the_sheet() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let lines_before = app
        .project
        .graphics
        .iter()
        .filter(|g| g.layer == "schematic" && g.shape == "line")
        .count();
    tap_strip(&ctx, &mut app, "icon:tool-part-table")?;
    assert!(
        matches!(app.tool, Tool::SheetPartTable),
        "Part table arms the table tool: {}",
        app.message
    );
    app.canvas_click(Point::new(70.0, 70.0), 10.0);
    let lines_after = app
        .project
        .graphics
        .iter()
        .filter(|g| g.layer == "schematic" && g.shape == "line")
        .count();
    assert!(
        lines_after > lines_before + 2,
        "the table grid lines appear on the sheet: {} -> {} ({})",
        lines_before,
        lines_after,
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_draws_a_schematic_box_and_a_heading() -> Result<(), String> {
    use super::modifiers::{click, screen_of};
    use super::support::type_into;
    let (mut app, ctx) = sample(Tab::Schematic);
    tap_strip(&ctx, &mut app, "icon:tool-box")?;
    app.canvas_click(Point::new(20.0, 30.0), 10.0);
    app.canvas_click(Point::new(50.0, 45.0), 10.0);
    let rect = app
        .project
        .graphics
        .iter()
        .find(|g| g.layer == "schematic" && g.shape == "rect")
        .ok_or_else(|| format!("a box is on the sheet: {}", app.message))?;
    assert_eq!(rect.layer, "schematic");
    let box_corner = rect.points[0];
    tap_strip(&ctx, &mut app, "icon:tool-text")?;
    let note_at = Point::new(22.0, 28.0);
    let at = screen_of(&app, note_at);
    click(&ctx, &mut app, at, egui::Modifiers::NONE);
    type_into(&ctx, &mut app, "textinput:Sheet text", "Block title")?;
    let text = app
        .project
        .graphics
        .iter()
        .find(|g| g.layer == "schematic" && g.shape == "text" && g.text == "Block title")
        .ok_or_else(|| format!("the heading is on the sheet: {}", app.message))?;
    assert_eq!(text.layer, "schematic");
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let box_on_canvas = screen_of(&app, box_corner);
    assert!(
        marks_near(&output, box_on_canvas, 12.0) > 0,
        "the canvas draws the box outline"
    );
    assert!(
        paints_text(&ctx, &mut app, "Block title")?,
        "the canvas shows the heading text"
    );
    let full = pcbcraft_io::preview_png(&app.project, "schematic")
        .map_err(|e| format!("plot with shapes failed: {e}"))?;
    let without_heading = schematic_preview_without(&app.project, "text")?;
    let without_box = schematic_preview_without(&app.project, "rect")?;
    assert_ne!(
        full, without_heading,
        "the schematic preview draws the heading strokes"
    );
    assert_ne!(
        full, without_box,
        "the schematic preview draws the box outline"
    );
    assert_ne!(
        without_heading, without_box,
        "the box and heading change different parts of the preview"
    );
    Ok(())
}
