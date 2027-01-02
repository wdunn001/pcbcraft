use super::*;
use egui::{Color32, Pos2, Rect, vec2};
use pcbcraft_geom::Point;

/// Screen-space slack when a label corner may sit on the drill edge.
const LABEL_DRILL_TOLERANCE_PX: f32 = 2.0;

/// How drilled holes are hit-tested for silk label corners.
#[derive(Clone, Debug)]
enum DrillHit {
    Round { center: Pos2, radius_px: f32 },
    Outline(Vec<Pos2>),
}

fn pos_to_point(p: Pos2) -> Point {
    Point::new(p.x as f64, p.y as f64)
}

fn label_corners(rect: Rect) -> [Pos2; 4] {
    [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
}

fn label_fits_drill(label: Rect, drill: &DrillHit) -> bool {
    label_corners(label)
        .iter()
        .all(|corner| corner_inside_drill(*corner, drill))
}

fn corner_inside_drill(corner: Pos2, drill: &DrillHit) -> bool {
    match drill {
        DrillHit::Round { center, radius_px } => {
            (corner - *center).length() <= radius_px + LABEL_DRILL_TOLERANCE_PX
        }
        DrillHit::Outline(points) if points.len() >= 3 => {
            let ring: Vec<Point> = points.iter().map(|p| pos_to_point(*p)).collect();
            let at = pos_to_point(corner);
            pcbcraft_geom::point_in_polygon(at, &ring)
                || pcbcraft_geom::polygon_boundary_distance(at, &ring)
                    <= f64::from(LABEL_DRILL_TOLERANCE_PX)
        }
        DrillHit::Outline(_) => false,
    }
}

fn silk_label_rects(
    shapes: &[egui::epaint::ClippedShape],
    silk: Color32,
    words: &[String],
) -> Vec<Rect> {
    shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t)
                if t.fallback_color == silk
                    && words
                        .iter()
                        .any(|w| t.galley.text().split(' ').any(|part| part == w)) =>
            {
                Some(s.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .collect()
}

fn assert_drilled_pad_silk_labels_fit(
    labels: &[Rect],
    pads: &[Rect],
    drills: &[DrillHit],
    at: &str,
) -> Result<(), String> {
    for label in labels {
        if !pads.iter().any(|pad| pad.expand(2.0).contains_rect(*label)) {
            return Err(format!("a label leaves its pad at {at}: {label:?}"));
        }
        if !drills.iter().any(|drill| label_fits_drill(*label, drill)) {
            return Err(format!(
                "a label leaves its drill outline at {at}: {label:?}"
            ));
        }
    }
    for (i, a) in labels.iter().enumerate() {
        for b in labels.iter().skip(i + 1) {
            if a.shrink(1.5).intersects(b.shrink(1.5)) {
                return Err(format!("two labels cover each other at {at}: {a:?} {b:?}"));
            }
        }
    }
    Ok(())
}

fn assert_drilled_pad_silk_labels_nonempty(
    labels: &[Rect],
    pads: &[Rect],
    drills: &[DrillHit],
    at: &str,
) -> Result<(), String> {
    if labels.is_empty() {
        return Err(format!("no drilled pad silk label collected at {at}"));
    }
    assert_drilled_pad_silk_labels_fit(labels, pads, drills, at)
}

fn footprint_pad_screen_rects(
    footprint: &pcbcraft_doc::Footprint,
    camera: Camera,
    screen: Rect,
    holes: bool,
) -> Vec<Rect> {
    footprint
        .pads
        .iter()
        .map(|pad| {
            let mut r = Rect::NOTHING;
            let pts = if holes {
                pad.drill_outline_points()
            } else {
                pad.outline_points()
            };
            for p in pts {
                r.extend_with(camera.screen(footprint.place(p), screen));
            }
            r
        })
        .filter(|r| r.is_positive())
        .collect()
}

fn footprint_pad_screen_drills(
    footprint: &pcbcraft_doc::Footprint,
    camera: Camera,
    screen: Rect,
) -> Vec<DrillHit> {
    footprint
        .pads
        .iter()
        .filter_map(|pad| {
            let capsule = pad.drill_capsule()?;
            let world_start = footprint.place(capsule.start);
            let world_end = footprint.place(capsule.end);
            if world_start.distance(world_end) < 0.01 {
                let center = camera.screen(world_start, screen);
                let rim = footprint.place(capsule.start.offset(Point::new(capsule.radius, 0.0)));
                let radius_px = (camera.screen(rim, screen) - center).length();
                if radius_px > 0.0 {
                    Some(DrillHit::Round { center, radius_px })
                } else {
                    None
                }
            } else {
                let outline: Vec<Pos2> = pad
                    .drill_outline_points()
                    .into_iter()
                    .map(|p| camera.screen(footprint.place(p), screen))
                    .collect();
                (outline.len() >= 3).then_some(DrillHit::Outline(outline))
            }
        })
        .collect()
}

fn rect_drill_outline(rect: Rect) -> DrillHit {
    DrillHit::Outline(label_corners(rect).to_vec())
}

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
        let room = PadBox::of(&bar(40.0, 10.0, degrees), false).ok_or("no box")?;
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
    let fit = |w: f32, h: f32| {
        PadBox::of(&bar(w, h, 0.0), false).and_then(|r| Fit::choose(&parts, r, 48.0))
    };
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
        let room = PadBox::of(&bar(120.0, 90.0, degrees), false).ok_or("no box")?;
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

#[test]
fn drilled_pad_footprint_paints_and_collects_silk_labels() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    assert!(app.open_showcase(), "the showcase opens");
    let mut project = app.project.clone();
    let header = project
        .components
        .iter()
        .find(|c| c.reference == "J3")
        .map(|c| c.id)
        .ok_or("no debug header")?;
    project.board.footprints.retain(|f| f.component == header);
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
        .filter(|c| c.id == header)
        .flat_map(|c| pin_rows(&project, c))
        .flat_map(|p| {
            let net = p.net.unwrap_or_default();
            [p.number, p.name, net]
        })
        .filter(|s| !s.is_empty())
        .collect();
    let silk = app.art().silk;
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
                let pads = footprint_pad_screen_rects(&footprint, camera, screen, false);
                let drills = footprint_pad_screen_drills(&footprint, camera, screen);
                let labels = silk_label_rects(&output.shapes, silk, &strings);
                let at = format!("zoom {zoom}, {turns} turns, mirrored {mirror}");
                assert_drilled_pad_silk_labels_fit(&labels, &pads, &drills, &at)?;
                most = most.max(labels.len());
            }
        }
    }
    assert!(
        most >= 7,
        "zoomed in, every header pin carries a silk label: {most}"
    );
    Ok(())
}

