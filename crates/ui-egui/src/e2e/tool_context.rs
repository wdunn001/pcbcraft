//! Stories for the Layout tool bar following the work: the layer, the selection
//! and the armed tool choose which tools are on the row, and the rest wait in
//! More and in the command search.
use super::super::*;
use super::layers::pcb_app;
use super::support::*;
use crate::draw_target::{Side, Target};

const ALWAYS: [&str; 3] = ["tool-select", "tool-move", "tool-measure"];
const COPPER: [&str; 5] = [
    "tool-route",
    "tool-via",
    "tool-zone",
    "tool-keepout",
    "tool-pad",
];
const DRAWING: [&str; 6] = [
    "tool-line",
    "tool-box",
    "tool-circle",
    "tool-outline",
    "tool-words",
    "tool-draw-shape",
];
const BOARD: [&str; 5] = [
    "tool-box",
    "tool-circle",
    "tool-outline",
    "tool-cutout",
    "tool-hole",
];
const PLACEMENT: [&str; 2] = ["tool-route", "tool-fiducial"];

fn on_row(ctx: &egui::Context, app: &mut App, tool: &str) -> bool {
    control_center_within(ctx, app, &format!("icon:{tool}"), 0.0, TOOL_BAR_BOTTOM).is_ok()
}

/// The row holds `want` beside Select, Move and Measure, and no other context tool.
fn row_is(ctx: &egui::Context, app: &mut App, want: &[&str]) {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    for tool in ALWAYS.iter().chain(want) {
        assert!(on_row(ctx, app, tool), "{tool} is on the tool bar");
    }
    let others = [&COPPER[..], &DRAWING[..], &BOARD[..], &PLACEMENT[..]];
    for tool in others.concat() {
        if !want.contains(&tool) {
            assert!(!on_row(ctx, app, tool), "{tool} is not on the tool bar");
        }
    }
}

#[test]
fn a_newcomer_sees_copper_tools_while_working_with_tracks() {
    let (ctx, mut app) = pcb_app();
    row_is(&ctx, &mut app, &COPPER);
}

#[test]
fn a_newcomer_sees_drawing_tools_on_the_silkscreen() {
    let (ctx, mut app) = pcb_app();
    press_on(&ctx, &mut app, "side:top/silk", egui::Key::Enter);
    row_is(&ctx, &mut app, &DRAWING);
}

#[test]
fn a_newcomer_sees_no_text_tool_on_the_solder_mask_and_no_drawing_on_paste() {
    let (ctx, mut app) = pcb_app();
    app.set_target(Target::Mask(Side::Top));
    let mask: Vec<&str> = DRAWING
        .into_iter()
        .filter(|tool| *tool != "tool-words")
        .collect();
    row_is(&ctx, &mut app, &mask);
    app.set_target(Target::Paste(Side::Top));
    row_is(&ctx, &mut app, &[]);
}

#[test]
fn a_newcomer_sees_outline_and_hole_tools_on_the_board_edge() {
    let (ctx, mut app) = pcb_app();
    press_on(&ctx, &mut app, "edge", egui::Key::Enter);
    row_is(&ctx, &mut app, &BOARD);
}

#[test]
fn a_newcomer_sees_placement_tools_with_a_part_picked() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let part = app
        .project
        .board
        .footprints
        .first()
        .map(|f| f.id)
        .ok_or("the practice board has a part")?;
    app.select(Some(part));
    row_is(&ctx, &mut app, &PLACEMENT);
    Ok(())
}

#[test]
fn a_newcomer_sees_placement_tools_when_the_parts_row_is_picked_in_the_layers_tree()
-> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    row_is(&ctx, &mut app, &COPPER);
    tap_id(&ctx, &mut app, "button:Parts")?;
    assert_eq!(
        app.subject,
        crate::selection::Selection::Row("components".into()),
        "the Parts row is the selection, not a footprint on the board: {:?}",
        app.subject
    );
    row_is(&ctx, &mut app, &PLACEMENT);
    Ok(())
}

#[test]
fn a_newcomer_sees_placement_tools_when_a_parts_sublayer_is_picked_in_the_layers_tree()
-> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    row_is(&ctx, &mut app, &COPPER);
    press_on(&ctx, &mut app, "side:top/components", egui::Key::Enter);
    assert_eq!(
        app.subject,
        crate::selection::Selection::Sublayer("side:top/components".into()),
        "the top Pads sublayer is the selection: {:?}",
        app.subject
    );
    row_is(&ctx, &mut app, &PLACEMENT);
    Ok(())
}

