//! A person cuts shapes out of the board with the real controls: the shape
//! picker, clicks and drags on the canvas, and the Properties buttons.

use super::super::*;
use super::board::right_click;
use super::modifiers::{click, drag, screen_of};
use super::support::*;
use crate::cutout_edit::{CutoutHandle, part_at};
use crate::outline_arcs::{OutlineHit, pick_at};
use egui::Modifiers;
use pcbcraft_geom::Point;

/// An empty 60 by 40 board on the Layout tab with the Cutout tool armed.
fn bare_board() -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run(
        "board.set_outline",
        json!({"points":[{"x":0.0,"y":0.0},{"x":60.0,"y":0.0},{"x":60.0,"y":40.0},{"x":0.0,"y":40.0}]}),
    );
    app.change_tab(Tab::Pcb);
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    tap_strip(&ctx, &mut app, "button:Cutout")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    Ok((ctx, app))
}

fn click_board(ctx: &egui::Context, app: &mut App, x: f64, y: f64) {
    let at = screen_of(app, Point::new(x, y));
    click(ctx, app, at, Modifiers::NONE);
}

fn only_extent(app: &App) -> Result<(Point, Point), String> {
    match app.project.board.cutouts.as_slice() {
        [cut] => Ok(cut.extent()),
        other => Err(format!("one cut-out, not {}: {}", other.len(), app.message)),
    }
}

fn primary_modifiers() -> egui::Modifiers {
    if crate::tool_modifiers::Platform::host() == crate::tool_modifiers::Platform::Mac {
        egui::Modifiers::COMMAND
    } else {
        egui::Modifiers {
            ctrl: true,
            ..Default::default()
        }
    }
}

fn key_with_modifiers(
    ctx: &egui::Context,
    app: &mut App,
    key: egui::Key,
    modifiers: egui::Modifiers,
) {
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            }],
            modifiers,
        );
    }
}

fn spans(app: &App, lo: (f64, f64), hi: (f64, f64)) -> Result<(), String> {
    let (a, b) = only_extent(app)?;
    let gap = (a.x - lo.0).abs() + (a.y - lo.1).abs() + (b.x - hi.0).abs() + (b.y - hi.1).abs();
    if gap < 0.02 {
        Ok(())
    } else {
        Err(format!(
            "the cut spans ({}, {}) to ({}, {}), not ({}, {}) to ({}, {})",
            a.x, a.y, b.x, b.y, lo.0, lo.1, hi.0, hi.1
        ))
    }
}

