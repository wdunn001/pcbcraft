//! End-to-end stories for the Library tab: search, place parts, edit symbols and footprints,
//! collections and export. Each `a_newcomer_*` test drives the real window like a first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
use super::super::*;
use super::board::right_click;
use super::support::*;
use crate::authoring::Draft;
use pcbcraft_library::Graphic;

#[test]
fn a_newcomer_searches_for_a_part_and_it_is_ready_to_place() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Keyword or part number")?,
        "the part search opens with a box that says what to type"
    );
    tap_id(
        &ctx,
        &mut app,
        "button:#-pin connector, Built in \u{b7} MIT OR Apache-#.#",
    )?;
    assert!(
        matches!(&app.tool, Tool::Place(kind) if kind.contains("connector")),
        "a connector can be armed straight from the list, got {:?}",
        app.tool
    );
    authoring::tests::tap(&ctx, &mut app, "Capacitor")?;
    assert!(
        matches!(&app.tool, Tool::Place(kind) if kind == "capacitor"),
        "a capacitor can be armed from the list, got {:?}",
        app.tool
    );
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "textinput:Keyword or part number")?;
    for letter in "resistor".chars() {
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Text(letter.into())],
            egui::Modifiers::NONE,
        );
    }
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.part_search, "resistor",
        "typing in the search box arrives letter by letter"
    );
    assert!(
        paints_text(&ctx, &mut app, "Resistor")?,
        "the matching part stays in the list"
    );
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !out.shapes.iter().any(|s| matches!(
            &s.shape,
            egui::Shape::Text(t) if t.galley.text() == "Capacitor"
        )),
        "parts that do not match the search disappear from the list"
    );
    authoring::tests::tap(&ctx, &mut app, "Resistor")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        matches!(&app.tool, Tool::Place(kind) if kind == "resistor"),
        "picking the part arms the schematic to place it, got {:?}",
        app.tool
    );
    assert_eq!(
        app.tab,
        Tab::Schematic,
        "the sheet comes forward to receive it"
    );
    Ok(())
}

#[test]
fn a_newcomer_searches_a_chip_and_its_body_fits_the_footprint() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "textinput:Keyword or part number")?;
    for letter in "resistor".chars() {
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Text(letter.into())],
            egui::Modifiers::NONE,
        );
    }
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Resistor")?,
        "the matching part stays in the list"
    );
    let body = pcbcraft_library::ParamBody::from_footprint_name("0603", "resistor")
        .map_err(|e| format!("the 0603 chip body must build from its package name, got {e}"))?;
    let mesh = body.mesh();
    let (min, max) = mesh
        .bounds()
        .ok_or_else(|| "the 0603 body has no geometry to measure".to_owned())?;
    assert!(
        min[2].abs() < 0.001,
        "the chip body sits flat on the board at z=0, got {}",
        min[2]
    );
    assert!(
        max[2] <= 1.0,
        "the 0603 body must not be taller than its package height, got {}",
        max[2]
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_what_each_part_is_and_hides_a_whole_set() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.tool_call("sample_design", json!({}));
    let r1 = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .map(|c| c.id)
        .ok_or("the practice board should have a resistor")?;
    app.tool_call(
        "component.field",
        json!({"id": r1, "key": "Description", "value": "blinky red"}),
    );
    app.tool_call(
        "library.symbol.upsert",
        json!({"definition": {
            "name": "SetR",
            "reference": "R",
            "value": "10k",
            "description": "thin film",
            "keywords": "resistor trim",
            "footprint": "",
            "set": "Power bits",
            "pins": [{"number": "1", "name": "", "position": {"x": -5.0, "y": 0.0},
                "angle": 0.0, "length": 2.5, "electrical_type": "passive",
                "unit": 1, "body_style": 0}],
            "graphics": [],
            "extends": null,
            "raw_source": "",
            "unsupported": []
        }}),
    );
    let ctx = egui::Context::default();
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // The component list no longer shows a description or source line per row.
    assert!(
        paints_text(&ctx, &mut app, "Power bits (1 part)")?,
        "library parts are grouped under their set name: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "thin film")?,
        "each library part is a card that says what it is: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "SetR")?,
        "the part itself is offered under its set: {}",
        app.message
    );
    let at = app.schematic.center;
    app.run(
        "part.place",
        json!({
            "target": "schematic",
            "position": {"x": at.x, "y": at.y + 24.0},
            "name": "SetR"
        }),
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let on_sheet = app
        .project
        .components
        .iter()
        .filter(|c| {
            c.library_symbol
                .as_ref()
                .is_some_and(|s| s.definition.name == "SetR")
        })
        .count();
    assert_eq!(
        on_sheet, 1,
        "placing from the set puts the part on the schematic"
    );
    authoring::tests::tap(&ctx, &mut app, "Power bits (1 part)")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !paints_text(&ctx, &mut app, "SetR")?,
        "hiding the set drops its cards from the add list: {}",
        app.message
    );
    let still_on_sheet = app
        .project
        .components
        .iter()
        .filter(|c| {
            c.library_symbol
                .as_ref()
                .is_some_and(|s| s.definition.name == "SetR")
        })
        .count();
    assert_eq!(
        still_on_sheet, 1,
        "the placed part stays on the schematic when its set is hidden"
    );
    authoring::tests::tap(&ctx, &mut app, "Power bits (1 part)")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "SetR")?,
        "ticking it again brings the group back: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_a_pad_into_an_unplated_locating_peg() -> Result<(), String> {
    let mut pad = authoring::new_pad("3", 2.0);
    pad.pad_type = "unplated".into();
    authoring::apply_unplated_defaults(&mut pad);
    if !pad.number.is_empty() || !pad.layers.is_empty() {
        return Err("an unplated peg must have no number and no copper layers".into());
    }
    let drill = pad.drill.as_ref().ok_or("the peg lost its drill")?;
    if drill.size.x <= 0.0 || pad.size.x > 0.0 {
        return Err("the drill must be positive and the peg must carry no copper".into());
    }
    let definition = pcbcraft_library::FootprintDefinition {
        name: "Peg".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![authoring::new_pad("1", 0.0), pad],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    pcbcraft_doc::validate_footprint_support(&definition)?;

    Ok(())
}

fn peg_connector_project() -> Result<pcbcraft_doc::Project, String> {
    use pcbcraft_doc::{Footprint, Layer, Net, Pad, Track};
    use pcbcraft_geom::Point;
    use pcbcraft_library::{Drill, FootprintDefinition, FootprintPad};
    let pad = |number: &str, kind: &str, x: f64, y: f64, size: f64, drill: f64| FootprintPad {
        number: number.into(),
        pad_type: kind.into(),
        shape: "circle".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(size, size),
        layers: if kind == "unplated" {
            vec![]
        } else {
            vec!["*.Cu".into(), "*.Mask".into()]
        },
        drill: Some(Drill {
            size: Point::new(drill, drill),
            offset: Point::default(),
        }),
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    };
    let pads = vec![
        pad("1", "thru_hole", -2.54, 0.0, 1.6, 0.8),
        pad("2", "thru_hole", 2.54, 0.0, 1.6, 0.8),
        pad("", "unplated", 0.0, 0.0, 0.0, 3.0),
    ];
    let definition = FootprintDefinition {
        name: "PegConn".into(),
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
    };
    let mut p = pcbcraft_doc::Project::default();
    p.nets.push(Net {
        id: 1,
        name: "SIG".into(),
        ..Default::default()
    });
    let mut part = pcbcraft_doc::component_template("resistor", 2, "J1".into(), Point::default())
        .ok_or("no template")?;
    part.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
        library: "test".into(),
        definition,
    });
    p.components.push(part);
    p.board.footprints.push(Footprint {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: 4,
        component: 2,
        position: Point::new(30.0, 20.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: pads
            .into_iter()
            .map(|g| Pad {
                number: g.number.clone(),
                offset: g.position,
                diameter: g.size.x,
                net: None,
                castellated: None,
                geometry: Some(g),
            })
            .collect(),
    });
    p.board.tracks.push(Track {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: 5,
        net: 1,
        start: Point::new(20.0, 20.0),
        end: Point::new(40.0, 20.0),
        width: 0.2,
        layer: Layer::Front,
        arc: None,
    });
    p.validate()?;
    Ok(p)
}

