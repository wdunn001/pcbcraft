//! Everyday editing stories: pick several objects, copy a corner, measure, clean up tracks.

use super::super::*;
use super::support::*;
use pcbcraft_doc::Component;

fn sample() -> App {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app
}

fn two_parts(app: &App) -> Result<(Id, Id), String> {
    let mut parts: Vec<&Component> = app.project.components.iter().collect();
    parts.sort_by(|a, b| a.position.x.total_cmp(&b.position.x));
    match parts.as_slice() {
        [a, b, ..] => Ok((a.id, b.id)),
        _ => Err("the sample needs two parts".into()),
    }
}

#[test]
fn a_newcomer_reads_the_part_kind_and_copies_one_object() -> Result<(), String> {
    let mut app = sample();
    app.tab = Tab::Schematic;
    app.tool_call(
        "pad.add",
        json!({"shape":"circle","width":1.6,"position":{"x":10.0,"y":10.0}}),
    );
    let part = app
        .project
        .components
        .iter()
        .find(|c| c.kind == "test_point")
        .map(|c| c.id)
        .ok_or_else(|| app.message.clone())?;
    app.select(Some(part));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Test point")?,
        "Properties names the kind"
    );
    let shown = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        shown.shapes.iter().all(|shape| !matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "test_point"
        )),
        "the internal identifier is not shown"
    );
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Copy],
        egui::Modifiers::NONE,
    );
    assert_eq!(app.message, "Copied 1 object");
    Ok(())
}

#[test]
fn a_newcomer_copies_a_corner_of_the_board() -> Result<(), String> {
    let mut app = sample();
    app.tab = Tab::Schematic;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (first, second) = two_parts(&app)?;
    let (lo1, hi1) = app.bounds_of(first).ok_or("first part has no box")?;
    let (lo2, hi2) = app.bounds_of(second).ok_or("second part has no box")?;
    let margin = 8.0;
    let lo = Point::new(lo1.x.min(lo2.x) - margin, lo1.y.min(lo2.y) - margin);
    let hi = Point::new(hi1.x.max(hi2.x) + margin, hi1.y.max(hi2.y) + margin);
    let before = app.project.components.len();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.ids_in_rect(lo, hi).contains(&first) && app.ids_in_rect(lo, hi).contains(&second),
        "the box corners cover both parts before the drag"
    );
    box_select_by_drag(&ctx, &mut app, lo, hi)?;
    let picked = app.selection();
    assert!(
        picked.contains(&first) && picked.contains(&second),
        "the box picks both parts: {}",
        app.message
    );
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Copy],
        egui::Modifiers::NONE,
    );
    assert_eq!(app.message, "Copied 2 objects");
    let text = app.edit.clip.clone().ok_or("Ctrl+C should copy text")?;
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Paste(text)],
        egui::Modifiers::NONE,
    );
    assert_eq!(
        app.project.components.len(),
        before + picked.len(),
        "Ctrl+V adds one copy per picked part: {}",
        app.message
    );
    let copies = app.selection();
    assert_eq!(copies.len(), picked.len(), "the copies are the selection");
    assert!(copies.iter().all(|c| !picked.contains(c)));
    let first_copy = copies[0];
    let from = app
        .project
        .component(first_copy)
        .ok_or("copy missing")?
        .position;
    app.move_selection(3.0, 0.0);
    let to = app
        .project
        .component(first_copy)
        .ok_or("copy missing")?
        .position;
    assert!(
        (to.x - from.x - 3.0).abs() < 1e-9,
        "the copies move together"
    );
    assert_eq!(app.project.components.len(), before + picked.len());
    Ok(())
}

#[test]
fn a_newcomer_measures_between_two_holes() -> Result<(), String> {
    let mut app = sample();
    app.tab = Tab::Pcb;
    app.run(
        "board.hole_place",
        json!({"position":{"x":10.0,"y":10.0},"diameter":3.2}),
    );
    app.run(
        "board.hole_place",
        json!({"position":{"x":16.0,"y":18.0},"diameter":3.2}),
    );
    assert_eq!(app.project.board.holes.len(), 2, "{}", app.message);
    let ctx = egui::Context::default();
    let key = egui::Event::Key {
        key: egui::Key::U,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&ctx, &mut app, vec![key], egui::Modifiers::NONE);
    assert!(matches!(app.tool, Tool::Measure), "U arms the measure tool");
    // Clicks land near the holes and snap onto their centres.
    app.canvas_click(Point::new(10.2, 9.9), 10.0);
    app.canvas_click(Point::new(15.9, 18.1), 10.0);
    let reading = app.measure_readout().ok_or("no reading")?;
    assert!(reading.contains("Distance 10.00 mm"), "{reading}");
    assert!(
        reading.contains("dx 6.00") && reading.contains("dy 8.00"),
        "{reading}"
    );
    assert_eq!(app.message, reading, "the status strip carries the reading");
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        egui::Modifiers::NONE,
    );
    assert!(app.measure_readout().is_none(), "Esc clears the reading");
    assert!(matches!(app.tool, Tool::Select));
    Ok(())
}