#[test]
fn a_newcomer_cuts_every_box_shape_with_two_clicks() -> Result<(), String> {
    for label in ["Rectangle", "Rounded", "Ellipse", "L shape", "Chamfered"] {
        let (ctx, mut app) = bare_board()?;
        authoring::tests::tap(&ctx, &mut app, label)?;
        click_board(&ctx, &mut app, 10.0, 10.0);
        click_board(&ctx, &mut app, 30.0, 22.0);
        spans(&app, (10.0, 10.0), (30.0, 22.0)).map_err(|e| format!("{label}: {e}"))?;
        if label == "L shape" {
            let cut = app.project.board.cutouts.first().ok_or("an L cut")?;
            assert!(
                cut.contains(Point::new(12.0, 18.0)),
                "the leg of the L should be cut out: {}",
                app.message
            );
            assert!(
                !cut.contains(Point::new(25.0, 18.0)),
                "the notch of the L should stay open: {}",
                app.message
            );
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_cuts_a_polygon_and_a_freehand_shape() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    authoring::tests::tap(&ctx, &mut app, "Polygon")?;
    click_board(&ctx, &mut app, 30.0, 20.0);
    click_board(&ctx, &mut app, 38.0, 20.0);
    let first = app.project.board.cutouts.first().ok_or("a polygon")?;
    assert_eq!(first.edges().0.len(), 6, "{}", app.message);
    authoring::tests::tap(&ctx, &mut app, "Freehand")?;
    for (x, y) in [(5.0, 5.0), (15.0, 5.0), (10.0, 14.0)] {
        click_board(&ctx, &mut app, x, y);
    }
    key(&ctx, &mut app, egui::Key::Enter);
    let drawn = app.project.board.cutouts.get(1).ok_or("a freehand cut")?;
    assert_eq!(drawn.edges().0.len(), 3, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_closes_a_freehand_cutout_by_clicking_the_first_point() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    authoring::tests::tap(&ctx, &mut app, "Freehand")?;
    for (x, y) in [(8.0, 8.0), (18.0, 8.0), (13.0, 16.0)] {
        click_board(&ctx, &mut app, x, y);
    }
    click_board(&ctx, &mut app, 8.0, 8.0);
    let drawn = app.project.board.cutouts.first().ok_or("a freehand cut")?;
    assert_eq!(drawn.edges().0.len(), 3, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_resizes_a_cutout_from_the_properties_panel() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    authoring::tests::tap(&ctx, &mut app, "Rectangle")?;
    click_board(&ctx, &mut app, 10.0, 10.0);
    click_board(&ctx, &mut app, 30.0, 22.0);
    let id = app.project.board.cutouts.first().ok_or("a cut")?.id;
    app.tool = Tool::Select;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    type_into(&ctx, &mut app, "spinbutton:Selected cutout width", "30")?;
    type_into(&ctx, &mut app, "spinbutton:Selected cutout height", "18")?;
    authoring::tests::tap(&ctx, &mut app, "Set size")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    spans(&app, (5.0, 7.0), (35.0, 25.0))?;
    Ok(())
}

#[test]
fn a_newcomer_reshapes_a_cutout_by_its_handles_and_undoes_it() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    authoring::tests::tap(&ctx, &mut app, "Rectangle")?;
    click_board(&ctx, &mut app, 10.0, 10.0);
    click_board(&ctx, &mut app, 30.0, 22.0);
    let id = app.project.board.cutouts.first().ok_or("a cut")?.id;
    app.tool = Tool::Select;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    // Drag the corner at (10, 10) outward.
    let from = screen_of(&app, Point::new(10.0, 10.0));
    let to = screen_of(&app, Point::new(5.0, 5.0));
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    spans(&app, (5.0, 5.0), (30.0, 22.0))?;
    // Bend a side by dragging the round curve marker on the right edge (not the stroke).
    let from = screen_of(&app, Point::new(30.7, 16.0));
    let to = screen_of(&app, Point::new(34.7, 16.0));
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    let (_, arcs) = app.project.board.cutouts.first().ok_or("a cut")?.edges();
    assert!(arcs.iter().any(Option::is_some), "{}", app.message);
    app.tool_call("undo", json!({}));
    app.refresh();
    let (_, arcs) = app.project.board.cutouts.first().ok_or("a cut")?.edges();
    assert!(arcs.iter().all(Option::is_none), "one undo step per edit");
    Ok(())
}

#[test]
fn a_newcomer_turns_a_drawn_box_into_a_cutout() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    app.run(
        "graphic.add",
        json!({"layer":"board","shape":"rect","points":[{"x":12.0,"y":8.0},{"x":24.0,"y":18.0}],"width":0.15,"sublayer":"F.SilkS"}),
    );
    app.refresh();
    let id = app.project.graphics.first().ok_or("a drawn box")?.id;
    app.tool = Tool::Select;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Cut out this shape")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    spans(&app, (12.0, 8.0), (24.0, 18.0))?;
    assert!(
        app.project.graphics.is_empty(),
        "the drawing became the cut"
    );
    Ok(())
}

/// A rectangle cut-out from (10, 10) to (30, 22), selected with the Select tool.
fn selected_box() -> Result<(egui::Context, App), String> {
    let (ctx, mut app) = bare_board()?;
    authoring::tests::tap(&ctx, &mut app, "Rectangle")?;
    click_board(&ctx, &mut app, 10.0, 10.0);
    click_board(&ctx, &mut app, 30.0, 22.0);
    let id = app.project.board.cutouts.first().ok_or("a cut")?.id;
    app.tool = Tool::Select;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    Ok((ctx, app))
}

#[test]
fn a_newcomer_resizes_a_circle_cutout_by_its_rim_handle() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    click_board(&ctx, &mut app, 25.0, 20.0);
    let id = app.project.board.cutouts.first().ok_or("a circle cut")?.id;
    let centre = app
        .project
        .board
        .cutouts
        .first()
        .ok_or("a circle cut")?
        .center();
    let radius = app
        .project
        .board
        .cutouts
        .first()
        .ok_or("a circle cut")?
        .as_circle()
        .ok_or("a round cut")?
        .1;
    app.tool = Tool::Select;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let grow_to = crate::canvas::snap(Point::new(centre.x + radius + 3.0, centre.y));
    let from = screen_of(
        &app,
        crate::canvas::snap(Point::new(centre.x + radius, centre.y)),
    );
    let to = screen_of(&app, grow_to);
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    let new_radius = app
        .project
        .board
        .cutouts
        .first()
        .ok_or("a circle cut")?
        .as_circle()
        .ok_or("a round cut")?
        .1;
    let want = centre.distance(grow_to);
    if (new_radius - want).abs() > 0.02 {
        return Err(format!(
            "the rim handle should grow the radius to about {want} mm, not to {new_radius}"
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_straightens_a_bent_cutout_side_from_properties() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    authoring::tests::tap(&ctx, &mut app, "Rectangle")?;
    click_board(&ctx, &mut app, 10.0, 10.0);
    click_board(&ctx, &mut app, 30.0, 22.0);
    let id = app.project.board.cutouts.first().ok_or("a cut")?.id;
    app.tool = Tool::Select;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let from = screen_of(&app, Point::new(30.7, 16.0));
    let to = screen_of(&app, Point::new(34.7, 16.0));
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    let right_side_index = 1;
    let mid = {
        let (_, arcs) = app.project.board.cutouts.first().ok_or("a cut")?.edges();
        arcs.get(right_side_index)
            .copied()
            .flatten()
            .ok_or_else(|| {
                format!(
                    "dragging the curve marker should bend that segment: {}",
                    app.message
                )
            })?
    };
    let mid_screen = screen_of(&app, mid);
    click(&ctx, &mut app, mid_screen, Modifiers::NONE);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Straighten side")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let (_, arcs) = app.project.board.cutouts.first().ok_or("a cut")?.edges();
    assert!(
        arcs.get(right_side_index).copied().flatten().is_none(),
        "straighten should make the bent right side straight: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_moves_a_side_by_dragging_and_with_the_arrows() -> Result<(), String> {
    let (ctx, mut app) = selected_box()?;
    // Grab the right side away from its curve marker.
    let from = screen_of(&app, Point::new(30.0, 13.0));
    let to = screen_of(&app, Point::new(36.0, 13.0));
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    spans(&app, (10.0, 10.0), (36.0, 22.0))?;
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let (_, hi) = only_extent(&app)?;
    assert!((hi.x - 36.5).abs() < 1e-6, "one grid step: {hi:?}");
    app.tool_call("undo", json!({}));
    app.tool_call("undo", json!({}));
    app.refresh();
    spans(&app, (10.0, 10.0), (30.0, 22.0))
}

#[test]
fn a_newcomer_nudges_a_cutout_side_with_arrows_on_the_curve_marker() -> Result<(), String> {
    let (ctx, mut app) = selected_box()?;
    let side = 1;
    let shape = app
        .edited_shape()
        .ok_or("the box cut-out should be selected")?;
    let probe = world_beside_polygon_curve_marker(&shape.points, &shape.arcs, side)?;
    assert_eq!(
        part_at(&shape, probe, zoom(&app)),
        Some(CutoutHandle::Curve(side)),
        "the probe should sit on the curve marker, not the side stroke"
    );
    let at = screen_of(&app, probe);
    click(&ctx, &mut app, at, Modifiers::NONE);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    match app.picked_part() {
        Some((_, CutoutHandle::Curve(i))) if i == side => {}
        Some((_, other)) => {
            return Err(format!(
                "the curve marker should be picked for arrow nudge, not {other:?}: {}",
                app.message
            ));
        }
        None => {
            return Err(format!(
                "the curve marker should be picked before the arrows: {}",
                app.message
            ));
        }
    }
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let (_, hi) = only_extent(&app)?;
    assert!(
        (hi.x - 30.5).abs() < 1e-6,
        "one grid step on the right side: {hi:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_moves_a_side_with_the_typed_offset_in_properties() -> Result<(), String> {
    let (ctx, mut app) = selected_box()?;
    click_board(&ctx, &mut app, 30.0, 13.0);
    type_into(&ctx, &mut app, "spinbutton:Side offset", "3")?;
    authoring::tests::tap(&ctx, &mut app, "Move side")?;
    spans(&app, (10.0, 10.0), (33.0, 22.0))
}

#[test]
fn a_newcomer_removes_a_corner_from_the_right_click_menu_without_picking_first()
-> Result<(), String> {
    let (ctx, mut app) = selected_box()?;
    let corner = screen_of(&app, Point::new(30.0, 22.0));
    right_click(&ctx, &mut app, corner);
    authoring::tests::tap(&ctx, &mut app, "Remove corner")
        .map_err(|e| format!("right click on a corner opens remove, then picking it: {e}"))?;
    let cut = app.project.board.cutouts.first().ok_or("the cut stays")?;
    assert_eq!(cut.edges().0.len(), 3, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_removes_a_corner_with_delete_and_keeps_the_cutout() -> Result<(), String> {
    let (ctx, mut app) = selected_box()?;
    click_board(&ctx, &mut app, 30.0, 22.0);
    key(&ctx, &mut app, egui::Key::Delete);
    let cut = app.project.board.cutouts.first().ok_or("the cut stays")?;
    assert_eq!(cut.edges().0.len(), 3, "{}", app.message);
    click_board(&ctx, &mut app, 10.0, 10.0);
    key(&ctx, &mut app, egui::Key::Delete);
    let cut = app.project.board.cutouts.first().ok_or("the cut stays")?;
    assert_eq!(cut.edges().0.len(), 3, "never below three: {}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_moves_a_side_and_removes_a_corner_on_a_drawn_board_polygon() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    app.run(
        "graphic.add",
        json!({
            "layer": "board",
            "shape": "polygon",
            "points": [
                {"x": 10.0, "y": 10.0},
                {"x": 25.0, "y": 10.0},
                {"x": 25.0, "y": 20.0},
                {"x": 10.0, "y": 20.0}
            ],
            "width": 0.15,
            "sublayer": "F.SilkS"
        }),
    );
    app.refresh();
    let id = app
        .project
        .graphics
        .iter()
        .find(|g| g.layer == "board" && g.shape == "polygon")
        .ok_or("a board polygon")?
        .id;
    app.tool = Tool::Select;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let from = screen_of(&app, Point::new(25.0, 14.0));
    let to = screen_of(&app, Point::new(30.0, 14.0));
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    let graphic = app
        .project
        .graphics
        .iter()
        .find(|g| g.id == id)
        .ok_or("the polygon stays")?;
    let hi_x = graphic
        .points
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    if (hi_x - 30.0).abs() > 0.6 {
        return Err(format!(
            "the right side moved outward to about 30 mm, not {hi_x}: {}",
            app.message
        ));
    }
    let corner = screen_of(&app, Point::new(30.0, 20.0));
    right_click(&ctx, &mut app, corner);
    authoring::tests::tap(&ctx, &mut app, "Remove corner")
        .map_err(|e| format!("right click on a corner opens remove, then picking it: {e}"))?;
    let graphic = app
        .project
        .graphics
        .iter()
        .find(|g| g.id == id)
        .ok_or("the polygon stays")?;
    assert_eq!(
        graphic.points.len(),
        3,
        "corner delete leaves three corners: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_deletes_a_board_corner() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    app.tool = Tool::Select;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    click_board(&ctx, &mut app, 60.0, 40.0);
    key(&ctx, &mut app, egui::Key::Delete);
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        Some(3),
        "{}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_keeps_a_picked_board_corner_when_removal_is_refused_after_an_external_edit()
-> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    app.tool = Tool::Select;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    click_board(&ctx, &mut app, 60.0, 40.0);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let picked = app
        .outline_ui
        .corner()
        .ok_or("a board corner should be picked")?;
    let before = app.project.board.outline.as_ref().map(Vec::len);
    let app_revision = app.revision;
    edit_session_without_refresh(
        &app,
        "board.resize",
        json!({
            "width": app.project.board.width + 1.0,
            "height": app.project.board.height
        }),
    )?;
    assert_eq!(app.revision, app_revision, "the app view stays stale");
    assert!(
        app.remove_picked_corner(),
        "removal runs before refresh picks up the edit: {}",
        app.message
    );
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        before,
        "no corner was removed: {}",
        app.message
    );
    assert!(
        app.message.contains("stale revision"),
        "the refusal is explained: {}",
        app.message
    );
    assert_eq!(
        app.outline_ui.corner(),
        Some(picked),
        "the pick stays on the corner: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_clears_the_board_corner_pick_after_accepted_removal() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    app.tool = Tool::Select;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    click_board(&ctx, &mut app, 60.0, 40.0);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert!(
        app.outline_ui.corner().is_some(),
        "a corner is picked before removal: {}",
        app.message
    );
    key(&ctx, &mut app, egui::Key::Delete);
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        Some(3),
        "a corner was removed: {}",
        app.message
    );
    assert!(
        app.outline_ui.corner().is_none(),
        "the pick clears after a successful removal: {}",
        app.message
    );
    Ok(())
}

fn three_corner_board_with_picked_corner() -> Result<(egui::Context, App, usize), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run(
        "board.set_outline",
        json!({"points": [
            {"x":0.0,"y":0.0},
            {"x":60.0,"y":0.0},
            {"x":0.0,"y":40.0}
        ]}),
    );
    app.change_tab(Tab::Pcb);
    app.tool = Tool::Select;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    open_tree_row(&ctx, &mut app, "edge");
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert!(
        app.try_pick_outline(Point::new(0.0, 0.0), 20.0),
        "a board corner should be picked: {}",
        app.message
    );
    let picked = app
        .outline_ui
        .corner()
        .ok_or("the inspector needs a picked corner")?;
    Ok((ctx, app, picked))
}

fn painted_label_center(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
) -> Result<egui::Pos2, String> {
    let _ = scrolled_to(ctx, app, label)?;
    let output = frame(ctx, app, vec![], Modifiers::NONE);
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let c = t.pos + t.galley.size() / 2.0;
                shape.clip_rect.contains(c).then_some(c)
            }
            _ => None,
        })
        .next_back()
        .ok_or_else(|| format!("{label} is not on screen"))
}

#[test]
fn a_newcomer_sees_three_corner_minimum_in_remove_corner_hover() -> Result<(), String> {
    let (ctx, mut app, _) = three_corner_board_with_picked_corner()?;
    let at = painted_label_center(&ctx, &mut app, "Remove this corner")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, at, "at least 3 corners")?,
        "hovering Remove this corner on a triangle warns about the three-corner minimum"
    );
    assert!(
        !paints_while_hovering(&ctx, &mut app, at, "Take away the corner")?,
        "the normal remove-corner tip should not show on a three-corner shape"
    );
    Ok(())
}

#[test]
fn a_newcomer_clicking_remove_corner_on_three_corners_leaves_shape_unchanged() -> Result<(), String>
{
    let (ctx, mut app, picked) = three_corner_board_with_picked_corner()?;
    let before = app.project.board.outline.as_ref().map(Vec::len);
    authoring::tests::tap(&ctx, &mut app, "Remove this corner")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        before,
        "no corner was removed: {}",
        app.message
    );
    assert!(
        app.message.contains("3 corners"),
        "the refusal is explained: {}",
        app.message
    );
    assert_eq!(
        app.outline_ui.corner(),
        Some(picked),
        "the pick stays on the corner: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_keeps_a_picked_board_corner_when_delete_is_refused() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    app.tool = Tool::Select;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    click_board(&ctx, &mut app, 60.0, 40.0);
    key(&ctx, &mut app, egui::Key::Delete);
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        Some(3),
        "{}",
        app.message
    );
    click_board(&ctx, &mut app, 60.0, 0.0);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let picked = app
        .outline_ui
        .corner()
        .ok_or("the corner should stay picked after the click")?;
    key(&ctx, &mut app, egui::Key::Delete);
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        Some(3),
        "a three-corner outline does not lose another corner: {}",
        app.message
    );
    assert!(
        app.message.contains("3 corners"),
        "the refusal is explained: {}",
        app.message
    );
    assert_eq!(
        app.outline_ui.corner(),
        Some(picked),
        "the pick stays on the corner: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_moves_the_keyboard_cursor_instead_of_nudging_a_picked_side() -> Result<(), String> {
    let (ctx, mut app) = selected_box()?;
    let (lo, hi) = only_extent(&app)?;
    click_board(&ctx, &mut app, 30.0, 13.0);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    match app.picked_part() {
        Some((_, CutoutHandle::Side(1))) => {}
        Some((_, other)) => {
            return Err(format!(
                "clicking the right side should pick that side, not {other:?}: {}",
                app.message
            ));
        }
        None => {
            return Err(format!(
                "clicking the right side should pick it before the arrows: {}",
                app.message
            ));
        }
    }
    assert!(
        app.key_cursor.is_none(),
        "the keyboard cursor should stay off until K: {}",
        app.message
    );
    key(&ctx, &mut app, egui::Key::K);
    assert!(
        app.key_cursor.is_some(),
        "K turns the keyboard cursor on: {}",
        app.message
    );
    let before = app.key_cursor.ok_or("the keyboard cursor should be on")?;
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let after = app.key_cursor.ok_or("the keyboard cursor should stay on")?;
    assert!(
        (after.x - before.x - 0.5).abs() < 0.01,
        "ArrowRight moves the cursor one grid step: {:?} -> {:?}",
        before,
        after
    );
    spans(&app, (lo.x, lo.y), (hi.x, hi.y))?;
    let (hold_lo, hold_hi) = only_extent(&app)?;
    key_with_modifiers(&ctx, &mut app, egui::Key::ArrowRight, primary_modifiers());
    spans(&app, (hold_lo.x, hold_lo.y), (hold_hi.x, hold_hi.y))?;
    Ok(())
}

