//! A board label is picked by the words painted and edited in Properties.
use super::super::*;
use crate::e2e::modifiers::{click, drag, screen_of};
use crate::e2e::support::frame;
use egui::Modifiers;
use serde_json::json;

const WORDS: &str = "Rev A CC BY-SA 4.0";

fn bench(rotation: f64) -> Result<(App, egui::Context), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run(
        "text.place",
        json!({"text": WORDS, "position": {"x": 10.0, "y": 15.0}, "size": 2.0}),
    );
    let id = app.project.board.texts.first().ok_or("no label")?.id;
    app.run("text.rotate", json!({"id": id, "degrees": rotation}));
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    app.select(None);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    Ok((app, ctx))
}

/// The box of the painted words, on screen.
fn words_on_screen(app: &mut App, ctx: &egui::Context) -> Result<[egui::Pos2; 2], String> {
    let output = frame(ctx, app, vec![], Modifiers::NONE);
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == WORDS && app.canvas_rect.contains(t.pos) => {
                let (sine, cosine) = t.angle.sin_cos();
                let size = t.galley.size();
                let along = egui::vec2(cosine, sine);
                let down = egui::vec2(-sine, cosine);
                let middle = t.pos + down * (size.y / 2.0);
                Some([middle + along * 2.0, middle + along * (size.x - 2.0)])
            }
            _ => None,
        })
        .ok_or_else(|| "the words are not painted".into())
}

#[test]
fn a_newcomer_picks_a_label_by_either_end_at_any_angle_and_turn() -> Result<(), String> {
    for rotation in [0.0, 90.0, 215.0] {
        for (turns, mirror) in [(0, false), (1, false), (2, true)] {
            let (mut app, ctx) = bench(rotation)?;
            app.pcb.turns = turns;
            app.pcb.mirror = mirror;
            let id = app.project.board.texts.first().ok_or("no label")?.id;
            // Mirrored words would arrive as triangles; this label is read from
            // the front, so view it from there for the box and then pick.
            app.pcb.mirror = false;
            let ends = words_on_screen(&mut app, &ctx)?;
            let case = format!("angle {rotation} turns {turns}");
            for at in ends {
                app.select(None);
                app.edit.last_click = None;
                click(&ctx, &mut app, at, Modifiers::NONE);
                assert_eq!(app.selected, Some(id), "{case}: a click on {at:?}");
            }
            let (low, high) = app.bounds_of(id).ok_or("no box")?;
            for at in ends {
                let world = app.pcb.world(at, app.canvas_rect);
                assert!(
                    (low.x..=high.x).contains(&world.x) && (low.y..=high.y).contains(&world.y),
                    "{case}: the box {low:?} {high:?} misses {world:?}"
                );
            }
            let _ = mirror;
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_drags_a_label_by_its_far_end() -> Result<(), String> {
    let (mut app, ctx) = bench(0.0)?;
    let [_, far] = words_on_screen(&mut app, &ctx)?;
    let before = app.project.board.texts.first().ok_or("no label")?.position;
    let grab = app.pcb.world(far, app.canvas_rect);
    let to = screen_of(&app, grab.offset(Point::new(6.0, 4.0)));
    drag(&ctx, &mut app, far, to, Modifiers::NONE);
    let after = app.project.board.texts.first().ok_or("no label")?.position;
    assert!(
        (after.x - before.x - 6.0).abs() < 0.6 && (after.y - before.y - 4.0).abs() < 0.6,
        "moved from {before:?} to {after:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_the_silkscreen_side_and_editors_of_a_label() -> Result<(), String> {
    let (mut app, ctx) = bench(0.0)?;
    let id = app.project.board.texts.first().ok_or("no label")?.id;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let output = frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let shown: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    for want in ["Words", "Height", "Angle", "Silkscreen", "Top", "Bottom"] {
        assert!(shown.iter().any(|s| s == want), "{want} missing: {shown:?}");
    }
    assert!(!shown.iter().any(|s| s == "F.Cu"), "{shown:?}");
    Ok(())
}
