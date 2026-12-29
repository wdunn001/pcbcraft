//! Every placed item is taken hold of with the pointer, dragged, and put back
//! by one undo (#1198).

use super::super::*;
use super::modifiers::{click, drag, screen_of};
use super::support::*;
use crate::canvas::gestures::Hit;
use egui::Modifiers;
use pcbcraft_doc::junction_on_wire_vertex;
use pcbcraft_geom::Point;

const DX: f64 = 6.0;
const DY: f64 = 4.0;
/// Snapped drags should land within one board grid step of the pointer delta.
const DRAG_GRID: f64 = 0.5;

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// An empty design with the items `build` asks for, shown on `tab`.
fn bench(tab: Tab, build: &[(&str, serde_json::Value)]) -> Result<(App, egui::Context), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    for (command, params) in build {
        let before = app.revision;
        app.run(command, params.clone());
        if app.revision == before {
            return Err(format!("{command}: {}", app.message));
        }
    }
    app.change_tab(tab);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    app.finish_board_check();
    // A command that adds a shape may leave it picked; each story starts with
    // nothing picked.
    app.select(None);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    Ok((app, ctx))
}

fn net(name: &str) -> (&'static str, serde_json::Value) {
    ("net.create", json!({"name": name}))
}

fn net_id(name: &str) -> Result<Id, String> {
    // Nets are the first objects of a bench, so their ids are known.
    let (app, _) = bench(Tab::Pcb, &[net(name)])?;
    app.project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or_else(|| "net".into())
}

fn move_by(ctx: &egui::Context, app: &mut App, grab: Point) {
    let from = screen_of(app, grab);
    let to = screen_of(app, pt(grab.x + DX, grab.y + DY));
    drag(ctx, app, from, to, Modifiers::NONE);
}

fn undo(app: &mut App) -> Result<(), String> {
    app.session
        .lock()
        .map_err(|_| "session lock")?
        .undo()
        .map_err(|e| e.to_string())?;
    app.refresh();
    Ok(())
}

/// Drag from `grab` and check that `anchor` went with the pointer, and that
/// one undo puts it back.
fn joins(points: &[Point], a: Point, b: Point) -> bool {
    let ends = [points.first().copied(), points.last().copied()];
    [a, b].iter().all(|q| {
        ends.iter()
            .any(|e| e.is_some_and(|e| e.distance(*q) < 0.05))
    })
}

fn dragged(
    ctx: &egui::Context,
    app: &mut App,
    grab: Point,
    anchor: impl Fn(&Project) -> Option<Point>,
) -> Result<(), String> {
    let was = anchor(&app.project).ok_or("the item should be there")?;
    move_by(ctx, app, grab);
    let now = anchor(&app.project).ok_or("the item should remain")?;
    let want = pt(was.x + DX, was.y + DY);
    assert!(
        now.distance(want) < DRAG_GRID,
        "moved from {was:?} to {now:?}, wanted {want:?}: {}",
        app.message
    );
    undo(app)?;
    assert_eq!(anchor(&app.project), Some(was), "one undo puts it back");
    Ok(())
}

#[test]
fn a_newcomer_drags_a_single_pad_footprint_by_its_pad() -> Result<(), String> {
    let sig = net_id("SIG")?;
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[
            net("SIG"),
            (
                "pad.add",
                json!({
                    "position": pt(20.0, 15.0),
                    "number": "1",
                    "shape": "circle",
                    "width": 2.0,
                    "net": sig,
                }),
            ),
        ],
    )?;
    let fp = app.project.board.footprints[0].id;
    app.select(Some(fp));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let pad_at = app
        .project
        .footprint(fp)
        .and_then(|f| f.pad_position("1"))
        .ok_or("the pad should sit on the board")?;
    assert_eq!(
        app.hit_at(pad_at, 10.0),
        Hit::Pad(fp, "1".into()),
        "the pointer should meet the pad once the part is picked"
    );
    dragged(&ctx, &mut app, pad_at, |p| {
        p.footprint(fp).map(|f| f.position)
    })
}

#[test]
fn a_newcomer_drags_a_mounting_hole() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.hole_place",
            json!({"position":pt(20.0, 15.0),"diameter":3.2}),
        )],
    )?;
    dragged(&ctx, &mut app, pt(20.0, 15.0), |p| {
        p.board.holes.first().map(|h| h.position)
    })
}

