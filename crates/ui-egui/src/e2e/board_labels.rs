//! Board part reference and value labels: zoom scaling and collision handling.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
use egui::Pos2;

use super::super::*;
use super::support::*;

const BOARD_SPOT: (f64, f64) = (22.0, 22.0);

/// Matches `layout_art::footprint_boxes` courtyard margin so gap stories track painted layout.
const LAYOUT_COURTYARD_MARGIN_MM: f64 = 0.9;

fn settle_board_shell(ctx: &egui::Context, app: &mut App) {
    app.needs_fit = false;
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    pin_board_view(app, ctx);
}

fn board_camera(app: &App) -> Camera {
    Camera {
        mirror: app.pcb.mirror,
        turns: app.pcb.turns,
        up: app.pcb.up,
        center: app.pcb.center,
        zoom: app.pcb.zoom,
    }
}

fn board_output(app: &mut App, ctx: &egui::Context, zoom: f32, center: Point) -> egui::FullOutput {
    app.pcb.center = center;
    app.pcb.zoom = zoom;
    pin_board_view(app, ctx);
    frame(ctx, app, vec![], egui::Modifiers::NONE)
}

fn move_board_footprints(app: &mut App, at: Point) -> Result<(), String> {
    let ids: Vec<Id> = app.project.board.footprints.iter().map(|f| f.id).collect();
    for id in ids {
        app.run(
            "footprint.move",
            json!({"id": id, "position": {"x": at.x, "y": at.y}}),
        );
    }
    app.refresh();
    Ok(())
}

fn pad_courtyard_board_corners(footprint: &pcbcraft_doc::Footprint) -> Result<[Point; 4], String> {
    let pts: Vec<Point> = footprint
        .pads
        .iter()
        .flat_map(|pad| pad.outline_points())
        .collect();
    let first = pts.first().ok_or("the footprint has no pad outline")?;
    let (mut lo, mut hi) = (*first, *first);
    for q in &pts {
        lo = Point::new(lo.x.min(q.x), lo.y.min(q.y));
        hi = Point::new(hi.x.max(q.x), hi.y.max(q.y));
    }
    let m = LAYOUT_COURTYARD_MARGIN_MM;
    Ok([
        Point::new(lo.x - m, lo.y - m),
        Point::new(hi.x + m, lo.y - m),
        Point::new(hi.x + m, hi.y + m),
        Point::new(lo.x - m, hi.y + m),
    ])
}

/// Courtyard polygon in screen space; same corners as `layout_art::footprint_boxes` (0.9 mm margin).
fn courtyard_corners_screen(
    footprint: &pcbcraft_doc::Footprint,
    camera: Camera,
    canvas: Rect,
) -> Result<Vec<Pos2>, String> {
    let courtyard = pad_courtyard_board_corners(footprint)?;
    Ok(courtyard
        .into_iter()
        .map(|q| camera.screen(footprint.place(q), canvas))
        .collect())
}

fn footprint_on_canvas(app: &App, footprint: &pcbcraft_doc::Footprint) -> bool {
    footprint_courtyard_screen_rect(footprint, app)
        .map(|courtyard| app.canvas_rect.intersects(courtyard))
        .unwrap_or(false)
}

fn footprint_courtyard_screen_rect(
    footprint: &pcbcraft_doc::Footprint,
    app: &App,
) -> Result<Rect, String> {
    let corners = courtyard_corners_screen(footprint, board_camera(app), app.canvas_rect)?;
    let first = corners
        .first()
        .ok_or("the footprint courtyard has no corners")?;
    let mut bounds = Rect::from_min_max(*first, *first);
    for corner in corners.iter().skip(1) {
        bounds.extend_with(*corner);
    }
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return Err("the footprint courtyard has no screen area".into());
    }
    Ok(bounds)
}

/// Screen anchors from the pad courtyard; matches `board_part_label_anchors` when boxes are used.
fn board_part_label_anchors_e2e(
    footprint: &pcbcraft_doc::Footprint,
    app: &App,
    gap: f32,
) -> Result<(Pos2, Pos2), String> {
    let corners = courtyard_corners_screen(footprint, board_camera(app), app.canvas_rect)?;
    let top = corners.iter().fold(f32::INFINITY, |m, q| m.min(q.y));
    let bottom = corners.iter().fold(f32::NEG_INFINITY, |m, q| m.max(q.y));
    let mid = corners.iter().map(|q| q.x).sum::<f32>() / corners.len().max(1) as f32;
    Ok((Pos2::new(mid, top - gap), Pos2::new(mid, bottom + gap)))
}

/// Screen y of the courtyard top edge beside the reference label; matches `board_part_label_anchors`.
fn courtyard_reference_edge_screen_y(
    footprint: &pcbcraft_doc::Footprint,
    app: &App,
) -> Result<f32, String> {
    let corners = courtyard_corners_screen(footprint, board_camera(app), app.canvas_rect)?;
    Ok(corners.iter().fold(f32::INFINITY, |m, q| m.min(q.y)))
}

/// The box the layout measures: the whole line, not only the inked glyphs.
fn text_screen_rect(text: &egui::epaint::TextShape) -> Rect {
    text.galley.rect.translate(text.pos.to_vec2())
}

fn footprint_screen_center(app: &App, footprint: &pcbcraft_doc::Footprint) -> Pos2 {
    board_camera(app).screen(footprint.position, app.canvas_rect)
}

fn reference_offset_from_footprint(
    app: &App,
    output: &egui::FullOutput,
    footprint: &pcbcraft_doc::Footprint,
    reference: &str,
) -> Result<egui::Vec2, String> {
    let rect = board_text_rect(app, output, reference)
        .ok_or_else(|| format!("the reference {reference} is not painted"))?;
    Ok(rect.center() - footprint_screen_center(app, footprint))
}

fn value_offset_from_footprint(
    app: &App,
    output: &egui::FullOutput,
    footprint: &pcbcraft_doc::Footprint,
    value: &str,
) -> Result<egui::Vec2, String> {
    let rect = board_text_rect(app, output, value)
        .ok_or_else(|| format!("the value {value} is not painted"))?;
    Ok(rect.center() - footprint_screen_center(app, footprint))
}

