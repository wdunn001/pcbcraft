//! Board text and reference pictures follow every quarter turn and both faces.
use super::super::*;
use base64::Engine as _;
use egui::Color32;
use pcbcraft_doc::{ArtShape, ArtSide, BoardText};
use serde_json::json;

const WORDS: &str = "SENSOR NODE";
const LOGO: &[u8] = include_bytes!("../../../../io/tests/fixtures/logo-64x64-two-color.png");

#[derive(Clone, Copy, Debug)]
enum Kind {
    Label,
    ArtWords,
    DrawnWords,
    PackageText,
}

fn anchor() -> Point {
    Point::new(20.0, 15.0)
}

fn board_with(kind: Kind, back: bool) -> Result<Project, String> {
    let mut project = Project::default();
    match kind {
        Kind::Label => project.board.texts.push(BoardText {
            id: 90,
            text: WORDS.into(),
            position: anchor(),
            size: 2.0,
            layer: if back { Layer::Back } else { Layer::Front },
            rotation: 30.0,
            component: None,
        }),
        Kind::ArtWords => project.board.user_layers.push(
            serde_json::from_value(json!({
                "id": 91, "name": "Words", "kind": "silk", "visible": true,
                "side": if back { ArtSide::Bottom } else { ArtSide::Top },
                "shapes": [ArtShape::Text {
                    at: anchor(), text: WORDS.into(), size: 2.0, rotate: 30.0,
                }],
            }))
            .map_err(|e| e.to_string())?,
        ),
        Kind::DrawnWords => project.graphics.push(
            serde_json::from_value(json!({
                "id": 92, "layer": "board", "shape": "text", "points": [anchor()],
                "width": 2.0, "text": WORDS,
                "sublayer": if back { "B.SilkS" } else { "F.SilkS" },
            }))
            .map_err(|e| e.to_string())?,
        ),
        Kind::PackageText => {
            let mut part =
                pcbcraft_doc::component_template("resistor", 1, "R1".into(), Point::default())
                    .ok_or("missing template")?;
            part.library_footprint = Some(
                serde_json::from_value(json!({
                    "library": "test",
                    "definition": {
                        "name": "words", "description": "", "keywords": "", "pads": [], "raw_source": "", "unsupported": [],
                        "graphics": [pcbcraft_library::Graphic::Text {
                            position: Point::default(), angle: 30.0, text: WORDS.into(),
                            size: Point::new(2.0, 2.0), layer: "F.SilkS".into(),
                        }],
                    },
                }))
                .map_err(|e| e.to_string())?,
            );
            project.components.push(part);
            project.board.footprints.push(
                serde_json::from_value(json!({
                    "id": 93, "component": 1, "position": anchor(), "rotation": 0.0,
                    "pads": [], "side": if back { Some(Layer::Back) } else { None },
                }))
                .map_err(|e| e.to_string())?,
            );
        }
    }
    Ok(project)
}

fn camera(mirror: bool, turns: u8) -> Camera {
    Camera {
        center: Point::new(20.0, 15.0),
        zoom: 10.0,
        mirror,
        turns,
        up: true,
    }
}

fn painted(project: Project, camera: Camera) -> Vec<egui::Shape> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.project = project;
    app.tab = Tab::Pcb;
    app.pcb = camera;
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(1000.0))),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |root_ui| {
        egui::CentralPanel::default().show(root_ui, |ui| {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.0));
            app.paint_board(ui.painter(), rect, camera, &app.project);
        });
    });
    output.textures_delta.clear();
    output.shapes.into_iter().map(|s| s.shape).collect()
}

/// Where the painted words start, which way they run and which way is down.
fn frame_of(shapes: &[egui::Shape]) -> Option<(Pos2, Vec2, Vec2)> {
    shapes.iter().find_map(|shape| match shape {
        egui::Shape::Text(t) if t.galley.text() == WORDS => {
            let (s, c) = t.angle.sin_cos();
            Some((t.pos, Vec2::new(c, s), Vec2::new(-s, c)))
        }
        // Mirrored words arrive as triangles: four corners a glyph.
        egui::Shape::Mesh(m)
            if m.texture_id == egui::TextureId::default()
                && m.vertices.len() >= 4
                && m.vertices.iter().all(|v| v.uv != egui::epaint::WHITE_UV) =>
        {
            let [a, b, c] = [m.vertices[0].pos, m.vertices[1].pos, m.vertices[2].pos];
            Some((a, (b - a).normalized(), (c - a).normalized()))
        }
        _ => None,
    })
}

