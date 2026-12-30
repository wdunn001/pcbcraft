use pcbcraft_library::{
    builtin_part_pin_pad_valid, catalog_listings, generate_builtin_part, load_builtin,
    parse_part_file,
};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.01
}

fn pad<'a>(
    def: &'a pcbcraft_library::FootprintDefinition,
    num: &str,
) -> Result<&'a pcbcraft_library::FootprintPad, String> {
    def.pads
        .iter()
        .find(|p| p.number == num)
        .ok_or_else(|| format!("missing pad {num}"))
}

#[test]
fn rp2040_qfn56_symbol_pins_match_its_footprint_pads() -> Result<(), String> {
    builtin_part_pin_pad_valid(&load_builtin("rp2040")?, "qfn56")
}

#[test]
fn a_builtin_part_file_without_a_datasheet_url_is_refused() -> Result<(), String> {
    let mut text = include_str!("../data/parts/rp2040.toml").to_owned();
    text = text.replace(
        "url = \"https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf\"",
        "url = \"\"",
    );
    let err = parse_part_file(&text)
        .err()
        .ok_or("expected the empty datasheet url to be refused")?;
    assert!(err.contains("datasheet url"), "unexpected error: {err}");
    Ok(())
}

#[test]
fn a_quad_with_two_exposed_pad_sizes_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/rp2040.toml").replace(
        "thermal_size_mm = 3.2",
        "thermal_size_mm = 3.2\ntab_width_mm = 3.2\ntab_length_mm = 3.2",
    );
    let err = generate_builtin_part(&parse_part_file(&text)?, "qfn56")
        .err()
        .ok_or("expected two exposed pad sizes to be refused")?;
    assert!(err.contains("thermal pad size"), "unexpected error: {err}");
    Ok(())
}

/// The Library dock reads the catalog on every frame, so a second read must not parse again.
#[test]
fn the_catalog_lists_rp2040_and_is_parsed_only_once() -> Result<(), String> {
    let first = catalog_listings()?;
    assert!(
        first.iter().any(|row| row.id == "rp2040"),
        "the catalog lists the RP2040"
    );
    assert!(
        std::ptr::eq(first, catalog_listings()?),
        "a second read returns the rows of the first"
    );
    Ok(())
}

#[test]
fn embedded_rp2040_loads_with_pins_and_package() -> Result<(), String> {
    let doc = load_builtin("rp2040")?;
    assert_eq!(doc.part.mpn, "RP2040");
    assert_eq!(doc.package.len(), 1);
    assert_eq!(doc.package[0].pin.len(), 57);
    assert_eq!(
        doc.package[0].land.basis,
        pcbcraft_library::LandBasis::Maker
    );
    Ok(())
}

/// Figure 168, datasheet page 584: rows 6.00 apart inside and 7.75 outside, 14 pads of
/// 0.20 width on a 0.40 pitch per side, and a 3.20 square exposed pad. Pin 1 is at the top of the
/// left side and the numbers run counterclockwise (Figure 171). Footprint y points down.
#[test]
fn rp2040_qfn56_matches_the_maker_land_pattern() -> Result<(), String> {
    let part = generate_builtin_part(&load_builtin("rp2040")?, "qfn56")?;
    let fp = &part.footprint;
    assert_eq!(fp.pads.len(), 57);
    let centre = (6.00 + 7.75) / 4.0;
    let length = (7.75 - 6.00) / 2.0;
    for i in 0..14u32 {
        let along = -2.6 + 0.4 * f64::from(i);
        let sides = [
            (i + 1, (-centre, along), (length, 0.2)),
            (i + 15, (along, centre), (0.2, length)),
            (i + 29, (centre, -along), (length, 0.2)),
            (i + 43, (-along, -centre), (0.2, length)),
        ];
        for (number, at, size) in sides {
            let found = pad(fp, &number.to_string())?;
            assert!(
                near(found.position.x, at.0) && near(found.position.y, at.1),
                "pad {number} is at {:?}, expected {at:?}",
                found.position
            );
            assert!(
                near(found.size.x, size.0) && near(found.size.y, size.1),
                "pad {number} measures {:?}, expected {size:?}",
                found.size
            );
        }
    }
    let ep = pad(fp, "EP")?;
    assert!(near(ep.position.x, 0.0) && near(ep.position.y, 0.0));
    assert!(near(ep.size.x, 3.2) && near(ep.size.y, 3.2));
    Ok(())
}

#[test]
fn rp2040_qfn56_pin_names_match_the_datasheet_order() -> Result<(), String> {
    let pkg = &load_builtin("rp2040")?.package[0];
    let expected = [
        ("1", "IOVDD"),
        ("2", "GPIO0"),
        ("3", "GPIO1"),
        ("4", "GPIO2"),
        ("5", "GPIO3"),
        ("6", "GPIO4"),
        ("7", "GPIO5"),
        ("8", "GPIO6"),
        ("9", "GPIO7"),
        ("10", "IOVDD"),
        ("11", "GPIO8"),
        ("12", "GPIO9"),
        ("13", "GPIO10"),
        ("14", "GPIO11"),
        ("15", "GPIO12"),
        ("16", "GPIO13"),
        ("17", "GPIO14"),
        ("18", "GPIO15"),
        ("19", "TESTEN"),
        ("20", "XIN"),
        ("21", "XOUT"),
        ("22", "IOVDD"),
        ("23", "DVDD"),
        ("24", "SWCLK"),
        ("25", "SWDIO"),
        ("26", "RUN"),
        ("27", "GPIO16"),
        ("28", "GPIO17"),
        ("29", "GPIO18"),
        ("30", "GPIO19"),
        ("31", "GPIO20"),
        ("32", "GPIO21"),
        ("33", "IOVDD"),
        ("34", "GPIO22"),
        ("35", "GPIO23"),
        ("36", "GPIO24"),
        ("37", "GPIO25"),
        ("38", "GPIO26"),
        ("39", "GPIO27"),
        ("40", "GPIO28"),
        ("41", "GPIO29"),
        ("42", "IOVDD"),
        ("43", "ADC_AVDD"),
        ("44", "VREG_VIN"),
        ("45", "VREG_VOUT"),
        ("46", "USB_DM"),
        ("47", "USB_DP"),
        ("48", "USB_VDD"),
        ("49", "IOVDD"),
        ("50", "DVDD"),
        ("51", "QSPI_SD3"),
        ("52", "QSPI_SCLK"),
        ("53", "QSPI_SD0"),
        ("54", "QSPI_SD2"),
        ("55", "QSPI_SD1"),
        ("56", "QSPI_CSn"),
        ("EP", "GND"),
    ];
    for (number, name) in expected {
        let pin = pkg
            .pin
            .iter()
            .find(|p| p.number == number)
            .ok_or_else(|| format!("missing pin {number}"))?;
        assert_eq!(pin.name, name, "pin {number}");
    }
    Ok(())
}
