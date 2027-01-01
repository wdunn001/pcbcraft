//! Stories for project-library part records: verification badge and Verify now.
use super::super::*;
use super::support::{
    create_app, frame, leftmost_painted_text_center_filtered, paints_text, paints_while_hovering,
    scrolled_to, show_tooltips_immediately,
};
use super::workbench::{centre_of, settled};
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
        "TestMfg",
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
    let part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-BAD", true)?;
    let mut app = create_app(shared, Preferences::default(), None, None);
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

#[test]
fn a_newcomer_hovers_the_verification_pill_without_the_pick_tooltip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let _part_id = seed_soic8_part_record(&shared, "TEST-SOIC8-PILL", true)?;
    let mut app = create_app(shared, Preferences::default(), None, None);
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