#[test]
fn a_newcomer_drags_a_cut_out() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.cutout.add",
            json!({"center":pt(20.0, 15.0),"radius":3.0}),
        )],
    )?;
    dragged(&ctx, &mut app, pt(23.0, 15.0), |p| {
        p.board.cutouts.first().map(|c| c.center())
    })
}

#[test]
fn a_newcomer_drags_an_assembly_mark() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.fiducial_place",
            json!({"position":pt(20.0, 15.0),"diameter":1.0}),
        )],
    )?;
    dragged(&ctx, &mut app, pt(20.0, 15.0), |p| {
        p.board.fiducials.first().map(|f| f.position)
    })
}

#[test]
fn a_newcomer_drags_a_net_tie() -> Result<(), String> {
    let a = net_id("A")?;
    let (mut app, ctx) = bench(Tab::Pcb, &[net("A"), net("B")])?;
    let b = app
        .project
        .nets
        .iter()
        .map(|n| n.id)
        .find(|n| *n != a)
        .ok_or("two nets")?;
    app.run(
        "board.nettie_place",
        json!({"net_a":a,"net_b":b,"position":pt(20.0, 15.0),"diameter":1.5}),
    );
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    dragged(&ctx, &mut app, pt(20.0, 15.0), |p| {
        p.board.netties.first().map(|t| t.position)
    })
}

#[test]
fn a_newcomer_drags_a_datum() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.datum_add",
            json!({"name":"D1","position":pt(20.0, 15.0)}),
        )],
    )?;
    dragged(&ctx, &mut app, pt(20.0, 15.0), |p| {
        p.board.datums.first().map(|d| d.position)
    })
}

#[test]
fn a_newcomer_drags_a_via() -> Result<(), String> {
    let gnd = net_id("GND")?;
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[
            net("GND"),
            (
                "via.place",
                json!({"net":gnd,"position":pt(20.0, 15.0),"diameter":0.6,"drill":0.3}),
            ),
        ],
    )?;
    dragged(&ctx, &mut app, pt(20.0, 15.0), |p| {
        p.board.vias.first().map(|v| v.position)
    })
}

#[test]
fn a_newcomer_drags_board_text() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "text.place",
            json!({"text":"HELLO","position":pt(20.0, 15.0),"size":2.0}),
        )],
    )?;
    dragged(&ctx, &mut app, pt(21.0, 16.0), |p| {
        p.board.texts.first().map(|t| t.position)
    })
}

#[test]
fn a_newcomer_drags_a_drawn_shape() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "graphic.add",
            json!({"layer":"board","shape":"rect","width":0.15,"sublayer":"F.SilkS",
                   "points":[pt(14.0, 12.0), pt(24.0, 20.0)]}),
        )],
    )?;
    dragged(&ctx, &mut app, pt(19.0, 12.0), |p| {
        p.graphics.first().and_then(|g| g.points.first().copied())
    })
}

#[test]
fn a_newcomer_drags_a_dimension_and_all_of_it_moves() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "dimension.add",
            json!({"layer":"board","start":pt(12.0, 12.0),"end":pt(28.0, 12.0),"offset":4.0}),
        )],
    )?;
    let was = app.project.graphics.clone();
    let grab = was
        .iter()
        .find(|g| g.points.len() == 2 && (g.points[0].y - g.points[1].y).abs() < 1e-6)
        .map(|g| pt(g.points[0].x + 4.0, g.points[0].y))
        .ok_or("the dimension line")?;
    move_by(&ctx, &mut app, grab);
    for (old, new) in was.iter().zip(&app.project.graphics) {
        assert_eq!(
            old.points.len(),
            new.points.len(),
            "each graphic keeps its vertices: {old:?} {new:?}"
        );
        for (a, b) in old.points.iter().zip(&new.points) {
            let want = pt(a.x + DX, a.y + DY);
            assert!(
                b.distance(want) < DRAG_GRID,
                "every vertex moves with the dimension: {a:?} -> {b:?}, wanted {want:?}: {}",
                app.message
            );
        }
    }
    undo(&mut app)?;
    assert_eq!(app.project.graphics, was, "one undo puts it back");
    Ok(())
}

