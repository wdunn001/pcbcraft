//! Properties and tree labels for silk and mask graphics drawn on the board.

use super::super::*;
use super::support::*;
use crate::selection::Selection;
use pcbcraft_geom::Point;

fn add_graphic(params: serde_json::Value) -> (&'static str, serde_json::Value) {
    ("graphic.add", params)
}

fn place_text(params: serde_json::Value) -> (&'static str, serde_json::Value) {
    ("text.place", params)
}

#[test]
fn a_newcomer_edits_a_board_drawing_with_no_sublayer_from_properties() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[add_graphic(json!({
            "layer":"board","shape":"line","width":0.2,"sublayer":"",
            "points":[{"x":10.0,"y":20.0},{"x":30.0,"y":40.0}]
        }))],
    )?;
    let line = app
        .project
        .graphics
        .first()
        .map(|g| g.id)
        .ok_or("the imported line exists")?;
    app.select(Some(line));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text_in_properties(&ctx, &mut app, "Stroke")?,
        "Properties shows stroke width for a board line with no sublayer"
    );
    tap_properties_segment(&ctx, &mut app, "Print layer", 1, 2)?;
    assert_eq!(
        app.project
            .graphics
            .iter()
            .find(|g| g.id == line)
            .map(|g| g.sublayer.as_str()),
        Some("F.Mask"),
        "Print layer picks top solder mask for an unassigned board line: {}",
        app.message
    );
    tap_properties_segment(&ctx, &mut app, "Side", 1, 2)?;
    assert_eq!(
        app.project
            .graphics
            .iter()
            .find(|g| g.id == line)
            .map(|g| g.sublayer.as_str()),
        Some("B.Mask"),
        "Side moves the mask graphic to the bottom: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_edits_a_silkscreen_shape_from_the_tree_and_properties() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[
            add_graphic(json!({
                "layer":"board","shape":"line","width":0.15,"sublayer":"F.SilkS",
                "points":[{"x":10.0,"y":20.0},{"x":30.0,"y":40.0}]
            })),
            place_text(json!({
                "text":"SILK","position":{"x":14.0,"y":24.0},"size":1.2
            })),
            add_graphic(json!({
                "layer":"board","shape":"text","width":1.2,"sublayer":"F.SilkS",
                "points":[{"x":12.0,"y":22.0}],"text":"LOGO"
            })),
        ],
    )?;
    let line = app
        .project
        .graphics
        .iter()
        .find(|g| g.shape == "line")
        .map(|g| g.id)
        .ok_or("the line graphic exists")?;
    let text = app
        .project
        .graphics
        .iter()
        .find(|g| g.shape == "text")
        .map(|g| g.id)
        .ok_or("the text graphic exists")?;
    let placed = app
        .project
        .board
        .texts
        .iter()
        .find(|t| t.text == "SILK")
        .map(|t| t.id)
        .ok_or("placed silk words exist")?;
    open_tree_row(&ctx, &mut app, "side:top");
    press_on(&ctx, &mut app, "side:top", egui::Key::Enter);
    press_on(&ctx, &mut app, "side:top/silk", egui::Key::Enter);
    let label = app
        .project
        .graphics
        .iter()
        .find(|g| g.id == line)
        .map(|g| g.tree_label())
        .ok_or("tree label")?;
    assert!(
        paints_text(&ctx, &mut app, &label)?,
        "the tree names the line well enough to tell it apart: {label}"
    );
    app.select(Some(placed));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    type_into(&ctx, &mut app, "textinput:Value", "MARK")?;
    assert_eq!(
        app.project
            .board
            .texts
            .iter()
            .find(|t| t.id == placed)
            .map(|t| t.text.as_str()),
        Some("MARK"),
        "Properties edits words placed with the drawing tool: {}",
        app.message
    );
    app.select(Some(text));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_properties_segment(&ctx, &mut app, "Side", 1, 2)?;
    assert_eq!(
        app.project
            .graphics
            .iter()
            .find(|g| g.id == text)
            .map(|g| g.sublayer.as_str()),
        Some("B.SilkS"),
        "Properties moves the text to bottom silk: {}",
        app.message
    );
    let rot_before = app
        .project
        .graphics
        .iter()
        .find(|g| g.id == text)
        .map(|g| g.rotation)
        .ok_or("text rotation")?;
    key(&ctx, &mut app, egui::Key::R);
    let rot_after = app
        .project
        .graphics
        .iter()
        .find(|g| g.id == text)
        .map(|g| g.rotation)
        .ok_or("text rotation after R")?;
    assert!(
        (rot_after - rot_before - 90.0).abs() < 1e-9,
        "R turns a text graphic about its anchor"
    );
    let before = app
        .project
        .graphics
        .iter()
        .find(|g| g.id == line)
        .map(|g| g.points.clone())
        .ok_or("line points")?;
    app.select(Some(line));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::R);
    let after = app
        .project
        .graphics
        .iter()
        .find(|g| g.id == line)
        .map(|g| g.points.clone())
        .ok_or("rotated line")?;
    assert_ne!(before, after, "R turns the selected shape");
    Ok(())
}

