//! Stories for putting a part on the bottom and looking at the board from below.
use super::super::*;
use super::support::*;

fn open_practice_board() -> Result<(App, egui::Context), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.select(Some(10));
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((app, ctx))
}

fn painted_in(ctx: &egui::Context, app: &mut App, colour: egui::Color32) -> bool {
    frame(ctx, app, vec![], egui::Modifiers::NONE)
        .shapes
        .iter()
        .any(|s| match &s.shape {
            egui::Shape::Path(path) => path.fill == colour,
            egui::Shape::Mesh(_) => false,
            _ => false,
        })
}

#[test]
fn a_newcomer_flips_a_part_to_the_bottom() -> Result<(), String> {
    let (mut app, ctx) = open_practice_board()?;
    let back = app.colours().canvas.back;
    assert!(
        !painted_in(&ctx, &mut app, back),
        "on the top no pad is drawn in the bottom colour"
    );
    // Side is a Top | Bottom control in the Position section of Properties.
    tap_properties_segment(&ctx, &mut app, "Side", 1, 2)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let side = app
        .project
        .footprint(10)
        .map(|f| f.board_side())
        .ok_or("the practice part should still be on the board")?;
    assert_eq!(
        side,
        pcbcraft_doc::Layer::Back,
        "the part is on the bottom: {}",
        app.message
    );
    // The bottom copper must be the active layer, or it is drawn dimmed.
    app.set_target(crate::draw_target::Target::Copper(
        pcbcraft_doc::Layer::Back,
    ));
    app.preferences.reduced_motion = true;
    assert!(
        painted_in(&ctx, &mut app, back),
        "the flipped part draws its pads in the bottom colour"
    );
    let placement = pcbcraft_io::placement_text(&app.project)?;
    assert!(
        placement.lines().any(|l| l.contains(",B,")),
        "the placement file lists the part as bottom: {placement}"
    );
    tap_properties_segment(&ctx, &mut app, "Side", 0, 2)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert_eq!(
        app.project.footprint(10).map(|f| f.board_side()),
        Some(pcbcraft_doc::Layer::Front),
        "the Top choice flips the part back"
    );
    Ok(())
}

#[test]
fn a_newcomer_looks_at_the_board_from_below() -> Result<(), String> {
    let (mut app, ctx) = open_practice_board()?;
    let rect = app.canvas_rect;
    let left_before = app.pcb.screen(pcbcraft_geom::Point::new(0.0, 0.0), rect).x;
    let right_before = app
        .pcb
        .screen(
            pcbcraft_geom::Point::new(app.project.board.width, 0.0),
            rect,
        )
        .x;
    assert!(
        left_before < right_before,
        "the top view runs left to right"
    );
    authoring::tests::tap(&ctx, &mut app, "Bottom")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(app.pcb.mirror, "the Bottom choice is on");
    let rect = app.canvas_rect;
    let left = app.pcb.screen(pcbcraft_geom::Point::new(0.0, 0.0), rect).x;
    let right = app
        .pcb
        .screen(
            pcbcraft_geom::Point::new(app.project.board.width, 0.0),
            rect,
        )
        .x;
    assert!(left > right, "the board outline is mirrored left to right");
    let reference = app
        .project
        .components
        .first()
        .map(|c| c.reference.clone())
        .ok_or("the practice design has parts")?;
    let upright = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE)
        .shapes
        .iter()
        .any(|s| match &s.shape {
            egui::Shape::Text(t) => t.galley.text() == reference && t.angle == 0.0,
            _ => false,
        });
    assert!(
        upright,
        "the reference text {reference} stays upright and readable"
    );
    authoring::tests::tap(&ctx, &mut app, "Top")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(!app.pcb.mirror, "Top returns");
    let back = app
        .pcb
        .screen(pcbcraft_geom::Point::new(0.0, 0.0), app.canvas_rect)
        .x;
    assert!(back < right_before, "the top view runs left to right again");
    Ok(())
}

#[test]
fn bottom_copper_draws_on_top_when_seen_from_below() {
    let order: Vec<&u8> = crate::board_side::bottom_last([1u8, 0, 1, 0].iter(), true, |v| *v == 1);
    assert_eq!(order, vec![&0, &0, &1, &1], "bottom items paint last");
    let same: Vec<&u8> = crate::board_side::bottom_last([1u8, 0, 1, 0].iter(), false, |v| *v == 1);
    assert_eq!(same, vec![&1, &0, &1, &0], "the top view keeps its order");
}