fn footprint_id_for_reference(app: &App, reference: &str) -> Result<pcbcraft_doc::Id, String> {
    app.project
        .board
        .footprints
        .iter()
        .find_map(|f| {
            app.project
                .component(f.component)
                .filter(|c| c.reference == reference)
                .map(|_| f.id)
        })
        .ok_or_else(|| format!("no footprint with reference {reference}"))
}

fn move_one_footprint(app: &mut App, reference: &str, at: Point) -> Result<(), String> {
    let id = app
        .project
        .board
        .footprints
        .iter()
        .find_map(|f| {
            app.project
                .component(f.component)
                .filter(|c| c.reference == reference)
                .map(|_| f.id)
        })
        .ok_or_else(|| format!("no footprint with reference {reference}"))?;
    app.run(
        "footprint.move",
        json!({"id": id, "position": {"x": at.x, "y": at.y}}),
    );
    app.refresh();
    let moved = app
        .project
        .board
        .footprints
        .iter()
        .any(|f| f.id == id && f.position == at);
    if !moved {
        return Err(format!("{reference} did not move: {}", app.message));
    }
    Ok(())
}

fn thru_hole_footprint_pad(number: &str, x_mm: f64, y_mm: f64) -> pcbcraft_library::FootprintPad {
    pcbcraft_library::FootprintPad {
        number: number.into(),
        pad_type: "thru_hole".into(),
        shape: "circle".into(),
        // y picks the reference or the value clearance story.
        position: Point::new(x_mm, y_mm),
        rotation: 0.0,
        size: Point::new(3.2, 3.2),
        layers: vec!["*.Cu".into(), "*.Mask".into()],
        drill: Some(pcbcraft_library::Drill {
            size: Point::new(1.0, 1.0),
            offset: Point::default(),
        }),
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

/// Give the named part two drilled pads, one per symbol pin, through the session so board sync keeps it.
fn equip_library_thru_hole_footprint(
    app: &mut App,
    reference: &str,
    pad_y_mm: f64,
) -> Result<(), String> {
    let component_id = app
        .project
        .board
        .footprints
        .iter()
        .find_map(|f| {
            app.project
                .component(f.component)
                .filter(|c| c.reference == reference)
                .map(|c| c.id)
        })
        .ok_or_else(|| format!("no component with reference {reference}"))?;
    let pads = vec![
        thru_hole_footprint_pad("1", 1.27, pad_y_mm),
        thru_hole_footprint_pad("2", -1.27, pad_y_mm),
    ];
    {
        let mut s = app.session.lock().map_err(|_| "session lock")?;
        let c = s
            .project
            .components
            .iter_mut()
            .find(|c| c.id == component_id)
            .ok_or_else(|| format!("component {component_id} is missing"))?;
        c.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "e2e".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "TH".into(),
                description: String::new(),
                keywords: String::new(),
                pads: pads.clone(),
                graphics: vec![],
                model: None,
                rules: None,
                box_body: None,
                source: None,
                raw_source: String::new(),
                unsupported: vec![],
                retained: vec![],
            },
        });
        let board_pads: Vec<pcbcraft_doc::Pad> = pads
            .into_iter()
            .map(|pad| pcbcraft_doc::Pad {
                number: pad.number.clone(),
                offset: pad.position,
                diameter: pad.size.x.max(pad.size.y),
                net: c
                    .pins
                    .iter()
                    .find(|pin| pin.number == pad.number)
                    .and_then(|pin| pin.net),
                castellated: None,
                geometry: Some(pad),
            })
            .collect();
        for f in s
            .project
            .board
            .footprints
            .iter_mut()
            .filter(|f| f.component == component_id)
        {
            f.pads = board_pads.clone();
        }
        s.revision += 1;
    }
    app.run("board.sync", json!({}));
    app.refresh();
    Ok(())
}

fn footprint_pad_screen_bounds(app: &App, footprint: &pcbcraft_doc::Footprint) -> Vec<Rect> {
    const PAD_CLEARANCE: f32 = 1.0;
    let camera = board_camera(app);
    let rect = app.canvas_rect;
    footprint
        .pads
        .iter()
        .filter_map(|pad| {
            let mut bounds = Rect::NOTHING;
            for q in pad.outline_points() {
                let screen = camera.screen(footprint.place(q), rect);
                bounds = bounds.union(Rect::from_center_size(screen, egui::Vec2::ZERO));
            }
            (bounds.width() > 0.0 && bounds.height() > 0.0).then_some(bounds.expand(PAD_CLEARANCE))
        })
        .collect()
}

fn reference_clear_of_footprint_pads(
    app: &App,
    output: &egui::FullOutput,
    footprint: &pcbcraft_doc::Footprint,
    reference: &str,
) -> Result<bool, String> {
    let label = board_text_rect(app, output, reference)
        .ok_or_else(|| format!("the reference {reference} is not painted"))?;
    let pads = footprint_pad_screen_bounds(app, footprint);
    Ok(pads.iter().all(|pad| !label.intersects(*pad)))
}

fn value_clear_of_footprint_pads(
    app: &App,
    output: &egui::FullOutput,
    footprint: &pcbcraft_doc::Footprint,
    value: &str,
) -> Result<bool, String> {
    let label = board_text_rect(app, output, value)
        .ok_or_else(|| format!("the value {value} is not painted"))?;
    let pads = footprint_pad_screen_bounds(app, footprint);
    Ok(pads.iter().all(|pad| !label.intersects(*pad)))
}

fn footprint_screen_obstacles_off_canvas(
    app: &App,
    footprint: &pcbcraft_doc::Footprint,
) -> Result<bool, String> {
    let canvas = app.canvas_rect;
    let pads_off = footprint_pad_screen_bounds(app, footprint)
        .iter()
        .all(|pad| !canvas.intersects(*pad));
    let courtyard_off = match footprint_courtyard_screen_rect(footprint, app) {
        Ok(courtyard) => !canvas.intersects(courtyard),
        Err(_) => true,
    };
    Ok(pads_off && courtyard_off)
}