#[test]
fn a_newcomer_places_a_connector_with_locating_pegs() -> Result<(), String> {
    let project = peg_connector_project()?;
    let mut session = pcbcraft_engine::Session::default();
    session.project = project.clone();
    let shared = pcbcraft_mcp::shared(session);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // A route across the connector touches the peg drill, so the checks
    // must say so even though the peg has no copper and no net.
    let findings = pcbcraft_rules::drc(&project);
    if !findings
        .iter()
        .any(|f| f.objects.contains(&4) && f.objects.contains(&5))
    {
        return Err(format!(
            "no finding for the track through the peg: {findings:?}"
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_pegs_drawn_as_holes_and_not_as_copper() -> Result<(), String> {
    let project = peg_connector_project()?;
    let footprint = project.board.footprints.first().ok_or("no footprint")?;
    let mut mechanical = 0;
    for pad in &footprint.pads {
        if canvas::is_mechanical_pad(pad) {
            mechanical += 1;
            let at = footprint.pad_world_position(pad);
            if (at.x - 30.0).abs() > 1e-9 || (at.y - 20.0).abs() > 1e-9 {
                return Err(format!("peg drawn at {at:?}, not at its offset"));
            }
            if pad.drill_outline_points().is_empty() {
                return Err("a peg needs a drill outline to draw".into());
            }
        }
    }
    if mechanical != 1 {
        return Err(format!("expected one peg, found {mechanical}"));
    }
    Ok(())
}

#[test]
fn a_newcomer_finds_a_real_part_by_number_and_places_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![], none);
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], none);
    authoring::tests::tap(&ctx, &mut app, "Keyword or part number")?;
    for letter in "resistor".chars() {
        frame(&ctx, &mut app, vec![egui::Event::Text(letter.into())], none);
    }
    assert!(
        paints_text(&ctx, &mut app, "Part sources are off")?,
        "with no source the list says sources are off"
    );
    assert!(
        !paints_text(&ctx, &mut app, "R_Small")?,
        "no remote parts appear while sources are off"
    );
    // The open library answers from its recordings: no network in a story.
    tap_id(&ctx, &mut app, "button:Turn on Open library")?;
    use_recorded_library(&mut app, "real-part")?;
    app.part_search = "resistor".into();
    assert!(
        waits_for_text(&ctx, &mut app, "R_Small")?,
        "the open library lists the parts that match the words: {}",
        app.message
    );
    let source = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?;
    let found = pcbcraft_library::sources::PartSource::search(source.as_ref(), "resistor")
        .map_err(|e| e.to_string())?;
    let part = found
        .iter()
        .find(|p| p.mpn == "R")
        .ok_or("the library should know the part R")?;
    let before = shared
        .lock()
        .map_err(|_| "session")?
        .project
        .components
        .len();
    app.place_online_for_test(&ctx, part, "schematic", Point::new(20.0, 20.0));
    // The worker thread can be slow on a busy runner (a full suite there has run for fifteen
    // minutes), so wait up to 90 seconds.
    for _ in 0..1800 {
        frame(&ctx, &mut app, vec![], none);
        let now = shared
            .lock()
            .map_err(|_| "session")?
            .project
            .components
            .len();
        if now > before {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let session = shared.lock().map_err(|_| "session")?;
    assert_eq!(
        session.project.components.len(),
        before + 1,
        "picking the found part puts it on the sheet: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_finds_a_chip_package_by_name_and_places_it_on_the_board() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![], none);
    app.change_tab(Tab::Schematic);
    // The open library answers from its recordings: no network in a story.
    use_recorded_library(&mut app, "chip-package")?;
    app.dock.view = library_dock::ViewKind::Footprints;
    // Typed the way people type it: dash, capitals, no size.
    app.part_search = "LQFP-64".into();
    assert!(
        waits_for_text(&ctx, &mut app, "LQFP-64")?,
        "the footprint list shows the 64-pin package: {}",
        app.message
    );
    let source = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?;
    let found = source
        .search_cards(
            pcbcraft_library::open_library::CardScope::Footprints,
            "lqfp64",
        )
        .map_err(|e| e.to_string())?;
    let part = found
        .iter()
        .find(|p| p.mpn == "LQFP-64_10x10mm_P0.5mm")
        .ok_or("the library should know the package")?;
    app.place_online_for_test(&ctx, part, "board", Point::new(30.0, 30.0));
    // The worker thread can be slow on a busy runner, so wait up to 30 seconds.
    for _ in 0..600 {
        frame(&ctx, &mut app, vec![], none);
        if !shared
            .lock()
            .map_err(|_| "session")?
            .project
            .board
            .footprints
            .is_empty()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let session = shared.lock().map_err(|_| "session")?;
    let placed = session
        .project
        .board
        .footprints
        .first()
        .ok_or_else(|| format!("picking the package puts it on the board: {}", app.message))?;
    assert_eq!(placed.pads.len(), 64, "all 64 pads arrive");
    assert_eq!(placed.position, Point::new(30.0, 30.0));
    let component = session
        .project
        .components
        .iter()
        .find(|c| c.id == placed.component)
        .ok_or("the board part has a schematic part")?;
    let fp = component
        .library_footprint
        .as_ref()
        .ok_or("the part carries the package")?;
    assert_eq!(fp.definition.name, "LQFP-64_10x10mm_P0.5mm");
    assert_eq!(component.pins.len(), 64, "one schematic pin per pad");
    Ok(())
}

#[test]
fn open_library_3d_models_fetch_only_when_the_person_asks() -> Result<(), String> {
    use crate::library_online;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    use_recorded_library(&mut app, "real-part-second")?;
    let source = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?;
    let off = library_online::import_open(&source, "Device/R", false)?;
    assert!(off.get("model").is_none());
    assert_eq!(off["notices"].as_array().map(|a| a.len()), Some(2));
    let on = library_online::import_open(&source, "Device/R", true)?;
    assert!(on.get("model").is_some());
    assert_eq!(on["notices"].as_array().map(|a| a.len()), Some(3));
    assert!(
        on["notices"]
            .as_array()
            .and_then(|a| a.last())
            .and_then(|v| v.as_str())
            .is_some_and(|n| n.contains("CC-BY-SA 4.0") && n.contains(".step")),
        "the model notice carries the licence and file"
    );
    Ok(())
}

/// A footprint whose two pads sit on top of each other, saved into the
/// project library the way an import would.
fn app_with_overlapping_pads() -> Result<(App, egui::Context), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared,
        Preferences::default(),
        None,
        Some("footprint-editor"),
    );
    app.refresh();
    let Some(authoring::Draft::Footprint(mut def)) = app.library.editor.draft.clone() else {
        return Err("the footprint editor should start with a draft".to_string());
    };
    def.name = "SquashedPair".into();
    for pad in &mut def.pads {
        pad.position = Point::new(0.0, 0.0);
        pad.size = Point::new(2.0, 2.0);
    }
    app.run("library.footprint.upsert", json!({"definition": def}));
    let revision = app.revision;
    app.refresh_footprint_quality();
    assert_eq!(
        app.revision, revision,
        "checking a footprint must not change the design"
    );
    Ok((app, egui::Context::default()))
}

#[test]
fn a_newcomer_sees_a_library_finding_with_a_fix_in_the_findings_sheet() -> Result<(), String> {
    let (mut app, ctx) = app_with_overlapping_pads()?;
    app.home_open = false;
    app.change_tab(Tab::Pcb);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.open_sheet(crate::bottom_sheet::SheetTab::Findings);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    {
        let needle = "SquashedPair: Two pads share the same copper area";
        assert!(
            scrolled_to_at(&ctx, &mut app, needle, 720.0)?,
            "the findings sheet should show \"{needle}\""
        );
        let at = painted_text_at(&ctx, &mut app, needle)?
            .ok_or("the finding row is not visible after scrolling")?;
        let hover = at + egui::vec2(30.0, 8.0);
        let fix = "Fix: Move or resize the pads so their outlines no longer overlap";
        assert!(
            paints_while_hovering(&ctx, &mut app, hover, fix)?,
            "hovering the finding row should paint the fix hint"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_a_quality_badge_beside_each_project_footprint() -> Result<(), String> {
    let (mut app, ctx) = app_with_overlapping_pads()?;
    assert!(
        app.library
            .quality
            .findings_for("SquashedPair")
            .iter()
            .any(|f| f.error && f.code == "lib_pad_overlap"),
        "the squashed footprint should be marked as having a mistake to fix"
    );
    let _tall = TallScope::enter();
    show_tooltips_immediately(&ctx);
    app.open_library_sources();
    app.library.editor.mode = 0;
    let mut badge_at = painted_quality_errors_badge_at(&ctx, &mut app)?;
    if badge_at.is_none() {
        for _ in 0..10 {
            frame(
                &ctx,
                &mut app,
                vec![
                    egui::Event::PointerMoved(egui::pos2(720.0, 500.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0.0, -6.0),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
            badge_at = painted_quality_errors_badge_at(&ctx, &mut app)?;
            if badge_at.is_some() {
                break;
            }
        }
    }
    let badge_at = badge_at
        .ok_or("the project footprint list should show a badge with how many errors to fix")?;
    for _ in 0..12 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let badge_at = painted_quality_errors_badge_at(&ctx, &mut app)?.unwrap_or(badge_at);
    assert!(
        paints_while_hovering(
            &ctx,
            &mut app,
            badge_at,
            "This footprint has mistakes that can make a bad board"
        )?,
        "hovering the badge should paint its explanation"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_the_clockwise_pin_warning_in_the_library() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared,
        Preferences::default(),
        None,
        Some("footprint-editor"),
    );
    app.refresh();
    let params = pcbcraft_library::LandPatternParams {
        name: "MirrorSoic".into(),
        pitch: 1.27,
        pin_count: 8,
        body_length: 4.9,
        body_width: 3.9,
        ..Default::default()
    };
    let mut def = pcbcraft_library::generate_footprint(
        "soic",
        pcbcraft_library::LandPatternDensity::Nominal,
        &params,
    )?;
    for pad in &mut def.pads {
        pad.position.x = -pad.position.x;
    }
    def.name = "MirrorSoic".into();
    app.run("library.footprint.upsert", json!({"definition": def}));
    let revision = app.revision;
    app.refresh_footprint_quality();
    assert_eq!(
        app.revision, revision,
        "checking a footprint must not change the design"
    );
    assert!(
        app.library
            .quality
            .findings_for("MirrorSoic")
            .iter()
            .any(|f| f.code == "lib_pin_order_clockwise"),
        "the mirrored SOIC should warn about clockwise pins"
    );
    Ok(())
}

#[test]
fn a_newcomer_draws_a_two_pin_symbol_with_the_mouse() -> Result<(), String> {
    let (shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::clear_symbol_draft(&mut app);
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    authoring::tests::tap(&ctx, &mut app, "Pin")?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(-2.0, 0.0))?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(2.0, 0.0))?;
    authoring::tests::tap(&ctx, &mut app, "Draw rectangle")?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(-1.0, -1.0))?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(1.0, 1.0))?;
    let draft = authoring::tests::draft_symbol(&app)?;
    assert_eq!(draft.pins.len(), 2, "two pin clicks place two pins");
    assert!(
        draft
            .pins
            .iter()
            .any(|p| p.position == Point::new(-2.0, 0.0)),
        "pin one sits on the first grid click"
    );
    assert!(
        draft
            .pins
            .iter()
            .any(|p| p.position == Point::new(2.0, 0.0)),
        "pin two sits on the second grid click"
    );
    let rect = draft
        .graphics
        .iter()
        .find_map(|g| match &g.primitive {
            Graphic::Rectangle { start, end, .. } => Some((*start, *end)),
            _ => None,
        })
        .ok_or("rectangle body missing")?;
    assert_eq!(rect.0, Point::new(-1.0, -1.0));
    assert_eq!(rect.1, Point::new(1.0, 1.0));
    authoring::tests::tap(&ctx, &mut app, "Save")?;
    let session = shared.lock().map_err(|_| "session unavailable")?;
    assert_eq!(session.project.library.symbols.len(), 1);
    assert_eq!(session.project.library.symbols[0].pins.len(), 2);
    Ok(())
}

#[test]
fn a_newcomer_drags_a_pad_into_place() -> Result<(), String> {
    let (shared, mut app, ctx) = authoring::tests::editor("footprint-editor")?;
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    authoring::tests::tap(&ctx, &mut app, "Select")?;
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    let before = app
        .library
        .editor
        .draft
        .as_ref()
        .and_then(|d| match d {
            Draft::Footprint(f) => f.pads.get(1).map(|p| p.position),
            _ => None,
        })
        .ok_or("pad 2 missing from the default footprint")?;
    authoring::tests::library_world_drag(
        &ctx,
        &mut app,
        before,
        before.offset(Point::new(1.0, 0.0)),
    )?;
    let after_drag = app
        .library
        .editor
        .draft
        .as_ref()
        .and_then(|d| match d {
            Draft::Footprint(f) => f.pads.get(1).map(|p| p.position),
            _ => None,
        })
        .ok_or("draft lost after drag")?;
    assert!(
        (after_drag.x - before.x - 1.0).abs() < 1e-6,
        "pad 2 moves one 1.0 mm step on the 0.5 mm grid"
    );
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    {
        let session = shared.lock().map_err(|_| "session unavailable")?;
        let saved = &session.project.library.footprints[0].pads[1].position;
        assert!((saved.x - after_drag.x).abs() < 1e-6);
    }
    app.tool_call("undo", json!({}));
    let session = shared.lock().map_err(|_| "session unavailable")?;
    assert!(
        (session.project.library.footprints[0].pads[1].position.x - before.x).abs() < 1e-6,
        "undo puts pad 2 back where it started"
    );
    Ok(())
}

#[test]
fn a_newcomer_confirms_the_drawing_view_of_a_footprint() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("footprint-editor")?;
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    app.refresh_footprint_quality();
    assert!(
        app.library
            .quality
            .findings_for("NewFootprint")
            .iter()
            .any(|f| f.code == "lib_view_not_confirmed"),
        "a new footprint should warn that the drawing view is not confirmed"
    );
    type_into(
        &ctx,
        &mut app,
        "textinput:Source document",
        "Regulator datasheet",
    )?;
    type_into(&ctx, &mut app, "spinbutton:Source page", "3")?;
    tap_segment(&ctx, &mut app, "fp-drawing-view", 0.0, f32::INFINITY, 1, 3)?;
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    app.refresh_footprint_quality();
    assert!(
        app.library
            .quality
            .findings_for("NewFootprint")
            .iter()
            .all(|f| f.code != "lib_view_not_confirmed"),
        "top view and a page should clear the not confirmed finding"
    );
    Ok(())
}

#[test]
fn a_newcomer_gives_a_footprint_a_3d_box_body() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("footprint-editor")?;
    let box_body = |app: &App| -> Result<bool, String> {
        match app.library.editor.draft.as_ref() {
            Some(Draft::Footprint(f)) => Ok(f.box_body.is_some()),
            _ => Err("the footprint draft is missing".into()),
        }
    };
    assert!(
        !box_body(&app)?,
        "a new footprint starts without a box body"
    );
    authoring::tests::tap(&ctx, &mut app, "Box body")?;
    assert!(
        box_body(&app)?,
        "ticking Box body gives the footprint a 3D box body"
    );
    authoring::tests::tap(&ctx, &mut app, "Box body")?;
    assert!(
        !box_body(&app)?,
        "clearing Box body removes the 3D box body"
    );
    Ok(())
}

#[test]
fn a_newcomer_drags_a_drawing_shape_and_its_handle() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::clear_symbol_draft(&mut app);
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    authoring::tests::tap(&ctx, &mut app, "Draw rectangle")?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(-2.0, -1.0))?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(1.0, 1.0))?;
    let before = authoring::tests::draft_symbol(&app)?
        .graphics
        .iter()
        .find_map(|g| match &g.primitive {
            Graphic::Rectangle { start, end, .. } => Some((*start, *end)),
            _ => None,
        })
        .ok_or("rectangle missing from the draft")?;
    authoring::tests::tap(&ctx, &mut app, "Select")?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(-0.5, -1.0))?;
    authoring::tests::library_world_drag(
        &ctx,
        &mut app,
        Point::new(-0.5, -1.0),
        Point::new(0.5, 0.0),
    )?;
    let after_body = authoring::tests::draft_symbol(&app)?
        .graphics
        .iter()
        .find_map(|g| match &g.primitive {
            Graphic::Rectangle { start, end, .. } => Some((*start, *end)),
            _ => None,
        })
        .ok_or("rectangle missing after dragging the body")?;
    assert_eq!(
        after_body.0,
        before.0.offset(Point::new(1.0, 1.0)),
        "dragging the shape moves both corners together"
    );
    assert_eq!(
        after_body.1,
        before.1.offset(Point::new(1.0, 1.0)),
        "dragging the shape moves both corners together"
    );
    authoring::tests::library_world_drag(
        &ctx,
        &mut app,
        Point::new(after_body.1.x, after_body.1.y),
        Point::new(after_body.1.x + 1.0, after_body.1.y),
    )?;
    let after_handle = authoring::tests::draft_symbol(&app)?
        .graphics
        .iter()
        .find_map(|g| match &g.primitive {
            Graphic::Rectangle { start, end, .. } => Some((*start, *end)),
            _ => None,
        })
        .ok_or("rectangle missing after dragging a handle")?;
    assert_eq!(after_handle.0, after_body.0);
    assert_eq!(
        after_handle.1,
        after_body.1.offset(Point::new(1.0, 0.0)),
        "dragging the opposite-corner handle stretches the rectangle"
    );
    authoring::tests::library_world_drag(
        &ctx,
        &mut app,
        Point::new(-3.0, -2.0),
        Point::new(-2.0, -2.0),
    )?;
    let after_empty_drag = authoring::tests::draft_symbol(&app)?
        .graphics
        .iter()
        .find_map(|g| match &g.primitive {
            Graphic::Rectangle { start, end, .. } => Some((*start, *end)),
            _ => None,
        })
        .ok_or("rectangle missing after dragging from empty canvas")?;
    assert_eq!(
        after_empty_drag,
        (
            after_handle.0.offset(Point::new(1.0, 0.0)),
            after_handle.1.offset(Point::new(1.0, 0.0)),
        ),
        "dragging from empty canvas still moves the selected shape"
    );
    Ok(())
}

