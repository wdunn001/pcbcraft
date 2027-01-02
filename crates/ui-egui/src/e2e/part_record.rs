//! Stories for project-library part records: verification badge and Verify now.
use super::super::*;
use super::support::{
    frame, leftmost_painted_text_center_filtered, library_card_shows_text,
    library_card_text_rect_starting_with, painted_text_at_on_library_card, paints_text,
    paints_while_hovering, scrolled_to, show_tooltips_immediately, tap_at,
};
use super::workbench::{centre_of, settled};
use egui::Rect;
use pcbcraft_library::{
    LandPatternDensity, LandPatternParams, Model3dRef, ParamBody, PinKind, PinSpec, Requirement,
    generate_footprint, part_from_library_bundle,
};
use pcbcraft_mcp::SharedSession;
use serde_json::json;

pub(super) fn seed_soic8_part_record(
    shared: &SharedSession,
    mpn: &str,
    remove_pad_eight: bool,
    manufacturer: &str,
) -> Result<Id, String> {
    let p = LandPatternParams {
        name: "SOIC8".into(),
        pitch: 1.27,
        pin_count: 8,
        body_length: 4.9,
        body_width: 3.9,
        ..Default::default()
    };
    let mut footprint = generate_footprint("soic", LandPatternDensity::Nominal, &p)?;
    if remove_pad_eight {
        footprint.pads.retain(|pad| pad.number != "8");
    }
    let symbol = pcbcraft_library::SymbolDefinition {
        name: "U8".into(),
        reference: "U".into(),
        value: "TEST".into(),
        description: String::new(),
        keywords: String::new(),
        footprint: footprint.name.clone(),
        set: String::new(),
        pins: (1..=8)
            .map(|n| pcbcraft_library::SymbolPin {
                number: n.to_string(),
                name: format!("P{n}"),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                angle: 0.0,
                length: 2.54,
                electrical_type: "passive".into(),
                unit: 1,
                body_style: 1,
                graphical_style: "line".into(),
                visible: true,
            })
            .collect(),
        graphics: vec![],
        extends: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let (mut part, _) = part_from_library_bundle(
        1,
        symbol.clone(),
        footprint.clone(),
        manufacturer,
        mpn,
        "https://example.com/r.pdf",
        vec![],
    )?;
    part.mpn_source = pcbcraft_library::MpnSource::Library;
    part.pins = (1..=8)
        .map(|n| PinSpec {
            number: n.to_string(),
            name: format!("P{n}"),
            pads: vec![n.to_string()],
            kind: PinKind::Passive,
            library_type: "passive".into(),
            unit: None,
        })
        .collect();
    part.model3d = Some(Model3dRef::Parametric {
        body: ParamBody::from_key(&part.package_key, "ic"),
    });
    part.requirements.push(Requirement {
        kind: "decoupling".into(),
        detail: "100 nF on each supply".into(),
        source: "4".into(),
    });
    part.id = 0;
    let part_json = serde_json::to_value(&part).map_err(|e| e.to_string())?;
    let mut s = shared.lock().map_err(|_| "session lock".to_string())?;
    s.project.library.symbols.push(symbol);
    s.project.library.footprints.push(footprint);
    let out = s
        .execute("part.add", json!({"part": part_json}), None)
        .map_err(|e| e.to_string())?;
    let id = out
        .pointer("/result/id")
        .and_then(serde_json::Value::as_u64)
        .ok_or("part.add should return an id")?;
    Ok(id)
}

#[test]
fn a_newcomer_sees_why_a_part_is_not_verified() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-BAD", true, "TestMfg")?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "TEST-SOIC8-BAD")?,
        "the library lists the part record as a card"
    );
    assert!(
        paints_text(&ctx, &mut app, "Unverified")?,
        "the library card carries the unverified badge"
    );
    let card_tip = t!("part.record.unverified.tip");
    let pill_at = leftmost_painted_text_center_filtered(&ctx, &mut app, "Unverified", |c| {
        c.x > 120.0 && c.x < 720.0
    })?
    .ok_or("the library card should paint the Unverified pill")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, pill_at, &card_tip)?,
        "hovering the library card pill shows the same tip as the properties badge"
    );
    assert!(
        app.libws
            .compare_3d
            .has_mesh_for(&format!("part-record-3d|{part_id}")),
        "the library card draws a 3D thumbnail from the record's model"
    );
    app.library_open_part(&ctx, &library_dock::Card::Record(part_id));
    settled(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "Unverified")?,
        "properties name the unverified state"
    );
    assert!(
        scrolled_to(&ctx, &mut app, "Verify now")?,
        "Verify now stays visible in the aside"
    );
    let pad_reason = "pin 8 claims pad 8 which is not on footprint";
    assert!(
        !paints_text(&ctx, &mut app, pad_reason)?,
        "the pad mismatch stays hidden until Verify now runs"
    );
    let out = settled(&ctx, &mut app);
    let at = centre_of(&out, "Verify now", f32::MAX).ok_or("Verify now visible")?;
    for pressed in [true, false] {
        let event = egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = frame(&ctx, &mut app, vec![event], egui::Modifiers::NONE);
    }
    for _ in 0..32 {
        settled(&ctx, &mut app);
        if paints_text(&ctx, &mut app, pad_reason)? {
            return Ok(());
        }
    }
    Err("Verify now should name the pin missing its pad".into())
}