fn board_text_rect(app: &App, output: &egui::FullOutput, label: &str) -> Option<Rect> {
    let canvas = app.canvas_rect;
    output.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(text) = &shape.shape else {
            return None;
        };
        if text.galley.text() != label {
            return None;
        }
        let rect = text_screen_rect(text);
        canvas.intersects(rect).then_some(rect)
    })
}

fn reference_gap_above_courtyard(
    app: &App,
    output: &egui::FullOutput,
    footprint: &pcbcraft_doc::Footprint,
    reference: &str,
) -> Result<f32, String> {
    let courtyard_edge = courtyard_reference_edge_screen_y(footprint, app)?;
    let rect = board_text_rect(app, output, reference)
        .ok_or_else(|| format!("the reference {reference} is not painted"))?;
    Ok(courtyard_edge - rect.max.y)
}

fn board_reference_shapes(app: &App, output: &egui::FullOutput) -> Vec<(String, Rect)> {
    let canvas = app.canvas_rect;
    output
        .shapes
        .iter()
        .filter_map(|shape| {
            let egui::Shape::Text(text) = &shape.shape else {
                return None;
            };
            if !canvas.intersects(text_screen_rect(text)) {
                return None;
            }
            let body = text.galley.text();
            if body.starts_with('R') && body[1..].chars().all(|c| c.is_ascii_digit()) {
                Some((body.to_owned(), text_screen_rect(text)))
            } else {
                None
            }
        })
        .collect()
}

fn references_overlap(shapes: &[(String, Rect)]) -> Option<(String, String)> {
    for i in 0..shapes.len() {
        for j in (i + 1)..shapes.len() {
            if shapes[i].1.intersects(shapes[j].1) {
                return Some((shapes[i].0.clone(), shapes[j].0.clone()));
            }
        }
    }
    None
}

/// Indicator row on the showcase board, where references used to stack at medium zoom.
const SHOWCASE_LABEL_SPOT: (f64, f64) = (42.0, 13.0);

fn painted_component_reference(
    app: &App,
    output: &egui::FullOutput,
) -> (Vec<(String, Rect)>, Vec<String>) {
    let mut painted = Vec::new();
    let mut hidden = Vec::new();
    for footprint in &app.project.board.footprints {
        if !footprint_on_canvas(app, footprint) {
            continue;
        }
        let Some(component) = app.project.component(footprint.component) else {
            continue;
        };
        let reference = &component.reference;
        match board_text_rect(app, output, reference) {
            Some(rect) => painted.push((reference.clone(), rect)),
            None => hidden.push(reference.clone()),
        }
    }
    (painted, hidden)
}

fn on_canvas_text_labels(output: &egui::FullOutput, canvas: Rect) -> Vec<(String, Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|shape| {
            let egui::Shape::Text(text) = &shape.shape else {
                return None;
            };
            let rect = text_screen_rect(text);
            canvas
                .intersects(rect)
                .then(|| (text.galley.text().to_owned(), rect))
        })
        .collect()
}

/// One painted value rectangle per on-canvas footprint; repeated value strings stay distinct.
fn painted_component_values(app: &App, output: &egui::FullOutput) -> Vec<(String, Rect)> {
    let canvas = app.canvas_rect;
    let gap = crate::canvas::edge_gap_px(app.pcb.zoom);
    let candidates = on_canvas_text_labels(output, canvas);
    let mut used = vec![false; candidates.len()];
    let mut painted = Vec::new();
    for footprint in &app.project.board.footprints {
        if !footprint_on_canvas(app, footprint) {
            continue;
        }
        let Some(component) = app.project.component(footprint.component) else {
            continue;
        };
        if component.value.is_empty() {
            continue;
        }
        let Ok((_, val_anchor)) = board_part_label_anchors_e2e(footprint, app, gap) else {
            continue;
        };
        let mut best: Option<usize> = None;
        let mut best_dist = f32::INFINITY;
        for (index, (body, rect)) in candidates.iter().enumerate() {
            if used[index] || body != &component.value {
                continue;
            }
            let dist = rect.center().distance(val_anchor);
            if dist < best_dist {
                best_dist = dist;
                best = Some(index);
            }
        }
        if let Some(index) = best {
            used[index] = true;
            painted.push((component.value.clone(), candidates[index].1));
        }
    }
    painted
}

fn painted_equal_width_values(app: &App, output: &egui::FullOutput) -> Vec<(String, Rect)> {
    let canvas = app.canvas_rect;
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if canvas.intersects(text_screen_rect(text)) => {
                let body = text.galley.text();
                (body.len() == 4 && body.chars().all(|c| c.is_ascii_digit()))
                    .then(|| (body.to_owned(), text_screen_rect(text)))
            }
            _ => None,
        })
        .collect()
}

fn painted_resistor_values(app: &App, output: &egui::FullOutput) -> Vec<(String, Rect)> {
    let canvas = app.canvas_rect;
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if canvas.intersects(text_screen_rect(text)) => {
                let body = text.galley.text();
                (body.ends_with('R')
                    && body.strip_suffix('R').is_some_and(|digits| {
                        !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
                    }))
                .then(|| (body.to_owned(), text_screen_rect(text)))
            }
            _ => None,
        })
        .collect()
}

fn painted_values_overlap(values: &[(String, Rect)]) -> Option<(String, String)> {
    for i in 0..values.len() {
        for j in (i + 1)..values.len() {
            if values[i].1.intersects(values[j].1) {
                return Some((values[i].0.clone(), values[j].0.clone()));
            }
        }
    }
    None
}

fn place_hidden_value_board(app: &mut App) -> Result<Point, String> {
    let at = Point::new(BOARD_SPOT.0, BOARD_SPOT.1);
    app.change_tab(Tab::Pcb);
    app.refresh();
    for index in 1..=9 {
        app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": format!("R{index}"),
                "value": format!("{index:04}"),
                "position": {"x": at.x, "y": at.y},
            }),
        );
    }
    app.run("board.sync", json!({}));
    move_board_footprints(app, at)?;
    Ok(at)
}