#[test]
fn a_newcomer_selects_a_pad_on_the_canvas_and_sees_its_fields() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("footprint-editor")?;
    app.preferences.reduced_motion = true;
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    authoring::tests::tap(&ctx, &mut app, "Select")?;
    let pad_pos = app
        .library
        .editor
        .draft
        .as_ref()
        .and_then(|d| match d {
            Draft::Footprint(f) => f.pads.first().map(|p| p.position),
            _ => None,
        })
        .ok_or("default footprint pad missing")?;
    authoring::tests::library_world_click(&ctx, &mut app, pad_pos)?;
    assert!(
        paints_text(&ctx, &mut app, "Copper size")?,
        "clicking a pad on the canvas opens its form fields without tapping the row"
    );
    let output = authoring::tests::frame(&ctx, &mut app, vec![]);
    assert!(
        output.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == "Pad 1 · Plated through-hole"
                && t.galley.job.sections.first().is_some_and(|x|
                    x.format.color == egui::Color32::from_rgb(255, 214, 102)))),
        "the selected pad's row is highlighted"
    );
    authoring::tests::tap(&ctx, &mut app, "Pad 1 · Plated through-hole")?;
    assert!(
        !paints_text(&ctx, &mut app, "Copper size")?,
        "tapping the row header collapses the canvas-revealed pad row"
    );
    Ok(())
}

#[test]
fn a_newcomer_draws_library_shapes_with_rubber_band_preview() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::clear_symbol_draft(&mut app);
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    authoring::tests::tap(&ctx, &mut app, "Draw line")?;
    let hover_baseline =
        authoring::tests::library_world_hover(&ctx, &mut app, Point::new(0.0, 0.0))?;
    let baseline = authoring::tests::library_canvas_line_segments(&app, &hover_baseline)?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(-2.0, 0.0))?;
    let hover_preview =
        authoring::tests::library_world_hover(&ctx, &mut app, Point::new(2.0, 0.0))?;
    let preview = authoring::tests::library_canvas_line_segments(&app, &hover_preview)?;
    assert!(
        preview > baseline,
        "the line tool paints a rubber-band preview before the second click"
    );
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(2.0, 0.0))?;
    let draft = authoring::tests::draft_symbol(&app)?;
    assert!(
        draft.graphics.iter().any(|g| matches!(
            g.primitive,
            Graphic::Line {
                start,
                end,
                ..
            } if start == Point::new(-2.0, 0.0) && end == Point::new(2.0, 0.0)
        )),
        "the second click commits the line"
    );
    authoring::tests::tap(&ctx, &mut app, "Draw circle")?;
    let hover_baseline =
        authoring::tests::library_world_hover(&ctx, &mut app, Point::new(0.0, -3.0))?;
    let baseline = authoring::tests::library_canvas_circle_strokes(&app, &hover_baseline)?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(0.0, -3.0))?;
    let hover_preview =
        authoring::tests::library_world_hover(&ctx, &mut app, Point::new(2.0, -3.0))?;
    let preview = authoring::tests::library_canvas_circle_strokes(&app, &hover_preview)?;
    assert!(
        preview > baseline,
        "the circle tool paints a rubber-band preview before the second click"
    );
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(2.0, -3.0))?;
    let draft = authoring::tests::draft_symbol(&app)?;
    assert!(
        draft_symbol_graphics(&draft).any(|g| matches!(
            g,
            Graphic::Circle { center, radius, .. }
                if *center == Point::new(0.0, -3.0) && (*radius - 2.0).abs() < 1e-6
        )),
        "two clicks commit a circle"
    );
    authoring::tests::tap(&ctx, &mut app, "Draw arc")?;
    let hover_baseline =
        authoring::tests::library_world_hover(&ctx, &mut app, Point::new(-3.0, 1.0))?;
    let baseline = authoring::tests::library_canvas_open_paths(&app, &hover_baseline)?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(-3.0, 1.0))?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(-1.0, 2.0))?;
    let hover_preview =
        authoring::tests::library_world_hover(&ctx, &mut app, Point::new(1.0, 1.0))?;
    let preview = authoring::tests::library_canvas_open_paths(&app, &hover_preview)?;
    assert!(
        preview > baseline,
        "the arc tool paints a path preview before the third click"
    );
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(1.0, 1.0))?;
    let draft = authoring::tests::draft_symbol(&app)?;
    assert!(
        draft_symbol_graphics(&draft).any(|g| matches!(
            g,
            Graphic::Arc {
                start,
                mid,
                end,
                ..
            } if *start == Point::new(-3.0, 1.0)
                && *mid == Point::new(-1.0, 2.0)
                && *end == Point::new(1.0, 1.0)
        )),
        "three clicks commit an arc with the chosen points"
    );
    authoring::tests::tap(&ctx, &mut app, "Draw polyline")?;
    let hover_baseline =
        authoring::tests::library_world_hover(&ctx, &mut app, Point::new(0.0, 3.0))?;
    let baseline = authoring::tests::library_canvas_open_paths(&app, &hover_baseline)?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(0.0, 3.0))?;
    let hover_preview =
        authoring::tests::library_world_hover(&ctx, &mut app, Point::new(2.0, 4.0))?;
    let preview = authoring::tests::library_canvas_open_paths(&app, &hover_preview)?;
    assert!(
        preview > baseline,
        "the polyline tool paints a path preview before the next click"
    );
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(2.0, 4.0))?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(-2.0, 4.0))?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(0.0, 3.0))?;
    let draft = authoring::tests::draft_symbol(&app)?;
    assert!(
        draft_symbol_graphics(&draft).any(|g| matches!(
            g,
            Graphic::Polyline { points, .. }
                if points.as_slice()
                    == [
                        Point::new(0.0, 3.0),
                        Point::new(2.0, 4.0),
                        Point::new(-2.0, 4.0),
                    ]
        )),
        "clicking the first point again closes the polyline"
    );
    Ok(())
}

fn draft_symbol_graphics(
    draft: &pcbcraft_library::SymbolDefinition,
) -> impl Iterator<Item = &Graphic> {
    draft.graphics.iter().map(|g| &g.primitive)
}

#[test]
fn a_newcomer_rotates_and_deletes_pins_and_pads_from_the_canvas() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::clear_symbol_draft(&mut app);
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    authoring::tests::tap(&ctx, &mut app, "Pin")?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(0.0, 0.0))?;
    authoring::tests::tap(&ctx, &mut app, "Select")?;
    authoring::tests::library_world_click(&ctx, &mut app, Point::new(0.0, 0.0))?;
    let angle_before = authoring::tests::draft_symbol(&app)?.pins[0].angle;
    authoring::tests::library_world_hover(&ctx, &mut app, Point::new(0.0, 0.0))?;
    key(&ctx, &mut app, egui::Key::R);
    let angle_after = authoring::tests::draft_symbol(&app)?.pins[0].angle;
    assert_eq!(
        angle_after,
        (angle_before + 90.0).rem_euclid(360.0),
        "R rotates the selected pin ninety degrees"
    );
    authoring::tests::library_world_hover(&ctx, &mut app, Point::new(0.0, 0.0))?;
    key(&ctx, &mut app, egui::Key::Delete);
    assert!(
        authoring::tests::draft_symbol(&app)?.pins.is_empty(),
        "Delete removes the selected pin"
    );
    let (_shared, mut app, ctx) = authoring::tests::editor("footprint-editor")?;
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    authoring::tests::tap(&ctx, &mut app, "Select")?;
    let pad_pos = app
        .library
        .editor
        .draft
        .as_ref()
        .and_then(|d| match d {
            Draft::Footprint(f) => f.pads.first().map(|p| p.position),
            _ => None,
        })
        .ok_or("pad missing")?;
    authoring::tests::library_world_click(&ctx, &mut app, pad_pos)?;
    authoring::tests::library_world_hover(&ctx, &mut app, pad_pos)?;
    let rot_before = match app.library.editor.draft.as_ref() {
        Some(Draft::Footprint(f)) => f.pads[0].rotation,
        _ => return Err("footprint draft missing".into()),
    };
    key(&ctx, &mut app, egui::Key::R);
    let rot_after = match app.library.editor.draft.as_ref() {
        Some(Draft::Footprint(f)) => f.pads[0].rotation,
        _ => return Err("footprint draft missing".into()),
    };
    assert_eq!(
        rot_after,
        (rot_before + 90.0).rem_euclid(360.0),
        "R rotates the selected pad ninety degrees"
    );
    let pads_before = match app.library.editor.draft.as_ref() {
        Some(Draft::Footprint(f)) => f.pads.len(),
        _ => return Err("footprint draft missing".into()),
    };
    authoring::tests::library_world_hover(&ctx, &mut app, pad_pos)?;
    key(&ctx, &mut app, egui::Key::Delete);
    let pads_after = match app.library.editor.draft.as_ref() {
        Some(Draft::Footprint(f)) => f.pads.len(),
        _ => return Err("footprint draft missing".into()),
    };
    assert_eq!(
        pads_after,
        pads_before.saturating_sub(1),
        "Delete removes the selected pad"
    );
    Ok(())
}

#[test]
fn a_newcomer_pans_zooms_and_fits_the_library_editor_canvas() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    let zoom_fit = app.library.editor.camera.zoom;
    let center_fit = app.library.editor.camera.center;
    authoring::tests::library_canvas_wheel(&ctx, &mut app, 12.0)?;
    assert!(
        (app.library.editor.camera.zoom - zoom_fit).abs() > 0.01,
        "scrolling over the canvas changes the zoom"
    );
    let rect = app.library.editor.canvas_rect.ok_or("canvas missing")?;
    authoring::tests::library_canvas_middle_drag(
        &ctx,
        &mut app,
        rect.center(),
        rect.center() + egui::vec2(40.0, -25.0),
    )?;
    assert!(
        (app.library.editor.camera.center.x - center_fit.x).abs() > 1e-6
            || (app.library.editor.camera.center.y - center_fit.y).abs() > 1e-6,
        "middle drag pans the canvas"
    );
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    assert!(
        (app.library.editor.camera.zoom - zoom_fit).abs() < 0.05,
        "Fit restores the fitted zoom after pan and scroll"
    );
    assert!(
        (app.library.editor.camera.center.x - center_fit.x).abs() < 1e-6
            && (app.library.editor.camera.center.y - center_fit.y).abs() < 1e-6,
        "Fit restores the view centre after a pan"
    );
    Ok(())
}

