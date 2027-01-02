//! Stories for signal-integrity overlay marks on the layout canvas.

use super::super::finding_set::{Loudness, Row};
use super::super::*;
use super::support::*;
use pcbcraft_doc::Id;
use pcbcraft_geom::Point;
use pcbcraft_rules::FindingMarkers;

const GAP_MM: [f64; 2] = [12.0, 20.0];
const STITCH_MM: [f64; 2] = [22.0, 18.0];
const PARALLEL_MM: [[f64; 2]; 2] = [[10.0, 15.0], [25.0, 15.0]];

fn screen(app: &App, mm: [f64; 2]) -> egui::Pos2 {
    app.pcb.screen(Point::new(mm[0], mm[1]), app.canvas_rect)
}

fn board_rect(app: &App) -> egui::Rect {
    let canvas = app.canvas_rect;
    let corner = |x: f64, y: f64| app.pcb.screen(Point::new(x, y), canvas);
    egui::Rect::from_two_pos(
        corner(0.0, 0.0),
        corner(app.project.board.width, app.project.board.height),
    )
}

fn walk_shapes<F: FnMut(&egui::Shape)>(shape: &egui::Shape, f: &mut F) {
    if let egui::Shape::Vec(inner) = shape {
        inner.iter().for_each(|s| walk_shapes(s, f));
    } else {
        f(shape);
    }
}

fn line_segments(output: &egui::FullOutput) -> Vec<[egui::Pos2; 2]> {
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::LineSegment { points, .. } = shape {
                out.push(*points);
            }
        });
    }
    out
}

fn near(a: egui::Pos2, b: egui::Pos2) -> bool {
    a.distance(b) < 2.0
}

/// Labels sit a few pixels from the mark; this is wider than geometry `near`.
const LABEL_NEAR_MARK_PX: f32 = 16.0;

fn label_near_mark(text_pos: egui::Pos2, text_size: egui::Vec2, mark: egui::Pos2) -> bool {
    egui::Rect::from_min_size(text_pos, text_size).distance_to_pos(mark) <= LABEL_NEAR_MARK_PX
}

fn segment_matches(segments: &[[egui::Pos2; 2]], from: egui::Pos2, to: egui::Pos2) -> bool {
    segments
        .iter()
        .any(|[a, b]| (near(*a, from) && near(*b, to)) || (near(*a, to) && near(*b, from)))
}

fn gap_cross_painted(app: &App, output: &egui::FullOutput) -> bool {
    let p = screen(app, GAP_MM);
    if !board_rect(app).contains(p) {
        return false;
    }
    let size = 6.0;
    let segs = line_segments(output);
    segment_matches(
        &segs,
        p + egui::vec2(-size, -size),
        p + egui::vec2(size, size),
    ) && segment_matches(
        &segs,
        p + egui::vec2(-size, size),
        p + egui::vec2(size, -size),
    )
}

fn stitch_ring_painted(app: &App, output: &egui::FullOutput) -> bool {
    let want = screen(app, STITCH_MM);
    let mut found = false;
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::Circle(c) = shape
                && (c.radius - 4.0).abs() < 0.5
                && near(c.center, want)
                && c.stroke.width > 0.0
            {
                found = true;
            }
        });
    }
    found
}

fn parallel_bracket_painted(app: &App, output: &egui::FullOutput) -> bool {
    let sa = screen(app, PARALLEL_MM[0]);
    let sb = screen(app, PARALLEL_MM[1]);
    let along = sb - sa;
    if along.length() < 1e-3 {
        return false;
    }
    let perp = along.normalized().rot90() * 4.0;
    let segs = line_segments(output);
    segment_matches(&segs, sa + perp, sb + perp)
        && segment_matches(&segs, sa - perp, sa + perp)
        && segment_matches(&segs, sb - perp, sb + perp)
}

