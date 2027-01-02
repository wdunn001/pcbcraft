//! Stories for the library browser: dragging a part onto the drawing and the
//! card's right-click menu. Each starts at the Library tab of the left aside.

use super::super::*;
use super::audit;
use super::modifiers::screen_of;
use super::support::*;

/// Position checks after a library drop via screen pixels and `f32` world math.
const LIBRARY_DROP_POS_TOL_MM: f64 = 1e-3;

/// A new app on the sample design with the Library tab showing.
fn library_open() -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    Ok((ctx, app))
}

/// Where the last copy of `label` was painted, if it is on screen.
fn painted_at(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
    let mut found = None;
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape
            && text.galley.text() == label
        {
            found = Some(text.pos + text.galley.size() / 2.0);
        }
    }
    found
}

fn button(pos: egui::Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// How many painted marks use the library drag ghost colour on the canvas.
fn dock_drag_ghost_marks(app: &App, output: &egui::FullOutput) -> usize {
    fn solid(c: &egui::epaint::ColorMode) -> Option<egui::Color32> {
        match c {
            egui::epaint::ColorMode::Solid(c) => Some(*c),
            egui::epaint::ColorMode::UV(_) => None,
        }
    }
    fn walk(shape: &egui::Shape, tint: egui::Color32, canvas: Rect, n: &mut usize) {
        match shape {
            egui::Shape::Vec(inner) => inner.iter().for_each(|s| walk(s, tint, canvas, n)),
            egui::Shape::Path(p) => {
                if solid(&p.stroke.color) == Some(tint) || p.fill == tint {
                    *n += usize::from(p.points.first().is_some_and(|q| canvas.contains(*q)));
                }
            }
            egui::Shape::LineSegment { stroke, points }
                if stroke.color == tint && canvas.contains(points[0]) =>
            {
                *n += 1;
            }
            egui::Shape::Circle(c)
                if (c.stroke.color == tint || c.fill == tint) && canvas.contains(c.center) =>
            {
                *n += 1;
            }
            egui::Shape::Text(t) if t.fallback_color == tint && canvas.contains(t.pos) => {
                *n += 1;
            }
            _ => {}
        }
    }
    let tint = app.ghost_tint();
    let mut n = 0;
    for clipped in &output.shapes {
        walk(&clipped.shape, tint, app.canvas_rect, &mut n);
    }
    n
}

/// World position of a built-in library drag ghost from its painted pin circles.
fn dock_drag_ghost_world(app: &App, output: &egui::FullOutput) -> Result<Point, String> {
    let tint = app.ghost_tint();
    fn walk(shape: &egui::Shape, tint: egui::Color32, canvas: Rect, out: &mut Vec<egui::Pos2>) {
        match shape {
            egui::Shape::Vec(inner) => inner.iter().for_each(|s| walk(s, tint, canvas, out)),
            egui::Shape::Circle(c) if c.fill == tint && canvas.contains(c.center) => {
                out.push(c.center);
            }
            _ => {}
        }
    }
    let mut pins = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, tint, app.canvas_rect, &mut pins);
    }
    if pins.len() < 2 {
        return Err(format!(
            "expected two ghost pin circles on the canvas, saw {}",
            pins.len()
        ));
    }
    pins.sort_by(|a, b| a.x.total_cmp(&b.x));
    let template =
        pcbcraft_doc::component_template("resistor", 1, "preview".into(), Point::new(0.0, 0.0))
            .ok_or("built-in resistor template")?;
    let pin_world = app.schematic.world(pins[0], app.canvas_rect);
    Ok(Point::new(
        pin_world.x - template.pins[0].offset.x,
        pin_world.y - template.pins[0].offset.y,
    ))
}

fn type_in_library_search(ctx: &egui::Context, app: &mut App, words: &str) -> Result<(), String> {
    tap_id(ctx, app, "textinput:Keyword or part number")?;
    for letter in words.chars() {
        frame(
            ctx,
            app,
            vec![egui::Event::Text(letter.into())],
            egui::Modifiers::NONE,
        );
    }
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// Returns the frame output while a card is held over the canvas, before release.
fn drag_card_mid_output(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
    to: egui::Pos2,
    mods: egui::Modifiers,
) -> Result<egui::FullOutput, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let from = painted_at(&output, label).ok_or_else(|| format!("no card called {label}"))?;
    let primary = egui::PointerButton::Primary;
    frame(ctx, app, vec![egui::Event::PointerMoved(from)], mods);
    frame(ctx, app, vec![button(from, primary, true)], mods);
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 6.0);
        frame(ctx, app, vec![egui::Event::PointerMoved(at)], mods);
    }
    Ok(frame(ctx, app, vec![egui::Event::PointerMoved(to)], mods))
}

