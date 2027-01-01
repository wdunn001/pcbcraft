use pcbcraft_library::{
    LandPatternDensity, LandPatternParams, Model3dRef, ParamBody, PinKind, PinSpec, VerifyContext,
    generate_footprint, part_from_library_bundle, verify_part,
};

fn qfn16_part() -> Result<
    (
        pcbcraft_library::Part,
        pcbcraft_library::SymbolDefinition,
        pcbcraft_library::FootprintDefinition,
    ),
    String,
> {
    let p = LandPatternParams {
        name: "QFN16_EP".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 0.65,
        pin_count: 16,
        body_length: 3.0,
        body_width: 3.0,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 1.7,
        pad_number: String::new(),
    };
    let footprint = generate_footprint("qfn", LandPatternDensity::Nominal, &p)?;
    let symbol = pcbcraft_library::SymbolDefinition {
        name: "U16".into(),
        reference: "U".into(),
        value: "TEST".into(),
        description: String::new(),
        keywords: String::new(),
        footprint: footprint.name.clone(),
        set: String::new(),
        pins: (1..=16)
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
        2,
        symbol.clone(),
        footprint.clone(),
        "TestMfg",
        "TEST-QFN16",
        "https://example.com/ds.pdf",
        vec![],
    )?;
    part.mpn_source = pcbcraft_library::MpnSource::Library;
    part.pins = (1..=16)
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
    Ok((part, symbol, footprint))
}

#[test]
fn soic8_verify_happy_path() -> Result<(), String> {
    let p = LandPatternParams {
        name: "SOIC8".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 1.27,
        pin_count: 8,
        body_length: 4.9,
        body_width: 3.9,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 0.0,
        pad_number: String::new(),
    };
    let footprint = generate_footprint("soic", LandPatternDensity::Nominal, &p)?;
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
        "TEST-SOIC8",
        "https://example.com/ds.pdf",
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
    let ctx = VerifyContext {
        symbol: Some(&symbol),
        footprint: Some(&footprint),
    };
    let (v, messages) = verify_part(&part, ctx);
    assert!(v.checks.symbol_pads_match, "messages: {messages:?}");
    assert!(v.checks.model_fits, "messages: {messages:?}");
    assert!(v.checks.datasheet_ok);
    Ok(())
}

#[test]
fn soic16_pad_measured_package_key_still_verifies() -> Result<(), String> {
    let p = LandPatternParams {
        name: "SOIC16".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 1.27,
        pin_count: 16,
        body_length: 10.3,
        body_width: 7.5,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 0.0,
        pad_number: String::new(),
    };
    let footprint = generate_footprint("soic", LandPatternDensity::Nominal, &p)?;
    let measured = pcbcraft_library::PackageKey::from_footprint(&footprint)?;
    // The width saved parts already carry for this footprint: the distance between the pad rows.
    const STORED_WIDTH_MM: f64 = 9.7;
    assert!(
        (measured.body_width_mm - STORED_WIDTH_MM).abs() < 0.01,
        "pad-measured body width changed: {}",
        measured.body_width_mm
    );
    let symbol = pcbcraft_library::SymbolDefinition {
        name: "U16".into(),
        reference: "U".into(),
        value: "TEST".into(),
        description: String::new(),
        keywords: String::new(),
        footprint: footprint.name.clone(),
        set: String::new(),
        pins: (1..=16)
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
        "TEST-SOIC16",
        "https://example.com/ds.pdf",
        vec![],
    )?;
    part.mpn_source = pcbcraft_library::MpnSource::Library;
    part.package_key = measured.clone();
    part.package_key.body_width_mm = STORED_WIDTH_MM;
    part.pins = (1..=16)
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
    let ctx = VerifyContext {
        symbol: Some(&symbol),
        footprint: Some(&footprint),
    };
    let (v, messages) = verify_part(&part, ctx);
    assert!(v.checks.package_key_match, "messages: {messages:?}");
    Ok(())
}

#[test]
fn missing_pad_fails_symbol_match() -> Result<(), String> {
    let p = LandPatternParams {
        name: "SOIC8".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 1.27,
        pin_count: 8,
        body_length: 4.9,
        body_width: 3.9,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 0.0,
        pad_number: String::new(),
    };
    let mut footprint = generate_footprint("soic", LandPatternDensity::Nominal, &p)?;
    footprint.pads.retain(|pad| pad.number != "8");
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
    let (part, _) = part_from_library_bundle(
        1,
        symbol.clone(),
        footprint.clone(),
        "TestMfg",
        "TEST-SOIC8-BAD",
        "https://example.com/ds.pdf",
        vec![],
    )?;
    let ctx = VerifyContext {
        symbol: Some(&symbol),
        footprint: Some(&footprint),
    };
    let (v, messages) = verify_part(&part, ctx);
    assert!(!v.checks.symbol_pads_match);
    assert!(messages.iter().any(|m| m.contains('8')));
    Ok(())
}

#[test]
fn qfn16_ep_parametric_body_fits_courtyard() -> Result<(), String> {
    let (part, symbol, footprint) = qfn16_part()?;
    let ctx = VerifyContext {
        symbol: Some(&symbol),
        footprint: Some(&footprint),
    };
    let (v, messages) = verify_part(&part, ctx);
    assert!(v.checks.model_fits, "messages: {messages:?}");
    Ok(())
}

#[test]
fn oversized_parametric_body_fails_model_fit() -> Result<(), String> {
    let (mut part, symbol, footprint) = qfn16_part()?;
    part.package_key.courtyard_half_x = Some(0.5);
    part.package_key.courtyard_half_y = Some(0.5);
    let ctx = VerifyContext {
        symbol: Some(&symbol),
        footprint: Some(&footprint),
    };
    let (v, messages) = verify_part(&part, ctx);
    assert!(!v.checks.model_fits, "messages: {messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("3D body extends beyond the footprint courtyard")),
        "messages: {messages:?}"
    );
    assert!(!v.verified, "messages: {messages:?}");
    Ok(())
}

#[test]
fn a_part_with_no_3d_body_fails_model_fit() -> Result<(), String> {
    let (mut part, symbol, footprint) = qfn16_part()?;
    part.model3d = None;
    let ctx = VerifyContext {
        symbol: Some(&symbol),
        footprint: Some(&footprint),
    };
    let (v, messages) = verify_part(&part, ctx);
    assert!(!v.checks.model_fits, "messages: {messages:?}");
    assert!(
        messages.iter().any(|m| m.contains("part has no 3D body")),
        "messages: {messages:?}"
    );
    assert!(!v.verified, "messages: {messages:?}");
    Ok(())
}

#[test]
fn wrl_unit_scale_builds_mesh() -> Result<(), String> {
    let wrl = r#"#VRML V2.0 utf8
Shape {
  appearance Appearance { material Material { } }
  geometry IndexedFaceSet {
    coord Coordinate { point [ 0 0 0, 10 0 0, 0 10 0 ] }
    coordIndex [ 0 1 2 -1 ]
  }
}
"#;
    let mesh = pcbcraft_library::read_wrl_mesh(wrl, [1.0, 1.0, 1.0])?;
    assert!(!mesh.vertices.is_empty());
    assert!(!mesh.triangles.is_empty());
    Ok(())
}