fn fill_hidden_reference_board(app: &mut App) -> Result<(Point, Id), String> {
    let at = Point::new(BOARD_SPOT.0, BOARD_SPOT.1);
    app.change_tab(Tab::Pcb);
    app.refresh();
    // Twelve references fit around one spot, so the thirteenth has nowhere to go.
    for index in 1..=13 {
        app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": format!("R{index}"),
                "value": format!("{index}R"),
                "position": {"x": at.x, "y": at.y},
            }),
        );
    }
    app.run("board.sync", json!({}));
    move_board_footprints(app, at)?;
    let hidden = app
        .project
        .board
        .footprints
        .iter()
        .find_map(|f| {
            app.project
                .component(f.component)
                .filter(|c| c.reference == "R13")
                .map(|_| f.id)
        })
        .ok_or("R13 footprint exists on the board")?;
    // One more footprint at the same spot paints after R13, so the selection fallback must run
    // after the footprint loop.
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R14",
            "value": "14R",
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run("board.sync", json!({}));
    move_board_footprints(app, at)?;
    Ok((at, hidden))
}

/// Only drawing on the board counts: the move and rotate buttons of a selection float above it.
fn reference_not_obscured_by_later_shapes(
    ctx: &egui::Context,
    app: &App,
    output: &egui::FullOutput,
    reference: &str,
) -> Result<(), String> {
    let canvas = app.canvas_rect;
    let handles = ctx
        .memory(|m| m.area_rect(egui::Id::new("selection-handles")))
        .ok_or("the selection handles are not shown")?;
    let mut label_rect = None;
    let mut after = false;
    for clipped in &output.shapes {
        if let egui::Shape::Text(text) = &clipped.shape
            && text.galley.text() == reference
        {
            let rect = text_screen_rect(text);
            if !canvas.intersects(rect) {
                continue;
            }
            label_rect = Some(rect);
            after = true;
            continue;
        }
        if after {
            let bounds = clipped.shape.visual_bounding_rect();
            if let Some(label) = label_rect
                && !handles.expand(1.0).contains_rect(bounds)
                && bounds.width() > 0.0
                && bounds.height() > 0.0
                && label.intersects(bounds)
            {
                return Err(format!(
                    "a shape painted after {reference} covers the reference label"
                ));
            }
        }
    }
    label_rect.ok_or_else(|| format!("the reference {reference} is not painted on the canvas"))?;
    Ok(())
}

fn fill_stacked_reference_board(app: &mut App) -> Result<Point, String> {
    let at = Point::new(BOARD_SPOT.0, BOARD_SPOT.1);
    app.change_tab(Tab::Pcb);
    app.refresh();
    for index in 1..=6 {
        app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": format!("R{index}"),
                "value": format!("{index}R"),
                "position": {"x": at.x, "y": at.y},
            }),
        );
    }
    app.run("board.sync", json!({}));
    move_board_footprints(app, at)?;
    if app.project.board.footprints.len() < 6 {
        return Err(format!(
            "expected six stacked footprints, got {}",
            app.project.board.footprints.len()
        ));
    }
    Ok(at)
}