/// Drag a card onto `to` and release with the modifiers held throughout.
fn drag_card_to(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
    to: egui::Pos2,
    mods: egui::Modifiers,
) -> Result<(), String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let from = painted_at(&output, label).ok_or_else(|| format!("no card called {label}"))?;
    let primary = egui::PointerButton::Primary;
    frame(ctx, app, vec![egui::Event::PointerMoved(from)], mods);
    frame(ctx, app, vec![button(from, primary, true)], mods);
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 6.0);
        frame(ctx, app, vec![egui::Event::PointerMoved(at)], mods);
    }
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(to), button(to, primary, false)],
        mods,
    );
    frame(ctx, app, vec![], mods);
    Ok(())
}

/// Press on a card and release over the left aside so the schematic never takes the drop.
fn drag_card_cancel_on_dock(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
    release: egui::Pos2,
) -> Result<(), String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let from = painted_at(&output, label).ok_or_else(|| format!("no card called {label}"))?;
    let primary = egui::PointerButton::Primary;
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(from)],
        egui::Modifiers::NONE,
    );
    frame(
        ctx,
        app,
        vec![button(from, primary, true)],
        egui::Modifiers::NONE,
    );
    for step in 1..=4 {
        let at = from + (release - from) * (step as f32 / 4.0);
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(at)],
            egui::Modifiers::NONE,
        );
    }
    frame(
        ctx,
        app,
        vec![
            egui::Event::PointerMoved(release),
            button(release, primary, false),
        ],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

#[test]
fn a_newcomer_places_a_part_with_two_clicks_and_no_drag() -> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    let before = app.project.components.len();
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let card = painted_at(&output, "Resistor").ok_or("no Resistor card")?;
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::PointerMoved(card)],
        egui::Modifiers::NONE,
    );
    authoring::tests::tap(&ctx, &mut app, "Place")?;
    assert!(
        matches!(app.tool, Tool::Place(_)),
        "the Place button arms the placement tool: {:?}",
        app.tool
    );
    let drop = egui::pos2(900.0, 500.0);
    tap_at(&ctx, &mut app, drop)?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "the second click places the part: {}",
        app.message
    );
    let placed = app
        .project
        .components
        .last()
        .ok_or("the new part should be last")?;
    let at = canvas::snap(app.schematic.world(drop, app.canvas_rect));
    assert!(
        (placed.position.x - at.x).abs() < 1e-6 && (placed.position.y - at.y).abs() < 1e-6,
        "the symbol lands where the second click went: {:?} vs {:?}",
        placed.position,
        at
    );
    Ok(())
}

#[test]
fn a_newcomer_drags_a_part_from_the_library_onto_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    assert_eq!(app.tab, Tab::Schematic, "the sample opens on the schematic");
    type_in_library_search(&ctx, &mut app, "resistor")?;
    assert_eq!(
        app.part_search, "resistor",
        "the dock search narrows the list before the drag"
    );
    let before = app.project.components.len();
    let drop = egui::pos2(900.0, 500.0);
    let mid = drag_card_mid_output(&ctx, &mut app, "Resistor", drop, egui::Modifiers::NONE)?;
    assert!(
        dock_drag_ghost_marks(&app, &mid) >= 3,
        "the built-in ghost tints the body, pin circles and pin numbers before the drop"
    );
    frame(
        &ctx,
        &mut app,
        vec![button(drop, egui::PointerButton::Primary, false)],
        egui::Modifiers::NONE,
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "letting go over the schematic adds the part: {}",
        app.message
    );
    let placed = app
        .project
        .components
        .last()
        .ok_or("the new part should be last")?;
    let at = canvas::snap(app.schematic.world(drop, app.canvas_rect));
    assert!(
        (placed.position.x - at.x).abs() < LIBRARY_DROP_POS_TOL_MM
            && (placed.position.y - at.y).abs() < LIBRARY_DROP_POS_TOL_MM,
        "the symbol lands where the pointer let go: {:?} vs {:?}",
        placed.position,
        at
    );
    assert!(
        app.project
            .board
            .footprints
            .iter()
            .all(|f| f.component != placed.id),
        "dropping on the schematic does not put anything on the board"
    );
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        before,
        "one undo removes the dropped part: {}",
        app.message
    );
    Ok(())
}