/// The sample board with two holes, measured by hand with the toolbar ruler.
fn measured_board() -> Result<(App, egui::Context), String> {
    let mut app = sample();
    app.change_tab(Tab::Pcb);
    let holes = [Point::new(10.0, 10.0), Point::new(16.0, 18.0)];
    for at in holes {
        app.run("board.hole_place", json!({"position": at, "diameter": 3.2}));
    }
    let ctx = egui::Context::default();
    tap_strip(&ctx, &mut app, "icon:tool-measure")?;
    for at in holes {
        let screen = pcb_screen(&app, at);
        tap_at(&ctx, &mut app, screen)?;
    }
    assert!(
        paints_text(&ctx, &mut app, "10.00 mm")?,
        "the ruler draws its length: {}",
        app.message
    );
    Ok((app, ctx))
}

fn assert_ruler_gone(ctx: &egui::Context, app: &mut App, way: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    assert!(app.edit.measure.is_none(), "{way} dismisses the drawn line");
    assert!(
        app.measure_readout().is_none(),
        "{way} dismisses the reading"
    );
    assert!(
        !paints_text(ctx, app, "10.00 mm")?,
        "{way} leaves no length on screen"
    );
    Ok(())
}

#[test]
fn a_newcomer_puts_the_ruler_away_by_picking_another_tool() -> Result<(), String> {
    let (mut app, ctx) = measured_board()?;
    tap_strip(&ctx, &mut app, "icon:tool-select")?;
    assert!(matches!(app.tool, Tool::Select), "Select is picked");
    assert_ruler_gone(&ctx, &mut app, "Picking Select")?;

    let (mut app, ctx) = measured_board()?;
    tap_strip(&ctx, &mut app, "icon:tool-via")?;
    assert!(matches!(app.tool, Tool::Via), "Via is picked");
    assert_ruler_gone(&ctx, &mut app, "Picking Via")?;

    let (mut app, ctx) = measured_board()?;
    crate::authoring::tests::tap(&ctx, &mut app, "Schematic")?;
    assert_eq!(app.tab, Tab::Schematic, "the Schematic tab is open");
    assert_ruler_gone(&ctx, &mut app, "Switching tabs")
}

#[test]
fn a_newcomer_leaves_the_plot_ruler_by_switching_tabs() -> Result<(), String> {
    let mut app = sample();
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    {
        let _tall = TallScope::enter();
        crate::authoring::tests::tap(&ctx, &mut app, "Measure")?;
    }
    assert!(
        paints_text_tall(&ctx, &mut app, "Measure (on)")?,
        "the plot ruler is on"
    );
    crate::authoring::tests::tap(&ctx, &mut app, "Schematic")?;
    crate::authoring::tests::tap(&ctx, &mut app, "Manufacture")?;
    assert!(
        !paints_text_tall(&ctx, &mut app, "Measure (on)")?,
        "coming back finds the plot ruler off"
    );
    Ok(())
}