#[test]
fn drilled_pad_silk_label_fails_when_outside_pad_or_drill_outline() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(30.0, 20.0));
    let drill = rect_drill_outline(Rect::from_min_max(
        Pos2::new(14.0, 12.0),
        Pos2::new(26.0, 18.0),
    ));
    let inside = Rect::from_min_max(Pos2::new(16.0, 13.0), Pos2::new(20.0, 17.0));
    let outside_pad = Rect::from_min_max(Pos2::new(31.0, 13.0), Pos2::new(35.0, 17.0));
    let outside_drill = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(13.0, 17.0));
    assert!(
        assert_drilled_pad_silk_labels_fit(&[inside], &[pad], std::slice::from_ref(&drill), "ok")
            .is_ok(),
        "a label inside pad and drill should pass"
    );
    assert!(
        assert_drilled_pad_silk_labels_fit(
            &[outside_pad],
            &[pad],
            std::slice::from_ref(&drill),
            "bad pad",
        )
        .is_err(),
        "a label outside the pad must fail"
    );
    assert!(
        assert_drilled_pad_silk_labels_fit(&[outside_drill], &[pad], &[drill], "bad drill")
            .is_err(),
        "a label outside the drill must fail"
    );
    Ok(())
}

#[test]
fn drilled_pad_silk_labels_fail_when_they_cover_each_other() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0));
    let drill = rect_drill_outline(Rect::from_min_max(
        Pos2::new(10.0, 10.0),
        Pos2::new(90.0, 90.0),
    ));
    let a = Rect::from_min_max(Pos2::new(20.0, 20.0), Pos2::new(50.0, 50.0));
    let b = Rect::from_min_max(Pos2::new(40.0, 40.0), Pos2::new(70.0, 70.0));
    assert!(
        assert_drilled_pad_silk_labels_fit(&[a, b], &[pad], &[drill], "overlap").is_err(),
        "two labels on top of each other must fail"
    );
    Ok(())
}

