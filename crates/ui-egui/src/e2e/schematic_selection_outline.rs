//! Stories for the selection outline of a schematic part: it wraps the whole
//! drawn part, carries a square handle on each corner, and dragging a corner
//! resizes the part. The move and rotate buttons still act on it.
//!
//! Fixture: the showcase board, one part of each kind it has.

use super::super::*;
use super::support::*;

fn showcase() -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.home_open = true;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Showcase board")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Schematic")?;
    // Every page's parts sit on Main, so open them all up to click any of them.
    app.main_open.all = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // Each story sets its own zoom. A panel that opens or closes must not fit the sheet again:
    // at that zoom a click on a small part lands on the net label at its pin.
    pin_schematic_view(&mut app, &ctx);
    Ok((ctx, app))
}

/// One part per showcase kind: the one standing farthest from every other part,
/// so a click on it cannot land on a neighbour. Connectors come first.
fn one_of_each_kind(app: &App) -> Vec<(String, Id, Point)> {
    let mut kinds: Vec<String> = app
        .project
        .components
        .iter()
        .map(|c| c.kind.clone())
        .collect();
    kinds.sort();
    kinds.dedup();
    kinds.sort_by_key(|k| k != "connector");
    kinds
        .into_iter()
        .filter_map(|kind| {
            // Main places each page's parts at their own spot on the one sheet, so the
            // spot to click is where the sheet view puts the part, not the part's own position.
            let spot = |id: Id| app.sheet_view().component(id).map(|c| c.position);
            app.project
                .components
                .iter()
                .filter(|c| c.kind == kind)
                .filter_map(|c| {
                    let at = spot(c.id)?;
                    let near = app
                        .project
                        .components
                        .iter()
                        .filter(|o| o.id != c.id)
                        .filter_map(|o| spot(o.id))
                        .map(|o| o.distance(at))
                        .fold(f64::INFINITY, f64::min);
                    Some((near, c.id, at))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id, at)| (kind, id, at))
        })
        .collect()
}

/// Every shape the schematic paints, with its box on screen. Text counts its full line box.
fn schematic_shapes(app: &App) -> Vec<(String, egui::Rect)> {
    fn flatten(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(inner) => inner.iter().for_each(|s| flatten(s, out)),
            egui::Shape::Text(text) if text.galley.text().is_empty() => {}
            egui::Shape::Text(text) => {
                let at = text.galley.rect.translate(text.pos.to_vec2());
                out.push((format!("{} {at:?}", text.galley.text()), at));
            }
            _ => {
                let at = shape.visual_bounding_rect();
                if at.is_positive() {
                    out.push((format!("{shape:?}"), at));
                }
            }
        }
    }
    let ctx = egui::Context::default();
    crate::fonts::install(&ctx);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.paint_schematic(ui.painter(), app.canvas_rect, app.schematic, &app.project);
    });
    output.textures_delta.clear();
    let mut out = Vec::new();
    for clipped in &output.shapes {
        flatten(&clipped.shape, &mut out);
    }
    out
}

/// The outline of part `id` when selected, and the box of what it paints when not.
///
/// The painted box owes nothing to the code that computes the outline: the part stands
/// alone on a sheet, and its paint is every shape that goes away with it. The sheet is
/// sized and centred on what it holds, so one long wire stays on it to keep its frame and
/// grid in place when the part goes.
fn outline_and_paint(app: &mut App, id: Id) -> Result<(egui::Rect, egui::Rect), String> {
    let whole = app.project.clone();
    let mut part = whole
        .component(id)
        .ok_or("the part is in the showcase")?
        .schematic_views()
        .into_iter()
        .next()
        .ok_or("the part is drawn on a sheet")?;
    part.sheet = 0;
    app.project = pcbcraft_doc::Project {
        nets: whole.nets.clone(),
        components: vec![part.clone()],
        drawn_wires: vec![pcbcraft_doc::DrawnWire {
            id: id + 1,
            net: None,
            points: vec![
                part.position.offset(Point::new(-200.0, -200.0)),
                part.position.offset(Point::new(200.0, 200.0)),
            ],
        }],
        ..Default::default()
    };
    app.schematic.zoom = 8.0;
    app.schematic.center = part.position;
    app.select(Some(id));
    canvas::LAST_OUTLINE.with(|cell| cell.set(None));
    schematic_shapes(app);
    let outline = canvas::LAST_OUTLINE.with(|cell| cell.get());
    app.select(None);
    let with = schematic_shapes(app);
    app.project.components.clear();
    let without = schematic_shapes(app);
    app.project = whole;
    let painted = with
        .into_iter()
        .filter(|(key, _)| !without.iter().any(|(other, _)| other == key))
        .fold(egui::Rect::NOTHING, |all, (_, at)| all.union(at));
    if !painted.is_positive() {
        return Err(format!("{} paints nothing", part.reference));
    }
    let (outline, _) = outline.ok_or("the selected part paints an outline")?;
    Ok((outline, painted))
}

