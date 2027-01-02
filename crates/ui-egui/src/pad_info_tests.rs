use super::*;
use egui::{Color32, Pos2, Rect, vec2};

fn pad_number_in_silk_text(text: &str, pad_numbers: &[String]) -> Option<String> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    pad_numbers
        .iter()
        .find(|n| parts.contains(&n.as_str()))
        .cloned()
}

/// How far a stacked name or net line may sit from its pad number line on screen.
const SILK_STACK_PAIR_PX: f32 = 48.0;

fn pin_for_silk_detail_line(
    text: &str,
    center: Pos2,
    pins: &[PinInfo],
    number_anchors: &[(Pos2, String)],
) -> Result<String, String> {
    let by_name: Vec<_> = pins
        .iter()
        .filter(|p| !p.name.is_empty() && p.name == text)
        .collect();
    if by_name.len() == 1 {
        return Ok(by_name[0].number.clone());
    }
    let by_net: Vec<_> = pins
        .iter()
        .filter(|p| p.net.as_deref() == Some(text) && !text.is_empty())
        .collect();
    if by_net.len() == 1 {
        return Ok(by_net[0].number.clone());
    }
    let mut best: Option<(f32, String)> = None;
    for (anchor, pin) in number_anchors {
        let dist = center.distance(*anchor);
        if dist <= SILK_STACK_PAIR_PX
            && best.as_ref().is_none_or(|(best_dist, _)| dist < *best_dist)
        {
            best = Some((dist, pin.clone()));
        }
    }
    best.map(|(_, pin)| pin)
        .ok_or_else(|| format!("silk line {text:?} is not tied to a pin (at {center:?})"))
}

fn silk_labeled_rects(
    shapes: &[egui::epaint::ClippedShape],
    silk: Color32,
    pad_numbers: &[String],
    words: &[String],
    pins: &[PinInfo],
) -> Result<Vec<(Rect, String)>, String> {
    let silk_matches_word = |text: &str| {
        words
            .iter()
            .any(|w| text.split_whitespace().any(|part| part == w))
    };
    let mut candidates: Vec<(Rect, String, Pos2)> = shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t)
                if t.fallback_color == silk && silk_matches_word(t.galley.text()) =>
            {
                let rect = s.shape.visual_bounding_rect();
                Some((rect, t.galley.text().to_owned(), rect.center()))
            }
            _ => None,
        })
        .collect();
    let mut labels = Vec::with_capacity(candidates.len());
    let mut number_anchors: Vec<(Pos2, String)> = Vec::new();
    candidates.retain(|(rect, text, center)| {
        if let Some(pin) = pad_number_in_silk_text(text, pad_numbers) {
            number_anchors.push((*center, pin.clone()));
            labels.push((*rect, pin));
            false
        } else {
            true
        }
    });
    for (rect, text, center) in candidates {
        let pin = pin_for_silk_detail_line(&text, center, pins, &number_anchors)?;
        labels.push((rect, pin));
    }
    Ok(labels)
}

fn assert_drilled_pad_silk_labels_fit(
    labels: &[(Rect, String)],
    pads: &[(String, Rect, Rect)],
    at: &str,
) -> Result<(), String> {
    for (label, pin) in labels {
        let Some((_, pad, drill)) = pads.iter().find(|(number, _, _)| number == pin) else {
            return Err(format!("no pad for pin {pin} at {at}"));
        };
        if !pad.expand(2.0).contains_rect(*label) {
            return Err(format!("pin {pin} label leaves its pad at {at}: {label:?}"));
        }
        if !drill.expand(2.0).contains_rect(*label) {
            return Err(format!(
                "pin {pin} label leaves its drill outline at {at}: {label:?}"
            ));
        }
    }
    for (i, (a, _)) in labels.iter().enumerate() {
        for (b, _) in labels.iter().skip(i + 1) {
            if a.shrink(1.5).intersects(b.shrink(1.5)) {
                return Err(format!("two labels cover each other at {at}: {a:?} {b:?}"));
            }
        }
    }
    Ok(())
}

fn assert_drilled_pad_silk_labels_nonempty(
    labels: &[(Rect, String)],
    pads: &[(String, Rect, Rect)],
    at: &str,
) -> Result<(), String> {
    if labels.is_empty() {
        return Err(format!("no drilled pad silk label collected at {at}"));
    }
    assert_drilled_pad_silk_labels_fit(labels, pads, at)
}