#[test]
fn library_editor_canvas_and_form_show_the_same_pin_position_after_drag() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::tap(&ctx, &mut app, "Fit")?;
    authoring::tests::tap(&ctx, &mut app, "Select")?;
    let start = authoring::tests::draft_symbol(&app)?.pins[0].position;
    let target = canvas::snap(start.offset(Point::new(1.0, 0.5)));
    authoring::tests::library_world_drag(&ctx, &mut app, start, target)?;
    let draft_pos = authoring::tests::draft_symbol(&app)?.pins[0].position;
    assert_eq!(draft_pos, target, "drag updates the draft pin position");
    authoring::tests::tap(&ctx, &mut app, "Pin 1 · unit 1")?;
    authoring::tests::frame(&ctx, &mut app, vec![]);
    let shown = authoring::tests::draft_symbol(&app)?.pins[0].position;
    assert_eq!(
        shown, draft_pos,
        "the form reads the same coordinates the canvas wrote"
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_qfn_from_its_datasheet_numbers() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences::default(),
        None,
        Some("footprint-editor"),
    );
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Generate footprint")?;
    assert!(
        paints_text(
            &ctx,
            &mut app,
            "Type the numbers from the package drawing in the datasheet. Dimensions are millimetres."
        )?,
        "the form tells a newcomer what to type"
    );
    // The datasheet says: 0.4 mm pitch, 48 pins, 6 by 7 mm body (not the wizard defaults).
    choose_combo_option(&ctx, &mut app, "combobox:Package family", "SOIC")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.library.editor.wizard.family, "soic",
        "picking SOIC from the list should change the package family"
    );
    assert!(
        paints_text(&ctx, &mut app, "Lead span")?,
        "SOIC shows the lead span field once it is selected"
    );
    choose_combo_option(&ctx, &mut app, "combobox:Package family", "QFN")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.library.editor.wizard.family, "qfn",
        "picking QFN from the list should change the package family back"
    );
    type_into(&ctx, &mut app, "textinput:Footprint name", "QFN48_6X7")?;
    type_into(&ctx, &mut app, "spinbutton:Pitch", "0.4")?;
    assert!(
        (app.library.editor.wizard.pitch - 0.4).abs() < 1e-6,
        "pitch should read 0.4 mm after typing it"
    );
    type_into(&ctx, &mut app, "spinbutton:Pins", "48")?;
    assert_eq!(
        app.library.editor.wizard.pin_count, 48,
        "pin count should read 48 after typing it"
    );
    type_into(&ctx, &mut app, "spinbutton:Body length", "6")?;
    assert!(
        (app.library.editor.wizard.body_length - 6.0).abs() < 1e-6,
        "body length should read 6 mm after typing it"
    );
    type_into(&ctx, &mut app, "spinbutton:Body width", "7")?;
    assert!(
        (app.library.editor.wizard.body_width - 7.0).abs() < 1e-6,
        "body width should read 7 mm after typing it"
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "49 pads, with a thermal pad")?,
        "the preview counts the pads and shows the thermal pad"
    );
    authoring::tests::tap(&ctx, &mut app, "Create footprint")?;
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    let session = shared.lock().map_err(|_| "session unavailable")?;
    let saved = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "QFN48_6X7")
        .ok_or("the library does not hold the new footprint")?;
    assert_eq!(saved.pads.len(), 49, "48 pins plus the thermal pad");
    assert!(saved.pads.iter().any(|p| p.number == "EP"));
    let pin = |n: &str| -> Result<&pcbcraft_library::FootprintPad, String> {
        saved
            .pads
            .iter()
            .find(|p| p.number == n)
            .ok_or_else(|| format!("pad {n} missing from the generated footprint"))
    };
    let pitch_y = (pin("2")?.position.y - pin("1")?.position.y).abs();
    assert!(
        (pitch_y - 0.4).abs() < 0.05,
        "adjacent pins on the left side should sit one pitch apart"
    );
    assert!(
        pin("13")?.position.y.abs() > pin("1")?.position.x.abs(),
        "a 6 by 7 mm body should put the row holding pin 13 farther out on y than pin 1 is on x"
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_an_msop_from_its_datasheet_numbers() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences::default(),
        None,
        Some("footprint-editor"),
    );
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Generate footprint")?;
    app.library.editor.wizard.family = "msop";
    app.library.editor.wizard.name = "MSOP10_3X3".into();
    app.library.editor.wizard.pitch = 0.5;
    app.library.editor.wizard.pin_count = 10;
    app.library.editor.wizard.body_length = 3.0;
    app.library.editor.wizard.body_width = 3.0;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "10 pads")?,
        "the preview counts the MSOP pads"
    );
    authoring::tests::tap(&ctx, &mut app, "Create footprint")?;
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    let session = shared.lock().map_err(|_| "session unavailable")?;
    let saved = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "MSOP10_3X3")
        .ok_or("the library does not hold the new MSOP footprint")?;
    assert_eq!(saved.pads.len(), 10, "MSOP has one pad per pin");
    Ok(())
}

#[test]
fn a_newcomer_types_the_lead_span_of_an_soic() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences::default(),
        None,
        Some("footprint-editor"),
    );
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Generate footprint")?;
    app.library.editor.wizard.family = "soic";
    app.library.editor.wizard.name = "SOIC8_WIDE_SPAN".into();
    app.library.editor.wizard.pitch = 1.27;
    app.library.editor.wizard.pin_count = 8;
    app.library.editor.wizard.body_length = 4.9;
    app.library.editor.wizard.body_width = 3.9;
    app.library.editor.wizard.row_spacing = 6.2;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Lead span")?,
        "the form asks for the lead span of a gull wing package"
    );
    authoring::tests::tap(&ctx, &mut app, "Create footprint")?;
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    let session = shared.lock().map_err(|_| "session unavailable")?;
    let first = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "SOIC8_WIDE_SPAN")
        .and_then(|f| f.pads.iter().find(|p| p.number == "1"))
        .ok_or("the library does not hold pad 1 of the new footprint")?;
    assert!(
        (first.position.x + 2.8).abs() < 0.005,
        "pad 1 follows the lead span that was typed"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_why_impossible_numbers_cannot_make_a_footprint() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared,
        Preferences::default(),
        None,
        Some("footprint-editor"),
    );
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Generate footprint")?;
    app.library.editor.wizard.pitch = 40.0;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(
            &ctx,
            &mut app,
            "pitch must be between 0.1 and 25.4 millimetres"
        )?,
        "a pitch that no package has is explained in plain words"
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_chamfered_pad_and_then_a_custom_pad() -> Result<(), String> {
    let (shared, mut app, ctx) = authoring::tests::editor("footprint-editor")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Pad 1 · Plated through-hole")?;
    authoring::tests::tap(&ctx, &mut app, "circle")?;
    authoring::tests::tap(&ctx, &mut app, "Chamfered")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Top left")?,
        "a chamfered pad offers its corners by name"
    );
    authoring::tests::tap(&ctx, &mut app, "Top right")?;
    let Some(authoring::Draft::Footprint(draft)) = app.library.editor.draft.clone() else {
        return Err("the footprint editor lost its draft".to_string());
    };
    let chamfer = draft.pads[0].chamfer.ok_or("the chamfer was not created")?;
    assert_eq!(draft.pads[0].shape, "chamfered");
    assert!(chamfer.corners.top_left && chamfer.corners.top_right);
    assert!(!chamfer.corners.bottom_left && !chamfer.corners.bottom_right);
    assert!(
        (chamfer.ratio - 0.25).abs() < 1e-9,
        "default cut is a quarter"
    );
    authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    {
        let session = shared.lock().map_err(|_| "session unavailable")?;
        let saved = &session.project.library.footprints[0].pads[0];
        assert_eq!(saved.shape, "chamfered", "the cut pad reaches the project");
        assert_eq!(saved.chamfer, Some(chamfer));
    }
    authoring::tests::tap(&ctx, &mut app, "Chamfered")?;
    authoring::tests::tap(&ctx, &mut app, "Custom polygon")?;
    authoring::tests::tap(&ctx, &mut app, "Add point")?;
    let Some(authoring::Draft::Footprint(draft)) = app.library.editor.draft.clone() else {
        return Err("the footprint editor lost its draft".to_string());
    };
    assert_eq!(draft.pads[0].shape, "custom");
    assert!(draft.pads[0].chamfer.is_none(), "the cuts go away");
    assert_eq!(
        draft.pads[0].polygon.len(),
        5,
        "four corners plus the added point"
    );
    Ok(())
}

fn editor_app(page: &str) -> (App, egui::Context) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, Some(page));
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (app, ctx)
}

fn symbol_draft(app: &App) -> Result<pcbcraft_library::SymbolDefinition, String> {
    authoring::tests::draft_symbol(app)
}