fn board_outline_hi_x(app: &App) -> f64 {
    let board = &app.project.board;
    let pts = board.outline.as_deref().unwrap_or(&[]);
    pcbcraft_doc::outline_extent(pts, &board.outline_arcs)
        .map(|(_, hi)| hi.x)
        .unwrap_or(board.width)
}

/// A world point beside the curve marker of side `side`, outside the polygon.
fn world_beside_polygon_curve_marker(
    points: &[Point],
    arcs: &[Option<Point>],
    side: usize,
) -> Result<Point, String> {
    let n = points.len();
    if side >= n {
        return Err(format!("side {side} is outside the {}-side outline", n));
    }
    let a = points[side];
    let b = points[(side + 1) % n];
    let mid = arcs
        .get(side)
        .and_then(|m| *m)
        .unwrap_or_else(|| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 {
        return Err("the side has no length".into());
    }
    let outward = if pcbcraft_doc::outline_signed_area(points) < 0.0 {
        1.0
    } else {
        -1.0
    };
    let nx = outward * -dy / len;
    let ny = outward * dx / len;
    Ok(Point::new(mid.x + nx * 0.7, mid.y + ny * 0.7))
}

/// A world point beside the board outline curve marker of side `side`.
fn world_beside_curve_marker(app: &App, side: usize) -> Result<Point, String> {
    let (points, arcs) = app.editing_shape();
    world_beside_polygon_curve_marker(&points, &arcs, side)
}

fn zoom(app: &App) -> f32 {
    if app.tab == Tab::Pcb {
        app.pcb.zoom
    } else {
        app.schematic.zoom
    }
}

#[test]
fn a_newcomer_moves_a_board_outline_side_with_offset_on_the_curve_marker() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    app.tool = Tool::Select;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let before = board_outline_hi_x(&app);
    let side = 1;
    let probe = world_beside_curve_marker(&app, side)?;
    let (points, arcs) = app.editing_shape();
    assert_eq!(
        pick_at(&points, &arcs, probe, zoom(&app)),
        Some(OutlineHit::ArcMid(side)),
        "the probe should sit on the curve marker, not the side stroke"
    );
    let marker = screen_of(&app, probe);
    click(&ctx, &mut app, marker, Modifiers::NONE);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert_eq!(
        app.outline_ui.side(),
        None,
        "the click should not pick the side stroke: {}",
        app.message
    );
    assert_eq!(
        app.outline_ui.curve(),
        Some(side),
        "the click should pick the curve marker: {}",
        app.message
    );
    type_into(&ctx, &mut app, "spinbutton:Side offset", "3")?;
    authoring::tests::tap(&ctx, &mut app, "Move side")?;
    let after = board_outline_hi_x(&app);
    assert!(
        (after - before - 3.0).abs() < 0.15,
        "the right side should move outward by 3 mm: {before} -> {after}: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_cannot_pick_a_cutout_while_the_cutouts_layer_is_hidden() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    authoring::tests::tap(&ctx, &mut app, "Rectangle")?;
    click_board(&ctx, &mut app, 10.0, 10.0);
    click_board(&ctx, &mut app, 30.0, 22.0);
    let cutout = app.project.board.cutouts.first().ok_or("a cut")?.id;
    let on_edge = Point::new(20.0, 10.0);
    app.tool = Tool::Select;
    assert_eq!(
        app.pick_object(on_edge, 10.0),
        Some(cutout),
        "the cut-out edge is pickable while Cutouts is shown"
    );
    press_on(&ctx, &mut app, "edge", egui::Key::Space);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert!(
        !app.layer_shown("Cutouts"),
        "Space on Board edge hides cut-outs from the drawing"
    );
    assert_ne!(
        app.pick_object(on_edge, 10.0),
        Some(cutout),
        "a hidden cut-out is not picked"
    );
    app.select_at(on_edge, 10.0);
    assert_ne!(
        app.selected,
        Some(cutout),
        "a click on a hidden cut-out selects nothing"
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_and_removes_corners_from_the_properties_panel() -> Result<(), String> {
    let (ctx, mut app) = bare_board()?;
    authoring::tests::tap(&ctx, &mut app, "Rectangle")?;
    click_board(&ctx, &mut app, 12.0, 12.0);
    click_board(&ctx, &mut app, 28.0, 24.0);
    let id = app.project.board.cutouts.first().ok_or("a cut")?.id;
    app.tool = Tool::Select;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let corner = screen_of(&app, Point::new(12.0, 12.0));
    click(&ctx, &mut app, corner, Modifiers::NONE);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Remove corner")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert_eq!(
        app.project
            .board
            .cutouts
            .first()
            .ok_or("a cut")?
            .edges()
            .0
            .len(),
        3,
        "{}",
        app.message
    );
    let side = screen_of(&app, Point::new(28.0, 18.0));
    click(&ctx, &mut app, side, Modifiers::NONE);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Add corner")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert_eq!(
        app.project
            .board
            .cutouts
            .first()
            .ok_or("a cut")?
            .edges()
            .0
            .len(),
        4,
        "{}",
        app.message
    );
    Ok(())
}