/// How many times `needle` is painted as one visible text shape this frame.
fn painted_count(ctx: &egui::Context, app: &mut App, needle: &str) -> usize {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    output
        .shapes
        .iter()
        .filter(|s| {
            let egui::Shape::Text(t) = &s.shape else {
                return false;
            };
            if t.galley.text() != needle {
                return false;
            }
            let center = t.pos + t.galley.size() / 2.0;
            s.clip_rect.contains(center)
        })
        .count()
}

/// How many named controls match `id` this frame.
fn control_count(ctx: &egui::Context, app: &App, id: &str) -> usize {
    super::audit::controls(ctx, app)
        .into_iter()
        .filter(|c| c.id.as_deref() == Some(id))
        .count()
}

fn set_library_aside_width(ctx: &egui::Context, width: f32) {
    let saved = egui::containers::panel::PanelState {
        outer_rect: Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 900.0)),
    };
    ctx.data_mut(|d| d.insert_persisted(egui::Id::new("left-aside-library"), saved));
}

/// Manufacturer long enough to wrap on a narrow library card text band.
fn long_part_record_manufacturer() -> &'static str {
    "Acme Semiconductor International with a long trading name"
}

/// Source line long enough to use the full text band beside the thumbnail at 320px aside.
fn long_part_record_source_line() -> String {
    format!(
        "{} · {}",
        t!("part.record.card.source"),
        "Stored in this design file with a deliberately long licence note so the accent source line fills the card before the verification pill"
    )
}

