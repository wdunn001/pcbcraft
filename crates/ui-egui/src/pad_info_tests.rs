use super::*;
use egui::{Color32, Pos2, Rect, vec2};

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

fn pin_silk_label_words(pin: &PinInfo) -> Vec<String> {
    let net = pin.net.clone().unwrap_or_default();
    [pin.number.clone(), pin.name.clone(), net]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect()
}

fn silk_label_rects_on_pad(
    shapes: &[egui::epaint::ClippedShape],
    silk: Color32,
    words: &[String],
    pad: Rect,
) -> Vec<Rect> {
    silk_label_rects(shapes, silk, words)
        .into_iter()
        .filter(|label| pad.expand(2.0).contains_rect(*label))
        .collect()
}

/// Every header pin must have silk text on its own pad, not merely enough labels total.
fn assert_each_header_pin_has_silk_label_on_its_pad(
    shapes: &[egui::epaint::ClippedShape],
    silk: Color32,
    pin_pads: &[(PinInfo, Rect)],
    at: &str,
) -> Result<(), String> {
    for (pin, pad_rect) in pin_pads {
        let words = pin_silk_label_words(pin);
        if silk_label_rects_on_pad(shapes, silk, &words, *pad_rect).is_empty() {
            return Err(format!(
                "header pin {} has no silk label on its pad at {at}",
                pin.number
            ));
        }
    }
    Ok(())
}

fn test_pin(number: &str, name: &str, net: Option<&str>) -> PinInfo {
    PinInfo {
        number: number.to_owned(),
        name: name.to_owned(),
        net: net.map(str::to_owned),
        electrical_type: String::new(),
    }
}

fn assert_drilled_pad_silk_labels_fit(
    labels: &[Rect],
    pads: &[Rect],
    drills: &[Rect],
    at: &str,
) -> Result<(), String> {
    for label in labels {
        if !pads.iter().any(|pad| pad.expand(2.0).contains_rect(*label)) {
            return Err(format!("a label leaves its pad at {at}: {label:?}"));
        }
        if !drills
            .iter()
            .any(|drill| drill.expand(2.0).contains_rect(*label))
        {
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
    drills: &[Rect],
    at: &str,
) -> Result<(), String> {
    if labels.is_empty() {
        return Err(format!("no drilled pad silk label collected at {at}"));
    }
    assert_drilled_pad_silk_labels_fit(labels, pads, drills, at)
}

fn pad_screen_rect(
    footprint: &pcbcraft_doc::Footprint,
    pad: &pcbcraft_doc::Pad,
    camera: Camera,
    screen: Rect,
    holes: bool,
) -> Rect {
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
        .map(|pad| pad_screen_rect(footprint, pad, camera, screen, holes))
        .filter(|r| r.is_positive())
        .collect()
}

/// One screen pad per header pin; errors when a pin is missing or has no on-screen outline.
fn header_pin_pads(
    footprint: &pcbcraft_doc::Footprint,
    pins: &[PinInfo],
    camera: Camera,
    screen: Rect,
) -> Result<Vec<(PinInfo, Rect)>, String> {
    if pins.is_empty() {
        return Err("header has no pins to check".into());
    }
    let mut pin_pads = Vec::with_capacity(pins.len());
    for pin in pins {
        let pad = footprint
            .pads
            .iter()
            .find(|p| p.number == pin.number)
            .ok_or_else(|| format!("header pin {} has no matching footprint pad", pin.number))?;
        let pad_rect = pad_screen_rect(footprint, pad, camera, screen, false);
        if !pad_rect.is_positive() {
            return Err(format!(
                "header pin {} pad outline is off-screen at the current view",
                pin.number
            ));
        }
        pin_pads.push((pin.clone(), pad_rect));
    }
    Ok(pin_pads)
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
    let silk = app.art().silk;
    let component = project
        .components
        .iter()
        .find(|c| c.id == header)
        .ok_or("no header component")?;
    let pins = pin_rows(&project, component);
    if pins.is_empty() {
        return Err("showcase debug header has no pins".into());
    }
    let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(900.0, 900.0));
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
                let drills = footprint_pad_screen_rects(&footprint, camera, screen, true);
                let labels = silk_label_rects(&output.shapes, silk, &strings);
                let at = format!("zoom {zoom}, {turns} turns, mirrored {mirror}");
                assert_drilled_pad_silk_labels_fit(&labels, &pads, &drills, &at)?;
                if zoom >= 100.0 {
                    for pin in &pins {
                        let pad = footprint
                            .pads
                            .iter()
                            .find(|p| p.number == pin.number)
                            .ok_or_else(|| {
                                format!("header pin {} has no matching footprint pad", pin.number)
                            })?;
                        let pin_camera = Camera {
                            mirror,
                            turns,
                            up: false,
                            center: footprint.place(pad.offset),
                            zoom,
                        };
                        let ctx = egui::Context::default();
                        let mut pin_output = ctx.run_ui(egui::RawInput::default(), |root| {
                            egui::CentralPanel::default().show(root, |ui| {
                                app.paint_board(ui.painter(), screen, pin_camera, &project);
                            });
                        });
                        pin_output.textures_delta.clear();
                        let pin_pads = header_pin_pads(
                            &footprint,
                            std::slice::from_ref(pin),
                            pin_camera,
                            screen,
                        )?;
                        assert_each_header_pin_has_silk_label_on_its_pad(
                            &pin_output.shapes,
                            silk,
                            &pin_pads,
                            &at,
                        )?;
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn zoomed_in_each_header_pin_pad_has_its_own_silk_label() -> Result<(), String> {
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
    let component = project
        .components
        .iter()
        .find(|c| c.id == header)
        .ok_or("no header component")?;
    let pins = pin_rows(&project, component);
    let silk = app.art().silk;
    let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(900.0, 900.0));
    let camera = Camera {
        mirror: false,
        turns: 0,
        up: false,
        center: footprint.position,
        zoom: 300.0,
    };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| {
            app.paint_board(ui.painter(), screen, camera, &project);
        });
    });
    output.textures_delta.clear();
    if pins.is_empty() {
        return Err("showcase debug header has no pins".into());
    }
    let pin_pads = header_pin_pads(&footprint, &pins, camera, screen)?;
    let at = "zoom 300";
    assert_each_header_pin_has_silk_label_on_its_pad(&output.shapes, silk, &pin_pads, at)?;
    Ok(())
}