fn footprint_pad_screen_geoms(
    footprint: &pcbcraft_doc::Footprint,
    camera: Camera,
    screen: Rect,
) -> Vec<(String, Rect, Rect)> {
    footprint
        .pads
        .iter()
        .filter_map(|pad| {
            let mut pad_rect = Rect::NOTHING;
            for p in pad.outline_points() {
                pad_rect.extend_with(camera.screen(footprint.place(p), screen));
            }
            let mut drill_rect = Rect::NOTHING;
            for p in pad.drill_outline_points() {
                drill_rect.extend_with(camera.screen(footprint.place(p), screen));
            }
            if pad_rect.is_positive() {
                Some((pad.number.clone(), pad_rect, drill_rect))
            } else {
                None
            }
        })
        .collect()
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

fn one_pad_geoms(pad: Rect, drill: Rect) -> Vec<(String, Rect, Rect)> {
    vec![("1".to_owned(), pad, drill)]
}

fn collect_painted_silk_labels(
    pad_labels: Vec<PadLabel>,
    silk: Color32,
    pad_numbers: &[String],
    words_all: &[String],
    pins: &[PinInfo],
) -> Result<Vec<(Rect, String)>, String> {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| {
            paint_pad_labels(ui.painter(), pad_labels.clone(), 40.0);
        });
    });
    output.textures_delta.clear();
    silk_labeled_rects(&output.shapes, silk, pad_numbers, words_all, pins)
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
    let pad_numbers: Vec<String> = footprint
        .pads
        .iter()
        .map(|p| p.number.clone())
        .filter(|n| !n.is_empty())
        .collect();
    let header_component = project
        .components
        .iter()
        .find(|c| c.id == header)
        .ok_or("no header component")?;
    let pins = pin_rows(&project, header_component);
    let pin_count = pins.len();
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
                let geoms = footprint_pad_screen_geoms(&footprint, camera, screen);
                let labels =
                    silk_labeled_rects(&output.shapes, silk, &pad_numbers, &strings, &pins)?;
                let at = format!("zoom {zoom}, {turns} turns, mirrored {mirror}");
                assert_drilled_pad_silk_labels_fit(&labels, &geoms, &at)?;
                most = most.max(labels.len());
            }
        }
    }
    assert!(
        most >= pin_count * 2,
        "zoomed in, header pins carry number, name and net lines: {most}"
    );
    Ok(())
}

#[test]
fn each_label_is_matched_to_its_pin_pad() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(30.0, 20.0));
    let drill = Rect::from_min_max(Pos2::new(14.0, 12.0), Pos2::new(26.0, 18.0));
    let inside = Rect::from_min_max(Pos2::new(16.0, 13.0), Pos2::new(20.0, 17.0));
    let geoms = one_pad_geoms(pad, drill);
    assert!(
        assert_drilled_pad_silk_labels_fit(&[(inside, "1".to_owned())], &geoms, "ok").is_ok(),
        "a label inside its named pad and drill should pass"
    );
    Ok(())
}

#[test]
fn label_must_fit_named_pad_and_its_drill() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(30.0, 20.0));
    let drill = Rect::from_min_max(Pos2::new(14.0, 12.0), Pos2::new(26.0, 18.0));
    let inside = Rect::from_min_max(Pos2::new(16.0, 13.0), Pos2::new(20.0, 17.0));
    let outside_pad = Rect::from_min_max(Pos2::new(31.0, 13.0), Pos2::new(35.0, 17.0));
    let outside_drill = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(13.0, 17.0));
    let geoms = one_pad_geoms(pad, drill);
    assert!(
        assert_drilled_pad_silk_labels_fit(&[(inside, "1".to_owned())], &geoms, "ok").is_ok(),
        "a label inside pad and drill should pass"
    );
    assert!(
        assert_drilled_pad_silk_labels_fit(&[(outside_pad, "1".to_owned())], &geoms, "bad pad")
            .is_err(),
        "a label outside the named pad must fail"
    );
    assert!(
        assert_drilled_pad_silk_labels_fit(&[(outside_drill, "1".to_owned())], &geoms, "bad drill")
            .is_err(),
        "a label outside the named pad drill must fail"
    );
    Ok(())
}

