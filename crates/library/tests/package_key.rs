use pcbcraft_library::listing::{
    ListingPackageKeyCompare, compare_listing_package_keys, package_key, package_key_for_footprint,
};
use pcbcraft_library::{
    FootprintDefinition, LandPatternDensity, LandPatternParams, PackageFamily, PackageKey,
    ParamBody, generate_footprint,
};

fn generated_soic(
    name: &str,
    pin_count: u32,
    body_width: f64,
    body_length: f64,
) -> Result<FootprintDefinition, String> {
    let p = LandPatternParams {
        name: name.into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 1.27,
        pin_count,
        body_length,
        body_width,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 0.0,
        pad_number: String::new(),
    };
    generate_footprint("soic", LandPatternDensity::Nominal, &p)
}

fn distributor_soic_listing(pins: u32, width: f64) -> String {
    match width {
        3.9 => format!("{pins}-SOIC (0.154\", 3.90mm Width)"),
        5.3 => format!("{pins}-SOIC (0.209\", 5.30mm Width)"),
        7.5 => format!("{pins}-SOIC (0.295\", 7.50mm Width)"),
        _ => String::new(),
    }
}

#[test]
fn soic16_from_footprint_is_not_classified_as_bga() -> Result<(), String> {
    let fp = generated_soic("SOIC16", 16, 7.5, 10.3)?;
    let key = PackageKey::from_footprint(&fp)?;
    assert_eq!(key.family, PackageFamily::GullWing);
    Ok(())
}

#[test]
fn full_bga_grid_from_footprint_is_classified_as_bga() -> Result<(), String> {
    let p = LandPatternParams {
        name: "BGA16".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 0.8,
        pin_count: 16,
        body_length: 4.0,
        body_width: 4.0,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 4,
        grid_cols: 4,
        thermal_size: 0.0,
        pad_number: String::new(),
    };
    let fp = generate_footprint("bga", LandPatternDensity::Nominal, &p)?;
    let key = PackageKey::from_footprint(&fp)?;
    assert_eq!(key.family, PackageFamily::Bga);
    Ok(())
}

#[test]
fn soic8_package_key_from_generated_footprint() -> Result<(), String> {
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
    let fp = generate_footprint("soic", LandPatternDensity::Nominal, &p)?;
    let key = PackageKey::from_footprint(&fp)?;
    assert_eq!(key.pin_count, 8);
    assert!((key.pitch_mm - 1.27).abs() < 0.1);
    assert!(
        (key.body_width_mm - 3.81).abs() < 0.01,
        "pad-measured body width changed: {}",
        key.body_width_mm
    );
    Ok(())
}

/// Twenty pins is not a square count, so the width stays the smaller pad span
/// that saved parts carry, not the 7.0 mm between the pad rows.
#[test]
fn ssop20_keeps_the_smaller_pad_span_as_its_width() -> Result<(), String> {
    let p = LandPatternParams {
        name: "SSOP20".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 0.65,
        pin_count: 20,
        body_length: 7.2,
        body_width: 5.3,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 0.0,
        pad_number: String::new(),
    };
    let fp = generate_footprint("ssop", LandPatternDensity::Nominal, &p)?;
    let key = PackageKey::from_footprint(&fp)?;
    assert_eq!(key.family, PackageFamily::GullWing);
    assert!(
        (key.body_width_mm - 5.85).abs() < 0.01,
        "pad-measured body width changed: {}",
        key.body_width_mm
    );
    Ok(())
}

#[test]
fn qfn33_includes_exposed_pad_in_key() -> Result<(), String> {
    let p = LandPatternParams {
        name: "QFN33".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 0.5,
        pin_count: 32,
        body_length: 5.0,
        body_width: 5.0,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 2.5,
        pad_number: String::new(),
    };
    let fp = generate_footprint("qfn", LandPatternDensity::Nominal, &p)?;
    let key = PackageKey::from_footprint(&fp)?;
    assert!(key.exposed_pad_mm > 0.0);
    Ok(())
}