fn canvas_contains_text_near_mark(
    output: &egui::FullOutput,
    app: &App,
    needle: &str,
    mark_mm: [f64; 2],
) -> bool {
    let board = board_rect(app);
    let mark = screen(app, mark_mm);
    let mut hit = false;
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::Text(text) = shape
                && text.galley.text().contains(needle)
                && board.contains(text.pos)
                && label_near_mark(text.pos, text.galley.size(), mark)
            {
                hit = true;
            }
        });
    }
    hit
}

fn output_with_text_at(ctx: &egui::Context, label: &str, pos: egui::Pos2) -> egui::FullOutput {
    use egui::epaint::TextShape;
    let galley = ctx.fonts_mut(|fonts| {
        fonts.layout_no_wrap(
            label.to_owned(),
            egui::FontId::default(),
            egui::Color32::WHITE,
        )
    });
    let mut output = egui::FullOutput::default();
    output.shapes.push(egui::epaint::ClippedShape {
        clip_rect: egui::Rect::EVERYTHING,
        shape: egui::Shape::Text(TextShape::new(pos, galley, egui::Color32::WHITE)),
    });
    output
}

const FAR_ON_BOARD_MM: [f64; 2] = [55.0, 36.0];

fn mini_board() -> Result<(egui::Context, App, Id, Id), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run("project.set_auto_sync", json!({"auto_sync": false}));
    for (reference, x) in [("R1", 40.0), ("R2", 50.0)] {
        app.run(
            "component.add",
            json!({"kind":"resistor","reference":reference,"value":"1k","position":{"x":x,"y":40.0}}),
        );
    }
    app.run(
        "wire.connect",
        json!({"from":{"component":1,"pin":"1"},"to":{"component":2,"pin":"1"}}),
    );
    app.refresh();
    let net = app
        .project
        .nets
        .first()
        .ok_or("the wire should make one net")?
        .id;
    app.run(
        "track.add",
        json!({
            "net": net,
            "start": {"x": PARALLEL_MM[0][0], "y": PARALLEL_MM[0][1]},
            "end": {"x": PARALLEL_MM[1][0], "y": PARALLEL_MM[1][1]},
            "width": 0.2,
            "layer": "F.Cu"
        }),
    );
    app.run(
        "via.place",
        json!({
            "net": net,
            "position": {"x": 20.0, "y": 15.0},
            "diameter": 0.6,
            "drill": 0.3
        }),
    );
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let via = app
        .project
        .board
        .vias
        .first()
        .ok_or("the via should exist")?
        .id;
    let track = app
        .project
        .board
        .tracks
        .first()
        .ok_or("the track should exist")?
        .id;
    Ok((ctx, app, via, track))
}

fn focus_return_path(app: &mut App, via: Id) -> Result<(), String> {
    let message = "return path gap for test near (12.0, 20.0) mm";
    app.checks = json!({
        "drc": [{
            "code": "return_path",
            "severity": "warning",
            "message": message,
            "objects": [via],
            "markers": {
                "gap_mm": GAP_MM,
                "stitch_mm": STITCH_MM
            }
        }]
    });
    let row = Row {
        key: "drc",
        code: "return_path".into(),
        message: message.into(),
        objects: vec![via],
        loudness: Loudness::Warning,
        footprint: None,
        hint: String::new(),
        markers: FindingMarkers {
            gap_mm: Some(GAP_MM),
            stitch_mm: Some(STITCH_MM),
            ..FindingMarkers::default()
        },
    };
    if !app.focus_signal_integrity_finding(&row) {
        return Err(format!(
            "the return-path finding should focus on the layout canvas: {}",
            app.message
        ));
    }
    Ok(())
}

