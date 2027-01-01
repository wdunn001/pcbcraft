use super::*;
use egui::{Pos2, Rect, vec2};

fn bar(width: f32, height: f32, degrees: f32) -> Vec<Pos2> {
    let turn = egui::emath::Rot2::from_angle(degrees.to_radians());
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        .map(|(x, y)| Pos2::new(100.0, 100.0) + turn * vec2(x * width, y * height))
        .to_vec()
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_owned()).collect()
}

#[test]
fn a_long_pad_is_read_along_its_long_side_at_any_turn() -> Result<(), String> {
    for degrees in [0.0, 30.0, 90.0, 180.0, 270.0] {
        let room = PadBox::of(&bar(40.0, 10.0, degrees)).ok_or("no box")?;
        assert!(
            (room.long - 40.0).abs() < 0.1,
            "long side at {degrees}: {room:?}"
        );
        assert!(
            (room.short - 10.0).abs() < 0.1,
            "short side at {degrees}: {room:?}"
        );
        assert!(
            room.along.x >= -0.01,
            "text is never upside down at {degrees}"
        );
    }
    Ok(())
}

#[test]
fn a_pad_shows_as_much_as_fits_and_nothing_when_too_small() -> Result<(), String> {
    let parts = words(&["12", "UART_TX", "3V3"]);
    let fit =
        |w: f32, h: f32| PadBox::of(&bar(w, h, 0.0)).and_then(|r| Fit::choose(&parts, r, 48.0));
    assert_eq!(
        fit(120.0, 90.0).ok_or("big")?.lines,
        parts,
        "three lines in a big pad"
    );
    let long = fit(200.0, 14.0).ok_or("long")?;
    assert_eq!(
        long.lines,
        words(&["12 UART_TX 3V3"]),
        "one line along a long pad"
    );
    assert_eq!(
        fit(24.0, 10.0).ok_or("small")?.lines,
        words(&["12"]),
        "number alone"
    );
    assert_eq!(fit(6.0, 6.0), None, "a speck carries no label");
    Ok(())
}

#[test]
fn stacked_lines_read_number_first_on_level_and_upright_pads() -> Result<(), String> {
    for degrees in [0.0, 90.0] {
        let room = PadBox::of(&bar(120.0, 90.0, degrees)).ok_or("no box")?;
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let label = PadLabel {
                    room,
                    parts: words(&["12", "SCL"]),
                    color: egui::Color32::WHITE,
                    near: true,
                };
                paint_pad_labels(ui.painter(), vec![label], 40.0);
            });
        });
        output.textures_delta.clear();
        let at = |word: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == word => {
                        Some(s.shape.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .ok_or_else(|| format!("{word} is not drawn at {degrees}"))
        };
        let (number, name) = (at("12")?, at("SCL")?);
        if degrees == 0.0 {
            assert!(number.y < name.y, "the number sits above the name");
        } else {
            assert!(
                number.x < name.x,
                "the number sits left of the name, read sideways"
            );
        }
    }
    Ok(())
}

/// Every pad label of the showcase MCU, at every zoom, quarter turn and side.
#[test]
fn mcu_pad_labels_stay_inside_their_pads_and_never_cover_each_other() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    assert!(app.open_showcase(), "the showcase opens");
    let mut project = app.project.clone();
    let mcu = project
        .components
        .iter()
        .find(|c| c.reference == "U3")
        .map(|c| c.id)
        .ok_or("no MCU")?;
    project.board.footprints.retain(|f| f.component == mcu);
    let footprint = project
        .board
        .footprints
        .first()
        .ok_or("no footprint")?
        .clone();
    let strings: Vec<String> = app
        .project
        .components
        .iter()
        .filter(|c| c.id == mcu)
        .flat_map(|c| pin_rows(&project, c))
        .flat_map(|p| {
            let net = p.net.unwrap_or_default();
            [p.number, p.name, net]
        })
        .filter(|s| !s.is_empty())
        .collect();
    let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(900.0, 900.0));
    let mut most = 0;
    for zoom in [3.0, 8.0, 20.0, 46.0, 100.0, 300.0] {
        for turns in 0..4 {
            for mirror in [false, true] {
                let camera = Camera {
                    mirror,
                    turns,
                    up: false,
                    center: footprint.position,
                    zoom,
                };
                let ctx = egui::Context::default();
                let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        app.paint_board(ui.painter(), screen, camera, &project);
                    });
                });
                output.textures_delta.clear();
                let pads: Vec<Rect> = footprint
                    .pads
                    .iter()
                    .map(|pad| {
                        let mut r = Rect::NOTHING;
                        for p in pad.outline_points() {
                            r.extend_with(camera.screen(footprint.place(p), screen));
                        }
                        r
                    })
                    .collect();
                let labels: Vec<Rect> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t)
                            if t.fallback_color == app.art().on_copper
                                && strings
                                    .iter()
                                    .any(|w| t.galley.text().split(' ').any(|part| part == w)) =>
                        {
                            Some(s.shape.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .collect();
                let at = format!("zoom {zoom}, {turns} turns, mirrored {mirror}");
                for label in &labels {
                    assert!(
                        pads.iter().any(|pad| pad.expand(2.0).contains_rect(*label)),
                        "a label leaves its pad at {at}: {label:?}"
                    );
                }
                for (i, a) in labels.iter().enumerate() {
                    for b in labels.iter().skip(i + 1) {
                        assert!(
                            !a.shrink(1.5).intersects(b.shrink(1.5)),
                            "two labels cover each other at {at}: {a:?} {b:?}"
                        );
                    }
                }
                most = most.max(labels.len());
            }
        }
    }
    assert!(
        most > 33,
        "zoomed in, pads carry names and nets too: {most}"
    );
    Ok(())
}
