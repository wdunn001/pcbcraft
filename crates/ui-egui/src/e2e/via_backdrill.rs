//! End-to-end stories for via back-drill: stub readout in the project unit, drill table
//! rows, and warning colour when the stack leaves too much barrel. Each `a_newcomer_*` test
//! drives the real window like a first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
//! - crates/ui-egui/src/authoring.rs (`authoring::tests::tap`)
use super::super::*;
use super::support::*;

/// Six copper layers with prepreg gaps so the stub readout has a stack distance.
fn six_layer_stack(app: &mut App) {
    for n in 0..6 {
        let name = match n {
            0 => "F.Cu".to_string(),
            5 => "B.Cu".to_string(),
            k => format!("In{k}.Cu"),
        };
        app.tool_call(
            "board.set_layer_record",
            json!({"name": name, "kind": "copper", "thickness": 0.035}),
        );
        if n < 5 {
            app.tool_call(
                "board.set_layer_record",
                json!({"name": format!("Prepreg{n}"), "kind": "prepreg", "thickness": 0.2}),
            );
        }
    }
}

fn place_via_and_enable_backdrill_from_bottom(
    mut app: &mut App,
    ctx: &egui::Context,
) -> Result<(pcbcraft_doc::Id, pcbcraft_doc::BackDrill), String> {
    six_layer_stack(app);
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice design should have a net")?;
    app.tool_call(
        "via.place",
        json!({"net": net, "position": {"x": 12.0, "y": 12.0}, "diameter": 0.7, "drill": 0.3}),
    );
    let via = app
        .project
        .board
        .vias
        .last()
        .map(|v| v.id)
        .ok_or("the via should be on the board")?;
    app.select(Some(via));
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Off")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "From the bottom")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let spec = app
        .project
        .board
        .vias
        .iter()
        .find(|v| v.id == via)
        .and_then(|v| v.backdrill)
        .ok_or_else(|| format!("choosing a start records a back-drill: {}", app.message))?;
    Ok((via, spec))
}

fn stub_left_label(app: &App, stub_mm: f64) -> String {
    let length = pcbcraft_text::format_length_mm(stub_mm, &app.project.unit);
    app.catalog
        .format("via_backdrill.left", &[("length", length.as_str())])
}

fn stub_left_text_color(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
) -> Result<Option<egui::Color32>, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(output.shapes.iter().find_map(|clipped| {
        if let egui::Shape::Text(t) = &clipped.shape
            && t.galley.text() == label
        {
            return Some(t.override_text_color.unwrap_or(t.fallback_color));
        }
        None
    }))
}

#[test]
fn a_newcomer_backdrills_a_via_and_sees_it_in_the_drill_table() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    let (via, spec) = place_via_and_enable_backdrill_from_bottom(&mut app, &ctx)?;
    assert_eq!(spec.from, pcbcraft_doc::BackDrillFrom::Bottom);
    assert!(
        spec.diameter > 0.3,
        "the new drill is larger than the via hole"
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to(&ctx, &mut app, "Stub left")?,
        "the pane says how much stub is left: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "tab:Manufacture")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Back-drill")?,
        "the drill table lists the back-drill: {}",
        app.message
    );
    let rows = pcbcraft_io::drill_table(&app.project)?;
    assert!(
        rows.iter()
            .any(|r| r.function == pcbcraft_io::DrillFunction::BackDrill && r.count == 1),
        "one back-drill row: {rows:?}"
    );
    let _ = via;
    Ok(())
}

#[test]
fn in_a_mil_project_stub_left_readout_shows_mil() -> Result<(), String> {
    let mut app = super::workbench::fresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call("project.set_unit", json!({"unit": "mil"}));
    let ctx = egui::Context::default();
    let (via_id, spec) = place_via_and_enable_backdrill_from_bottom(&mut app, &ctx)?;
    let via = app
        .project
        .board
        .vias
        .iter()
        .find(|v| v.id == via_id)
        .ok_or("via")?;
    let stub_mm = app
        .project
        .backdrill_stub(via, &spec)
        .ok_or("stack should yield a stub length")?;
    let label = stub_left_label(&app, stub_mm);
    assert!(
        label.contains("mil"),
        "the readout should name mils: {label}"
    );
    assert!(
        paints_text(&ctx, &mut app, &label)?,
        "the pane should paint the stub readout: {}",
        app.message
    );
    Ok(())
}