#[test]
fn header_pin_pads_errors_when_the_pin_list_is_empty() -> Result<(), String> {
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
    let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(900.0, 900.0));
    let camera = Camera {
        mirror: false,
        turns: 0,
        up: false,
        center: footprint.position,
        zoom: 100.0,
    };
    let Err(err) = header_pin_pads(&footprint, &[], camera, screen) else {
        return Err("an empty pin list must not count as checked".into());
    };
    assert_eq!(err, "header has no pins to check");
    Ok(())
}

#[test]
fn header_pin_pads_errors_when_a_pin_has_no_matching_footprint_pad() -> Result<(), String> {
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
    let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(900.0, 900.0));
    let camera = Camera {
        mirror: false,
        turns: 0,
        up: false,
        center: footprint.position,
        zoom: 100.0,
    };
    let orphan = test_pin("99", "NONE", None);
    let Err(err) = header_pin_pads(&footprint, &[orphan], camera, screen) else {
        return Err("a pin with no footprint pad must not pass".into());
    };
    assert!(
        err.contains("header pin 99") && err.contains("no matching footprint pad"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn fails_when_any_header_pin_lacks_a_label_despite_extra_silk_lines_elsewhere() -> Result<(), String>
{
    let silk = Color32::from_rgb(210, 220, 230);
    let pad1 = Rect::from_center_size(Pos2::new(120.0, 120.0), vec2(48.0, 48.0));
    let pad2 = Rect::from_center_size(Pos2::new(220.0, 120.0), vec2(48.0, 48.0));
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| {
            let p = ui.painter();
            let font = egui::FontId::proportional(14.0);
            for word in ["1", "3V3", "TP"] {
                p.text(
                    pad1.center(),
                    egui::Align2::CENTER_CENTER,
                    word,
                    font.clone(),
                    silk,
                );
            }
        });
    });
    output.textures_delta.clear();
    let pin_pads = [
        (test_pin("1", "3V3", Some("3V3")), pad1),
        (test_pin("2", "GND", Some("GND")), pad2),
    ];
    let Err(err) = assert_each_header_pin_has_silk_label_on_its_pad(
        &output.shapes,
        silk,
        &pin_pads,
        "fixture",
    ) else {
        return Err("pin 2 missing its silk label should fail the per-pin check".into());
    };
    assert!(
        err.contains("header pin 2") && err.contains("has no silk label on its pad"),
        "extra silk on pin 1 must not hide a missing pin 2 label: {err}"
    );
    Ok(())
}

#[test]
fn failure_message_names_the_missing_pin_and_matches_per_pin_check() -> Result<(), String> {
    let silk = Color32::from_rgb(210, 220, 230);
    let pad = Rect::from_center_size(Pos2::new(80.0, 80.0), vec2(40.0, 40.0));
    let pin_pads = [(test_pin("5", "UART_TX", Some("UART_TX")), pad)];
    let Err(err) =
        assert_each_header_pin_has_silk_label_on_its_pad(&[], silk, &pin_pads, "zoom 100")
    else {
        return Err("missing silk on the only pin should fail".into());
    };
    assert_eq!(err, "header pin 5 has no silk label on its pad at zoom 100");
    Ok(())
}

#[test]
fn drilled_pad_silk_label_fails_when_outside_pad_or_drill_outline() -> Result<(), String> {
    let pad = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(30.0, 20.0));
    let drill = Rect::from_min_max(Pos2::new(14.0, 12.0), Pos2::new(26.0, 18.0));
    let inside = Rect::from_min_max(Pos2::new(16.0, 13.0), Pos2::new(20.0, 17.0));
    let outside_pad = Rect::from_min_max(Pos2::new(31.0, 13.0), Pos2::new(35.0, 17.0));
    let outside_drill = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(13.0, 17.0));
    assert!(
        assert_drilled_pad_silk_labels_fit(&[inside], &[pad], &[drill], "ok").is_ok(),
        "a label inside pad and drill should pass"
    );
    assert!(
        assert_drilled_pad_silk_labels_fit(&[outside_pad], &[pad], &[drill], "bad pad").is_err(),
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
    let drill = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(90.0, 90.0));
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
    let drill = Rect::from_min_max(Pos2::new(2.0, 2.0), Pos2::new(8.0, 8.0));
    assert!(
        assert_drilled_pad_silk_labels_nonempty(&[], &[pad], &[drill], "empty").is_err(),
        "an empty collection must fail"
    );
    Ok(())
}