fn close(a: Vec2, b: Vec2) -> bool {
    (a - b).length() < 0.02
}

fn follows_the_view(kind: Kind) -> Result<(), String> {
    for back in [false, true] {
        for mirror in [false, true] {
            for turns in 0..4 {
                let cam = camera(mirror, turns);
                let case = format!("{kind:?} back {back} mirror {mirror} turns {turns}");
                let shapes = painted(board_with(kind, back)?, cam);
                let (start, along, down) =
                    frame_of(&shapes).ok_or_else(|| format!("{case}: words not painted"))?;
                let turn = |x: f64, y: f64| {
                    let (x, y) = cam.turn(x, y);
                    Vec2::new(x as f32, y as f32)
                };
                let base: f64 = match kind {
                    Kind::DrawnWords => 0.0,
                    // Turning a package over mirrors its angle too.
                    Kind::PackageText if back => -30.0,
                    _ => 30.0,
                };
                let (sine, cosine) = base.to_radians().sin_cos();
                let (run, up) = (turn(cosine, sine), turn(-sine, cosine));
                let expected = if back { -run } else { run };
                assert!(
                    close(along, expected),
                    "{case}: runs {along:?}, not {expected:?}"
                );
                assert!(close(down, -up), "{case}: down is {down:?}, not {:?}", -up);
                let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.0));
                let from = start - cam.screen(anchor(), rect);
                let (across, above) = (from.dot(run), from.dot(up));
                match kind {
                    Kind::Label => assert!(
                        across > -3.0 && above > -3.0,
                        "{case}: starts at {across}, {above} from the lower left anchor"
                    ),
                    Kind::ArtWords | Kind::DrawnWords => assert!(
                        across > -3.0 && above < 3.0,
                        "{case}: starts at {across}, {above} from the upper left anchor"
                    ),
                    Kind::PackageText => assert!(
                        (across > 0.0) == back,
                        "{case}: starts at {across} from the middle"
                    ),
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_silkscreen_label_follows_every_turn_and_face() -> Result<(), String> {
    follows_the_view(Kind::Label)
}

#[test]
fn art_layer_words_follow_every_turn_and_face() -> Result<(), String> {
    follows_the_view(Kind::ArtWords)
}

#[test]
fn drawn_words_follow_every_turn_and_face() -> Result<(), String> {
    follows_the_view(Kind::DrawnWords)
}

#[test]
fn package_text_follows_every_turn_and_face() -> Result<(), String> {
    follows_the_view(Kind::PackageText)
}

#[test]
fn a_reference_picture_turns_and_flips_with_the_board() -> Result<(), String> {
    let mut session = pcbcraft_engine::Session::default();
    let data = base64::engine::general_purpose::STANDARD.encode(LOGO);
    for (command, params) in [
        ("file.attach_binary", json!({"name":"logo.png","data":data})),
        (
            "reference_image.add",
            json!({"file":"logo.png","view":"pcb","x":10,"y":10,"scale":0.2,"opacity":0.5}),
        ),
    ] {
        session
            .execute(command, params, None)
            .map_err(|e| e.to_string())?;
    }
    for mirror in [false, true] {
        for turns in 0..4 {
            let cam = camera(mirror, turns);
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.0));
            let shapes = painted(session.project.clone(), cam);
            let mesh = shapes
                .iter()
                .find_map(|s| match s {
                    egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => Some(m),
                    _ => None,
                })
                .ok_or("picture not painted")?;
            // The upper left pixel belongs at the board's (x, y + height).
            let first = mesh
                .vertices
                .iter()
                .find(|v| v.uv == Pos2::ZERO)
                .ok_or("no upper left corner")?;
            let want = cam.screen(Point::new(10.0, 10.0 + 64.0 * 0.2), rect);
            assert!(
                first.pos.distance(want) < 0.5,
                "mirror {mirror} turns {turns}: {:?}, not {want:?}",
                first.pos
            );
            assert_ne!(first.color, Color32::TRANSPARENT);
        }
    }
    Ok(())
}

#[test]
fn the_selection_box_of_a_turned_label_covers_the_words() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.project = board_with(Kind::Label, false)?;
    app.tab = Tab::Pcb;
    let (low, high) = app.bounds_of(90).ok_or("no box")?;
    let end = anchor().offset(Point::new(13.0, 0.0).rotate(30.0));
    assert!(
        low.x <= anchor().x && high.x >= end.x && high.y >= end.y,
        "{low:?} {high:?} misses {end:?}"
    );
    Ok(())
}