#[test]
fn a_newcomer_picks_a_keepout_and_drags_it() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "rules.area_add",
            json!({"keepout":true,"clearance":0.1,"x":14.0,"y":12.0,"width":10.0,"height":8.0}),
        )],
    )?;
    let inside = pt(19.0, 16.0);
    let at = screen_of(&app, inside);
    click(&ctx, &mut app, at, Modifiers::NONE);
    assert!(app.selected.is_some(), "a click picks the area");
    dragged(&ctx, &mut app, inside, |p| {
        p.board
            .rule_areas
            .first()
            .map(|a| pt(a.region.x, a.region.y))
    })
}

#[test]
fn a_newcomer_drags_a_pour_only_once_it_is_picked() -> Result<(), String> {
    let gnd = net_id("GND")?;
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[
            net("GND"),
            (
                "zone.place",
                json!({"net":gnd,"outline":[pt(10.0, 10.0), pt(30.0, 10.0),
                                            pt(30.0, 26.0), pt(10.0, 26.0), pt(10.0, 10.0)]}),
            ),
        ],
    )?;
    let was = app.project.board.zones.clone();
    let inside = pt(18.0, 17.0);
    move_by(&ctx, &mut app, inside);
    assert_eq!(app.project.board.zones, was, "an unpicked pour stays put");
    app.select(None);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let at = screen_of(&app, inside);
    click(&ctx, &mut app, at, Modifiers::NONE);
    assert_eq!(app.selected, was.first().map(|z| z.id), "a click picks it");
    dragged(&ctx, &mut app, inside, |p| {
        p.board
            .zones
            .first()
            .and_then(|z| z.outline.first().copied())
    })
}

#[test]
fn a_newcomer_drags_a_locked_shape_and_is_told_why_it_stays() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.cutout.add",
            json!({"center":pt(20.0, 15.0),"radius":3.0}),
        )],
    )?;
    let id = app
        .project
        .board
        .cutouts
        .first()
        .map(|c| c.id)
        .ok_or("cut")?;
    app.run("object.set_locked", json!({"id":id,"locked":true}));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let was = app.project.board.cutouts.clone();
    move_by(&ctx, &mut app, pt(23.0, 15.0));
    assert_eq!(app.project.board.cutouts, was);
    assert!(app.message.contains("locked"), "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_nudges_a_mounting_hole_with_an_arrow_key() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.hole_place",
            json!({"position":pt(20.0, 15.0),"diameter":3.2}),
        )],
    )?;
    let was = app.project.board.holes.first().map(|h| h.position);
    let at = screen_of(&app, pt(20.0, 15.0));
    click(&ctx, &mut app, at, Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let now = app
        .project
        .board
        .holes
        .first()
        .map(|h| h.position)
        .ok_or("the hole should remain")?;
    let want = pt(20.5, 15.0);
    assert!(
        now.distance(want) < 0.05,
        "moved from {was:?} to {now:?}, wanted {want:?}: {}",
        app.message
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.board.holes.first().map(|h| h.position),
        was,
        "one undo puts it back"
    );
    Ok(())
}

#[test]
fn a_newcomer_cannot_nudge_a_locked_mounting_hole() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.hole_place",
            json!({"position":pt(20.0, 15.0),"diameter":3.2}),
        )],
    )?;
    let id = app
        .project
        .board
        .holes
        .first()
        .map(|h| h.id)
        .ok_or("hole")?;
    let was = app.project.board.holes[0].position;
    app.run("object.set_locked", json!({"id":id,"locked":true}));
    let at = screen_of(&app, pt(20.0, 15.0));
    click(&ctx, &mut app, at, Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    assert_eq!(
        app.project.board.holes[0].position, was,
        "a locked hole stays put: {}",
        app.message
    );
    assert!(
        app.message.contains("locked"),
        "the status should say why: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_nudges_a_port_with_an_arrow_key() -> Result<(), String> {
    let sda = net_id("SDA")?;
    let was = pt(20.0, 15.0);
    let (mut app, ctx) = bench(
        Tab::Schematic,
        &[
            net("SDA"),
            (
                "schematic.place_port",
                json!({"name":"SDA","net":sda,"sheet":0,"position":was}),
            ),
        ],
    )?;
    let at = screen_of(&app, was);
    click(&ctx, &mut app, at, Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let now = app
        .project
        .ports
        .first()
        .map(|p| p.position)
        .ok_or("the port should remain")?;
    let want = pt(20.5, 15.0);
    assert!(
        now.distance(want) < 0.05,
        "moved from {was:?} to {now:?}, wanted {want:?}: {}",
        app.message
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.ports.first().map(|p| p.position),
        Some(was),
        "one undo puts it back"
    );
    Ok(())
}

#[test]
fn a_newcomer_nudges_a_fiducial_with_an_arrow_key() -> Result<(), String> {
    let was = pt(20.0, 15.0);
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.fiducial_place",
            json!({"position":was,"diameter":1.0}),
        )],
    )?;
    let at = screen_of(&app, was);
    click(&ctx, &mut app, at, Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let now = app
        .project
        .board
        .fiducials
        .first()
        .map(|f| f.position)
        .ok_or("the fiducial should remain")?;
    let want = pt(20.5, 15.0);
    assert!(
        now.distance(want) < 0.05,
        "moved from {was:?} to {now:?}, wanted {want:?}: {}",
        app.message
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.board.fiducials.first().map(|f| f.position),
        Some(was),
        "one undo puts it back"
    );
    Ok(())
}