#[test]
fn a_newcomer_extends_selection_with_shift_click() -> Result<(), String> {
    let mut app = sample();
    app.tab = Tab::Schematic;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (first, second) = two_parts(&app)?;
    let at = |app: &App, id: Id| app.project.component(id).map(|c| c.position);
    let p1 = at(&app, first).ok_or("first part missing")?;
    let p2 = at(&app, second).ok_or("second part missing")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let on_first = super::modifiers::centre_of(&app, first)?;
    super::modifiers::click(&ctx, &mut app, on_first, egui::Modifiers::NONE);
    assert_eq!(app.selection(), vec![first], "{p1:?} {}", app.message);
    let on_second = super::modifiers::centre_of(&app, second)?;
    super::modifiers::click(&ctx, &mut app, on_second, egui::Modifiers::SHIFT);
    assert_eq!(
        app.selection(),
        vec![first, second],
        "Shift+click adds the part at {p2:?}: {}",
        app.message
    );
    let before = app.project.components.len();
    assert!(
        scrolled_to(&ctx, &mut app, "Duplicate")?,
        "two parts selected shows Duplicate in Properties: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Duplicate")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.components.len(),
        before + 2,
        "Duplicate in Properties copies both parts: {}",
        app.message
    );
    assert!(
        scrolled_to(&ctx, &mut app, "Delete")?,
        "the pair still selected offers Delete: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Delete")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.components.len(),
        before,
        "Delete in Properties removes both selected parts: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_finds_editing_shortcuts_in_the_keyboard_list() -> Result<(), String> {
    let mut app = sample();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Help")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Shortcuts")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.shortcuts_open,
        "the Help menu opens the keyboard shortcuts list"
    );
    // The new rows sit below the fold, so wheel down the list and gather what it shows.
    let over = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE)
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(t) if t.galley.text() == "Undo the last action" => Some(t.pos),
            _ => None,
        })
        .ok_or("the list opens on its first row")?;
    // Each row is a key cell and an action cell on one line.
    let mut rows = Vec::new();
    for _ in 0..40 {
        let output = frame(
            &ctx,
            &mut app,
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
    for (key, action) in [
        ("Ctrl+C", "Copy the selected objects as text"),
        ("Ctrl+V", "Paste the copied objects, ready to move"),
        ("Ctrl+A", "Select every object that is not locked or hidden"),
        ("Shift+click", "Add an object to the selection"),
        (
            "Ctrl+click",
            "Add an object to the selection or take it out",
        ),
        (
            "Drag on empty canvas",
            "Draw a box and select what it touches",
        ),
        ("U", "Measure tool: click two points to read the distance"),
    ] {
        assert!(
            rows.iter().any(|(k, a)| k == key && a == action),
            "scrolling the keyboard shortcuts window should reach {key}: {action}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_runs_track_cleanup_from_the_menu() -> Result<(), String> {
    let mut app = sample();
    app.tab = Tab::Pcb;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_strip(&ctx, &mut app, "button:More")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Clean up tracks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.message.starts_with("Track cleanup"),
        "the menu reports a count: {}",
        app.message
    );
    Ok(())
}

/// Four resistors placed by hand and synced to the board, at staggered heights.
fn four_board_parts() -> Result<(App, Vec<Id>), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    for (i, y) in [10.0, 14.0, 8.0, 12.0].into_iter().enumerate() {
        app.run(
            "component.add",
            json!({"kind":"resistor","position":{"x":10.0 + 12.0 * i as f64,"y":y}}),
        );
    }
    app.run("board.sync", json!({}));
    app.change_tab(Tab::Pcb);
    let ids: Vec<Id> = app.project.board.footprints.iter().map(|f| f.id).collect();
    if ids.len() < 4 {
        return Err(format!("the board needs four parts: {}", app.message));
    }
    Ok((app, ids))
}

#[test]
fn a_newcomer_lines_up_four_connectors() -> Result<(), String> {
    let (mut app, ids) = four_board_parts()?;
    let ys = |app: &App| -> Vec<f64> {
        app.project
            .board
            .footprints
            .iter()
            .map(|f| f.position.y)
            .collect()
    };
    let before = ys(&app);
    app.set_selection(ids);
    app.align_selection("top");
    let after = ys(&app);
    assert!(
        after.windows(2).all(|w| (w[0] - w[1]).abs() < 1e-9),
        "every part sits at one height: {after:?} ({})",
        app.message
    );
    app.tool_call("undo", json!({}));
    assert_eq!(ys(&app), before, "one undo restores every position");
    Ok(())
}

#[test]
fn a_newcomer_makes_a_row_of_led_footprints_with_an_array() -> Result<(), String> {
    let (mut app, ids) = four_board_parts()?;
    let before = app.project.board.footprints.len();
    app.set_selection(vec![ids[0]]);
    app.open_array_dialog();
    assert!(app.edit.arrange.open, "the array dialog opens");
    app.edit.arrange.rows = 1;
    app.edit.arrange.columns = 5;
    app.edit.arrange.pitch_x = 6.0;
    app.run_array();
    assert_eq!(
        app.project.board.footprints.len(),
        before + 4,
        "one part becomes a row of five: {}",
        app.message
    );
    assert!(!app.edit.arrange.open, "the dialog closes on success");
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.board.footprints.len(),
        before,
        "one undo removes the row"
    );
    Ok(())
}

#[test]
fn align_needs_two_selected_items() -> Result<(), String> {
    let (mut app, ids) = four_board_parts()?;
    app.set_selection(vec![ids[0]]);
    let before: Vec<_> = app
        .project
        .board
        .footprints
        .iter()
        .map(|f| f.position)
        .collect();
    app.align_selection("left");
    let after: Vec<_> = app
        .project
        .board
        .footprints
        .iter()
        .map(|f| f.position)
        .collect();
    assert_eq!(before, after, "nothing moves with one part selected");
    assert!(app.message.contains("at least two"), "{}", app.message);
    Ok(())
}