#[test]
fn a_newcomer_reads_short_labels_in_the_symbol_editor() -> Result<(), String> {
    let (mut app, ctx) = editor_app("symbol-editor");
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for label in ["Save", "Duplicate"] {
        assert!(
            paints_text(&ctx, &mut app, label)?,
            "the symbol editor shows the short label {label}"
        );
    }
    for old in ["Save symbol to project library", "Duplicate preview unit"] {
        assert!(
            !paints_text(&ctx, &mut app, old)?,
            "the old long label {old:?} should not appear"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_describes_a_new_symbol_in_every_box() -> Result<(), String> {
    let (mut app, ctx) = editor_app("symbol-editor");
    type_into(&ctx, &mut app, "textinput:Name", "Amplifier")?;
    type_into(&ctx, &mut app, "textinput:Reference prefix", "U")?;
    type_into(&ctx, &mut app, "textinput:Default value", "LM358")?;
    type_into(&ctx, &mut app, "textinput:Description", "Dual op amp")?;
    type_into(&ctx, &mut app, "textinput:Suggested footprint", "SOIC-8")?;
    type_into(&ctx, &mut app, "textinput:Set name", "Analog")?;
    let draft = symbol_draft(&app)?;
    assert_eq!(draft.name, "Amplifier", "the name is the one typed");
    assert_eq!(
        draft.reference, "U",
        "the reference prefix is the one typed"
    );
    assert_eq!(draft.value, "LM358", "the default value is the one typed");
    assert_eq!(
        draft.description, "Dual op amp",
        "the note is the one typed"
    );
    assert_eq!(draft.footprint, "SOIC-8", "the package is the one typed");
    assert_eq!(draft.set, "Analog", "the set is the one typed");
    Ok(())
}

#[test]
fn a_newcomer_adds_pins_and_shapes_to_a_symbol_and_makes_a_second_unit() -> Result<(), String> {
    let (mut app, ctx) = editor_app("symbol-editor");
    let pins = symbol_draft(&app)?.pins.len();
    tap_id(&ctx, &mut app, "button:Add pin")?;
    assert_eq!(
        symbol_draft(&app)?.pins.len(),
        pins + 1,
        "one click, one pin"
    );
    let shapes = symbol_draft(&app)?.graphics.len();
    for (index, button) in [
        "button:Line",
        "button:Rectangle",
        "button:Circle",
        "button:Arc",
        "button:Polyline",
    ]
    .into_iter()
    .enumerate()
    {
        tap_id(&ctx, &mut app, button)?;
        assert_eq!(
            symbol_draft(&app)?.graphics.len(),
            shapes + index + 1,
            "{button} adds one shape to the drawing"
        );
    }
    // Opening a pin or a shape shows its own fields.
    tap_id(&ctx, &mut app, "button:Pin # · unit #")?;
    tap_id(&ctx, &mut app, "button:Graphic # · unit #")?;
    tap_id(&ctx, &mut app, "button:Duplicate")?;
    assert!(
        symbol_draft(&app)?.pins.iter().any(|pin| pin.unit == 2),
        "the copy lives in a second unit"
    );
    Ok(())
}

#[test]
fn a_newcomer_hides_a_symbol_pin_from_the_schematic() -> Result<(), String> {
    let (mut app, ctx) = editor_app("symbol-editor");
    authoring::tests::clear_symbol_draft(&mut app);
    tap_id(&ctx, &mut app, "button:Add pin")?;
    tap_id(&ctx, &mut app, "button:Pin # · unit #")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let shown = |app: &App| -> Result<bool, String> {
        Ok(symbol_draft(app)?.pins.iter().all(|pin| pin.visible))
    };
    assert!(shown(&app)?, "a new pin is drawn");
    tap_id(&ctx, &mut app, "checkbox:Hide on the schematic")?;
    assert!(!shown(&app)?, "ticking the box hides the pin line");
    tap_id(&ctx, &mut app, "checkbox:Hide on the schematic")?;
    assert!(shown(&app)?, "unticking it draws the pin again");
    Ok(())
}

/// Click one entry of the pin form's style row by the words it shows.
fn pick_pin_style(ctx: &egui::Context, app: &mut App, style: &str) -> Result<(), String> {
    let found = ["selectable", "button", "radiobutton"]
        .iter()
        .any(|role| tap_id(ctx, app, &format!("{role}:{style}")).is_ok());
    if found {
        Ok(())
    } else {
        authoring::tests::tap(ctx, app, style)
    }
}

#[test]
fn a_newcomer_picks_how_a_symbol_pin_is_drawn() -> Result<(), String> {
    let (mut app, ctx) = editor_app("symbol-editor");
    tap_id(&ctx, &mut app, "button:Add pin")?;
    let count = |app: &App, style: &str| -> Result<usize, String> {
        Ok(symbol_draft(app)?
            .pins
            .iter()
            .filter(|pin| pin.graphical_style == style)
            .count())
    };
    let inverted = count(&app, "inverted")?;
    let clock = count(&app, "clock")?;
    tap_id(&ctx, &mut app, "button:Pin # · unit #")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text_tall(&ctx, &mut app, "Pin graphical style")?,
        "the open pin shows its drawing style row"
    );
    pick_pin_style(&ctx, &mut app, "inverted")?;
    assert_eq!(
        count(&app, "inverted")?,
        inverted + 1,
        "choosing Inverted marks the pin as drawn with an inversion circle"
    );
    pick_pin_style(&ctx, &mut app, "clock")?;
    assert_eq!(
        count(&app, "clock")?,
        clock + 1,
        "choosing Clock changes the same pin to a clock triangle"
    );
    assert_eq!(
        count(&app, "inverted")?,
        inverted,
        "the pin no longer carries the earlier style"
    );
    Ok(())
}

/// The closed outlines the last frame painted, as screen points.
fn painted_outlines(ctx: &egui::Context, app: &mut App) -> Vec<Vec<egui::Pos2>> {
    frame(ctx, app, vec![], egui::Modifiers::NONE)
        .shapes
        .into_iter()
        .filter_map(|clipped| match clipped.shape {
            egui::Shape::Path(path) if path.closed => Some(path.points),
            _ => None,
        })
        .collect()
}

#[test]
fn a_newcomer_marks_a_pin_as_a_clock() -> Result<(), String> {
    let (shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::clear_symbol_draft(&mut app);
    type_into(&ctx, &mut app, "textinput:Name", "Counter")?;
    for _ in 0..3 {
        tap_id(&ctx, &mut app, "button:Add pin")?;
    }
    // Three new pins share one spot; give the third its own so its wedge is its own.
    if let Some(Draft::Symbol(def)) = app.library.editor.draft.as_mut() {
        for (pin, y) in def.pins.iter_mut().zip([-2.54, 0.0, 2.54]) {
            pin.position.y = y;
        }
    }
    // Every open pin form has its own style row, so open only pin 3.
    authoring::tests::tap(&ctx, &mut app, "Pin 3 · unit 1")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    pick_pin_style(&ctx, &mut app, "clock")?;
    authoring::tests::tap(&ctx, &mut app, "Save")?;
    let pin = {
        let session = shared.lock().map_err(|_| "session unavailable")?;
        let saved = session
            .project
            .library
            .symbols
            .iter()
            .find(|s| s.name == "Counter")
            .ok_or("the symbol was not saved")?;
        saved
            .pins
            .iter()
            .find(|p| p.number == "3")
            .ok_or("pin 3 was not saved")?
            .clone()
    };
    assert_eq!(pin.graphical_style, "clock", "pin 3 is saved as a clock");
    let at = Point::new(20.0, 20.0);
    app.tool_call(
        "component.place_custom",
        json!({"name": "Counter", "position": at}),
    );
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let wedge = pin
        .decoration_paths()
        .into_iter()
        .next()
        .ok_or("a clock pin has a wedge")?;
    let expected: Vec<egui::Pos2> = wedge
        .iter()
        .map(|p| crate::e2e::modifiers::screen_of(&app, at.offset(*p)))
        .collect();
    let outlines = painted_outlines(&ctx, &mut app);
    assert!(
        outlines.iter().any(|points| {
            points.len() == expected.len()
                && points
                    .iter()
                    .zip(&expected)
                    .all(|(a, b)| a.distance(*b) < 0.5)
        }),
        "the schematic draws the clock wedge at pin 3: wanted {expected:?}, got {outlines:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_a_drawing_tool_in_the_symbol_editor() -> Result<(), String> {
    use crate::authoring::LibraryTool;
    let (mut app, ctx) = editor_app("symbol-editor");
    for (button, tool) in [
        ("button:Draw line", LibraryTool::Line),
        ("button:Draw circle", LibraryTool::Circle),
        ("button:Draw arc", LibraryTool::Arc),
        ("button:Draw polyline", LibraryTool::Polyline),
    ] {
        tap_id(&ctx, &mut app, button)?;
        assert!(
            app.library.editor.tool == tool,
            "{button} arms its drawing tool"
        );
    }
    tap_id(&ctx, &mut app, "button:Fit")?;
    assert!(
        app.library.editor.tool == LibraryTool::Polyline,
        "Fit zooms the canvas and leaves the chosen tool alone"
    );
    let before = symbol_draft(&app)?.graphics.len();
    tap_id(&ctx, &mut app, "button:Text")?;
    assert_eq!(
        symbol_draft(&app)?.graphics.len(),
        before + 1,
        "Text adds one text label to the symbol"
    );
    Ok(())
}

#[test]
fn a_newcomer_lays_out_a_footprint_with_pads_and_a_drawing() -> Result<(), String> {
    use crate::authoring::LibraryTool;
    let (mut app, ctx) = editor_app("footprint-editor");
    let pads = match &app.library.editor.draft {
        Some(Draft::Footprint(draft)) => draft.pads.len(),
        _ => return Err("the footprint editor starts with a draft".into()),
    };
    tap_id(&ctx, &mut app, "button:Add pad")?;
    let after = match &app.library.editor.draft {
        Some(Draft::Footprint(draft)) => draft.pads.len(),
        _ => return Err("the footprint draft vanished".into()),
    };
    assert_eq!(after, pads + 1, "one click, one pad");
    tap_id(&ctx, &mut app, "button:Pad")?;
    assert!(
        app.library.editor.tool == LibraryTool::Pad,
        "Pad arms the pad tool"
    );
    tap_id(&ctx, &mut app, "button:Pad # · Plated through-hole")?;
    tap_id(&ctx, &mut app, "button:Line")?;
    tap_id(&ctx, &mut app, "button:Graphic #")?;
    let shapes = match &app.library.editor.draft {
        Some(Draft::Footprint(draft)) => draft.graphics.len(),
        _ => 0,
    };
    assert!(shapes > 0, "the footprint now has a drawn shape to open");
    Ok(())
}

#[test]
fn a_newcomer_switches_between_the_library_and_the_editor() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.open_library_sources();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Library,
        "the Sources page is in the Library tab"
    );
    tap_id(&ctx, &mut app, "button:New symbol")?;
    assert!(
        matches!(app.library.editor.draft, Some(Draft::Symbol(_))),
        "New symbol starts a symbol draft"
    );
    assert_eq!(
        app.libws.page,
        library_workspace::Page::Edit,
        "New symbol opens the editor on the Edit page"
    );
    tap_id(&ctx, &mut app, "tab:Sources")?;
    assert_eq!(
        app.libws.page,
        library_workspace::Page::Sources,
        "the Sources tab comes back to browsing"
    );
    tap_id(&ctx, &mut app, "button:New footprint")?;
    assert!(
        matches!(app.library.editor.draft, Some(Draft::Footprint(_))),
        "New footprint starts a package draft"
    );
    tap_id(&ctx, &mut app, "tab:Sources")?;
    tap_id(&ctx, &mut app, "button:Built in parts")?;
    tap_id(&ctx, &mut app, "button:Original starter symbols")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Place in schematic >")?,
        "the starter symbols open with a button to place each one"
    );
    Ok(())
}

#[test]
fn a_newcomer_reaches_parts_and_sources_from_the_library_menu() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.region().left_tab = "library".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !scrolled_to_left(&ctx, &mut app, "Browse component libraries")?,
        "the parts list has no browse link"
    );
    for (item, page) in [
        ("Library sources", library_workspace::Page::Sources),
        ("Library parts", library_workspace::Page::Overview),
    ] {
        app.change_tab(Tab::Schematic);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::open_page(&ctx, &mut app, item)?;
        assert!(
            app.tab == Tab::Library && app.libws.page == page,
            "Library > {item} opens that page"
        );
    }
    app.change_tab(Tab::Schematic);
    app.run("view.library_sources", json!({}));
    assert!(
        app.tab == Tab::Library && app.libws.page == library_workspace::Page::Sources,
        "the command list opens Library sources too"
    );
    for command in ["view.library_sources", "view.library_parts"] {
        app.home_open = true;
        app.run(command, json!({}));
        assert!(
            !app.home_open,
            "{command} leaves the start screen, so its page is the one showing"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_exports_their_edited_part_to_a_file() -> Result<(), String> {
    let (shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::clear_symbol_draft(&mut app);
    type_into(&ctx, &mut app, "textinput:Name", "EditedExportSymbol")?;
    type_into(&ctx, &mut app, "textinput:Default value", "CustomValue")?;
    authoring::tests::tap(&ctx, &mut app, "Save")?;
    {
        let session = shared.lock().map_err(|_| "session unavailable")?;
        assert_eq!(session.project.library.symbols.len(), 1);
        assert_eq!(
            session.project.library.symbols[0].name, "EditedExportSymbol",
            "the edited symbol lives in the project library"
        );
    }
    authoring::tests::tap(&ctx, &mut app, "Sources")?;
    assert!(
        paints_text(&ctx, &mut app, "This project's definitions")?,
        "the project library list is on the Sources page"
    );
    let export_file = std::env::temp_dir().join(format!(
        "pcbcraft-newcomer-export-{}.kicad_sym",
        std::process::id()
    ));
    let export_path = export_file.to_string_lossy().into_owned();
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    assert!(app.chooser_open(), "Export opens the chooser");
    chooser_saves_export_file(
        &ctx,
        &mut app,
        export_file.parent().ok_or("export folder missing")?,
        export_file
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("export name missing")?,
    )?;
    assert!(
        export_file.exists(),
        "export wrote a symbol library file to the chosen path"
    );
    let mut fresh = pcbcraft_engine::Session::default();
    fresh
        .execute(
            "library.import_symbol_file",
            json!({"path": export_path}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let imported = fresh
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == "EditedExportSymbol")
        .ok_or("the exported symbol did not come back through import")?;
    assert_eq!(
        imported.value, "CustomValue",
        "import brings back the same default value"
    );
    let _ = std::fs::remove_file(&export_file);
    Ok(())
}

/// Fixture file inside the library crate's test fixtures.
fn library_fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../library/tests/fixtures")
        .join(name)
}

#[test]
fn a_newcomer_exports_a_part_with_unknown_nodes_and_loses_none_of_them() -> Result<(), String> {
    let (shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    {
        let mut session = shared.lock().map_err(|_| "session unavailable")?;
        session
            .execute(
                "library.import_symbol_file",
                json!({"path": library_fixture("unknown-nodes.kicad_sym").to_string_lossy()}),
                None,
            )
            .map_err(|e| e.to_string())?;
    }
    app.refresh();
    authoring::tests::tap(&ctx, &mut app, "Sources")?;
    // The page grows as the browser's folder read lands; type only once the
    // export box is painted and switched on.
    waits_for_sources(&ctx, &mut app)?;
    let export_file = std::env::temp_dir().join(format!(
        "pcbcraft-lossless-symbol-{}.kicad_sym",
        std::process::id()
    ));
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    chooser_saves_export_file(
        &ctx,
        &mut app,
        export_file.parent().ok_or("export folder missing")?,
        export_file
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("export name missing")?,
    )?;
    let text = std::fs::read_to_string(&export_file)
        .map_err(|e| format!("export wrote no symbol file: {e}"))?;
    let _ = std::fs::remove_file(&export_file);
    assert!(
        text.contains("(power_flag_hint yes)"),
        "the exported symbol file keeps the node the app does not edit: {text}"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_a_footprint_and_keeps_its_pad_details_and_extra_nodes() -> Result<(), String>
{
    let (shared, mut app, ctx) = authoring::tests::editor("footprint-editor")?;
    {
        let mut session = shared.lock().map_err(|_| "session unavailable")?;
        session
            .execute(
                "library.import_footprint_file",
                json!({"path": library_fixture("unknown-nodes.kicad_mod").to_string_lossy()}),
                None,
            )
            .map_err(|e| e.to_string())?;
    }
    app.refresh();
    authoring::tests::tap(&ctx, &mut app, "Sources")?;
    let folder = std::env::temp_dir().join(format!("pcbcraft-lossless-fp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    waits_for_sources(&ctx, &mut app)?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    assert!(app.chooser_open(), "Export opens the folder chooser");
    chooser_goes_to(&ctx, &mut app, &folder)?;
    tap_id(&ctx, &mut app, "button:Export to this folder")?;
    let text = std::fs::read_to_string(folder.join("UnknownNodes.kicad_mod"))
        .map_err(|e| format!("export wrote no footprint file: {e}"))?;
    let _ = std::fs::remove_dir_all(&folder);
    for needle in [
        "(private_layers \"In1.Cu\" \"In2.Cu\")",
        "(net_tie_pad_groups \"1, 2\")",
        "(thermal_bridge_angle 45)",
    ] {
        assert!(
            text.contains(needle),
            "the exported footprint lost {needle}"
        );
    }
    Ok(())
}

/// Draw frames until the collection browser has read its folders.
fn waits_for_collections(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    waits_for_library_read(ctx, app)
}

/// Draw frames until the Sources page has listed its sources.
fn waits_for_sources(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    let listed = waits_until(ctx, app, |app| {
        app.library.sources.is_some() && app.library.pending.is_none()
    });
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    if listed {
        Ok(())
    } else {
        Err("the sources were never listed".into())
    }
}

/// Keeps the folder list of a story away from the real user configuration:
/// the session reads and writes its settings in a folder of its own.
struct OwnSources {
    config: pcbcraft_engine::user_config::UserConfig,
    folder: std::path::PathBuf,
}

impl OwnSources {
    fn take(name: &str) -> Result<Self, String> {
        let (config, folder) = private_config(name)?;
        Ok(Self { config, folder })
    }
}

impl Drop for OwnSources {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn libraries_page(
    name: &str,
) -> Result<(OwnSources, pcbcraft_mcp::SharedSession, App, egui::Context), String> {
    let own = OwnSources::take(name)?;
    let shared = session_with(&own.config);
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    app.open_library_browse();
    waits_for_collections(&ctx, &mut app)?;
    Ok((own, shared, app, ctx))
}

#[test]
fn a_newcomer_adds_a_folder_picks_its_library_and_searches_it() -> Result<(), String> {
    let (_own, _shared, mut app, ctx) = libraries_page("browser")?;
    app.open_library_sources();
    let shelf = std::fs::canonicalize(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures"),
    )
    .map_err(|e| format!("fixture shelf missing: {e}"))?
    .to_string_lossy()
    .into_owned();
    tap_id(&ctx, &mut app, "button:Choose folder")?;
    type_into(&ctx, &mut app, "textinput:Folder path", &shelf)?;
    tap_id(&ctx, &mut app, "button:Go")?;
    tap_id(&ctx, &mut app, "button:Add this folder")?;
    let added = waits_until(&ctx, &mut app, |app| app.library.notice.contains("Added"));
    assert!(
        added,
        "adding the folder reports back: {}",
        app.library.notice
    );
    tap_id(&ctx, &mut app, "button:fixtures")?;
    waits_for_collections(&ctx, &mut app)?;
    let (added_path, collection_name) = app
        .library
        .catalog
        .as_ref()
        .and_then(|catalog| catalog.get("symbol_libraries"))
        .and_then(Value::as_array)
        .and_then(|libs| {
            libs.iter().find_map(|lib| {
                let path = lib.get("path").and_then(Value::as_str)?;
                if !path.starts_with(&shelf) || !path.contains("lm358.kicad_sym") {
                    return None;
                }
                let name = lib.get("name").and_then(Value::as_str)?.to_owned();
                Some((path.to_owned(), name))
            })
        })
        .ok_or("the lm358 collection from the added folder is missing from the list")?;
    assert!(
        !on_screen(&ctx, &mut app, "textinput:Library path"),
        "Sources shows no typed library path box"
    );
    tap_id(&ctx, &mut app, "combobox:Library source")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, &collection_name)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.library.path, added_path,
        "the path is the collection picked in the dropdown"
    );
    // Picking a collection starts a library search; controls stay off until it finishes.
    waits_for_collections(&ctx, &mut app)?;
    type_into(
        &ctx,
        &mut app,
        "textinput:Search names, descriptions, keywords",
        "a",
    )?;
    // Enter in the search box already searched; let that read finish before
    // pressing the button, which is switched off meanwhile.
    waits_for_collections(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Search")?;
    waits_for_collections(&ctx, &mut app)?;
    assert!(
        app.library.results.is_some() || !app.library.error.is_empty(),
        "the search answers in the list or in words"
    );
    tap_id(&ctx, &mut app, "button:Refresh folders")?;
    waits_for_collections(&ctx, &mut app)?;
    assert!(
        app.library.catalog.is_some(),
        "Refresh folders reads the collections again"
    );
    Ok(())
}

#[test]
fn a_newcomer_narrows_the_shown_library_entries_and_clears_the_filter() -> Result<(), String> {
    let (_own, _shared, mut app, ctx) = libraries_page("filter")?;
    type_into(&ctx, &mut app, "textinput:Filter shown results", "resistor")?;
    assert_eq!(
        app.library.filter, "resistor",
        "the filter keeps what was typed"
    );
    tap_id(&ctx, &mut app, "button:Clear filter")?;
    assert!(
        app.library.filter.is_empty(),
        "Clear filter empties the box"
    );
    Ok(())
}

/// A new empty folder under the temp folder, for a story that saves and picks files.
pub(super) fn story_folder(name: &str) -> Result<std::path::PathBuf, String> {
    let folder = std::env::temp_dir().join(format!("pcbcraft-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    Ok(folder)
}

/// Save an export file through the chooser in the folder shown.
fn chooser_saves_export_file(
    ctx: &egui::Context,
    app: &mut App,
    folder: &std::path::Path,
    filename: &str,
) -> Result<(), String> {
    chooser_goes_to(ctx, app, folder)?;
    type_into(ctx, app, "textinput:File name", filename)?;
    tap_id(ctx, app, "button:Export here")
}

/// The chooser window shows `folder`: type it into the path box and press Go.
pub(super) fn chooser_goes_to(
    ctx: &egui::Context,
    app: &mut App,
    folder: &std::path::Path,
) -> Result<(), String> {
    type_into(ctx, app, "textinput:Folder path", &folder.to_string_lossy())?;
    tap_id(ctx, app, "button:Go")
}

#[test]
fn a_newcomer_saves_a_collection_file_and_loads_it_back() -> Result<(), String> {
    let folder = story_folder("collection")?;
    let file = folder.join("library.pcbcraft-lib");
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences::default(),
        None,
        Some("symbol-editor"),
    );
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Save")?;
    tap_id(&ctx, &mut app, "tab:Sources")?;
    waits_for_sources(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Save library")?;
    assert!(app.chooser_open(), "Save library opens the chooser");
    chooser_goes_to(&ctx, &mut app, &folder)?;
    tap_id(&ctx, &mut app, "button:Save here")?;
    assert!(!app.chooser_open(), "the chooser closes after Save here");
    assert!(
        file.is_file(),
        "the collection file lands on disk: {}",
        app.message
    );
    let said = app.library.editor.notice.clone().unwrap_or_default();
    assert!(
        said.contains("Saved the project library"),
        "the page says so: {said}"
    );
    app.run("library.symbol.remove", json!({"name": "NewSymbol"}));
    tap_id(&ctx, &mut app, "button:Load library")?;
    assert!(app.chooser_open(), "Load library opens the chooser");
    chooser_goes_to(&ctx, &mut app, &folder)?;
    tap_id(&ctx, &mut app, "button:library.pcbcraft-lib")?;
    tap_id(&ctx, &mut app, "button:Load this file")?;
    let said = app.library.editor.notice.clone().unwrap_or_default();
    let session = shared.lock().map_err(|_| "session unavailable")?;
    assert_eq!(
        session.project.library.symbols.len(),
        1,
        "Load library brings the saved collection back: {said}"
    );
    drop(session);
    assert!(
        said.contains("Loaded library.pcbcraft-lib"),
        "the page says what loaded: {said}"
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

#[test]
fn a_newcomer_is_told_why_a_collection_file_would_not_load() -> Result<(), String> {
    let folder = story_folder("badcollection")?;
    std::fs::write(folder.join("broken.pcbcraft-lib"), "not a collection")
        .map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, Some("symbol-editor"));
    app.refresh();
    let ctx = egui::Context::default();
    tap_id(&ctx, &mut app, "tab:Sources")?;
    waits_for_sources(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Load library")?;
    chooser_goes_to(&ctx, &mut app, &folder)?;
    tap_id(&ctx, &mut app, "button:broken.pcbcraft-lib")?;
    tap_id(&ctx, &mut app, "button:Load this file")?;
    let said = app.library.editor.notice.clone().unwrap_or_default();
    assert!(
        said.contains("Could not load broken.pcbcraft-lib"),
        "a file that is not a collection gets a plain reason on the page: {said}"
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

#[test]
fn a_newcomer_cancels_the_chooser_and_nothing_changes() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, Some("symbol-editor"));
    app.refresh();
    let ctx = egui::Context::default();
    tap_id(&ctx, &mut app, "tab:Sources")?;
    waits_for_sources(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Load library")?;
    assert!(app.chooser_open());
    tap_id(&ctx, &mut app, "button:Cancel")?;
    assert!(!app.chooser_open(), "Cancel closes the chooser");
    assert!(
        app.library.editor.notice.is_none(),
        "Cancel says nothing and loads nothing"
    );
    Ok(())
}

#[test]
fn a_newcomer_closes_the_load_chooser_with_escape_from_the_path_field() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, Some("symbol-editor"));
    app.refresh();
    let ctx = egui::Context::default();
    tap_id(&ctx, &mut app, "tab:Sources")?;
    waits_for_sources(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Load library")?;
    assert!(
        app.chooser_open(),
        "Load library opens the chooser outside settings"
    );
    tap_id(&ctx, &mut app, "textinput:Folder path")?;
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Text("still-typing".to_owned())],
        egui::Modifiers::NONE,
    );
    key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        !app.chooser_open(),
        "Escape closes the Load chooser while the path field has focus"
    );
    assert!(
        app.library.editor.notice.is_none(),
        "Escape drops the pick and loads nothing"
    );
    assert!(
        !app.prefs_ui.open && !app.project_settings.open,
        "Escape on a standalone chooser does not open a settings dialog"
    );
    Ok(())
}

#[test]
fn a_newcomer_switches_the_collection_between_symbols_and_footprints_and_names_an_export_folder()
-> Result<(), String> {
    let (_own, _shared, mut app, ctx) = libraries_page("kinds")?;
    tap_id(&ctx, &mut app, "button:Footprints")?;
    tap_id(&ctx, &mut app, "button:Symbols")?;
    assert!(
        !on_screen(&ctx, &mut app, "textinput:Footprint export folder"),
        "Sources has no typed footprint export folder box"
    );
    Ok(())
}

#[test]
fn a_newcomer_cancels_a_symbol_export_chooser_without_writing() -> Result<(), String> {
    let (_shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::clear_symbol_draft(&mut app);
    type_into(&ctx, &mut app, "textinput:Name", "CancelExport")?;
    authoring::tests::tap(&ctx, &mut app, "Save")?;
    authoring::tests::tap(&ctx, &mut app, "Sources")?;
    waits_for_sources(&ctx, &mut app)?;
    let export_file = std::env::temp_dir().join(format!(
        "pcbcraft-cancel-export-{}.kicad_sym",
        std::process::id()
    ));
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    assert!(app.chooser_open(), "Export opens the chooser");
    chooser_goes_to(
        &ctx,
        &mut app,
        export_file.parent().ok_or("export folder missing")?,
    )?;
    type_into(
        &ctx,
        &mut app,
        "textinput:File name",
        export_file
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("export name missing")?,
    )?;
    tap_id(&ctx, &mut app, "button:Cancel")?;
    assert!(!app.chooser_open(), "Cancel closes the chooser");
    assert!(!export_file.exists(), "cancel left no export file on disk");
    Ok(())
}

#[test]
fn a_newcomer_exports_a_symbol_without_typing_a_path() -> Result<(), String> {
    let (shared, mut app, ctx) = authoring::tests::editor("symbol-editor")?;
    authoring::tests::clear_symbol_draft(&mut app);
    type_into(&ctx, &mut app, "textinput:Name", "ChooserExport")?;
    authoring::tests::tap(&ctx, &mut app, "Save")?;
    {
        let session = shared.lock().map_err(|_| "session unavailable")?;
        assert_eq!(session.project.library.symbols.len(), 1);
    }
    authoring::tests::tap(&ctx, &mut app, "Sources")?;
    waits_for_sources(&ctx, &mut app)?;
    assert!(
        !on_screen(&ctx, &mut app, "textinput:Symbol export file"),
        "Sources has no typed symbol export path box"
    );
    let export_file = std::env::temp_dir().join(format!(
        "pcbcraft-chooser-export-{}.kicad_sym",
        std::process::id()
    ));
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    chooser_saves_export_file(
        &ctx,
        &mut app,
        export_file.parent().ok_or("export folder missing")?,
        export_file
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("export name missing")?,
    )?;
    assert!(
        export_file.is_file(),
        "export wrote a symbol library file through the chooser"
    );
    let _ = std::fs::remove_file(&export_file);
    Ok(())
}

#[test]
fn a_newcomer_views_and_edits_a_3d_model_for_a_part_in_the_library() -> Result<(), String> {
    let (_own, _shared, mut app, ctx) = libraries_page("3d-model")?;
    // Create a footprint and save it to the project library.
    let mut fp = authoring::new_footprint();
    fp.name = "HasModel".into();
    app.tool_call("library.footprint.upsert", json!({"definition": fp}));
    // Set a 3D model on the footprint.
    app.tool_call(
        "library.footprint.set_model",
        json!({"name": "HasModel", "path": "wedge.gltf"}),
    );
    // Create a symbol with that footprint.
    let mut sym = authoring::new_symbol();
    sym.name = "Test part".into();
    sym.footprint = "HasModel".into();
    app.tool_call("library.symbol.upsert", json!({"definition": sym.clone()}));
    app.refresh();
    // Open the part in the library workspace.
    app.library_open_part(&ctx, &library_dock::Card::Project(Box::new(sym)));
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    // Navigate to the 3D model tab.
    tap_id(&ctx, &mut app, "tab:#D model")?;
    // Verify the 3D model transform panel shows.
    assert!(
        paints_text(&ctx, &mut app, "Model file")?,
        "the library preview shows the 3D model transform panel for footprints with models"
    );
    // Verify the model path is shown.
    assert!(
        paints_text(&ctx, &mut app, "wedge.gltf")?,
        "the model path appears in the preview"
    );
    // Verify the transform controls are present.
    assert!(
        paints_text(&ctx, &mut app, "Offset")?,
        "the model transform panel has offset controls"
    );
    assert!(
        paints_text(&ctx, &mut app, "Scale")?,
        "the model transform panel has scale controls"
    );
    assert!(
        paints_text(&ctx, &mut app, "Rotation")?,
        "the model transform panel has rotation controls"
    );
    Ok(())
}

#[test]
fn a_newcomer_publishes_a_part_and_installs_it_from_a_registry_folder() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![], none);
    let registry = std::env::temp_dir().join(format!("pcbcraft-registry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&registry);
    std::fs::create_dir_all(&registry).map_err(|e| e.to_string())?;
    let registry_path = registry.to_string_lossy().to_string();
    let files = serde_json::json!({
        "MyPart.kicad_sym": base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            "(kicad_symbol_lib version 20240108)(symbol MyPart (in_bom yes)(on_board yes))"
        )
    });
    let published = app.tool_call(
        "registry.publish",
        serde_json::json!({
            "registry": registry_path.clone(),
            "id": "my-part",
            "title": "My Part",
            "version": "1.0.0",
            "kind": "part",
            "tags": ["custom"],
            "files": files
        }),
    );
    assert!(published, "publishing to a local registry folder works");
    let dest = std::env::temp_dir().join(format!("pcbcraft-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dest);
    let installed = app.tool_call(
        "registry.install",
        serde_json::json!({
            "registry": registry_path.clone(),
            "id": "my-part",
            "version": "1.0.0",
            "dest": dest.to_string_lossy().to_string()
        }),
    );
    assert!(installed, "installing from a local registry folder works");
    let installed_file = dest.join("MyPart.kicad_sym");
    assert!(
        installed_file.is_file(),
        "the installed file exists on disk"
    );
    let _ = std::fs::remove_dir_all(&registry);
    let _ = std::fs::remove_dir_all(&dest);
    Ok(())
}

fn open_online_library(
    recorded: &str,
    sample_design: bool,
) -> Result<(pcbcraft_mcp::SharedSession, App, egui::Context), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    if sample_design {
        app.tool_call("sample_design", json!({}));
    }
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Turn on Open library")?;
    use_recorded_library(&mut app, recorded)?;
    Ok((shared, app, ctx))
}

fn wait_online_worker(ctx: &egui::Context, app: &mut App) {
    waits_until(ctx, app, |app| !app.dock_worker_busy());
}

const R_SMALL_CARD: &str = "button:R_Small, Open library \u{b7} CC-BY-SA #.#";

/// Import an open-library card from its context menu Import row.
fn import_open_library_card(
    ctx: &egui::Context,
    app: &mut App,
    card_gate_id: &str,
) -> Result<(), String> {
    pick_from_card_menu(ctx, app, card_gate_id, "button:Import")
}

/// Right-click a library card and press the row `row_gate_id` of its menu.
///
/// Only a control on the menu's own layer counts: the Library tab has an Import button of its
/// own, which acts on the part that is open there and not on this card.
fn pick_from_card_menu(
    ctx: &egui::Context,
    app: &mut App,
    card_gate_id: &str,
    row_gate_id: &str,
) -> Result<(), String> {
    let _tall = TallScope::enter();
    let pos = control_center(ctx, app, card_gate_id)?;
    right_click(ctx, app, pos);
    let row_pos = super::audit::controls(ctx, app)
        .into_iter()
        .filter(|c| {
            c.enabled
                && c.layer.order == egui::Order::Foreground
                && c.rect.height() >= 1.0
                && c.id.as_deref() == Some(row_gate_id)
        })
        .min_by(|a, b| {
            let da = (a.rect.center() - pos).length_sq();
            let db = (b.rect.center() - pos).length_sq();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|c| c.rect.center())
        .ok_or_else(|| format!("{row_gate_id} is not in the menu of {card_gate_id}"))?;
    tap_at(ctx, app, row_pos)
}

/// True when the card itself carries the Imported badge. Licence notices under the list also
/// start with that word, so only the exact badge text on the card's own row counts.
fn card_shows_imported(
    ctx: &egui::Context,
    app: &mut App,
    card_gate_id: &str,
) -> Result<bool, String> {
    const HALF_ROW: f32 = 48.0;
    let _tall = TallScope::enter();
    let card = control_center(ctx, app, card_gate_id)?;
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(output.shapes.iter().any(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            let badge = egui::Rect::from_min_size(text.pos, text.galley.size());
            text.galley.text() == "Imported"
                && shape.clip_rect.contains_rect(badge)
                && (badge.center().y - card.y).abs() < HALF_ROW
        } else {
            false
        }
    }))
}

/// Open the R_Small card in the Library tab and press the Import that acts on the open part.
///
/// Searches by the exact name: that tab lists footprints too, and "resistor" finds so many
/// of them that this card falls below the visible part of the list.
fn import_r_small_from_library_tab(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    app.change_tab(Tab::Library);
    app.region().left_tab = "library".to_owned();
    search_open_library(ctx, app, "R_Small")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let pos = control_center(ctx, app, R_SMALL_CARD)?;
    double_click_at(ctx, app, pos)?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    tap_library_workspace_import(ctx, app)?;
    wait_online_worker(ctx, app);
    Ok(())
}

fn search_open_library(ctx: &egui::Context, app: &mut App, query: &str) -> Result<(), String> {
    app.part_search = query.into();
    assert!(
        waits_until(ctx, app, |app| app.online_settled()),
        "the open library search should finish: {}",
        app.part_sources_state()
    );
    Ok(())
}

#[test]
fn a_newcomer_finds_a_resistor_online_and_places_it_on_the_layout() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("layout-resistor", false)?;
    let none = egui::Modifiers::NONE;
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    app.dock.hide_project = true;
    frame(&ctx, &mut app, vec![], none);
    search_open_library(&ctx, &mut app, "R_Small")?;
    frame(&ctx, &mut app, vec![], none);
    assert!(
        waits_for_text(&ctx, &mut app, "R_Small")?,
        "online cards show source and licence: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Open library")?,
        "the source name is on the card"
    );
    assert!(
        paints_text(&ctx, &mut app, "CC-BY-SA")?,
        "the licence is on the card"
    );
    let pos = control_center(
        &ctx,
        &mut app,
        "button:R_Small, Open library \u{b7} CC-BY-SA #.#",
    )?;
    double_click_at(&ctx, &mut app, pos)?;
    wait_online_worker(&ctx, &mut app);
    let session = shared.lock().map_err(|_| "session")?;
    assert_eq!(
        session.project.board.footprints.len(),
        1,
        "double click on the layout places the footprint: {}",
        app.message
    );
    assert_eq!(
        session.project.components.len(),
        1,
        "the schematic gains the part too"
    );
    Ok(())
}

#[test]
fn a_newcomer_clicks_an_online_card_three_times_quickly_and_gets_one_part() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("layout-triple-click", false)?;
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    app.dock.hide_project = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    search_open_library(&ctx, &mut app, "R_Small")?;
    let pos = control_center(&ctx, &mut app, R_SMALL_CARD)?;
    double_click_at(&ctx, &mut app, pos)?;
    tap_at(&ctx, &mut app, pos)?;
    wait_online_worker(&ctx, &mut app);
    let session = shared.lock().map_err(|_| "session")?;
    assert_eq!(
        session.project.board.footprints.len(),
        1,
        "three quick clicks on one card place one footprint: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_hovers_an_online_card_and_imports_it_with_its_button() -> Result<(), String> {
    let (_shared, mut app, ctx) = open_online_library("import-hover", false)?;
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.tooltip_grace_time = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    app.change_tab(Tab::Schematic);
    app.region().left_tab = "library".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    search_open_library(&ctx, &mut app, "R_Small")?;
    assert!(
        waits_for_text(&ctx, &mut app, "R_Small")?,
        "the online list answers: {}",
        app.message
    );
    let _tall = TallScope::enter();
    // The search of the installed libraries starts a moment after the typing, and its line above
    // the cards moves them. Point at a card only once the list stands still.
    assert!(
        waits_until(&ctx, &mut app, |app| app.dock_installed_settled()
            && !app.dock_online_picture_busy()),
        "the list should finish searching and loading its pictures"
    );
    let card = control_center(&ctx, &mut app, R_SMALL_CARD)?;
    let rest_on = |app: &mut App, pos: egui::Pos2| {
        frame(
            &ctx,
            app,
            vec![egui::Event::PointerMoved(pos)],
            egui::Modifiers::NONE,
        )
    };
    for _ in 0..2 {
        rest_on(&mut app, card);
    }
    let import_button = |app: &App| {
        super::audit::controls(&ctx, app)
            .into_iter()
            .find(|c| {
                c.enabled
                    && c.id
                        .as_deref()
                        .is_some_and(|id| id.starts_with("icon:library-card-import-"))
            })
            .ok_or("a card under the pointer shows its Import button")
    };
    let import = import_button(&app)?.rect.center();
    let hint_shown = (0..3).any(|_| {
        rest_on(&mut app, import).shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.text().starts_with("Copy this part's symbol"))
        })
    });
    assert!(hint_shown, "resting on Import explains what it copies");
    // A picture may arrive between press and release. The button must stay the same widget
    // with and without the spinner, or that click is lost.
    assert!(
        waits_until(&ctx, &mut app, |app| !app.dock_online_picture_busy()),
        "the pictures of the online cards should finish loading"
    );
    let with_picture = import_button(&app)?.widget;
    app.dock_forget_online_pictures();
    rest_on(&mut app, import);
    let loading = import_button(&app)?;
    assert_eq!(
        loading.widget, with_picture,
        "Import stays the same button while the card's picture loads"
    );
    let before = app.project.library.symbols.len();
    tap_at(&ctx, &mut app, loading.rect.center())?;
    wait_online_worker(&ctx, &mut app);
    assert_eq!(
        app.project.library.symbols.len(),
        before + 1,
        "Import adds the symbol to the project library: {}",
        app.message
    );
    assert!(
        app.project.components.is_empty(),
        "Import places nothing on the drawing"
    );
    Ok(())
}

#[test]
fn a_newcomer_imports_a_part_and_sees_where_its_licence_is_recorded() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("import-licence", false)?;
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(
        waits_for_text(&ctx, &mut app, "R_Small")?,
        "the online list answers: {}",
        app.message
    );
    let before: std::collections::BTreeSet<_> = app
        .project
        .library
        .symbols
        .iter()
        .map(|s| s.name.clone())
        .collect();
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    let added: Vec<_> = app
        .project
        .library
        .symbols
        .iter()
        .filter(|s| !before.contains(&s.name))
        .collect();
    assert_eq!(
        added.len(),
        1,
        "import adds one symbol to the project library"
    );
    assert_eq!(
        added[0].name, "R",
        "the R_Small online card imports the R symbol definition"
    );
    assert!(
        app.project
            .library
            .notices
            .iter()
            .any(|n| n.contains("CC-BY-SA")),
        "the licence is recorded with the part: {:?}",
        app.project.library.notices
    );
    app.part_search = "resistor".into();
    assert!(
        waits_until(&ctx, &mut app, |app| app.online_settled()),
        "the open library search should finish: {}",
        app.part_sources_state()
    );
    assert!(
        card_shows_imported(&ctx, &mut app, R_SMALL_CARD)?,
        "the card then shows Imported"
    );
    let _ = shared;
    Ok(())
}

#[test]
fn a_newcomer_works_offline_with_parts_already_imported() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("offline-import", false)?;
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    // Save the chip's folder listing while online, but not its file: asking the source
    // directly draws no card, and a drawn card would fetch the file for its picture.
    let source = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?;
    let chips = pcbcraft_library::sources::PartSource::search(source.as_ref(), "STM32F103R8")
        .map_err(|e| e.to_string())?;
    assert!(
        chips.iter().any(|p| p.mpn == "STM32F103R8Tx"),
        "the open library knows the chip while online"
    );
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let dir = std::env::temp_dir().join(format!(
        "pcbcraft-open-{}-offline-import",
        std::process::id()
    ));
    app.use_open_source(Box::new(sources::CacheOnly), Some(dir));
    app.part_sources_offline_for_test(flag.clone());
    app.part_search = "resistor".into();
    waits_until(&ctx, &mut app, |app| app.online_settled());
    assert!(
        on_screen(&ctx, &mut app, R_SMALL_CARD),
        "cached parts still list offline"
    );
    assert!(
        card_shows_imported(&ctx, &mut app, R_SMALL_CARD)?,
        "the cached card shows Imported after the first import"
    );
    import_r_small_from_library_tab(&ctx, &mut app)?;
    assert_eq!(
        app.message, "This part is already in the project library.",
        "re-importing from the Library tab says it is already in the library"
    );
    app.part_search = "zeppelin_nonexistent_xyz".into();
    waits_until(&ctx, &mut app, |app| app.online_settled());
    app.part_search = "STM32F103R8".into();
    waits_until(&ctx, &mut app, |app| app.online_settled());
    assert!(
        waits_for_text(&ctx, &mut app, "STM32F103R8Tx")?,
        "the offline cache should still list the STM32 part"
    );
    const STM32_CARD: &str = "button:STM#F#R#Tx, Open library \u{b7} CC-BY-SA #.#";
    import_open_library_card(&ctx, &mut app, STM32_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert_eq!(
        app.message,
        "no connection to the open library, and MCU_ST_STM32F1.kicad_symdir/STM32F103R8Tx.kicad_sym is not saved on this computer yet (Online parts are read from this computer only for now.)",
        "importing a part that is not cached offline reports the open-library offline error"
    );
    let _ = shared;
    Ok(())
}

#[test]
fn a_newcomer_keeps_both_when_a_part_name_is_taken() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("keep-both", false)?;
    let mut other = authoring::new_symbol();
    other.name = "R".into();
    other.pins = vec![];
    app.run("library.symbol.upsert", json!({"definition": other}));
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    assert!(
        !card_shows_imported(&ctx, &mut app, R_SMALL_CARD)?,
        "a different part with the same symbol name is not treated as imported"
    );
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert!(
        app.dock_import_conflict_open(),
        "a taken name opens the choice window"
    );
    tap_id(&ctx, &mut app, "button:Keep both")?;
    wait_online_worker(&ctx, &mut app);
    assert!(
        app.message.contains("R_2"),
        "the status line names the symbol the engine stored: {}",
        app.message
    );
    let names: Vec<_> = app
        .project
        .library
        .symbols
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert!(
        names.iter().any(|n| n == "R_2"),
        "keep both adds the part under a new name: {names:?}"
    );
    let count = app.project.library.symbols.len();
    import_r_small_from_library_tab(&ctx, &mut app)?;
    assert_eq!(
        app.message, "This part is already in the project library.",
        "a second import from the Library tab is idempotent"
    );
    assert_eq!(
        app.project.library.symbols.len(),
        count,
        "re-import does not add another symbol"
    );
    assert!(
        card_shows_imported(&ctx, &mut app, R_SMALL_CARD)?,
        "after keep both the online card shows Imported, not Not in project"
    );
    let _ = shared;
    Ok(())
}

#[test]
fn a_newcomer_is_asked_again_after_undoing_keep_both() -> Result<(), String> {
    let (_shared, mut app, ctx) = open_online_library("keep-both-undo", false)?;
    let mut other = authoring::new_symbol();
    other.name = "R".into();
    other.pins = vec![];
    app.run("library.symbol.upsert", json!({"definition": other}));
    let library_before = app.project.library.clone();
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    tap_id(&ctx, &mut app, "button:Keep both")?;
    assert_ne!(
        app.project.library, library_before,
        "keep both adds the part: {}",
        app.message
    );
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.library, library_before,
        "one undo takes the imported part out again"
    );
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert!(
        app.dock_import_conflict_open(),
        "the name is still taken, so the choice window opens again: {}",
        app.message
    );
    assert_eq!(
        app.project.library, library_before,
        "nothing is added before a choice is made"
    );
    Ok(())
}

#[test]
fn a_newcomer_replaces_a_part_when_importing_over_a_taken_name() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("replace-clash", false)?;
    let mut other = authoring::new_symbol();
    other.name = "R".into();
    other.description = "placeholder".into();
    other.pins = vec![];
    app.run("library.symbol.upsert", json!({"definition": other}));
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert!(app.dock_import_conflict_open());
    tap_id(&ctx, &mut app, "button:Replace")?;
    wait_online_worker(&ctx, &mut app);
    let r = app
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == "R")
        .ok_or("the library should still hold R")?;
    assert_ne!(
        r.description, "placeholder",
        "replace overwrites the existing symbol"
    );
    let _ = shared;
    Ok(())
}