#[test]
fn a_newcomer_zooms_in_and_labels_scale() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    app.refresh();
    app.run(
        "component.add",
        json!({"kind":"resistor","reference":"R_SCALE","value":"1k","position":{"x":BOARD_SPOT.0,"y":BOARD_SPOT.1}}),
    );
    app.run("board.sync", json!({}));
    move_board_footprints(&mut app, Point::new(BOARD_SPOT.0, BOARD_SPOT.1))?;
    app.change_tab(Tab::Pcb);
    let center = Point::new(BOARD_SPOT.0, BOARD_SPOT.1);
    app.pcb.center = center;
    settle_board_shell(&ctx, &mut app);
    let footprint = app
        .project
        .board
        .footprints
        .first()
        .ok_or("a footprint exists after sync")?
        .clone();
    let anchor_near = crate::canvas::edge_gap_px(18.0);
    let anchor_far = crate::canvas::edge_gap_px(7.0);
    let near = board_output(&mut app, &ctx, 18.0, center);
    let (expected_near, _) = board_part_label_anchors_e2e(&footprint, &app, anchor_near)?;
    let painted_near = board_text_rect(&app, &near, "R_SCALE")
        .ok_or("the reference R_SCALE is painted at zoom 18")?;
    assert!(
        (painted_near.max.y - expected_near.y).abs() < 2.0,
        "the reference anchor must follow the courtyard top: painted {:?} expected {:?}",
        painted_near.max.y,
        expected_near.y
    );
    let gap_near = reference_gap_above_courtyard(&app, &near, &footprint, "R_SCALE")?;
    let courtyard_near = footprint_courtyard_screen_rect(&footprint, &app)?;
    let far = board_output(&mut app, &ctx, 7.0, center);
    let (expected_far, _) = board_part_label_anchors_e2e(&footprint, &app, anchor_far)?;
    let painted_far = board_text_rect(&app, &far, "R_SCALE")
        .ok_or("the reference R_SCALE is painted at zoom 7")?;
    assert!(
        (painted_far.max.y - expected_far.y).abs() < 2.0,
        "the reference anchor must follow the courtyard top: painted {:?} expected {:?}",
        painted_far.max.y,
        expected_far.y
    );
    let gap_far = reference_gap_above_courtyard(&app, &far, &footprint, "R_SCALE")?;
    let courtyard_far = footprint_courtyard_screen_rect(&footprint, &app)?;
    assert!(
        anchor_near > anchor_far,
        "the layout gap grows with zoom: {anchor_near} vs {anchor_far}"
    );
    let gap_delta = gap_near - gap_far;
    let anchor_delta = anchor_near - anchor_far;
    assert!(
        (gap_delta - anchor_delta).abs() < 1.5,
        "painted gap must track the zoom-scaled anchor gap, not courtyard height alone: gap_delta {gap_delta} anchor_delta {anchor_delta}"
    );
    assert!(
        gap_far < courtyard_far.height() * 0.35,
        "the measured gap is the edge clearance, not the courtyard height: gap {gap_far} courtyard_h {}",
        courtyard_far.height()
    );
    assert!(
        gap_near < courtyard_near.height() * 0.35,
        "the measured gap is the edge clearance, not the courtyard height: gap {gap_near} courtyard_h {}",
        courtyard_near.height()
    );
    assert!(
        (gap_near - anchor_near).abs() < 2.0,
        "zoom 18 keeps the painted gap near the layout anchor gap: painted {gap_near} anchor {anchor_near}"
    );
    assert!(
        (gap_far - anchor_far).abs() < 2.0,
        "zoom 7 keeps the painted gap near the layout anchor gap: painted {gap_far} anchor {anchor_far}"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_no_label_collisions_on_dense_board() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    let center = fill_stacked_reference_board(&mut app)?;
    settle_board_shell(&ctx, &mut app);
    let output = board_output(&mut app, &ctx, 24.0, center);
    let refs = board_reference_shapes(&app, &output);
    assert!(
        refs.len() >= 6,
        "every stacked reference paints: got {}",
        refs.len()
    );
    let hit = references_overlap(&refs);
    assert!(
        hit.is_none(),
        "stacked references must nudge apart instead of overlapping: {:?}",
        hit
    );
    let values = painted_resistor_values(&app, &output);
    assert!(
        !values.is_empty(),
        "at least one stacked value must paint on the dense board: got {}",
        values.len()
    );
    let value_hit = references_overlap(&values);
    assert!(
        value_hit.is_none(),
        "stacked values must not overlap each other: {:?}",
        value_hit
    );
    for (reference, ref_rect) in &refs {
        for (value, val_rect) in &values {
            assert!(
                !ref_rect.intersects(*val_rect),
                "reference {reference} must not overlap value {value}"
            );
        }
    }
    for (reference, _) in &refs {
        let footprint = app
            .project
            .board
            .footprints
            .iter()
            .find(|fp| {
                app.project
                    .component(fp.component)
                    .is_some_and(|c| c.reference == *reference)
            })
            .ok_or_else(|| format!("footprint for {reference} exists on the board"))?;
        assert!(
            reference_clear_of_footprint_pads(&app, &output, footprint, reference)?,
            "reference {reference} must stay off its own pads"
        );
    }
    for (value, _) in &values {
        let footprint = app
            .project
            .board
            .footprints
            .iter()
            .find(|fp| {
                app.project
                    .component(fp.component)
                    .is_some_and(|c| c.value == *value)
            })
            .ok_or_else(|| format!("footprint with value {value} exists on the board"))?;
        assert!(
            value_clear_of_footprint_pads(&app, &output, footprint, value)?,
            "value {value} must stay off its own pads"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_stable_reference_when_panning() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    app.change_tab(Tab::Pcb);
    app.refresh();
    let main_at = Point::new(22.0, 20.0);
    // Northeast of R_MAIN so the neighbour courtyard covers R_MAIN's natural reference box. Pan
    // west until the blocker's pads leave the canvas while R_MAIN stays in view.
    let block_at = Point::new(24.5, 21.4);
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_MAIN",
            "value": "2R",
            "position": {"x": main_at.x, "y": main_at.y},
        }),
    );
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_BLOCK",
            "value": "1R",
            "position": {"x": block_at.x, "y": block_at.y},
        }),
    );
    app.run("board.sync", json!({}));
    move_one_footprint(&mut app, "R_MAIN", main_at)?;
    move_one_footprint(&mut app, "R_BLOCK", block_at)?;
    settle_board_shell(&ctx, &mut app);
    let main_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R_MAIN")
        })
        .ok_or("R_MAIN footprint exists on the board")?
        .clone();
    let zoom = 20.0_f32;
    let near_center = main_at;
    let near = board_output(&mut app, &ctx, zoom, near_center);
    let near_offset = reference_offset_from_footprint(&app, &near, &main_fp, "R_MAIN")?;
    assert!(
        board_text_rect(&app, &near, "R_BLOCK").is_some(),
        "the blocker must paint before pan so its obstacles affect layout"
    );
    let solo = {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut solo_app = App::create(shared, Preferences::default(), None, None);
        solo_app.change_tab(Tab::Pcb);
        solo_app.refresh();
        solo_app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": "R_MAIN",
                "value": "2R",
                "position": {"x": main_at.x, "y": main_at.y},
            }),
        );
        solo_app.run("board.sync", json!({}));
        move_one_footprint(&mut solo_app, "R_MAIN", main_at)?;
        settle_board_shell(&ctx, &mut solo_app);
        let output = board_output(&mut solo_app, &ctx, zoom, near_center);
        reference_offset_from_footprint(&solo_app, &output, &main_fp, "R_MAIN")?
    };
    assert!(
        (near_offset.x - solo.x).abs() > 0.5 || (near_offset.y - solo.y).abs() > 0.5,
        "the blocker must displace R_MAIN before pan: solo {:?} stacked {:?}",
        solo,
        near_offset
    );
    // Pan west until the courtyard of R_BLOCK, east of R_MAIN, is just off the canvas.
    let block_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R_BLOCK")
        })
        .ok_or("R_BLOCK footprint exists on the board")?
        .clone();
    let block_left = footprint_courtyard_screen_rect(&block_fp, &app)?.left();
    let shift_mm = f64::from((app.canvas_rect.right() - block_left + 4.0) / zoom);
    let panned_center = Point::new(near_center.x - shift_mm, near_center.y);
    let panned = board_output(&mut app, &ctx, zoom, panned_center);
    assert!(
        board_text_rect(&app, &panned, "R_MAIN").is_some(),
        "R_MAIN must stay on the canvas after pan"
    );
    assert!(
        footprint_screen_obstacles_off_canvas(&app, &block_fp)?,
        "the blocker pads and courtyard must leave the canvas after pan so viewport obstacle culling would change layout"
    );
    let panned_offset = reference_offset_from_footprint(&app, &panned, &main_fp, "R_MAIN")?;
    assert!(
        (near_offset.x - panned_offset.x).abs() < 0.5
            && (near_offset.y - panned_offset.y).abs() < 0.5,
        "panning must not change how R_MAIN sits on its footprint: {:?} vs {:?}",
        near_offset,
        panned_offset
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_selected_reference_when_layout_hides_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    let (center, hidden_id) = fill_hidden_reference_board(&mut app)?;
    settle_board_shell(&ctx, &mut app);
    let unselected = board_output(&mut app, &ctx, 20.0, center);
    assert!(
        board_text_rect(&app, &unselected, "R13").is_none(),
        "layout hides R13 when every candidate is blocked by earlier stacked references"
    );
    app.select(Some(hidden_id));
    let selected = board_output(&mut app, &ctx, 20.0, center);
    assert!(
        board_text_rect(&app, &selected, "R13").is_some(),
        "selecting the hidden footprint paints its reference above later footprint art"
    );
    reference_not_obscured_by_later_shapes(&ctx, &app, &selected, "R13")?;
    Ok(())
}