#[test]
fn chip_0603_fixture_key() -> Result<(), String> {
    let text = include_str!("fixtures/R_0805_2012Metric.kicad_mod");
    let fp = pcbcraft_library::read_footprint(text).map_err(|e| e.to_string())?;
    let key = PackageKey::from_footprint(&fp)?;
    assert_eq!(key.pin_count, 2);
    Ok(())
}

#[test]
fn each_footprint_width_matches_only_its_listing() -> Result<(), String> {
    let listings = [
        ("8-SOIC (0.154\", 3.90mm Width)", "SOIC-8_3.9x4.9mm_P1.27mm"),
        (
            "16-SOIC (0.295\", 7.50mm Width)",
            "SOIC-16_7.5x10.3mm_P1.27mm",
        ),
        (
            "20-SSOP (0.209\", 5.30mm Width)",
            "SSOP-20_5.3x7.2mm_P0.635mm",
        ),
    ];
    for (text, footprint_name) in listings {
        let listing_key = package_key(text);
        let fp_key = package_key(footprint_name);
        assert_eq!(
            compare_listing_package_keys(&listing_key.key, &fp_key.key),
            ListingPackageKeyCompare::Same,
            "{text} vs {footprint_name}"
        );
    }
    let narrow_listing = package_key("8-SOIC (0.154\", 3.90mm Width)");
    let wide_fp = package_key("SOIC-8_5.3x6.2mm_P1.27mm");
    assert_eq!(
        compare_listing_package_keys(&narrow_listing.key, &wide_fp.key),
        ListingPackageKeyCompare::Different
    );
    let p = LandPatternParams {
        name: "SOIC-8_3.9x4.9mm_P1.27mm".into(),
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
    let fp = generate_footprint("soic", LandPatternDensity::Nominal, &p)?;
    let measured = package_key_for_footprint(&fp);
    assert_eq!(
        compare_listing_package_keys(&narrow_listing.key, &measured.key),
        ListingPackageKeyCompare::Same
    );
    Ok(())
}

#[test]
fn soic_footprint_keys_cover_pins_and_body_widths() -> Result<(), String> {
    let pins = [8u32, 14, 16, 20];
    let widths = [3.9, 5.3, 7.5];
    let lengths = [(8, 4.9), (14, 8.9), (16, 10.3), (20, 12.7)];
    for &pin_count in &pins {
        let body_length = lengths
            .iter()
            .find(|(p, _)| *p == pin_count)
            .map(|(_, l)| *l)
            .ok_or("length table")?;
        for &width in &widths {
            let fp = generated_soic("U_TEST", pin_count, width, body_length)?;
            let key = package_key_for_footprint(&fp);
            let rounded = (width * 10.0).round() / 10.0;
            let want = format!("soic-{pin_count}-w{rounded:.1}");
            assert_eq!(key.key, want, "pins {pin_count} width {width}");
            for &other in &widths {
                let listing = package_key(&distributor_soic_listing(pin_count, other));
                let compare = compare_listing_package_keys(&key.key, &listing.key);
                if (other - width).abs() < 0.01 {
                    assert_eq!(compare, ListingPackageKeyCompare::Same);
                } else {
                    assert_eq!(compare, ListingPackageKeyCompare::Different);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn soic_name_without_width_uses_pad_row_spacing() -> Result<(), String> {
    let fp = generated_soic("SOIC-8", 8, 5.3, 4.9)?;
    assert_eq!(package_key_for_footprint(&fp).key, "soic-8-w5.3");
    Ok(())
}

/// Turning the footprint a quarter turn does not change its body width.
#[test]
fn soic_width_is_the_same_with_rows_along_either_axis() -> Result<(), String> {
    for (width, want) in [(3.9, "soic-8-w3.9"), (7.5, "soic-8-w7.5")] {
        let mut fp = generated_soic("U_TEST", 8, width, 4.9)?;
        assert_eq!(package_key_for_footprint(&fp).key, want);
        for pad in &mut fp.pads {
            std::mem::swap(&mut pad.position.x, &mut pad.position.y);
            std::mem::swap(&mut pad.size.x, &mut pad.size.y);
        }
        assert_eq!(package_key_for_footprint(&fp).key, want);
    }
    Ok(())
}

#[test]
fn ssop_footprint_keys_from_pad_pitch_and_width() -> Result<(), String> {
    let p = LandPatternParams {
        name: "U_TEST".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 0.635,
        pin_count: 24,
        body_length: 11.5,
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
    let fp = generate_footprint("ssop", LandPatternDensity::Nominal, &p)?;
    assert_eq!(package_key_for_footprint(&fp).key, "ssop-24-w3.9");
    Ok(())
}

#[test]
fn dip8_fixture_key() -> Result<(), String> {
    let text = include_str!("fixtures/DIP-8_W7.62mm.kicad_mod");
    let fp = pcbcraft_library::read_footprint(text).map_err(|e| e.to_string())?;
    let key = PackageKey::from_footprint(&fp)?;
    assert_eq!(key.pin_count, 8);
    Ok(())
}

#[test]
fn soic_footprint_name_with_body_dimensions_reads_eight_pins() -> Result<(), String> {
    let name = "SOIC-8_3.9x4.9mm_P1.27mm";
    let key = PackageKey::from_footprint_name(name)?;
    assert_eq!(key.pin_count, 8);
    assert!((key.body_width_mm - 3.9).abs() < 0.01);
    assert!((key.body_length_mm - 4.9).abs() < 0.01);
    Ok(())
}

/// Out-of-range or glued pin tokens must not parse as a shorter wrong count or as headers.
#[test]
fn footprint_names_with_invalid_pin_tokens_are_not_misparsed() -> Result<(), String> {
    for (name, wrong_pins) in [
        ("DIP-48_W15.24mm", 4),
        ("SOIC-64", 6),
        ("QFN-128", 12),
        ("SOP-4_4.4x2.6mm", 44),
        ("DFN-6_1.6x1.3mm", 61),
        ("QFN-8_3.0x3.0mm", 83),
    ] {
        match PackageKey::from_footprint_name(name) {
            Ok(key) if key.pin_count == wrong_pins => {
                return Err(format!(
                    "{name} must not parse as {wrong_pins} pins (got {key:?})"
                ));
            }
            Ok(_) | Err(_) => {}
        }
    }
    match PackageKey::from_footprint_name("QFP-10_10x10mm") {
        Ok(key) if key.family == PackageFamily::PinHeader && key.pin_count == 10 => {
            return Err("QFP-10_10x10mm must not parse as a 10-pin header".into());
        }
        Ok(_) | Err(_) => {}
    }
    Ok(())
}

/// A wide or narrow body from the name still has leads that reach past it.
#[test]
fn a_named_body_width_keeps_the_leads_outside_the_body() -> Result<(), String> {
    for (name, width) in [
        ("SOIC-16W_7.5x10.3mm_P1.27mm", 7.5),
        ("SOIC-16W-300mil", 7.62),
        ("SOIC-8", 3.9),
    ] {
        let key = PackageKey::from_footprint_name(name)?;
        assert!((key.body_width_mm - width).abs() < 0.01, "{name}: {key:?}");
        assert!(
            (key.lead_span_mm - key.body_width_mm - 2.1).abs() < 0.01,
            "{name}: {key:?}"
        );
        let with_leads = ParamBody::from_key(&key, "ic").mesh();
        let mut bare = key.clone();
        bare.lead_span_mm = bare.body_width_mm;
        let without = ParamBody::from_key(&bare, "ic").mesh();
        assert!(
            with_leads.vertices.len() > without.vertices.len(),
            "{name} has no leads"
        );
    }
    Ok(())
}