#[test]
fn library_drag_angle_snap_anchor_follows_the_press_not_the_drag_threshold() -> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    type_in_library_search(&ctx, &mut app, "resistor")?;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let from = painted_at(&output, "Resistor").ok_or("no Resistor card")?;
    let to = egui::pos2(920.0, 480.0);
    let primary = egui::PointerButton::Primary;
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::PointerMoved(from)],
        egui::Modifiers::NONE,
    );
    frame(
        &ctx,
        &mut app,
        vec![button(from, primary, true)],
        egui::Modifiers::NONE,
    );
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 6.0);
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(at)],
            egui::Modifiers::NONE,
        );
    }
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::PointerMoved(to)],
        egui::Modifiers::NONE,
    );
    let anchor = app
        .dock
        .dragged_from()
        .ok_or("a library card drag should record a press anchor")?;
    let press = app.schematic.world(from, app.canvas_rect);
    let pointer = app.schematic.world(to, app.canvas_rect);
    assert!(
        (anchor.x - press.x).abs() < 1e-6 && (anchor.y - press.y).abs() < 1e-6,
        "Shift angle snap measures from the press in world mm, not from {:?} (press {:?}, pointer {:?})",
        anchor,
        press,
        pointer
    );
    assert!(
        (anchor.x - pointer.x).abs() > 1.0 || (anchor.y - pointer.y).abs() > 1.0,
        "press and pointer should differ enough to catch a drag-threshold anchor"
    );
    Ok(())
}

#[test]
fn a_newcomer_library_drag_lands_the_same_with_move_tool_active() -> Result<(), String> {
    let drop = egui::pos2(650.0, 550.0);
    let shift = egui::Modifiers {
        shift: true,
        ..egui::Modifiers::NONE
    };
    let baseline = {
        let (ctx, mut app) = library_open()?;
        type_in_library_search(&ctx, &mut app, "resistor")?;
        let before = app.project.components.len();
        drag_card_to(&ctx, &mut app, "Resistor", drop, shift)?;
        app.project
            .components
            .get(before)
            .ok_or("the drag should add one part")?
            .position
    };
    let with_move = {
        let (ctx, mut app) = library_open()?;
        type_in_library_search(&ctx, &mut app, "resistor")?;
        let id = app
            .project
            .components
            .first()
            .ok_or("the sample design should have a part")?
            .id;
        let part_at = app
            .project
            .component(id)
            .ok_or("the sample part should still exist")?
            .position;
        let screen = app.schematic.screen(part_at, app.canvas_rect);
        tap_at(&ctx, &mut app, screen)?;
        for _ in 0..2 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        tap_strip(&ctx, &mut app, "icon:tool-move")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            matches!(app.tool, Tool::Move),
            "the move tool stays active while a library card is dragged"
        );
        let before = app.project.components.len();
        drag_card_to(&ctx, &mut app, "Resistor", drop, shift)?;
        app.project
            .components
            .get(before)
            .ok_or("the drag should add one part")?
            .position
    };
    assert!(
        (with_move.x - baseline.x).abs() < 1e-3 && (with_move.y - baseline.y).abs() < 1e-3,
        "the active move tool must not move the drop point: {:?} vs {:?}",
        with_move,
        baseline
    );
    Ok(())
}