#[test]
fn a_newcomer_drops_a_part_onto_the_bottom_layer() -> Result<(), String> {
    let (mut app, ctx) = open_practice_board()?;
    app.route_layer = pcbcraft_doc::Layer::Back;
    app.run(
        "component.add",
        json!({"kind":"resistor","position":[12,12],"reference":"R90"}),
    );
    app.run("board.sync", json!({}));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let component = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "R90")
        .map(|c| c.id)
        .ok_or("the new part should exist")?;
    let footprint = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == component)
        .ok_or("the new part should reach the board")?;
    assert_eq!(
        footprint.board_side(),
        pcbcraft_doc::Layer::Back,
        "it lands on the bottom with no extra click"
    );
    Ok(())
}

#[test]
fn a_newcomer_flips_a_part_from_its_right_click_menu() -> Result<(), String> {
    let (mut app, ctx) = open_practice_board()?;
    let at = app
        .project
        .object_position(10)
        .ok_or("the practice part has no position")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let screen = pcb_screen(&app, at);
    super::board::right_click(&ctx, &mut app, screen);
    authoring::tests::tap(&ctx, &mut app, "Flip to bottom")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert_eq!(
        app.project.footprint(10).map(|f| f.board_side()),
        Some(pcbcraft_doc::Layer::Back),
        "the menu row puts the part on the bottom: {}",
        app.message
    );
    let placement = pcbcraft_io::placement_text(&app.project)?;
    assert!(
        placement.lines().any(|l| l.contains(",B,")),
        "the placement file lists the part as bottom: {placement}"
    );
    super::board::right_click(&ctx, &mut app, screen);
    authoring::tests::tap(&ctx, &mut app, "Flip to top")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert_eq!(
        app.project.footprint(10).map(|f| f.board_side()),
        Some(pcbcraft_doc::Layer::Front),
        "the same row now reads Flip to top and brings the part back"
    );
    Ok(())
}

#[test]
fn adopting_the_active_layer_flips_more_than_a_batch_of_new_footprints() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.route_layer = pcbcraft_doc::Layer::Back;
    let known = crate::board_side::footprint_ids(&app.project);
    let commands: Vec<pcbcraft_engine::Command> = (0..130)
        .map(|i| pcbcraft_engine::Command {
            command: "pad.add".into(),
            params: json!({"shape":"circle","width":0.5,
                   "position":{"x":2.0 + f64::from(i % 26) * 2.0,"y":2.0 + f64::from(i / 26) * 2.0}}),
        })
        .collect();
    for chunk in commands.chunks(128) {
        app.session
            .lock()
            .map_err(|_| "session lock")?
            .batch(chunk, Some(app.revision))
            .map_err(|e| e.to_string())?;
        app.refresh();
    }
    let fresh: Vec<pcbcraft_doc::Id> = app
        .project
        .board
        .footprints
        .iter()
        .filter(|f| !known.contains(&f.id) && f.board_side() == pcbcraft_doc::Layer::Front)
        .map(|f| f.id)
        .collect();
    assert!(
        fresh.len() > 128,
        "the fixtures add more than one engine batch of new top-side pads"
    );
    let steps = app.adopt_active_layer(&known);
    assert_eq!(steps, 1, "flips squash to one undo step");
    assert!(
        app.canvas_refusal.is_none(),
        "adoption should not hit the batch limit: {}",
        app.message
    );
    for id in fresh {
        let side = app
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.board_side())
            .ok_or("each new pad should stay on the board")?;
        assert_eq!(
            side,
            pcbcraft_doc::Layer::Back,
            "every fresh footprint moves to the bottom"
        );
    }
    Ok(())
}