#[test]
fn a_newcomer_sees_footprint_clash_copy_when_a_footprint_name_is_taken() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("footprint-clash", false)?;
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    let fp = app
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name.starts_with("R_"))
        .ok_or("import should add a resistor footprint")?
        .clone();
    let fp_name = fp.name.clone();
    let mut changed = fp;
    changed.description = "Different package".into();
    app.run("library.footprint.upsert", json!({"definition": changed}));
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert!(
        app.dock_import_conflict_open(),
        "a different footprint with the same name opens the choice window"
    );
    assert!(
        paints_text(&ctx, &mut app, "Another footprint")?,
        "the dialog names a footprint clash for {fp_name}"
    );
    tap_id(&ctx, &mut app, "button:Cancel")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let saved = app
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == fp_name)
        .ok_or("the footprint should stay in the library after cancel")?;
    assert_eq!(
        saved.description, "Different package",
        "cancel leaves the edited footprint in the library"
    );
    let _ = shared;
    Ok(())
}

#[test]
fn a_newcomer_replaces_a_footprint_when_import_clashes() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("footprint-clash-replace", false)?;
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    let fp = app
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name.starts_with("R_"))
        .ok_or("import should add a resistor footprint")?
        .clone();
    let fp_name = fp.name.clone();
    let mut changed = fp;
    changed.description = "Different package".into();
    app.run("library.footprint.upsert", json!({"definition": changed}));
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert!(app.dock_import_conflict_open());
    tap_id(&ctx, &mut app, "button:Replace")?;
    wait_online_worker(&ctx, &mut app);
    let saved = app
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == fp_name)
        .ok_or("the footprint name should stay after replace")?;
    assert_ne!(
        saved.description, "Different package",
        "replace overwrites the edited footprint"
    );
    let _ = shared;
    Ok(())
}