#[test]
fn a_newcomer_library_drag_grid_snap_ignores_move_alt() -> Result<(), String> {
    let drop = egui::pos2(923.0, 483.0);
    let baseline = {
        let (ctx, mut app) = library_open()?;
        type_in_library_search(&ctx, &mut app, "resistor")?;
        let before = app.project.components.len();
        drag_card_to(&ctx, &mut app, "Resistor", drop, egui::Modifiers::NONE)?;
        app.project
            .components
            .get(before)
            .ok_or("the drag should add one part")?
            .position
    };
    let with_move_alt = {
        let (ctx, mut app) = library_open()?;
        type_in_library_search(&ctx, &mut app, "resistor")?;
        tap_strip(&ctx, &mut app, "icon:tool-move")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let alt = egui::Modifiers {
            alt: true,
            ..egui::Modifiers::NONE
        };
        let before = app.project.components.len();
        drag_card_to(&ctx, &mut app, "Resistor", drop, alt)?;
        app.project
            .components
            .get(before)
            .ok_or("the drag should add one part")?
            .position
    };
    assert!(
        (with_move_alt.x - baseline.x).abs() < 1e-3 && (with_move_alt.y - baseline.y).abs() < 1e-3,
        "alt with move armed must not turn off grid snap during a library drag: {:?} vs {:?}",
        with_move_alt,
        baseline
    );
    Ok(())
}

#[test]
fn a_newcomer_drops_a_library_part_where_the_shift_constrained_ghost_was() -> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    type_in_library_search(&ctx, &mut app, "resistor")?;
    let before = app.project.components.len();
    let drop = egui::pos2(920.0, 480.0);
    let shift = egui::Modifiers {
        shift: true,
        ..egui::Modifiers::NONE
    };
    let mid = drag_card_mid_output(&ctx, &mut app, "Resistor", drop, shift)?;
    let ghost_at = dock_drag_ghost_world(&app, &mid)?;
    let plain_at = canvas::snap(app.schematic.world(drop, app.canvas_rect));
    assert!(
        (ghost_at.x - plain_at.x).abs() > LIBRARY_DROP_POS_TOL_MM
            || (ghost_at.y - plain_at.y).abs() > LIBRARY_DROP_POS_TOL_MM,
        "with Shift held the ghost should sit off the plain snap at the pointer: {:?} vs {:?}",
        ghost_at,
        plain_at
    );
    let primary = egui::PointerButton::Primary;
    frame(
        &ctx,
        &mut app,
        vec![
            egui::Event::PointerMoved(drop),
            button(drop, primary, false),
        ],
        shift,
    );
    frame(&ctx, &mut app, vec![], shift);
    let placed = app
        .project
        .components
        .get(before)
        .ok_or("the drag should add one part")?;
    assert!(
        (placed.position.x - ghost_at.x).abs() < LIBRARY_DROP_POS_TOL_MM
            && (placed.position.y - ghost_at.y).abs() < LIBRARY_DROP_POS_TOL_MM,
        "with Shift held the part lands where the ghost was painted: {:?} vs {:?}",
        placed.position,
        ghost_at
    );
    Ok(())
}

#[test]
fn a_newcomer_does_not_see_a_library_ghost_after_a_drag_ends_off_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    type_in_library_search(&ctx, &mut app, "resistor")?;
    let cancel = egui::pos2(220.0, 400.0);
    drag_card_cancel_on_dock(&ctx, &mut app, "Resistor", cancel)?;
    assert!(
        app.dock.dragged_card().is_none(),
        "a drag that ends on the dock must clear the stored card; \
         dock_drag_clear_stale drops the ghost when no dock_part payload is in flight, \
         so a bare canvas press is not checked here"
    );
    Ok(())
}

const PASSIVE_KIND_TIP: &str =
    "Show only resistors, capacitors, inductors, diodes and similar parts. Click again to clear.";

#[test]
fn a_newcomer_keeps_their_library_search_when_switching_tabs() -> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    type_in_library_search(&ctx, &mut app, "r")?;
    let passive_chip = format!("button:{}", audit::fold_label(PASSIVE_KIND_TIP));
    tap_id(&ctx, &mut app, &passive_chip)?;
    assert!(
        app.dock.kinds.contains("passive"),
        "the passive kind filter stays on"
    );
    assert!(
        scrolled_to_left(&ctx, &mut app, "LED")?,
        "scroll the filtered list before leaving the schematic"
    );
    assert!(
        paints_text(&ctx, &mut app, "LED")?,
        "a matching part far down the list is on screen"
    );
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    app.region().left_tab = "library".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.part_search, "r",
        "the search text survives a schematic and layout round trip"
    );
    assert!(
        app.dock.kinds.contains("passive"),
        "the kind filter survives the tab switch"
    );
    assert!(
        paints_text(&ctx, &mut app, "LED")?,
        "the scroll offset is unchanged after coming back"
    );
    Ok(())
}