#[test]
fn a_newcomer_sees_maker_and_part_number_once_when_linked() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8", false, "TestMfg")?;
    app.refresh();
    let resistor = app
        .project
        .components
        .iter()
        .find(|c| c.reference.starts_with('R'))
        .map(|c| c.id)
        .ok_or("the practice design carries a resistor")?;
    assert!(
        app.tool_call(
            "part.attach",
            json!({"component": resistor, "part": part_id}),
        ),
        "linking should succeed: {}",
        app.message
    );
    app.change_tab(Tab::Pcb);
    app.select(Some(
        app.project
            .board
            .footprints
            .iter()
            .find(|f| f.component == resistor)
            .ok_or("the resistor has a footprint")?
            .id,
    ));
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    assert!(
        scrolled_to(&ctx, &mut app, "TestMfg")?,
        "maker from the part record should show in Properties: {}",
        app.message
    );
    assert_eq!(
        painted_count(&ctx, &mut app, "TestMfg"),
        1,
        "manufacturer from the record should paint once: {}",
        app.message
    );
    assert!(
        scrolled_to(&ctx, &mut app, "TEST-SOIC8")?,
        "part number from the part record should show in Properties: {}",
        app.message
    );
    assert_eq!(
        painted_count(&ctx, &mut app, "TEST-SOIC8"),
        1,
        "part number from the record should paint once: {}",
        app.message
    );
    assert_eq!(
        control_count(&ctx, &app, "textinput:Manufacturer"),
        0,
        "Sourcing should not repeat the maker field when linked"
    );
    assert_eq!(
        control_count(&ctx, &app, "textinput:Manufacturer part number"),
        0,
        "Sourcing should not repeat the part number field when linked"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_maker_and_part_number_once_on_a_linked_project_library_card()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8", false, "TestMfg")?;
    app.refresh();
    let at = app.schematic.center;
    app.run(
        "part.place",
        json!({
            "target": "schematic",
            "position": {"x": at.x, "y": at.y},
            "name": "U8"
        }),
    );
    app.refresh();
    let component = app
        .project
        .components
        .iter()
        .find(|c| {
            c.library_symbol
                .as_ref()
                .is_some_and(|s| s.definition.name == "U8")
        })
        .map(|c| c.id)
        .ok_or("U8 should be on the schematic")?;
    assert!(
        app.tool_call(
            "part.attach",
            json!({"component": component, "part": part_id}),
        ),
        "linking should succeed: {}",
        app.message
    );
    app.tool_call(
        "component.set_sourcing",
        json!({"id": component, "manufacturer": "CompMfg", "mpn": "COMP-1"}),
    );
    app.refresh();
    let sym = app
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == "U8")
        .cloned()
        .ok_or("the project library carries U8")?;
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    app.library_open_part(&ctx, &library_dock::Card::Project(Box::new(sym)));
    settled(&ctx, &mut app);
    assert_eq!(
        painted_count(&ctx, &mut app, "CompMfg"),
        1,
        "component maker should paint once in the Library Sourcing aside: {}",
        app.message
    );
    assert_eq!(
        painted_count(&ctx, &mut app, "COMP-1"),
        1,
        "component part number should paint once in the Library Sourcing aside: {}",
        app.message
    );
    assert_eq!(
        control_count(&ctx, &app, "textinput:Manufacturer"),
        1,
        "Sourcing should keep the maker field on a project library card"
    );
    assert_eq!(
        control_count(&ctx, &app, "textinput:Manufacturer part number"),
        1,
        "Sourcing should keep the part number field on a project library card"
    );
    Ok(())
}

#[test]
fn a_part_record_card_with_a_long_source_line_still_shows_its_verified_or_unverified_pill()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-LONG-SRC", true, "TestMfg")?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.set_part_record_card_source_for_test(part_id, long_part_record_source_line());
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    set_library_aside_width(&ctx, 320.0);
    settled(&ctx, &mut app);
    assert!(
        library_card_shows_text(&ctx, &mut app, "TEST-SOIC8-LONG-SRC", "Unverified"),
        "the verification pill stays visible on its card when the source line leaves no room beside it"
    );
    Ok(())
}

#[test]
fn hovering_the_wrapped_verification_pill_shows_the_matching_tooltip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-WRAP-TIP", true, "TestMfg")?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.set_part_record_card_source_for_test(part_id, long_part_record_source_line());
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    set_library_aside_width(&ctx, 320.0);
    settled(&ctx, &mut app);
    assert!(
        library_card_shows_text(&ctx, &mut app, "TEST-SOIC8-WRAP-TIP", "Unverified"),
        "the wrapped pill should paint inside its part record card"
    );
    let tip = t!("part.record.unverified.tip");
    let pill_at = leftmost_painted_text_center_filtered(&ctx, &mut app, "Unverified", |c| {
        c.x > 120.0 && c.x < 720.0
    })?
    .ok_or("the wrapped verification pill should paint on the library card")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, pill_at, &tip)?,
        "hovering the wrapped pill shows the verification tooltip"
    );
    Ok(())
}