#[test]
fn a_newcomer_keeps_both_footprints_when_import_clashes() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("footprint-clash-keep", false)?;
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    let fp = app
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name.starts_with("R_"))
        .ok_or("import should add a resistor footprint")?
        .clone();
    let fp_name = fp.name.clone();
    let mut changed = fp;
    changed.description = "Different package".into();
    app.run("library.footprint.upsert", json!({"definition": changed}));
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert!(app.dock_import_conflict_open());
    tap_id(&ctx, &mut app, "button:Keep both")?;
    wait_online_worker(&ctx, &mut app);
    let kept = app
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == fp_name)
        .ok_or("the original footprint name should remain")?;
    assert_eq!(
        kept.description, "Different package",
        "keep both leaves the edited footprint alone"
    );
    assert!(
        app.project.library.footprints.len() >= 2,
        "keep both should add another footprint"
    );
    let sym = app
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == "R")
        .ok_or("the R symbol should remain")?;
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == sym.footprint),
        "the symbol should point at a stored footprint after keep both"
    );
    let _ = shared;
    Ok(())
}

#[test]
fn a_newcomer_places_an_imported_part_with_its_footprint() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("import-then-place", false)?;
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    let sym = app
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == "R")
        .ok_or("import should add the R symbol")?;
    let fp_name = sym.footprint.clone();
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == fp_name),
        "the symbol footprint field must name a stored footprint"
    );
    // Place on board is in a card's menu on the Layout tab only.
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    app.part_search.clear();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    pick_from_card_menu(
        &ctx,
        &mut app,
        "button:R, From this project",
        "button:Place on board",
    )?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let session = shared.lock().map_err(|_| "session")?;
    let c = session
        .project
        .components
        .last()
        .ok_or("placing from the project card should add a part")?;
    assert!(
        c.library_footprint.is_some(),
        "placing from the project card must attach the library footprint"
    );
    assert_eq!(session.project.board.footprints.len(), 1);
    Ok(())
}