#[test]
fn a_newcomer_drops_a_library_part_on_a_wire_as_one_undo_step() -> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    let c = app.schematic.center;
    app.run(
        "component.add",
        json!({"kind": "resistor", "position": {"x": c.x - 15.0, "y": c.y}}),
    );
    let src = app
        .project
        .components
        .last()
        .ok_or("the first resistor should be on the sheet")?
        .clone();
    let src_pin = src.pin_position("1").ok_or("pin 1 has a spot")?;
    app.run(
        "component.add",
        json!({"kind": "resistor", "position": {"x": c.x + 15.0, "y": c.y}}),
    );
    let dst = app
        .project
        .components
        .last()
        .ok_or("the second resistor should be on the sheet")?
        .clone();
    let dst_pin = dst.pin_position("1").ok_or("pin 1 has a spot")?;
    let on_wire = canvas::snap(Point::new((src_pin.x + dst_pin.x) / 2.0, src_pin.y));
    app.run(
        "wire.place",
        json!({
            "points": [src_pin, dst_pin],
            "pins": [
                {"component": src.id, "pin": "1"},
                {"component": dst.id, "pin": "1"}
            ],
            "net": null
        }),
    );
    let before = app.project.components.len();
    let drop = screen_of(&app, on_wire);
    drag_card_to(&ctx, &mut app, "Resistor", drop, egui::Modifiers::NONE)?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "dropping on the wire adds a part the same way placement does: {}",
        app.message
    );
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        before,
        "the drop is one undo step: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_drags_a_part_from_the_library_onto_the_board() -> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Footprints,
        "the cards show footprints on the Layout"
    );
    let parts = app.project.components.len();
    let pads = app.project.board.footprints.len();
    let drop = egui::pos2(900.0, 500.0);
    let mid = drag_card_mid_output(&ctx, &mut app, "Resistor", drop, egui::Modifiers::NONE)?;
    assert_eq!(
        dock_drag_ghost_marks(&app, &mid),
        0,
        "dragging toward the board uses a name pill, not the schematic symbol ghost"
    );
    frame(
        &ctx,
        &mut app,
        vec![button(drop, egui::PointerButton::Primary, false)],
        egui::Modifiers::NONE,
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.board.footprints.len(),
        pads + 1,
        "letting go over the board places the footprint: {}",
        app.message
    );
    assert_eq!(
        app.project.components.len(),
        parts + 1,
        "the part joins the schematic as well"
    );
    let footprint = app
        .project
        .board
        .footprints
        .last()
        .ok_or("the new footprint should be last")?;
    let at = canvas::snap(app.pcb.world(drop, app.canvas_rect));
    assert!(
        (footprint.position.x - at.x).abs() < 1e-6 && (footprint.position.y - at.y).abs() < 1e-6,
        "the footprint lands where the pointer let go: {:?} vs {:?}",
        footprint.position,
        at
    );
    let part = app
        .project
        .components
        .iter()
        .find(|c| c.id == footprint.component)
        .ok_or("the footprint belongs to a part")?;
    assert_eq!(
        part.position.x, 0.0,
        "the schematic symbol waits unplaced at the left edge, not at the board spot"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_part_from_its_right_click_menu() -> Result<(), String> {
    let (ctx, mut app) = library_open()?;
    let before = app.project.components.len();
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let card = painted_at(&output, "Resistor").ok_or("no Resistor card")?;
    let secondary = egui::PointerButton::Secondary;
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::PointerMoved(card)],
        egui::Modifiers::NONE,
    );
    frame(
        &ctx,
        &mut app,
        vec![
            button(card, secondary, true),
            button(card, secondary, false),
        ],
        egui::Modifiers::NONE,
    );
    assert!(
        paints_text(&ctx, &mut app, "Place on schematic")?,
        "a right click on a card opens its menu"
    );
    assert!(
        paints_text(&ctx, &mut app, "Show source and licence")?,
        "the menu can say where the part comes from"
    );
    authoring::tests::tap(&ctx, &mut app, "Place on schematic")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "the menu entry places the part: {}",
        app.message
    );
    Ok(())
}