#[test]
fn drilled_pad_silk_label_collection_fails_when_none_collected() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::ZERO, Pos2::new(10.0, 10.0));
    let drill = rect_drill_outline(Rect::from_min_max(Pos2::new(2.0, 2.0), Pos2::new(8.0, 8.0)));
    assert!(
        assert_drilled_pad_silk_labels_nonempty(&[], &[pad], &[drill], "empty").is_err(),
        "an empty collection must fail"
    );
    Ok(())
}

#[test]
fn round_drill_label_corners_use_circle_or_outline_with_stated_tolerance() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0));
    let drill = DrillHit::Round {
        center: Pos2::new(50.0, 50.0),
        radius_px: 20.0,
    };
    let inside = Rect::from_center_size(Pos2::new(50.0, 50.0), egui::Vec2::splat(20.0));
    assert!(
        assert_drilled_pad_silk_labels_fit(
            &[inside],
            &[pad],
            std::slice::from_ref(&drill),
            "inside",
        )
        .is_ok(),
        "corners on the circle still pass within {LABEL_DRILL_TOLERANCE_PX} px"
    );
    let on_edge = Rect::from_min_max(Pos2::new(68.0, 48.0), Pos2::new(71.0, 52.0));
    assert!(
        corner_inside_drill(on_edge.right_top(), &drill),
        "a corner {LABEL_DRILL_TOLERANCE_PX} px outside the radius may pass"
    );
    Ok(())
}

#[test]
fn label_corner_inside_bbox_but_outside_round_drill_beyond_tolerance_fails() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0));
    let drill = DrillHit::Round {
        center: Pos2::new(50.0, 50.0),
        radius_px: 10.0,
    };
    let bbox_corner = Rect::from_min_max(Pos2::new(55.5, 55.5), Pos2::new(59.5, 59.5));
    assert!(
        Rect::from_center_size(Pos2::new(50.0, 50.0), egui::Vec2::splat(20.0))
            .contains_rect(bbox_corner),
        "the label sits inside the drill bounding box"
    );
    assert!(
        assert_drilled_pad_silk_labels_fit(&[bbox_corner], &[pad], &[drill], "outside").is_err(),
        "a corner outside the circle beyond {LABEL_DRILL_TOLERANCE_PX} px must fail"
    );
    Ok(())
}

#[test]
fn non_round_drill_label_corners_use_real_outline() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0));
    let slot = DrillHit::Outline(vec![
        Pos2::new(40.0, 49.0),
        Pos2::new(60.0, 49.0),
        Pos2::new(60.0, 51.0),
        Pos2::new(40.0, 51.0),
    ]);
    let inside = Rect::from_center_size(Pos2::new(50.0, 50.0), egui::Vec2::new(10.0, 1.0));
    let straddles = Rect::from_min_max(Pos2::new(45.0, 45.0), Pos2::new(55.0, 47.0));
    assert!(
        assert_drilled_pad_silk_labels_fit(
            &[inside],
            &[pad],
            std::slice::from_ref(&slot),
            "inside",
        )
        .is_ok(),
        "a label inside the slot outline passes"
    );
    assert!(
        assert_drilled_pad_silk_labels_fit(&[straddles], &[pad], &[slot], "corner").is_err(),
        "a label that crosses the slot edge must fail"
    );
    Ok(())
}

#[test]
fn stricter_drill_check_does_not_widen_tolerance_when_labels_cross_edge() -> Result<(), String> {
    assert!(
        (LABEL_DRILL_TOLERANCE_PX - 2.0).abs() < f32::EPSILON,
        "drill tolerance stays 2 screen px; widen placement instead"
    );
    Ok(())
}