#[test]
fn adopting_the_active_layer_skips_a_refused_through_hole_flip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.route_layer = pcbcraft_doc::Layer::Back;
    let known = crate::board_side::footprint_ids(&app.project);
    let before = app.project.board.footprints.len();
    let add = vec![
        pcbcraft_engine::Command {
            command: "pad.add".into(),
            params: json!({
                "position":{"x":2.0,"y":2.0},
                "shape":"rect",
                "width":1.0,
                "reference":"SMD1"
            }),
        },
        pcbcraft_engine::Command {
            command: "pad.add".into(),
            params: json!({
                "position":{"x":8.0,"y":8.0},
                "side":"through",
                "drill":0.8,
                "shape":"circle",
                "reference":"TH1"
            }),
        },
    ];
    app.session
        .lock()
        .map_err(|_| "session lock")?
        .batch(&add, Some(app.revision))
        .map_err(|e| e.to_string())?;
    app.refresh();
    assert_eq!(
        app.project.board.footprints.len(),
        before + 2,
        "both pads should land on the board"
    );
    let smd_id = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            f.pads.iter().any(|p| {
                p.geometry
                    .as_ref()
                    .is_some_and(|g| g.pad_type != "thru_hole")
            })
        })
        .map(|f| f.id)
        .ok_or("a surface pad footprint should exist")?;
    let tht_id = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            f.pads.iter().all(|p| {
                p.geometry
                    .as_ref()
                    .is_some_and(|g| g.pad_type == "thru_hole")
            })
        })
        .map(|f| f.id)
        .ok_or("a through-hole-only footprint should exist")?;
    let flip_steps = app.adopt_active_layer(&known);
    assert_eq!(flip_steps, 1, "successful flips squash to one undo step");
    assert_eq!(
        app.project
            .board
            .footprints
            .iter()
            .find(|f| f.id == smd_id)
            .map(|f| f.board_side())
            .ok_or("the smd pad stays on the board")?,
        pcbcraft_doc::Layer::Back,
        "the surface pad moves to the bottom"
    );
    assert_eq!(
        app.project
            .board
            .footprints
            .iter()
            .find(|f| f.id == tht_id)
            .map(|f| f.board_side())
            .ok_or("the through-hole pad stays on the board")?,
        pcbcraft_doc::Layer::Front,
        "a centred through-hole pad keeps the top side when flip is refused"
    );
    app.session
        .lock()
        .map_err(|_| "session lock")?
        .squash_last_undo(1 + flip_steps);
    app.session
        .lock()
        .map_err(|_| "session lock")?
        .undo()
        .map_err(|e| e.to_string())?;
    app.refresh();
    assert_eq!(
        app.project.board.footprints.len(),
        before,
        "one undo removes both added pads with their adoption flips"
    );
    Ok(())
}

#[test]
fn a_large_bottom_layer_add_with_a_refused_flip_keeps_the_earlier_undo_history()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let empty = app.project.board.footprints.len();
    app.route_layer = pcbcraft_doc::Layer::Front;
    app.run(
        "pad.add",
        json!({"shape":"circle","width":0.5,"position":{"x":50.0,"y":30.0}}),
    );
    let before = app.project.board.footprints.len();
    assert_eq!(before, empty + 1, "the earlier edit adds one pad");

    // More surface pads than the engine keeps undo steps, plus one refused flip.
    let surface = 40;
    app.route_layer = pcbcraft_doc::Layer::Back;
    let known = crate::board_side::footprint_ids(&app.project);
    let mut add: Vec<pcbcraft_engine::Command> = (0..surface)
        .map(|i| pcbcraft_engine::Command {
            command: "pad.add".into(),
            params: json!({"shape":"circle","width":0.5,
                   "position":{"x":2.0 + f64::from(i % 10) * 2.0,"y":2.0 + f64::from(i / 10) * 2.0}}),
        })
        .collect();
    add.push(pcbcraft_engine::Command {
        command: "pad.add".into(),
        params: json!({"side":"through","drill":0.8,"shape":"circle",
               "position":{"x":40.0,"y":20.0}}),
    });
    assert!(
        app.run_together(&add),
        "the pads should be added: {}",
        app.message
    );
    let sides: Vec<pcbcraft_doc::Layer> = app
        .project
        .board
        .footprints
        .iter()
        .filter(|f| !known.contains(&f.id))
        .map(|f| f.board_side())
        .collect();
    assert_eq!(sides.len(), add.len(), "every pad lands on the board");
    assert_eq!(
        sides
            .iter()
            .filter(|side| **side == pcbcraft_doc::Layer::Front)
            .count(),
        1,
        "only the refused through-hole pad stays on the top"
    );

    app.tool_call("undo", json!({}));
    app.refresh();
    assert_eq!(
        crate::board_side::footprint_ids(&app.project),
        known,
        "one undo removes every added pad and keeps the earlier one"
    );
    app.tool_call("undo", json!({}));
    app.refresh();
    assert_eq!(
        app.project.board.footprints.len(),
        empty,
        "the edit made before the add can still be undone"
    );
    Ok(())
}
