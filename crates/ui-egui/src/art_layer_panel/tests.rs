//! A silkscreen drawing, such as a logo, is handled as one object.
use super::super::*;
use crate::e2e::modifiers::{click, drag, screen_of};
use crate::e2e::support::frame;
use egui::Modifiers;
use serde_json::json;

fn bench(side: &str) -> Result<(App, egui::Context, Id), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run(
        "board.layer_add",
        json!({"name": "Logo", "kind": "silk", "side": side}),
    );
    let id = app.project.board.user_layers.first().ok_or("no layer")?.id;
    app.run(
        "board.layer_circle_add",
        json!({"layer": id, "x": 14.0, "y": 16.0, "radius": 1.0}),
    );
    app.run(
        "board.layer_line_add",
        json!({"layer": id, "x1": 20.0, "y1": 12.0, "x2": 20.0, "y2": 20.0}),
    );
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    app.select(None);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    Ok((app, ctx, id))
}

fn bounds(app: &App) -> Result<(Point, Point), String> {
    app.project
        .board
        .user_layers
        .first()
        .and_then(pcbcraft_doc::ArtLayer::bounds)
        .ok_or_else(|| "no drawing".into())
}

#[test]
fn a_newcomer_picks_and_drags_a_logo_as_one_object_from_any_view() -> Result<(), String> {
    for (turns, mirror) in [(0, false), (1, false), (2, true), (3, true)] {
        let (mut app, ctx, id) = bench("top")?;
        app.pcb.turns = turns;
        app.pcb.mirror = mirror;
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
        let case = format!("turns {turns} mirror {mirror}");
        // Between the two figures: inside the drawing, on no stroke.
        let inside = Point::new(17.0, 16.0);
        let at = screen_of(&app, inside);
        click(&ctx, &mut app, at, Modifiers::NONE);
        assert_eq!(app.selected, Some(id), "{case}");
        let before = bounds(&app)?;
        let to = screen_of(&app, inside.offset(Point::new(6.0, 4.0)));
        drag(&ctx, &mut app, at, to, Modifiers::NONE);
        let after = bounds(&app)?;
        assert!(
            (after.0.x - before.0.x - 6.0).abs() < 0.6
                && (after.1.y - before.1.y - 4.0).abs() < 0.6,
            "{case}: {before:?} to {after:?}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_resizes_turns_locks_and_deletes_a_logo() -> Result<(), String> {
    let (mut app, _ctx, id) = bench("bottom")?;
    let (low, high) = bounds(&app)?;
    app.run("board.layer_transform", json!({"layer": id, "factor": 2.0}));
    let (big_low, big_high) = bounds(&app)?;
    assert!((big_high.x - big_low.x - 2.0 * (high.x - low.x)).abs() < 1e-6);
    assert!(
        (big_high.x + big_low.x - high.x - low.x).abs() < 1e-6,
        "same middle"
    );
    app.select(Some(id));
    app.rotate();
    let (turned_low, turned_high) = bounds(&app)?;
    assert!((turned_high.x - turned_low.x - (big_high.y - big_low.y)).abs() < 0.05);
    app.run("object.set_locked", json!({"id": id, "locked": true}));
    let locked = bounds(&app)?;
    app.move_selection(3.0, 0.0);
    app.run("board.layer_transform", json!({"layer": id, "factor": 2.0}));
    assert_eq!(bounds(&app)?, locked, "a locked drawing stays");
    app.run("object.set_locked", json!({"id": id, "locked": false}));
    app.delete_selection();
    assert!(app.project.board.user_layers.is_empty(), "{}", app.message);
    app.tool_call("undo", json!({}));
    assert_eq!(app.project.board.user_layers.len(), 1);
    Ok(())
}

#[test]
fn a_newcomer_finds_the_logo_under_its_silkscreen_in_the_tree() -> Result<(), String> {
    for (side, path) in [("top", "Top"), ("bottom", "Bottom")] {
        let (mut app, ctx, id) = bench(side)?;
        app.select(Some(id));
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], Modifiers::NONE);
        }
        let output = frame(&ctx, &mut app, vec![], Modifiers::NONE);
        let shown: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(shown.iter().any(|s| s == "Logo"), "{path}: {shown:?}");
        assert!(shown.iter().any(|s| s == "Width"), "{path}: {shown:?}");
    }
    Ok(())
}