#[test]
fn a_newcomer_nudges_a_datum_linked_to_a_hole_and_the_hole_moves_with_it() -> Result<(), String> {
    let hole_at = pt(20.0, 15.0);
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[(
            "board.hole_place",
            json!({"position": hole_at, "diameter": 3.2}),
        )],
    )?;
    let hole_id = app
        .project
        .board
        .holes
        .first()
        .map(|h| h.id)
        .ok_or("the hole should exist")?;
    let revision_before = app.revision;
    app.run("board.datum_add", json!({"name":"MH1","hole":hole_id}));
    if app.revision == revision_before {
        return Err(format!("board.datum_add: {}", app.message));
    }
    let datum_id = app
        .project
        .board
        .datums
        .first()
        .map(|d| d.id)
        .ok_or("the datum should exist")?;
    assert_eq!(
        app.project.board.datums[0].hole,
        Some(hole_id),
        "the datum should stay tied to the hole before nudge"
    );
    app.select(Some(datum_id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let before_nudge = app.revision;
    key(&ctx, &mut app, egui::Key::ArrowRight);
    assert_eq!(
        app.revision,
        before_nudge + 1,
        "one arrow key should be one undo step: {}",
        app.message
    );
    let hole_pos = app
        .project
        .board
        .holes
        .first()
        .map(|h| h.position)
        .ok_or("the hole should remain")?;
    let datum = app
        .project
        .board
        .datums
        .first()
        .ok_or("the datum should remain")?;
    let want = pt(20.5, 15.0);
    assert!(
        hole_pos.distance(want) < 0.05,
        "the hole should move with the datum: {hole_at:?} -> {hole_pos:?}, wanted {want:?}"
    );
    assert!(
        datum.position.distance(want) < 0.05,
        "the datum should move one grid step: {hole_at:?} -> {:?}, wanted {want:?}",
        datum.position
    );
    assert_eq!(
        datum.hole,
        Some(hole_id),
        "nudging a linked datum should keep the hole tie"
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.board.holes.first().map(|h| h.position),
        Some(hole_at),
        "one undo puts the hole back"
    );
    assert_eq!(
        app.project.board.datums.first().map(|d| d.position),
        Some(hole_at),
        "one undo puts the datum back"
    );
    Ok(())
}

#[test]
fn a_newcomer_nudges_a_footprint_and_a_hole_with_one_arrow_key() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let hole_at = pt(45.0, 25.0);
    app.run(
        "board.hole_place",
        json!({"position": hole_at, "diameter": 3.2}),
    );
    let hole_id = app
        .project
        .board
        .holes
        .last()
        .map(|h| h.id)
        .ok_or_else(|| format!("the hole should exist: {}", app.message))?;
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    app.finish_board_check();
    let fp_id = app
        .project
        .board
        .footprints
        .first()
        .map(|f| f.id)
        .ok_or("the sample should include a part")?;
    let was_fp = app
        .project
        .footprint(fp_id)
        .map(|f| f.position)
        .ok_or("the sample part should be there")?;
    app.selected = Some(fp_id);
    app.edit.extra = vec![hole_id];
    let revision_before = app.revision;
    key(&ctx, &mut app, egui::Key::ArrowRight);
    assert_eq!(
        app.revision,
        revision_before + 1,
        "one arrow key should be one undo step: {}",
        app.message
    );
    let now_fp = app
        .project
        .footprint(fp_id)
        .map(|f| f.position)
        .ok_or("the sample part should remain")?;
    let now_hole = app
        .project
        .board
        .holes
        .iter()
        .find(|h| h.id == hole_id)
        .map(|h| h.position)
        .ok_or("the hole should remain")?;
    let want_fp = pt(was_fp.x + 0.5, was_fp.y);
    let want_hole = pt(hole_at.x + 0.5, hole_at.y);
    assert!(
        now_fp.distance(want_fp) < 0.05,
        "the footprint should move one grid step: {was_fp:?} -> {now_fp:?}, wanted {want_fp:?}"
    );
    assert!(
        now_hole.distance(want_hole) < 0.05,
        "the hole should move with the footprint: {hole_at:?} -> {now_hole:?}, wanted {want_hole:?}"
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.footprint(fp_id).map(|f| f.position),
        Some(was_fp),
        "one undo puts the footprint back"
    );
    assert_eq!(
        app.project
            .board
            .holes
            .iter()
            .find(|h| h.id == hole_id)
            .map(|h| h.position),
        Some(hole_at),
        "one undo puts the hole back"
    );
    Ok(())
}