#[test]
fn a_newcomer_selects_schematic_parts_and_outlines_cover_them() -> Result<(), String> {
    let (ctx, mut app) = showcase()?;
    let parts = one_of_each_kind(&app);
    assert!(
        parts.len() >= 12,
        "the showcase exposes one part per kind, got {}",
        parts.len()
    );
    for (kind, id, at) in parts {
        app.schematic.zoom = 8.0;
        app.schematic.center = at;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let screen = app.schematic.screen(at, app.canvas_rect);
        tap_at(&ctx, &mut app, screen)?;
        assert_eq!(
            app.schematic.zoom, 8.0,
            "the view keeps its zoom while the {kind} is clicked"
        );
        assert_eq!(app.selected, Some(id), "a click on the {kind} selects it");
        canvas::LAST_OUTLINE.with(|cell| cell.set(None));
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let (outline, _) = canvas::LAST_OUTLINE
            .with(|cell| cell.get())
            .ok_or_else(|| format!("the selected {kind} paints an outline"))?;
        // A resize handle: a 9 pixel square is painted on every outline corner.
        let corners = [
            outline.left_top(),
            outline.right_top(),
            outline.right_bottom(),
            outline.left_bottom(),
        ];
        for corner in corners {
            let handle = output.shapes.iter().any(|clipped| match &clipped.shape {
                egui::Shape::Rect(square) => {
                    (square.rect.width() - 9.0).abs() < 0.5
                        && (square.rect.height() - 9.0).abs() < 0.5
                        && square.rect.center().distance(corner) < 1.0
                }
                _ => false,
            });
            assert!(
                handle,
                "the {kind} outline has no handle on corner {corner:?}"
            );
        }
        let (outline, painted) = outline_and_paint(&mut app, id)?;
        assert!(
            outline.contains_rect(painted),
            "the {kind} outline {outline:?} misses part of what is painted {painted:?}"
        );
        // It stays close: the fixed margin, and up to two points for rounding of strokes.
        let slack = outline.expand(-canvas::OUTLINE_MARGIN - 2.0);
        assert!(
            painted.contains_rect(slack),
            "the {kind} outline {outline:?} reaches far beyond what is painted {painted:?}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_moves_and_rotates_schematic_parts() -> Result<(), String> {
    let (ctx, mut app) = showcase()?;
    // A part of Main's own page: Main refuses to turn a part of another page.
    let (id, at) = resizable_part(&app)?;
    let before = app
        .project
        .component(id)
        .map(|c| c.rotation)
        .ok_or("the part still exists")?;
    app.schematic.zoom = 8.0;
    app.schematic.center = at;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let screen = app.schematic.screen(at, app.canvas_rect);
    tap_at(&ctx, &mut app, screen)?;
    assert_eq!(app.selected, Some(id), "a click on the part selects it");
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap_icon(&ctx, &mut app, "handle-move")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        matches!(app.tool, Tool::Move),
        "the move handle arms the Move tool"
    );
    authoring::tests::tap_icon(&ctx, &mut app, "handle-rotate")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let after = app
        .project
        .component(id)
        .map(|c| c.rotation)
        .ok_or("the part still exists")?;
    assert!(
        (after - before).abs() > 1e-6,
        "the rotate handle turned the part: {before} -> {after}"
    );
    Ok(())
}

/// The part to resize: one on Main's own page (a part of another page is
/// read-only there) that draws a body rectangle, and stands farthest from the
/// others so a click on it cannot land on a neighbour.
fn resizable_part(app: &App) -> Result<(Id, Point), String> {
    let spot = |id: Id| app.sheet_view().component(id).map(|c| c.position);
    app.project
        .components
        .iter()
        .filter(|c| c.sheet == 0 && app.symbol_body_half(c.id).is_some())
        .filter_map(|c| {
            let at = spot(c.id)?;
            let near = app
                .project
                .components
                .iter()
                .filter(|o| o.id != c.id)
                .filter_map(|o| spot(o.id))
                .map(|o| o.distance(at))
                .fold(f64::INFINITY, f64::min);
            Some((near, c.id, at))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id, at)| (id, at))
        .ok_or_else(|| "the showcase has a part with a resizable body".to_string())
}

fn session_revision(app: &App) -> Result<u64, String> {
    app.session
        .lock()
        .map(|s| s.revision)
        .map_err(|_| "session unavailable".to_string())
}

#[test]
fn a_newcomer_drags_a_corner_to_resize_a_part() -> Result<(), String> {
    let (ctx, mut app) = showcase()?;
    let (id, at) = resizable_part(&app)?;
    app.schematic.zoom = 8.0;
    app.schematic.center = at;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let screen = app.schematic.screen(at, app.canvas_rect);
    tap_at(&ctx, &mut app, screen)?;
    assert_eq!(app.selected, Some(id), "a click on the part selects it");
    canvas::LAST_OUTLINE.with(|cell| cell.set(None));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (outline, _) = canvas::LAST_OUTLINE
        .with(|cell| cell.get())
        .ok_or("the selected part paints an outline")?;
    let before = app.symbol_body_half(id).ok_or("the part draws a body")?;
    let revision = session_revision(&app)?;

    // Take the bottom right square and pull it outward.
    let from = outline.right_bottom();
    let to = from + egui::vec2(24.0, 24.0);
    super::modifiers::drag(&ctx, &mut app, from, to, egui::Modifiers::NONE);

    let grown = app
        .symbol_body_half(id)
        .ok_or("the part still draws a body")?;
    assert!(
        grown.x > before.x + 0.5 && grown.y > before.y + 0.5,
        "the body grew, got {grown:?} from {before:?}"
    );
    assert_eq!(
        session_revision(&app)?,
        revision + 1,
        "the whole drag is one undo step"
    );

    app.tool_call("undo", json!({}));
    let back = app
        .symbol_body_half(id)
        .ok_or("the part still draws a body")?;
    assert!(
        (back.x - before.x).abs() < 1e-6 && (back.y - before.y).abs() < 1e-6,
        "undo restored the size, got {back:?} from {before:?}"
    );
    Ok(())
}
