//! Standards-rule coverage for footprint and symbol checkers.
use pcbcraft_geom::Point;
use pcbcraft_library::{
    FootprintDefinition, FootprintDrawingSource, FootprintDrawingView, FootprintPad, Graphic,
    LandPatternDensity, LandPatternParams, Model3D, SymbolDefinition, SymbolPin, builtin_ids,
    check_footprint, check_footprint_drawing_view, check_symbol, generate_builtin_part,
    generate_footprint, load_builtin, read_footprint,
};

fn smd_pad(number: &str, x: f64, y: f64) -> FootprintPad {
    FootprintPad {
        number: number.into(),
        pad_type: "smd".into(),
        shape: "rect".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(1.0, 1.0),
        layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn bare_footprint(pads: Vec<FootprintPad>, graphics: Vec<Graphic>) -> FootprintDefinition {
    FootprintDefinition {
        name: "RESC2012X70N".into(),
        description: String::new(),
        keywords: String::new(),
        pads,
        graphics,
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    }
}

fn has_code(findings: &[pcbcraft_library::FootprintFinding], code: &str) -> bool {
    findings.iter().any(|f| f.code == code)
}

#[test]
fn pad_number_gap_is_reported() {
    let def = bare_footprint(
        vec![smd_pad("1", -1.0, 0.0), smd_pad("3", 1.0, 0.0)],
        vec![],
    );
    assert!(has_code(&check_footprint(&def), "lib_pad_number_missing"));
}

#[test]
fn courtyard_off_grid_is_reported() {
    let def = bare_footprint(
        vec![smd_pad("1", 0.0, 0.0)],
        vec![Graphic::Rectangle {
            start: Point::new(-1.001, -1.0),
            end: Point::new(1.0, 1.0),
            width: 0.12,
            fill: "none".into(),
            layer: "pcbcraft.courtyard".into(),
        }],
    );
    assert!(has_code(&check_footprint(&def), "lib_courtyard_off_grid"));
}

#[test]
fn smd_missing_paste_is_reported() {
    let mut pad = smd_pad("1", 0.0, 0.0);
    pad.layers = vec!["F.Cu".into(), "F.Mask".into()];
    let def = bare_footprint(vec![pad], vec![]);
    assert!(has_code(
        &check_footprint(&def),
        "lib_smd_pad_missing_mask_or_paste"
    ));
}

#[test]
fn npth_with_copper_is_reported() {
    let mut pad = smd_pad("1", 0.0, 0.0);
    pad.pad_type = "np_thru_hole".into();
    let def = bare_footprint(vec![pad], vec![]);
    assert!(has_code(&check_footprint(&def), "lib_npth_has_copper"));
}

#[test]
fn symbol_duplicate_position_is_reported() {
    let pin = SymbolPin {
        number: "1".into(),
        name: "A".into(),
        position: Point::new(0.0, 2.54),
        angle: 0.0,
        length: 2.54,
        electrical_type: "passive".into(),
        unit: 1,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    };
    let def = SymbolDefinition {
        name: "U".into(),
        reference: "U".into(),
        value: "U".into(),
        description: String::new(),
        keywords: String::new(),
        footprint: String::new(),
        set: String::new(),
        pins: vec![
            pin.clone(),
            SymbolPin {
                number: "2".into(),
                ..pin
            },
        ],
        graphics: vec![],
        extends: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    assert!(has_code(&check_symbol(&def), "lib_pin_duplicate_position"));
}

#[test]
fn symbol_side_warning_for_top_pins() {
    let def = SymbolDefinition {
        name: "U".into(),
        reference: "U".into(),
        value: "U".into(),
        description: String::new(),
        keywords: String::new(),
        footprint: String::new(),
        set: String::new(),
        pins: (1..=4)
            .map(|n| SymbolPin {
                number: n.to_string(),
                name: n.to_string(),
                position: Point::new(0.0, n as f64 * 2.54),
                angle: 270.0,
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
    assert!(has_code(&check_symbol(&def), "lib_symbol_pins_top_bottom"));
}

#[test]
fn model_missing_warns_for_smd() {
    let def = bare_footprint(vec![smd_pad("1", 0.0, 0.0)], vec![]);
    assert!(has_code(&check_footprint(&def), "lib_model_missing"));
}

#[test]
fn thin_silk_is_reported() {
    let def = bare_footprint(
        vec![smd_pad("1", 0.0, 0.0)],
        vec![Graphic::Line {
            start: Point::new(-1.0, -1.0),
            end: Point::new(1.0, -1.0),
            width: 0.05,
            layer: "F.SilkS".into(),
        }],
    );
    assert!(has_code(&check_footprint(&def), "lib_silk_too_thin"));
}

#[test]
fn refdes_text_height_is_checked() {
    let def = bare_footprint(
        vec![smd_pad("1", 0.0, 0.0)],
        vec![Graphic::Text {
            position: Point::new(0.0, 0.0),
            angle: 0.0,
            text: "REF**".into(),
            size: Point::new(0.5, 0.5),
            layer: "F.Fab".into(),
        }],
    );
    assert!(has_code(&check_footprint(&def), "lib_refdes_text_small"));
}

#[test]
fn model_offset_unit_mismatch_is_reported() {
    let mut def = bare_footprint(vec![smd_pad("1", 0.0, 0.0)], vec![]);
    def.model = Some(Model3D {
        path: "pkg.step".into(),
        offset: [50.8, 0.0, 0.0],
        scale: [1.0, 1.0, 1.0],
        rotate: [0.0, 0.0, 0.0],
        cad_part: None,
        body_id: None,
        embedded: String::new(),
        raw_source: "(offset (xyz 50.8 0 0))".into(),
    });
    assert!(has_code(
        &check_footprint(&def),
        "lib_model_origin_mismatch"
    ));
}

fn generated_package(
    family: &str,
    pitch: f64,
    pin_count: u32,
    body: (f64, f64),
    row_spacing: f64,
) -> Result<FootprintDefinition, String> {
    let params = LandPatternParams {
        name: "PinOrderTest".into(),
        pitch,
        pin_count,
        body_length: body.0,
        body_width: body.1,
        row_spacing,
        ..LandPatternParams::default()
    };
    generate_footprint(family, LandPatternDensity::Nominal, &params)
}

fn mirror_x(def: &mut FootprintDefinition) {
    for pad in &mut def.pads {
        pad.position.x = -pad.position.x;
    }
}

fn rotate_pads(def: &mut FootprintDefinition, degrees: f64) {
    for pad in &mut def.pads {
        pad.position = pad.position.rotate(degrees);
    }
}

fn zigzag_header() -> FootprintDefinition {
    bare_footprint(
        vec![
            smd_pad("1", -2.54, -1.27),
            smd_pad("3", 0.0, -1.27),
            smd_pad("5", 2.54, -1.27),
            smd_pad("2", -1.27, 1.27),
            smd_pad("4", 1.27, 1.27),
            smd_pad("6", 3.81, 1.27),
        ],
        vec![],
    )
}

fn single_row_header() -> FootprintDefinition {
    bare_footprint(
        vec![
            smd_pad("1", -3.81, 0.0),
            smd_pad("2", -1.27, 0.0),
            smd_pad("3", 1.27, 0.0),
            smd_pad("4", 3.81, 0.0),
        ],
        vec![],
    )
}

#[test]
fn clockwise_soic_sot_and_qfp_warn_at_every_rotation() -> Result<(), String> {
    for (family, pitch, count, body, span) in [
        ("soic", 1.27, 8, (4.9, 3.9), 0.0),
        ("sot", 0.95, 3, (2.9, 1.3), 0.0),
        ("sot", 0.95, 5, (2.9, 1.6), 0.0),
        ("sot", 0.95, 6, (2.9, 1.6), 0.0),
        ("qfp", 0.5, 48, (7.0, 7.0), 9.0),
    ] {
        let mut mirrored = generated_package(family, pitch, count, body, span)?;
        mirror_x(&mut mirrored);
        for degrees in [0.0, 90.0, 180.0, 270.0] {
            let mut rotated = mirrored.clone();
            rotate_pads(&mut rotated, degrees);
            assert!(
                has_code(&check_footprint(&rotated), "lib_pin_order_clockwise"),
                "{family} at {degrees} degrees must warn"
            );
        }
    }
    Ok(())
}

#[test]
fn correct_packages_give_no_order_finding() -> Result<(), String> {
    for (family, pitch, count, body, span) in [
        ("soic", 1.27, 8, (4.9, 3.9), 0.0),
        ("sot", 0.95, 3, (2.9, 1.3), 0.0),
        ("sot", 0.95, 5, (2.9, 1.6), 0.0),
        ("sot", 0.95, 6, (2.9, 1.6), 0.0),
        ("qfp", 0.5, 48, (7.0, 7.0), 9.0),
    ] {
        let def = generated_package(family, pitch, count, body, span)?;
        for degrees in [0.0, 90.0, 180.0, 270.0] {
            let mut rotated = def.clone();
            rotate_pads(&mut rotated, degrees);
            assert!(
                !has_code(&check_footprint(&rotated), "lib_pin_order_clockwise"),
                "{family} at {degrees} degrees must not warn"
            );
        }
    }
    for id in builtin_ids() {
        let file = load_builtin(id).map_err(|e| format!("{id}: {e}"))?;
        for package in &file.package {
            let part =
                generate_builtin_part(&file, &package.id).map_err(|e| format!("{id}: {e}"))?;
            assert!(
                !has_code(&check_footprint(&part.footprint), "lib_pin_order_clockwise"),
                "{} {}",
                id,
                package.id
            );
        }
    }
    Ok(())
}

#[test]
fn zigzag_and_single_row_give_no_order_finding() {
    assert!(!has_code(
        &check_footprint(&zigzag_header()),
        "lib_pin_order_clockwise"
    ));
    assert!(!has_code(
        &check_footprint(&single_row_header()),
        "lib_pin_order_clockwise"
    ));
}

#[test]
fn to252_lead_row_and_tab_give_no_order_finding() -> Result<(), String> {
    let def = read_footprint(include_str!("fixtures/TO-252-3_TabPin2.kicad_mod"))
        .map_err(|e| e.to_string())?;
    assert_eq!(def.pads.len(), 3);
    assert!(
        !has_code(&check_footprint(&def), "lib_pin_order_clockwise"),
        "one lead column plus tab 2 must not warn"
    );
    Ok(())
}

fn five_lead_tab_three_clockwise() -> FootprintDefinition {
    bare_footprint(
        vec![
            smd_pad("1", -5.04, -3.42),
            smd_pad("2", -5.04, -1.14),
            smd_pad("3", 1.26, 0.0),
            smd_pad("4", -5.04, 1.14),
            smd_pad("5", -5.04, 3.42),
        ],
        vec![],
    )
}

fn centre_lead_and_tab_two(tab_before_centre: bool) -> FootprintDefinition {
    let pin_one = smd_pad("1", -5.04, -2.28);
    let centre_lead = smd_pad("2", -5.04, 0.0);
    let tab = smd_pad("2", 1.26, 0.0);
    let pin_three = smd_pad("3", -5.04, 2.28);
    let pads = if tab_before_centre {
        vec![pin_one, tab, centre_lead, pin_three]
    } else {
        vec![pin_one, centre_lead, tab, pin_three]
    };
    bare_footprint(pads, vec![])
}

#[test]
fn five_lead_tab_three_clockwise_has_no_lib_pin_order_clockwise_finding() {
    assert!(
        !has_code(
            &check_footprint(&five_lead_tab_three_clockwise()),
            "lib_pin_order_clockwise"
        ),
        "five leads with interior tab 3 must not warn"
    );
}

#[test]
fn centre_lead_two_before_tab_two_has_no_lib_pin_order_clockwise_finding() {
    assert!(
        !has_code(
            &check_footprint(&centre_lead_and_tab_two(false)),
            "lib_pin_order_clockwise"
        ),
        "centre lead 2 listed before tab 2 must not warn"
    );
}

#[test]
fn tab_two_before_centre_lead_two_has_no_lib_pin_order_clockwise_finding() {
    assert!(
        !has_code(
            &check_footprint(&centre_lead_and_tab_two(true)),
            "lib_pin_order_clockwise"
        ),
        "tab 2 listed before centre lead 2 must not warn"
    );
}

#[test]
fn an_unconfirmed_view_is_listed() {
    let def = bare_footprint(
        vec![smd_pad("1", -1.0, 0.0), smd_pad("2", 1.0, 0.0)],
        vec![],
    );
    assert!(has_code(
        &check_footprint_drawing_view(&def),
        "lib_view_not_confirmed"
    ));
}

#[test]
fn a_view_and_page_clear_it() {
    let mut def = bare_footprint(
        vec![smd_pad("1", -1.0, 0.0), smd_pad("2", 1.0, 0.0)],
        vec![],
    );
    def.source = Some(FootprintDrawingSource {
        document: "LM358".into(),
        page: Some(4),
        view: FootprintDrawingView::Bottom,
    });
    assert!(!has_code(
        &check_footprint_drawing_view(&def),
        "lib_view_not_confirmed"
    ));
}