#[test]
fn a_newcomer_drags_a_port_and_its_wire_follows() -> Result<(), String> {
    let sda = net_id("SDA")?;
    let anchor = pt(10.0, 15.0);
    let port_at = pt(20.0, 15.0);
    let (mut app, ctx) = bench(
        Tab::Schematic,
        &[
            net("SDA"),
            (
                "schematic.place_port",
                json!({"name":"SDA","net":sda,"sheet":0,"position":port_at}),
            ),
        ],
    )?;
    let port_pos = app
        .project
        .ports
        .first()
        .ok_or_else(|| format!("the port should exist: {}", app.message))?
        .position;
    app.run("wire.place", json!({"points":[anchor, port_pos],"net":sda}));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let wire_id = app
        .project
        .drawn_wires
        .last()
        .map(|w| w.id)
        .ok_or_else(|| format!("a wire should exist: {}", app.message))?;
    let was_port = port_pos;
    move_by(&ctx, &mut app, port_at);
    let port_now = app
        .project
        .ports
        .first()
        .map(|p| p.position)
        .ok_or("the port should remain")?;
    let want = pt(was_port.x + DX, was_port.y + DY);
    assert!(
        port_now.distance(want) < DRAG_GRID,
        "the port should move with the drag: {:?} -> {:?}",
        was_port,
        port_now
    );
    let points = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire_id)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    assert!(
        joins(&points, anchor, port_now),
        "the wire should stay on the anchor and the port before undo: {points:?}"
    );
    assert!(
        points.len() >= 2,
        "the wire should keep at least its ends before undo: {points:?}"
    );
    assert!(
        points.first().is_some_and(|p| p.distance(anchor) < 0.05),
        "the wire start should stay on the anchor before undo: {points:?}"
    );
    assert!(
        points
            .last()
            .is_some_and(|p| p.distance(port_now) < DRAG_GRID),
        "the wire end should move with the port before undo: {:?} -> {port_now:?}",
        points.last()
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.ports.first().map(|p| p.position),
        Some(was_port),
        "one undo puts the port back"
    );
    Ok(())
}

#[test]
fn a_newcomer_moves_two_shapes_and_is_told_why_the_locked_one_stayed() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[
            (
                "board.cutout.add",
                json!({"center":pt(14.0, 15.0),"radius":2.0}),
            ),
            (
                "board.cutout.add",
                json!({"center":pt(24.0, 15.0),"radius":2.0}),
            ),
        ],
    )?;
    let locked = app.project.board.cutouts[0].id;
    let free = app.project.board.cutouts[1].id;
    app.run("object.set_locked", json!({"id":locked,"locked":true}));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    app.selected = Some(free);
    app.edit.extra = vec![locked];
    app.move_selection(3.0, 0.0);
    let locked_center = app.project.board.cutouts[0].center();
    let free_center = app.project.board.cutouts[1].center();
    assert!(
        free_center.distance(pt(27.0, 15.0)) < DRAG_GRID,
        "the unlocked cut-out should move: {:?}",
        free_center
    );
    assert!(
        locked_center.distance(pt(14.0, 15.0)) < DRAG_GRID,
        "the locked cut-out stays put"
    );
    assert!(
        app.message.contains("stayed") && app.message.contains("locked"),
        "the status should explain the locked one stayed: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_drags_a_net_label() -> Result<(), String> {
    let sig = net_id("SIG")?;
    let at = pt(20.0, 15.0);
    let (mut app, ctx) = bench(
        Tab::Schematic,
        &[
            net("SIG"),
            (
                "label.place",
                json!({"kind":"label","net":sig,"name":"SIG","position":at}),
            ),
        ],
    )?;
    dragged(&ctx, &mut app, at, |p| p.labels.first().map(|l| l.position))
}