#[test]
fn silk_name_line_collected_on_wrong_pad_fails_fit() -> Result<(), String> {
    const PAD_PX: f32 = 120.0;
    const CENTER_SEP_PX: f32 = 200.0;
    let silk = Color32::from_gray(200);
    let pad_numbers = words(&["1", "2"]);
    let pins = vec![
        PinInfo {
            number: "1".to_owned(),
            name: "SCL".to_owned(),
            net: Some("+3V3".to_owned()),
            electrical_type: String::new(),
        },
        PinInfo {
            number: "2".to_owned(),
            name: "SDA".to_owned(),
            net: Some("+3V3".to_owned()),
            electrical_type: String::new(),
        },
    ];
    let pad1 = PadBox::of(&bar(PAD_PX, PAD_PX, 0.0)).ok_or("pad1")?;
    let pad2 = PadBox {
        center: pad1.center + vec2(CENTER_SEP_PX, 0.0),
        ..PadBox::of(&bar(PAD_PX, PAD_PX, 0.0)).ok_or("pad2")?
    };
    let words_all = words(&["1", "SCL", "SDA", "+3V3"]);
    let pad1_rect = Rect::from_center_size(pad1.center, vec2(PAD_PX, PAD_PX));
    let pad2_rect = Rect::from_center_size(pad2.center, vec2(PAD_PX, PAD_PX));
    let drill1 = pad1_rect.shrink(8.0);
    let drill2 = pad2_rect.shrink(8.0);
    let geoms = vec![
        ("1".to_owned(), pad1_rect, drill1),
        ("2".to_owned(), pad2_rect, drill2),
    ];
    let label_on_pad = |room: PadBox, parts: &[&str]| PadLabel {
        room,
        parts: words(parts),
        color: silk,
        near: true,
    };
    let control = collect_painted_silk_labels(
        vec![label_on_pad(pad1, &["1"]), label_on_pad(pad1, &["SCL"])],
        silk,
        &pad_numbers,
        &words_all,
        &pins,
    )?;
    assert!(
        assert_drilled_pad_silk_labels_fit(&control, &geoms, "control").is_ok(),
        "SCL on pad 1 with a large drill should pass collection and fit"
    );
    let wrong_pad = collect_painted_silk_labels(
        vec![label_on_pad(pad1, &["1"]), label_on_pad(pad2, &["SCL"])],
        silk,
        &pad_numbers,
        &words_all,
        &pins,
    )?;
    assert!(
        assert_drilled_pad_silk_labels_fit(&wrong_pad, &geoms, "wrong pad").is_err(),
        "a name line painted on pad 2 but tied to pin 1 must fail the pad fit check"
    );
    Ok(())
}

#[test]
fn label_on_wrong_pad_and_drill_fails() -> Result<(), String> {
    let pad1 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(20.0, 20.0));
    let drill1 = Rect::from_min_max(Pos2::new(2.0, 2.0), Pos2::new(8.0, 8.0));
    let pad2 = Rect::from_min_max(Pos2::new(50.0, 0.0), Pos2::new(70.0, 20.0));
    let drill2 = Rect::from_min_max(Pos2::new(52.0, 2.0), Pos2::new(68.0, 18.0));
    let on_pad2 = Rect::from_min_max(Pos2::new(55.0, 5.0), Pos2::new(60.0, 10.0));
    let geoms = vec![
        ("1".to_owned(), pad1, drill1),
        ("2".to_owned(), pad2, drill2),
    ];
    assert!(
        assert_drilled_pad_silk_labels_fit(&[(on_pad2, "1".to_owned())], &geoms, "wrong pad")
            .is_err(),
        "a label on another pad and drill must fail when tied to pin 1"
    );
    Ok(())
}

#[test]
fn drilled_pad_silk_labels_fail_when_they_cover_each_other() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0));
    let drill = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(90.0, 90.0));
    let a = Rect::from_min_max(Pos2::new(20.0, 20.0), Pos2::new(50.0, 50.0));
    let b = Rect::from_min_max(Pos2::new(40.0, 40.0), Pos2::new(70.0, 70.0));
    let geoms = one_pad_geoms(pad, drill);
    assert!(
        assert_drilled_pad_silk_labels_fit(
            &[(a, "1".to_owned()), (b, "1".to_owned())],
            &geoms,
            "overlap"
        )
        .is_err(),
        "two labels on top of each other must fail"
    );
    Ok(())
}

#[test]
fn drilled_pad_silk_label_collection_fails_when_none_collected() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::ZERO, Pos2::new(10.0, 10.0));
    let drill = Rect::from_min_max(Pos2::new(2.0, 2.0), Pos2::new(8.0, 8.0));
    let geoms = one_pad_geoms(pad, drill);
    assert!(
        assert_drilled_pad_silk_labels_nonempty(&[], &geoms, "empty").is_err(),
        "an empty collection must fail"
    );
    Ok(())
}