#[test]
fn a_newcomer_sees_value_hidden_when_colliding() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    let center = place_hidden_value_board(&mut app)?;
    settle_board_shell(&ctx, &mut app);
    let output = board_output(&mut app, &ctx, 20.0, center);
    let values = painted_equal_width_values(&app, &output);
    // Seven candidates; up-left always lands on the part's own courtyard, which leaves six.
    const VALUE_SLOTS: usize = 6;
    let painted: Vec<&str> = values.iter().map(|(v, _)| v.as_str()).collect();
    assert!(
        painted.contains(&"0001"),
        "the first stacked value paints: got {painted:?}"
    );
    assert_eq!(
        painted.len(),
        VALUE_SLOTS,
        "stacked equal-width values fill six slots and the rest hide: got {painted:?}"
    );
    let mut slots = Vec::new();
    for (value, rect) in &values {
        for (other, other_rect) in &slots {
            assert!(
                !rect.intersects(*other_rect),
                "value {value} must not share a nudge slot with {other}"
            );
        }
        slots.push((value.clone(), *rect));
    }
    assert!(
        board_text_rect(&app, &output, "0007").is_none(),
        "the seventh stacked value hides once every slot is taken"
    );
    let overlap = painted_values_overlap(&values);
    assert!(
        overlap.is_none(),
        "painted values must not overlap each other: {:?}",
        overlap
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_front_reference_clear_of_back_through_pad() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    let at = Point::new(BOARD_SPOT.0, BOARD_SPOT.1);
    app.change_tab(Tab::Pcb);
    app.refresh();
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_FRONT",
            "value": "1k",
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "J_THRU",
            "value": "HDR",
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run("board.sync", json!({}));
    equip_library_thru_hole_footprint(&mut app, "J_THRU", -1.4)?;
    move_one_footprint(&mut app, "R_FRONT", at)?;
    move_one_footprint(&mut app, "J_THRU", at)?;
    let thru_id = footprint_id_for_reference(&app, "J_THRU")?;
    app.run("footprint.flip", json!({"id": thru_id}));
    app.refresh();
    if app
        .project
        .board
        .footprints
        .iter()
        .any(|f| f.id == thru_id && f.board_side() == pcbcraft_doc::Layer::Front)
    {
        return Err(format!("J_THRU did not flip: {}", app.message));
    }
    settle_board_shell(&ctx, &mut app);
    let thru_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.id == thru_id)
        .ok_or("J_THRU footprint exists on the board")?;
    assert!(
        thru_fp.pads.iter().any(|pad| pad.drill_capsule().is_some()),
        "J_THRU must carry a drilled pad after the session footprint equip"
    );
    let main_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R_FRONT")
        })
        .ok_or("R_FRONT footprint exists on the board")?
        .clone();
    let zoom = 18.0_f32;
    let stacked = board_output(&mut app, &ctx, zoom, at);
    let stacked_offset = reference_offset_from_footprint(&app, &stacked, &main_fp, "R_FRONT")?;
    let solo = {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut solo_app = App::create(shared, Preferences::default(), None, None);
        solo_app.change_tab(Tab::Pcb);
        solo_app.refresh();
        solo_app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": "R_FRONT",
                "value": "1k",
                "position": {"x": at.x, "y": at.y},
            }),
        );
        solo_app.run("board.sync", json!({}));
        move_one_footprint(&mut solo_app, "R_FRONT", at)?;
        settle_board_shell(&ctx, &mut solo_app);
        let output = board_output(&mut solo_app, &ctx, zoom, at);
        reference_offset_from_footprint(&solo_app, &output, &main_fp, "R_FRONT")?
    };
    assert!(
        (stacked_offset.x - solo.x).abs() > 0.5 || (stacked_offset.y - solo.y).abs() > 0.5,
        "a back-side through-hole part must nudge the front reference: solo {:?} stacked {:?}",
        solo,
        stacked_offset
    );
    let thru_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "J_THRU")
        })
        .ok_or("J_THRU footprint exists on the board")?
        .clone();
    assert!(
        reference_clear_of_footprint_pads(&app, &stacked, &thru_fp, "R_FRONT")?,
        "the front reference must leave the drilled pad outline clear after nudging"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_wide_value_nudge_clear_of_neighbour_pad() -> Result<(), String> {
    const LONG_VALUE: &str = "RESISTOR_VALUE_10K_1PCT";
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    let at = Point::new(BOARD_SPOT.0, BOARD_SPOT.1);
    app.change_tab(Tab::Pcb);
    app.refresh();
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_WIDE",
            "value": LONG_VALUE,
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "J_THRU",
            "value": "HDR",
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run("board.sync", json!({}));
    equip_library_thru_hole_footprint(&mut app, "J_THRU", 1.4)?;
    move_one_footprint(&mut app, "R_WIDE", at)?;
    move_one_footprint(&mut app, "J_THRU", at)?;
    let thru_id = footprint_id_for_reference(&app, "J_THRU")?;
    app.run("footprint.flip", json!({"id": thru_id}));
    app.refresh();
    if app
        .project
        .board
        .footprints
        .iter()
        .any(|f| f.id == thru_id && f.board_side() == pcbcraft_doc::Layer::Front)
    {
        return Err(format!("J_THRU did not flip: {}", app.message));
    }
    settle_board_shell(&ctx, &mut app);
    let thru_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.id == thru_id)
        .ok_or("J_THRU footprint exists on the board")?;
    assert!(
        thru_fp.pads.iter().any(|pad| pad.drill_capsule().is_some()),
        "J_THRU must carry a drilled pad after the session footprint equip"
    );
    let wide_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R_WIDE")
        })
        .ok_or("R_WIDE footprint exists on the board")?
        .clone();
    let zoom = 20.0_f32;
    let stacked = board_output(&mut app, &ctx, zoom, at);
    assert!(
        board_text_rect(&app, &stacked, LONG_VALUE).is_some(),
        "the wide value paints on a dense board"
    );
    let nudged = value_offset_from_footprint(&app, &stacked, &wide_fp, LONG_VALUE)?;
    let solo = {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut solo_app = App::create(shared, Preferences::default(), None, None);
        solo_app.change_tab(Tab::Pcb);
        solo_app.refresh();
        solo_app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": "R_WIDE",
                "value": LONG_VALUE,
                "position": {"x": at.x, "y": at.y},
            }),
        );
        solo_app.run("board.sync", json!({}));
        move_one_footprint(&mut solo_app, "R_WIDE", at)?;
        settle_board_shell(&ctx, &mut solo_app);
        let output = board_output(&mut solo_app, &ctx, zoom, at);
        value_offset_from_footprint(&solo_app, &output, &wide_fp, LONG_VALUE)?
    };
    assert!(
        (nudged.x - solo.x).abs() > 0.5 || (nudged.y - solo.y).abs() > 0.5,
        "a back-side drilled pad must nudge the wide value off its natural slot: solo {:?} nudged {:?}",
        solo,
        nudged
    );
    let thru_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "J_THRU")
        })
        .ok_or("J_THRU footprint exists on the board")?
        .clone();
    let thru_pads = footprint_pad_screen_bounds(&app, &thru_fp);
    let nudged_rect = board_text_rect(&app, &stacked, LONG_VALUE)
        .ok_or_else(|| format!("the value {LONG_VALUE} is not painted"))?;
    let solo_rect = {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut solo_app = App::create(shared, Preferences::default(), None, None);
        solo_app.change_tab(Tab::Pcb);
        solo_app.refresh();
        solo_app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": "R_WIDE",
                "value": LONG_VALUE,
                "position": {"x": at.x, "y": at.y},
            }),
        );
        solo_app.run("board.sync", json!({}));
        move_one_footprint(&mut solo_app, "R_WIDE", at)?;
        settle_board_shell(&ctx, &mut solo_app);
        let output = board_output(&mut solo_app, &ctx, zoom, at);
        board_text_rect(&solo_app, &output, LONG_VALUE)
            .ok_or_else(|| format!("the solo value {LONG_VALUE} is not painted"))?
    };
    assert!(
        thru_pads.iter().any(|pad| solo_rect.intersects(*pad)),
        "the fixture must place a through pad through the natural wide value box"
    );
    assert!(
        thru_pads.iter().all(|pad| !nudged_rect.intersects(*pad)),
        "the nudged wide value must clear every through pad"
    );
    assert!(
        value_clear_of_footprint_pads(&app, &stacked, &thru_fp, LONG_VALUE)?,
        "the wide value must leave the drilled pad outline clear after nudging"
    );
    Ok(())
}