#[test]
fn a_newcomer_picks_a_shape_with_a_long_name_and_the_board_view_stays_put() -> Result<(), String> {
    let (mut app, ctx) = bench(
        Tab::Pcb,
        &[add_graphic(json!({
            "layer":"board","shape":"polygon","width":0.15,"sublayer":"F.SilkS",
            "points":[{"x":10.0,"y":10.0},{"x":25.0,"y":10.0},{"x":25.0,"y":20.0},{"x":10.0,"y":20.0}]
        }))],
    )?;
    let shape = app
        .project
        .graphics
        .first()
        .map(|g| g.id)
        .ok_or("the outline exists")?;
    let before = app.canvas_rect.width();
    app.select(Some(shape));
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let after = app.canvas_rect.width();
    assert!(
        (before - after).abs() < 1.0,
        "showing the shape in Properties leaves the board its width: {before} became {after}"
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_words_and_clicks_them_where_they_are_drawn() -> Result<(), String> {
    let anchor = Point::new(20.0, 20.0);
    let cases = [
        (
            "a silkscreen drawing",
            Tab::Pcb,
            add_graphic(json!({
                "layer":"board","shape":"text","width":1.2,"sublayer":"F.SilkS",
                "points":[anchor],"text":"LOGO"
            })),
        ),
        (
            "words placed with the drawing tool",
            Tab::Pcb,
            place_text(json!({"text":"LOGO","position":anchor,"size":1.2})),
        ),
        (
            "a note on the sheet",
            Tab::Schematic,
            add_graphic(json!({
                "layer":"schematic","shape":"text","width":1.2,
                "points":[anchor],"text":"LOGO"
            })),
        ),
    ];
    for (what, tab, command) in cases {
        let (mut app, ctx) = bench(tab, &[command])?;
        for camera in [&mut app.pcb, &mut app.schematic] {
            camera.center = anchor;
            camera.zoom = 20.0;
        }
        let words = app
            .project
            .graphics
            .first()
            .map(|g| g.id)
            .or_else(|| app.project.board.texts.first().map(|t| t.id))
            .ok_or("the words exist")?;
        let level = drawn_word_point(&ctx, &mut app, "LOGO")?;
        app.canvas_click(level, 20.0);
        assert_eq!(
            app.subject,
            Selection::Object(words),
            "{what}: level words are picked where they are drawn: {}",
            app.message
        );
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        key(&ctx, &mut app, egui::Key::R);
        app.select(None);
        let turned = drawn_word_point(&ctx, &mut app, "LOGO")?;
        let expected =
            anchor.offset(Point::new(level.x - anchor.x, level.y - anchor.y).rotate(90.0));
        assert!(
            turned.distance(expected) < 0.1,
            "{what}: R turns the drawn letters the same way as shapes, to {expected:?}, not {turned:?}"
        );
        app.canvas_click(level, 20.0);
        assert_ne!(
            app.subject,
            Selection::Object(words),
            "{what}: the empty space the words left behind picks nothing"
        );
        app.select(None);
        app.canvas_click(turned, 20.0);
        assert_eq!(
            app.subject,
            Selection::Object(words),
            "{what}: turned words are picked where they are drawn: {}",
            app.message
        );
    }
    Ok(())
}

/// The world point under the last letter of `word` as the canvas paints it,
/// halfway down the line, read from the painted shape and its angle.
fn drawn_word_point(ctx: &egui::Context, app: &mut App, word: &str) -> Result<Point, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let canvas = app.canvas_rect;
    let camera = if app.tab == Tab::Schematic {
        app.schematic
    } else {
        app.pcb
    };
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == word && canvas.contains(text.pos) => {
                let size = text.galley.size();
                let inside = egui::emath::Rot2::from_angle(text.angle)
                    * Vec2::new(size.x * 0.8, size.y * 0.5);
                Some(camera.world(text.pos + inside, canvas))
            }
            _ => None,
        })
        .ok_or_else(|| format!("the canvas paints {word}"))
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
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.finish_board_check();
    app.select(None);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((app, ctx))
}