#[test]
fn array_dialog_bounds_match_the_engine() -> Result<(), String> {
    let (mut app, ids) = four_board_parts()?;
    let before = app.project.board.footprints.len();
    app.set_selection(vec![ids[0]]);
    app.open_array_dialog();
    app.edit.arrange.rows = crate::arrange::ARRAY_MAX + 1;
    app.edit.arrange.columns = 2;
    app.run_array();
    assert_eq!(
        app.project.board.footprints.len(),
        before,
        "refused, nothing added"
    );
    assert!(
        app.message.contains("1-64"),
        "the engine reason shows: {}",
        app.message
    );
    assert!(
        app.edit.arrange.open,
        "the dialog stays open after a refusal"
    );
    app.edit.arrange.rows = crate::arrange::ARRAY_MAX;
    app.edit.arrange.columns = 1;
    app.edit.arrange.pitch_x = crate::arrange::PITCH_MAX + 1.0;
    app.edit.arrange.pitch_y = 5.0;
    app.run_array();
    assert_eq!(
        app.project.board.footprints.len(),
        before,
        "pitch over the limit is refused"
    );
    Ok(())
}

/// A newcomer who has never seen the app learns to line up two parts from the
/// canvas menu after selecting them.
#[test]
fn a_newcomer_aligns_two_parts_from_the_canvas_menu() -> Result<(), String> {
    let (mut app, ids) = four_board_parts()?;
    let ctx = egui::Context::default();

    // The newcomer picks two parts by dragging a box around them.
    let (first, second) = (ids[0], ids[1]);
    let (a, _) = app.bounds_of(first).ok_or("first part has no box")?;
    let (_, b) = app.bounds_of(second).ok_or("second part has no box")?;
    app.begin_box(a, false);
    app.edit.box_to = Some(b);
    app.finish_box();
    assert!(
        app.selection().contains(&first) && app.selection().contains(&second),
        "the box picks both parts"
    );

    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let mid = pcb_screen(&app, app.bounds_of(first).ok_or("first part has no box")?.0);
    super::board::right_click(&ctx, &mut app, mid);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Align top")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    // After the menu action, the parts should share one height.
    let ys = |app: &App| -> Vec<f64> {
        app.project
            .board
            .footprints
            .iter()
            .filter(|f| f.id == first || f.id == second)
            .map(|f| f.position.y)
            .collect()
    };
    let after_align = ys(&app);
    assert!(
        (after_align[0] - after_align[1]).abs() < 1e-9,
        "both parts now share one height: {after_align:?} ({})",
        app.message
    );

    // The newcomer wants to make a row of copies, so they select one part
    // and open the array dialog from the Layout tool bar More menu.
    app.set_selection(vec![first]);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_strip(&ctx, &mut app, "button:More")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Array…")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    // The dialog is open; the newcomer clicks "Make array".
    assert!(app.edit.arrange.open, "the array dialog is open");
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Make array")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    // New parts should have been created.
    let footprints = app.project.board.footprints.len();
    assert!(footprints > 2, "the array created new parts");
    assert!(
        !app.edit.arrange.open,
        "the dialog closes after making the array"
    );

    Ok(())
}

/// After a refused route, a batch move that commits clears the red canvas note
/// and replaces the status line, same as a single command that works.
#[test]
fn a_newcomer_clears_a_canvas_refusal_after_a_successful_batch_move() -> Result<(), String> {
    let mut app = sample();
    app.tab = Tab::Pcb;
    app.run(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},
               "to":{"x":-500.0,"y":-500.0},
               "layer":"F.Cu","mode":"octilinear"}),
    );
    let refusal = app
        .canvas_refusal
        .clone()
        .ok_or("a refused route leaves its reason for the canvas")?;
    assert_eq!(
        app.message, refusal,
        "the status bar and the canvas note agree"
    );
    let (part, _) = two_parts(&app)?;
    app.set_selection(vec![part]);
    let revision = app.revision;
    app.move_selection(1.0, 0.0);
    assert!(
        app.revision > revision,
        "the nudge batch should commit: {}",
        app.message
    );
    assert!(
        app.canvas_refusal.is_none(),
        "success clears the canvas note: {:?}",
        app.canvas_refusal
    );
    assert_ne!(
        app.message, refusal,
        "the status line shows the move, not the old refusal: {}",
        app.message
    );
    Ok(())
}