#[test]
fn the_verification_pill_does_not_overlap_other_card_text_or_buttons_at_default_dock_width()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let part_id = seed_soic8_part_record(
        &shared,
        "TEST-SOIC8-LAYOUT",
        true,
        long_part_record_manufacturer(),
    )?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.set_part_record_card_source_for_test(part_id, long_part_record_source_line());
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    set_library_aside_width(&ctx, 320.0);
    settled(&ctx, &mut app);
    const CARD: &str = "TEST-SOIC8-LAYOUT";
    assert!(
        library_card_shows_text(&ctx, &mut app, CARD, "Unverified"),
        "the wrapped pill should stay inside the card clip"
    );
    let source_line =
        library_card_text_rect_starting_with(&ctx, &mut app, CARD, &t!("part.record.card.source"))
            .ok_or("the card should paint the part record source line")?;
    let pill_at = leftmost_painted_text_center_filtered(&ctx, &mut app, "Unverified", |c| {
        c.x > 120.0 && c.x < 720.0
    })?
    .ok_or("the wrapped verification pill should paint")?;
    assert!(
        pill_at.y >= source_line.bottom() + 2.0,
        "the pill should sit on its own row under the source line, not on top of it"
    );
    let used = painted_text_at_on_library_card(&ctx, &mut app, CARD, "Used 0")?
        .ok_or("the used count should paint on the same card")?;
    assert!(
        used.y >= pill_at.y + 4.0,
        "meta and used count should stay below the wrapped pill"
    );
    assert!(
        library_card_shows_text(&ctx, &mut app, CARD, "Used 0"),
        "the used count should be whole on the card, not cut off at its bottom edge"
    );
    Ok(())
}

/// Move the pointer onto a part record card so its hover actions paint.
fn hover_part_record_card(ctx: &egui::Context, app: &mut App, mpn: &str) -> Result<(), String> {
    let center = record_card_centre(ctx, app, mpn)?;
    for _ in 0..6 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(center)],
            egui::Modifiers::NONE,
        );
    }
    Ok(())
}

fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Centre of the painted card title for a part record row.
fn record_card_centre(ctx: &egui::Context, app: &mut App, mpn: &str) -> Result<egui::Pos2, String> {
    let output = settled(ctx, app);
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == mpn => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
        .ok_or_else(|| format!("no part record card called {mpn:?} is on screen"))
}

fn library_card_place_icon(app: &App, part_id: Id) -> Result<Rect, String> {
    let key = format!("part-record/{part_id}");
    let id = format!("library-card-place-{key}");
    app.icon_rects()
        .get(&id)
        .copied()
        .ok_or_else(|| format!("{id} is not on screen"))
}

#[test]
fn a_newcomer_clicks_place_on_a_part_record_library_card() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-PLACE-BTN", false, "TestMfg")?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Schematic);
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    let before = app.project.components.len();
    hover_part_record_card(&ctx, &mut app, "TEST-SOIC8-PLACE-BTN")?;
    settled(&ctx, &mut app);
    let place = library_card_place_icon(&app, part_id)?;
    tap_at(&ctx, &mut app, place.center())?;
    settled(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "the card Place button should add one component"
    );
    assert!(
        app.project
            .components
            .iter()
            .any(|c| c.part == Some(part_id)),
        "the placed part should link to the library record"
    );
    Ok(())
}

#[test]
fn a_newcomer_double_clicks_a_part_record_card_to_place_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-DBL", false, "TestMfg")?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Schematic);
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    let before = app.project.components.len();
    let card = record_card_centre(&ctx, &mut app, "TEST-SOIC8-DBL")?;
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![egui::Event::PointerMoved(card)], none);
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![pointer_button(card, true)], none);
        frame(&ctx, &mut app, vec![pointer_button(card, false)], none);
    }
    frame(&ctx, &mut app, vec![], none);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "a double click on a part record card places one part: {}",
        app.message
    );
    assert!(
        app.project
            .components
            .iter()
            .any(|c| c.part == Some(part_id)),
        "the placed part should link to the library record"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_part_record_from_its_library_card() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-PLACE", false, "TestMfg")?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Schematic);
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    let before = app.project.components.len();
    app.dock_place_card(&ctx, &library_dock::Card::Record(part_id));
    settled(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "place on schematic should add one component"
    );
    let placed = app
        .project
        .components
        .iter()
        .find(|c| c.part == Some(part_id))
        .ok_or("the new part should link to the library record")?;
    assert_eq!(
        placed.value, "TEST-SOIC8-PLACE",
        "the placed part carries the record MPN"
    );
    Ok(())
}