fn focus_parallel_run(app: &mut App, track: Id) -> Result<(), String> {
    let message = "parallel run for test";
    app.checks = json!({
        "drc": [{
            "code": "parallel_crosstalk",
            "severity": "warning",
            "message": message,
            "objects": [track],
            "markers": {"parallel_mm": PARALLEL_MM}
        }]
    });
    let row = Row {
        key: "drc",
        code: "parallel_crosstalk".into(),
        message: message.into(),
        objects: vec![track],
        loudness: Loudness::Warning,
        footprint: None,
        hint: String::new(),
        markers: FindingMarkers {
            parallel_mm: Some(PARALLEL_MM),
            ..FindingMarkers::default()
        },
    };
    if !app.focus_signal_integrity_finding(&row) {
        return Err(format!(
            "the parallel-run finding should focus on the layout canvas: {}",
            app.message
        ));
    }
    Ok(())
}

/// A newcomer focuses signal-integrity findings and sees gap, stitch and parallel-run marks on the board.
#[test]
fn a_newcomer_sees_gap_stitch_and_parallel_run_marks_on_the_layout_canvas() -> Result<(), String> {
    let (ctx, mut app, via, track) = mini_board()?;
    focus_return_path(&mut app, via)?;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        gap_cross_painted(&app, &output),
        "the layout canvas should paint the gap cross at {:?}",
        GAP_MM
    );
    assert!(
        canvas_contains_text_near_mark(&output, &app, "Gap", GAP_MM),
        "the gap mark should label itself on the layout canvas"
    );
    assert!(
        stitch_ring_painted(&app, &output),
        "the layout canvas should paint the stitch ring at {:?}",
        STITCH_MM
    );
    assert!(
        canvas_contains_text_near_mark(&output, &app, "Stitch via", STITCH_MM),
        "the stitch mark should label itself on the layout canvas"
    );

    focus_parallel_run(&mut app, track)?;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        parallel_bracket_painted(&app, &output),
        "the layout canvas should paint the parallel-run bracket along {:?}",
        PARALLEL_MM
    );
    Ok(())
}

#[test]
fn gap_label_passes_only_when_text_is_near_the_gap_cross() -> Result<(), String> {
    let (ctx, mut app, via, _) = mini_board()?;
    focus_return_path(&mut app, via)?;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        canvas_contains_text_near_mark(&output, &app, "Gap", GAP_MM),
        "the painted gap label should sit beside the gap cross"
    );
    let far = screen(&app, FAR_ON_BOARD_MM);
    let misplaced = output_with_text_at(&ctx, "Gap", far);
    assert!(
        !canvas_contains_text_near_mark(&misplaced, &app, "Gap", GAP_MM),
        "gap text on the board but far from the cross should not count"
    );
    Ok(())
}

#[test]
fn stitch_via_label_passes_only_when_text_is_near_the_stitch_ring() -> Result<(), String> {
    let (ctx, mut app, via, _) = mini_board()?;
    focus_return_path(&mut app, via)?;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        canvas_contains_text_near_mark(&output, &app, "Stitch via", STITCH_MM),
        "the painted stitch label should sit beside the stitch ring"
    );
    let far = screen(&app, FAR_ON_BOARD_MM);
    let misplaced = output_with_text_at(&ctx, "Stitch via", far);
    assert!(
        !canvas_contains_text_near_mark(&misplaced, &app, "Stitch via", STITCH_MM),
        "stitch text on the board but far from the ring should not count"
    );
    Ok(())
}

#[test]
fn story_fails_when_either_label_is_on_the_board_but_far_from_its_mark() -> Result<(), String> {
    let (ctx, app, _, _) = mini_board()?;
    let far = screen(&app, FAR_ON_BOARD_MM);
    let gap_far = output_with_text_at(&ctx, "Gap", far);
    assert!(
        !canvas_contains_text_near_mark(&gap_far, &app, "Gap", GAP_MM),
        "the gap check should fail when the label is far from the cross"
    );
    let stitch_far = output_with_text_at(&ctx, "Stitch via", far);
    assert!(
        !canvas_contains_text_near_mark(&stitch_far, &app, "Stitch via", STITCH_MM),
        "the stitch check should fail when the label is far from the ring"
    );
    Ok(())
}