#[test]
fn a_newcomer_drags_a_port() -> Result<(), String> {
    let sda = net_id("SDA")?;
    let (mut app, ctx) = bench(
        Tab::Schematic,
        &[
            net("SDA"),
            (
                "schematic.place_port",
                json!({"name":"SDA","net":sda,"sheet":0,"position":pt(20.0, 15.0)}),
            ),
        ],
    )?;
    dragged(&ctx, &mut app, pt(20.0, 15.0), |p| {
        p.ports.first().map(|q| q.position)
    })
}

#[test]
fn a_newcomer_cannot_nudge_a_junction_off_its_wire_with_an_arrow_key() -> Result<(), String> {
    let sda = net_id("SDA")?;
    let start = pt(20.0, 15.0);
    let along = pt(20.5, 15.0);
    let (mut app, ctx) = bench(
        Tab::Schematic,
        &[
            net("SDA"),
            (
                "wire.place",
                json!({"points":[start, along, pt(30.0, 15.0)],"net":sda}),
            ),
            (
                "label.place",
                json!({"kind":"junction","net":sda,"position":start}),
            ),
        ],
    )?;
    let junction = app
        .project
        .labels
        .first()
        .map(|l| l.id)
        .ok_or("the junction should exist")?;
    let at = screen_of(&app, start);
    click(&ctx, &mut app, at, Modifiers::NONE);
    assert_eq!(
        app.selected,
        Some(junction),
        "a click on a junction should select it for arrow nudge"
    );
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let on_vertex = app
        .project
        .labels
        .first()
        .map(|l| l.position)
        .ok_or("the junction should remain")?;
    assert!(
        on_vertex.distance(along) < 0.05,
        "an arrow nudge should slide the junction along the wire to the next vertex: {:?}",
        on_vertex
    );
    let revision_before = app.revision;
    key(&ctx, &mut app, egui::Key::ArrowUp);
    let now = app
        .project
        .labels
        .first()
        .map(|l| l.position)
        .ok_or("the junction should remain")?;
    assert!(
        now.distance(on_vertex) < 0.05,
        "a nudge off the wire must be refused: {:?}",
        now
    );
    assert_eq!(
        app.revision, revision_before,
        "a refused nudge must not add an undo step"
    );
    Ok(())
}

#[test]
fn a_newcomer_drags_a_junction() -> Result<(), String> {
    let sda = net_id("SDA")?;
    let start = pt(20.0, 15.0);
    let end = pt(start.x + DX, start.y + DY);
    let (mut app, ctx) = bench(
        Tab::Schematic,
        &[
            net("SDA"),
            (
                "wire.place",
                json!({"points":[start, end, pt(30.0, 19.0)],"net":sda}),
            ),
            (
                "label.place",
                json!({"kind":"junction","net":sda,"position":start}),
            ),
        ],
    )?;
    let was = app
        .project
        .labels
        .first()
        .map(|l| l.position)
        .ok_or("the junction should be there")?;
    move_by(&ctx, &mut app, start);
    let now = app
        .project
        .labels
        .first()
        .map(|l| l.position)
        .ok_or("the junction should remain")?;
    let want = pt(was.x + DX, was.y + DY);
    assert!(
        now.distance(want) < DRAG_GRID,
        "moved from {was:?} to {now:?}, wanted {want:?}: {}",
        app.message
    );
    assert!(
        junction_on_wire_vertex(&app.project, sda, now),
        "the junction should stay on a wire vertex after drag: {now:?}"
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.labels.first().map(|l| l.position),
        Some(was),
        "one undo puts it back"
    );
    Ok(())
}

#[test]
fn a_newcomer_drags_a_shape_drawn_on_the_sheet() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Schematic,
        &[(
            "graphic.add",
            json!({"layer":"schematic","shape":"line",
                   "points":[pt(14.0, 12.0), pt(24.0, 12.0)]}),
        )],
    )?;
    dragged(&ctx, &mut app, pt(19.0, 12.0), |p| {
        p.graphics.first().and_then(|g| g.points.first().copied())
    })
}