#[test]
fn in_an_mm_project_stub_left_readout_shows_mm() -> Result<(), String> {
    let mut app = super::workbench::fresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call("project.set_unit", json!({"unit": "mm"}));
    let ctx = egui::Context::default();
    let (via_id, spec) = place_via_and_enable_backdrill_from_bottom(&mut app, &ctx)?;
    let via = app
        .project
        .board
        .vias
        .iter()
        .find(|v| v.id == via_id)
        .ok_or("via")?;
    let stub_mm = app
        .project
        .backdrill_stub(via, &spec)
        .ok_or("stack should yield a stub length")?;
    let label = stub_left_label(&app, stub_mm);
    assert!(
        label.contains("mm"),
        "the readout should name millimetres: {label}"
    );
    assert!(
        paints_text(&ctx, &mut app, &label)?,
        "the pane should paint the stub readout: {}",
        app.message
    );
    Ok(())
}

#[test]
fn in_an_inch_project_stub_left_readout_shows_inches_with_enough_precision() -> Result<(), String> {
    use pcbcraft_doc::LayerRecord;
    let mut app = super::workbench::fresh();
    app.tool_call("sample_design", json!({}));
    app.project.board.layer_records = vec![
        LayerRecord {
            name: "F.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            ..Default::default()
        },
        LayerRecord {
            name: "Core".into(),
            kind: "prepreg".into(),
            thickness: 0.127,
            ..Default::default()
        },
        LayerRecord {
            name: "B.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            ..Default::default()
        },
    ];
    app.tool_call("project.set_unit", json!({"unit": "inch"}));
    let net = app.project.nets.first().map(|n| n.id).ok_or("net")?;
    app.tool_call(
        "via.place",
        json!({"net": net, "position": {"x": 12.0, "y": 12.0}, "diameter": 0.7, "drill": 0.3}),
    );
    let via_id = app.project.board.vias.last().map(|v| v.id).ok_or("via")?;
    app.select(Some(via_id));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Off")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "From the bottom")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let via = app
        .project
        .board
        .vias
        .iter()
        .find(|v| v.id == via_id)
        .ok_or("via")?;
    let spec = via.backdrill.ok_or("back-drill should be on")?;
    let stub_mm = app.project.backdrill_stub(via, &spec).ok_or("stub")?;
    assert!(
        (stub_mm - 0.127).abs() < 1e-6,
        "the thin core should leave a 0.127 mm stub, got {stub_mm}"
    );
    let label = stub_left_label(&app, stub_mm);
    assert_eq!(
        label,
        app.catalog.format(
            "via_backdrill.left",
            &[(
                "length",
                pcbcraft_text::format_length_mm(stub_mm, "inch").as_str()
            )]
        ),
        "the readout should match the inch formatter"
    );
    assert!(
        label.contains("0.00500"),
        "a 0.127 mm stub should not read as zero inches: {label}"
    );
    assert!(
        paints_text(&ctx, &mut app, &label)?,
        "the pane should paint the stub readout: {}",
        app.message
    );
    Ok(())
}

#[test]
fn stub_over_limit_still_shows_warning_colour() -> Result<(), String> {
    let mut app = super::workbench::fresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    let (via_id, spec) = place_via_and_enable_backdrill_from_bottom(&mut app, &ctx)?;
    let via = app
        .project
        .board
        .vias
        .iter()
        .find(|v| v.id == via_id)
        .ok_or("via")?;
    let stub_mm = app.project.backdrill_stub(via, &spec).ok_or("stub")?;
    app.tool_call(
        "via.set_backdrill",
        json!({
            "id": via_id,
            "from": "bottom",
            "must_not_cut": app.project.layer_name(spec.must_not_cut),
            "max_stub": stub_mm * 0.5,
            "diameter": spec.diameter,
        }),
    );
    app.refresh();
    app.select(Some(via_id));
    let label = stub_left_label(&app, stub_mm);
    let warn = stub_left_text_color(&ctx, &mut app, &label)?
        .ok_or_else(|| format!("stub readout should paint: {label}"))?;
    let want = crate::theme::tokens(&ctx).gold;
    assert_eq!(
        warn, want,
        "an over-limit stub should use the warning colour"
    );
    Ok(())
}