#[test]
fn a_newcomer_with_a_narrow_library_sees_the_pill_and_the_used_count_on_one_card()
-> Result<(), String> {
    const CARD: &str = "TEST-R8";
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    seed_soic8_part_record(&shared, CARD, true, long_part_record_manufacturer())?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    set_library_aside_width(&ctx, 240.0);
    settled(&ctx, &mut app);
    assert!(
        library_card_shows_text(&ctx, &mut app, CARD, "Unverified"),
        "the narrowest library still shows whether the part is verified"
    );
    assert!(
        library_card_shows_text(&ctx, &mut app, CARD, "Used 0"),
        "a long manufacturer name does not push the used count off the narrow card"
    );
    Ok(())
}

#[test]
fn a_test_covers_a_source_line_too_long_for_the_pill_to_fit_beside_it() -> Result<(), String> {
    a_part_record_card_with_a_long_source_line_still_shows_its_verified_or_unverified_pill()
}

#[test]
fn a_newcomer_hovers_the_verification_pill_without_the_pick_tooltip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let _part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-PILL", true, "TestMfg")?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    show_tooltips_immediately(&ctx);
    settled(&ctx, &mut app);
    let mpn = "TEST-SOIC8-PILL";
    assert!(
        paints_text(&ctx, &mut app, mpn)?,
        "the library lists the part record as a card"
    );
    let card_tip = t!("part.record.unverified.tip");
    let pick_tip = t!("library.dock.pick.tip");
    let pill_at = leftmost_painted_text_center_filtered(&ctx, &mut app, "Unverified", |c| {
        c.x > 120.0 && c.x < 720.0
    })?
    .ok_or("the library card should paint the Unverified pill")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, pill_at, &card_tip)?,
        "hovering the verification pill shows its own tooltip"
    );
    assert!(
        !paints_while_hovering(&ctx, &mut app, pill_at, &pick_tip)?,
        "hovering the verification pill must not paint the card pick tooltip"
    );
    let title_at =
        leftmost_painted_text_center_filtered(&ctx, &mut app, mpn, |c| c.x > 120.0 && c.x < 720.0)?
            .ok_or("the library card should paint the part title")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, title_at, &pick_tip)?,
        "hovering elsewhere on the card still shows the pick tooltip"
    );
    Ok(())
}

#[test]
fn a_newcomer_hovers_the_verified_pill_on_a_part_record_card() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-VERIFIED", false, "TestMfg")?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.run("part.verify", json!({"id": part_id}));
    app.refresh();
    assert!(
        app.project
            .library
            .parts
            .iter()
            .find(|p| p.id == part_id)
            .is_some_and(|p| p.verification.verified),
        "part.verify should mark the record verified: {}",
        app.message
    );
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    show_tooltips_immediately(&ctx);
    settled(&ctx, &mut app);
    const MPN: &str = "TEST-SOIC8-VERIFIED";
    assert!(
        paints_text(&ctx, &mut app, MPN)?,
        "the library lists the verified part record as a card"
    );
    assert!(
        paints_text(&ctx, &mut app, "Verified")?,
        "the library card carries the verified badge"
    );
    let verified_tip = t!("part.record.verified.tip");
    let unverified_tip = t!("part.record.unverified.tip");
    let pill_at = leftmost_painted_text_center_filtered(&ctx, &mut app, "Verified", |c| {
        c.x > 120.0 && c.x < 720.0
    })?
    .ok_or("the library card should paint the Verified pill")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, pill_at, &verified_tip)?,
        "hovering the verified pill shows the verified tooltip"
    );
    assert!(
        !paints_while_hovering(&ctx, &mut app, pill_at, &unverified_tip)?,
        "hovering the verified pill must not paint the unverified tooltip"
    );
    Ok(())
}