#[test]
fn a_newcomer_keeps_select_move_and_measure_in_the_same_place() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let places = |ctx: &egui::Context, app: &mut App| -> Result<Vec<egui::Pos2>, String> {
        ALWAYS
            .iter()
            .map(|tool| {
                control_center_within(ctx, app, &format!("icon:{tool}"), 0.0, TOOL_BAR_BOTTOM)
            })
            .collect()
    };
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let start = places(&ctx, &mut app)?;
    for target in [Target::Silk(Side::Top), Target::Edge] {
        app.set_target(target);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            places(&ctx, &mut app)?,
            start,
            "the always-on tools stay put on {target:?}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_picks_a_drawing_from_the_board_and_draws_on_its_layer() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.run(
        "graphic.add",
        json!({"layer": "board", "shape": "line", "width": 0.15, "sublayer": "B.SilkS",
            "points": [{"x": 5.0, "y": 5.0}, {"x": 15.0, "y": 5.0}]}),
    );
    let drawn = app
        .project
        .graphics
        .iter()
        .find(|g| g.sublayer == "B.SilkS")
        .map(|g| g.id)
        .ok_or_else(|| format!("the line is on the board: {}", app.message))?;
    app.select(Some(drawn));
    row_is(&ctx, &mut app, &DRAWING);
    tap_strip(&ctx, &mut app, "icon:tool-box")?;
    assert_eq!(
        app.current_target(),
        Target::Silk(Side::Bottom),
        "Box draws on the layer of the picked drawing"
    );
    Ok(())
}

#[test]
fn a_newcomer_takes_a_hidden_tool_from_more_and_the_bar_follows() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    tap_strip(&ctx, &mut app, "icon:tool-words")?;
    assert_eq!(
        app.current_target(),
        Target::Silk(Side::Top),
        "Text picked on copper moves to the silkscreen"
    );
    row_is(&ctx, &mut app, &DRAWING);
    press_on(&ctx, &mut app, "edge", egui::Key::Enter);
    app.tool = Tool::Select;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_strip(&ctx, &mut app, "icon:tool-via")?;
    row_is(&ctx, &mut app, &COPPER);
    assert!(
        matches!(app.current_target(), Target::Copper(_)),
        "Via picked on the board edge moves to copper"
    );
    Ok(())
}

#[test]
fn a_newcomer_draws_a_copper_line_from_more_without_leaving_copper() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    tap_strip(&ctx, &mut app, "icon:tool-line")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        matches!(app.current_target(), Target::Copper(_)),
        "copper takes a line, so the layer stays"
    );
    assert!(
        on_row(&ctx, &mut app, "tool-line"),
        "the armed Line tool shows on the row"
    );
    Ok(())
}

#[test]
fn a_newcomer_pours_copper_with_the_zone_tool() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice board has a net")?;
    app.highlight_net = Some(net);
    let before = app.project.board.zones.len();
    tap_strip(&ctx, &mut app, "icon:tool-zone")?;
    for (x, y) in [(4.0, 4.0), (20.0, 4.0), (20.0, 14.0), (4.0, 14.0)] {
        app.canvas_click(Point::new(x, y), 10.0);
    }
    key(&ctx, &mut app, egui::Key::Enter);
    assert_eq!(
        app.project.board.zones.len(),
        before + 1,
        "Enter closes the corners into one pour: {}",
        app.message
    );
    let zone = app
        .project
        .board
        .zones
        .last()
        .ok_or("the pour is on the board")?;
    assert_eq!(zone.net, net, "the pour joins the net picked in the tree");
    assert_eq!(
        zone.layer, app.route_layer,
        "the pour is on the copper layer being worked on"
    );
    Ok(())
}

#[test]
fn a_newcomer_presses_a_tool_key_on_another_layer_and_the_bar_follows() {
    let (ctx, mut app) = pcb_app();
    app.set_target(Target::Silk(Side::Top));
    row_is(&ctx, &mut app, &DRAWING);
    key(&ctx, &mut app, egui::Key::X);
    row_is(&ctx, &mut app, &COPPER);
    assert!(
        matches!(app.current_target(), Target::Copper(_)),
        "the route key moves to copper"
    );
}

#[test]
fn a_newcomer_finds_a_hidden_tool_in_the_command_search() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.command_open = true;
    app.command_query = "mounting".into();
    tap_id(&ctx, &mut app, "button:Mounting hole (tool)")?;
    assert!(matches!(app.tool, Tool::Hole), "{}", app.message);
    row_is(&ctx, &mut app, &BOARD);
    Ok(())
}

#[test]
fn a_newcomer_gets_the_clean_up_actions_once_a_net_is_picked() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    row_is(&ctx, &mut app, &COPPER);
    assert!(
        !on_row(&ctx, &mut app, "tool-cleanup"),
        "with nothing picked the clean-up action waits in More"
    );
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice board has a net")?;
    app.select_subject(crate::selection::Selection::Net(net));
    row_is(&ctx, &mut app, &COPPER);
    assert!(
        on_row(&ctx, &mut app, "tool-cleanup"),
        "a picked net brings the clean-up action to the row"
    );
    Ok(())
}