#[test]
fn a_newcomer_imports_again_after_an_online_update_without_a_clash_window() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("import-after-update", false)?;
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert!(
        waits_until(&ctx, &mut app, |app| app.online_update_settled()),
        "the online update check should finish"
    );
    // The notice names the upstream file, R_Small, which is what the update check goes by.
    app.online_update_force_available("R_Small", "Device/R_Small");
    app.start_online_part_update(&ctx, "R_Small", None);
    assert!(
        app.dock_worker_busy(),
        "the update should fetch the part again: {}",
        app.message
    );
    wait_online_worker(&ctx, &mut app);
    // An imported card has no Import row, so the repeat import goes through the Library tab.
    import_r_small_from_library_tab(&ctx, &mut app)?;
    assert!(
        !app.dock_import_conflict_open(),
        "a repeat import after an update must not open the clash window: {}",
        app.message
    );
    assert_eq!(
        app.message, "This part is already in the project library.",
        "the repeat import finds the updated part in the library"
    );
    let _ = shared;
    Ok(())
}

#[test]
fn a_newcomer_cancels_import_when_a_part_name_is_taken() -> Result<(), String> {
    let (shared, mut app, ctx) = open_online_library("cancel-clash", false)?;
    let mut other = authoring::new_symbol();
    other.name = "R".into();
    other.description = "stays".into();
    other.pins = vec![];
    app.run("library.symbol.upsert", json!({"definition": other}));
    let library_before = app.project.library.clone();
    search_open_library(&ctx, &mut app, "resistor")?;
    assert!(waits_for_text(&ctx, &mut app, "R_Small")?);
    assert!(
        !card_shows_imported(&ctx, &mut app, R_SMALL_CARD)?,
        "the placeholder is not the same part as the online card"
    );
    import_open_library_card(&ctx, &mut app, R_SMALL_CARD)?;
    wait_online_worker(&ctx, &mut app);
    assert!(
        app.dock_import_conflict_open(),
        "a taken name opens the choice window: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "button:Cancel")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.library, library_before,
        "cancel leaves the project library unchanged"
    );
    let _ = shared;
    Ok(())
}