fn four_layer_board(app: &mut App) -> Result<(), String> {
    app.run("board.stackup_add_pair", json!({"after": "F.Cu"}));
    app.refresh();
    if app.project.copper_layer_count() != 4 {
        return Err(format!(
            "the board should have four copper layers: {}",
            app.message
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_near_side_reference_keep_anchor_when_mirrored_on_four_layers()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    let at = Point::new(BOARD_SPOT.0, BOARD_SPOT.1);
    app.change_tab(Tab::Pcb);
    app.refresh();
    four_layer_board(&mut app)?;
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_TOP",
            "value": "1k",
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_BOT",
            "value": "2k",
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run("board.sync", json!({}));
    move_one_footprint(&mut app, "R_TOP", at)?;
    move_one_footprint(&mut app, "R_BOT", at)?;
    let bot_id = footprint_id_for_reference(&app, "R_BOT")?;
    app.run("footprint.flip", json!({"id": bot_id}));
    app.refresh();
    authoring::tests::tap(&ctx, &mut app, "Bottom")?;
    settle_board_shell(&ctx, &mut app);
    assert!(app.pcb.mirror, "the bottom view mirrors the board");
    let bot_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R_BOT")
        })
        .ok_or("R_BOT footprint exists on the board")?
        .clone();
    let zoom = 18.0_f32;
    let stacked = board_output(&mut app, &ctx, zoom, at);
    let stacked_bot = reference_offset_from_footprint(&app, &stacked, &bot_fp, "R_BOT")?;
    let solo_bot = {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut solo_app = App::create(shared, Preferences::default(), None, None);
        solo_app.change_tab(Tab::Pcb);
        solo_app.refresh();
        four_layer_board(&mut solo_app)?;
        solo_app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": "R_BOT",
                "value": "2k",
                "position": {"x": at.x, "y": at.y},
            }),
        );
        solo_app.run("board.sync", json!({}));
        move_one_footprint(&mut solo_app, "R_BOT", at)?;
        let solo_id = footprint_id_for_reference(&solo_app, "R_BOT")?;
        solo_app.run("footprint.flip", json!({"id": solo_id}));
        solo_app.refresh();
        authoring::tests::tap(&ctx, &mut solo_app, "Bottom")?;
        settle_board_shell(&ctx, &mut solo_app);
        let output = board_output(&mut solo_app, &ctx, zoom, at);
        reference_offset_from_footprint(&solo_app, &output, &bot_fp, "R_BOT")?
    };
    assert!(
        (stacked_bot.x - solo_bot.x).abs() < 0.5 && (stacked_bot.y - solo_bot.y).abs() < 0.5,
        "on four layers the near-side back reference keeps its solo anchor when mirrored: solo {:?} stacked {:?}",
        solo_bot,
        stacked_bot
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_near_side_reference_keep_anchor_when_mirrored() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    let at = Point::new(BOARD_SPOT.0, BOARD_SPOT.1);
    app.change_tab(Tab::Pcb);
    app.refresh();
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_TOP",
            "value": "1k",
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R_BOT",
            "value": "2k",
            "position": {"x": at.x, "y": at.y},
        }),
    );
    app.run("board.sync", json!({}));
    move_one_footprint(&mut app, "R_TOP", at)?;
    move_one_footprint(&mut app, "R_BOT", at)?;
    let bot_id = footprint_id_for_reference(&app, "R_BOT")?;
    app.run("footprint.flip", json!({"id": bot_id}));
    app.refresh();
    authoring::tests::tap(&ctx, &mut app, "Bottom")?;
    settle_board_shell(&ctx, &mut app);
    assert!(app.pcb.mirror, "the bottom view mirrors the board");
    let bot_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R_BOT")
        })
        .ok_or("R_BOT footprint exists on the board")?
        .clone();
    let zoom = 18.0_f32;
    let stacked = board_output(&mut app, &ctx, zoom, at);
    let stacked_bot = reference_offset_from_footprint(&app, &stacked, &bot_fp, "R_BOT")?;
    let solo_bot = {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut solo_app = App::create(shared, Preferences::default(), None, None);
        solo_app.change_tab(Tab::Pcb);
        solo_app.refresh();
        solo_app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": "R_BOT",
                "value": "2k",
                "position": {"x": at.x, "y": at.y},
            }),
        );
        solo_app.run("board.sync", json!({}));
        move_one_footprint(&mut solo_app, "R_BOT", at)?;
        let solo_id = footprint_id_for_reference(&solo_app, "R_BOT")?;
        solo_app.run("footprint.flip", json!({"id": solo_id}));
        solo_app.refresh();
        authoring::tests::tap(&ctx, &mut solo_app, "Bottom")?;
        settle_board_shell(&ctx, &mut solo_app);
        let output = board_output(&mut solo_app, &ctx, zoom, at);
        reference_offset_from_footprint(&solo_app, &output, &bot_fp, "R_BOT")?
    };
    assert!(
        (stacked_bot.x - solo_bot.x).abs() < 0.5 && (stacked_bot.y - solo_bot.y).abs() < 0.5,
        "the near-side back reference keeps its solo anchor when mirrored: solo {:?} stacked {:?}",
        solo_bot,
        stacked_bot
    );
    let top_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R_TOP")
        })
        .ok_or("R_TOP footprint exists on the board")?
        .clone();
    let solo_top = {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut solo_app = App::create(shared, Preferences::default(), None, None);
        solo_app.change_tab(Tab::Pcb);
        solo_app.refresh();
        solo_app.run(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": "R_TOP",
                "value": "1k",
                "position": {"x": at.x, "y": at.y},
            }),
        );
        solo_app.run("board.sync", json!({}));
        move_one_footprint(&mut solo_app, "R_TOP", at)?;
        authoring::tests::tap(&ctx, &mut solo_app, "Bottom")?;
        settle_board_shell(&ctx, &mut solo_app);
        let output = board_output(&mut solo_app, &ctx, zoom, at);
        reference_offset_from_footprint(&solo_app, &output, &top_fp, "R_TOP")?
    };
    let stacked_top = reference_offset_from_footprint(&app, &stacked, &top_fp, "R_TOP")?;
    assert!(
        (stacked_top.x - solo_top.x).abs() > 0.5 || (stacked_top.y - solo_top.y).abs() > 0.5,
        "the far-side front reference must nudge off the near back label: solo {:?} stacked {:?}",
        solo_top,
        stacked_top
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_showcase_part_labels_without_collision() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    if !app.open_showcase() {
        return Err(format!("the showcase did not open: {}", app.message));
    }
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    settle_board_shell(&ctx, &mut app);
    let center = Point::new(SHOWCASE_LABEL_SPOT.0, SHOWCASE_LABEL_SPOT.1);
    let output = board_output(&mut app, &ctx, 16.0, center);
    let (references, hidden_references) = painted_component_reference(&app, &output);
    let part_count = references.len() + hidden_references.len();
    assert!(
        part_count >= 25,
        "the showcase view must include enough labelled parts on the canvas: got {part_count}"
    );
    assert!(
        references.len() * 10 >= part_count * 8,
        "at least eighty percent of in-view showcase references must paint at the indicator row zoom; hidden: {hidden_references:?}"
    );
    for reference in ["R10", "R11", "R12", "R13", "R14", "R15"] {
        assert!(
            references.iter().any(|(label, _)| label == reference),
            "showcase reference {reference} at the indicator row must paint at this zoom"
        );
    }
    let reference_hit = references_overlap(&references);
    assert!(
        reference_hit.is_none(),
        "showcase reference labels must not overlap: {:?}",
        reference_hit
    );
    let values = painted_component_values(&app, &output);
    let value_hit = painted_values_overlap(&values);
    assert!(
        value_hit.is_none(),
        "showcase value labels must not overlap each other: {:?}",
        value_hit
    );
    for (reference, ref_rect) in &references {
        for (value, val_rect) in &values {
            assert!(
                !ref_rect.intersects(*val_rect),
                "showcase reference {reference} must not overlap value {value}"
            );
        }
    }
    let pads: Vec<Rect> = app
        .project
        .board
        .footprints
        .iter()
        .flat_map(|footprint| footprint_pad_screen_bounds(&app, footprint))
        .collect();
    for (label, rect) in references.iter().chain(&values) {
        assert!(
            pads.iter().all(|pad| !rect.intersects(*pad)),
            "showcase label {label} must not cover a pad"
        );
    }
    Ok(())
}
