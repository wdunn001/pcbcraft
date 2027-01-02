//! Pin tables and pad layouts of the built-in PIC parts, typed from the datasheets.
#[path = "support/builtin_land_match.rs"]
mod builtin_land_match;

use builtin_land_match::assert_land_matches_drawing;
use pcbcraft_library::listing::{Category, category_from};
use pcbcraft_library::{
    BuiltinPartListing, FootprintPad, GeneratedBuiltinPart, Graphic, auto_fill, catalog_listings,
    generate_builtin_part, load_builtin, parse_part_file, validate_pin_pad_map,
};

/// Built-in PIC family ids for land tests. Embedded PIC parts use a `pic` id prefix.
fn pic_ids_for_land_tests(listings: &[BuiltinPartListing]) -> Result<Vec<String>, String> {
    let ids: Vec<_> = listings
        .iter()
        .filter(|row| row.id.starts_with("pic"))
        .map(|row| row.id.clone())
        .collect();
    if ids.is_empty() {
        return Err("PIC land tests need at least one built-in PIC part in the catalog".into());
    }
    Ok(ids)
}

fn pic_ids_from_catalog() -> Result<Vec<String>, String> {
    pic_ids_for_land_tests(catalog_listings()?)
}

fn make(id: &str, package: &str) -> Result<GeneratedBuiltinPart, String> {
    generate_builtin_part(&load_builtin(id)?, package)
}

/// `names` lists pin 1 first.
fn assert_pinout(id: &str, package: &str, names: &str) -> Result<(), String> {
    let part = make(id, package)?;
    let got: Vec<String> = part
        .symbol
        .pins
        .iter()
        .map(|p| format!("{}={}", p.number, p.name))
        .collect();
    let want: Vec<String> = names
        .split_whitespace()
        .enumerate()
        .map(|(i, name)| format!("{}={name}", i + 1))
        .collect();
    assert_eq!(got, want, "{id} {package}");
    let map = auto_fill(&part.symbol, &part.footprint);
    let findings = validate_pin_pad_map(&part.symbol, &part.footprint, &map);
    assert!(findings.is_empty(), "{id} {package}: {findings:?}");
    Ok(())
}

fn pad(part: &GeneratedBuiltinPart, number: &str) -> Result<FootprintPad, String> {
    part.footprint
        .pads
        .iter()
        .find(|p| p.number == number)
        .cloned()
        .ok_or_else(|| format!("no pad {number}"))
}

fn assert_at(part: &GeneratedBuiltinPart, number: &str, x: f64, y: f64) -> Result<(), String> {
    let got = pad(part, number)?.position;
    assert!(
        (got.x - x).abs() < 0.001 && (got.y - y).abs() < 0.001,
        "{} pad {number} at {got:?}, wanted {x}, {y}",
        part.footprint.name
    );
    Ok(())
}

fn assert_pad_size(
    part: &GeneratedBuiltinPart,
    number: &str,
    x: f64,
    y: f64,
) -> Result<(), String> {
    let got = pad(part, number)?.size;
    assert_eq!(
        (got.x, got.y),
        (x, y),
        "{} pad {number}",
        part.footprint.name
    );
    Ok(())
}

// DS41190G, pin diagram, page 4.
const PIC12F675: &str = "VDD GP5/T1CKI/OSC1/CLKIN GP4/AN3/T1G/OSC2/CLKOUT GP3/~MCLR/VPP \
    GP2/AN2/T0CKI/INT/COUT GP1/AN1/CIN-/VREF/ICSPCLK GP0/AN0/CIN+/ICSPDAT VSS";

// DS40044F, pin diagram, page 2.
const PIC16F628A: &str = "RA2/AN2/VREF RA3/AN3/CMP1 RA4/T0CKI/CMP2 RA5/~MCLR/VPP VSS RB0/INT \
    RB1/RX/DT RB2/TX/CK RB3/CCP1 RB4/PGM RB5 RB6/T1OSO/T1CKI/PGC RB7/T1OSI/PGD VDD \
    RA6/OSC2/CLKOUT RA7/OSC1/CLKIN RA0/AN0 RA1/AN1";

// DS39632E, 28-pin diagram, page 4.
const PIC18F2550: &str = "~MCLR/VPP/RE3 RA0/AN0 RA1/AN1 RA2/AN2/VREF-/CVREF RA3/AN3/VREF+ \
    RA4/T0CKI/C1OUT/RCV RA5/AN4/SS/HLVDIN/C2OUT VSS OSC1/CLKI OSC2/CLKO/RA6 RC0/T1OSO/T13CKI \
    RC1/T1OSI/CCP2/UOE RC2/CCP1 VUSB RC4/D-/VM RC5/D+/VP RC6/TX/CK RC7/RX/DT/SDO VSS VDD \
    RB0/AN12/INT0/FLT0/SDI/SDA RB1/AN10/INT1/SCK/SCL RB2/AN8/INT2/VMO RB3/AN9/CCP2/VPO \
    RB4/AN11/KBI0 RB5/KBI1/PGM RB6/KBI2/PGC RB7/KBI3/PGD";

#[test]
fn the_catalog_lists_each_pic_family_in_dip_and_soic() -> Result<(), String> {
    let list = catalog_listings()?;
    let pic_ids = pic_ids_for_land_tests(list)?;
    for id in pic_ids {
        let row = list
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| format!("catalog missing {id}"))?;
        assert_eq!(row.dock_category, "ic_mcu", "{id} is an MCU");
        assert!(
            row.package_labels
                .iter()
                .any(|label| label.contains("DIP") || label.contains("PDIP")),
            "{id} offers DIP: {:?}",
            row.package_labels
        );
        assert!(
            row.package_labels
                .iter()
                .any(|label| label.contains("SOIC")),
            "{id} offers SOIC: {:?}",
            row.package_labels
        );
        assert!(
            !row.datasheet_url.trim().is_empty(),
            "{id} cites a datasheet url"
        );
    }
    Ok(())
}

#[test]
fn pic12f675_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("pic12f675", "dip8", PIC12F675)?;
    assert_pinout("pic12f675", "soic8", PIC12F675)
}

#[test]
fn pic16f628a_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("pic16f628a", "dip18", PIC16F628A)?;
    assert_pinout("pic16f628a", "soic18", PIC16F628A)
}

#[test]
fn pic18f2550_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("pic18f2550", "dip28", PIC18F2550)?;
    assert_pinout("pic18f2550", "soic28", PIC18F2550)
}

#[test]
fn pic_keywords_stay_under_the_ic_filter_after_placement() -> Result<(), String> {
    for (id, package) in [
        ("pic12f675", "dip8"),
        ("pic16f628a", "dip18"),
        ("pic18f2550", "dip28"),
    ] {
        let part = make(id, package)?;
        let text = format!("{} {}", part.symbol.keywords, part.symbol.name);
        assert_eq!(category_from("", &text), Category::IcMcu, "{id} {package}");
    }
    Ok(())
}

#[test]
fn dip_pads_run_counterclockwise_on_the_narrow_row_spacing() -> Result<(), String> {
    let part = make("pic12f675", "dip8")?;
    assert_at(&part, "1", -3.81, -3.81)?;
    assert_at(&part, "4", -3.81, 3.81)?;
    assert_at(&part, "5", 3.81, 3.81)?;
    assert_at(&part, "8", 3.81, -3.81)?;
    assert_pad_size(&part, "1", 1.6, 1.6)?;
    let pad_one = pad(&part, "1")?;
    let drill = pad_one
        .drill
        .as_ref()
        .ok_or("pic12f675 dip8 pad 1 needs a drill")?;
    assert!((drill.size.x - 0.8).abs() < 0.001);
    let wide = make("pic18f2550", "dip28")?;
    assert_at(&wide, "1", -3.81, -16.51)?;
    assert_at(&wide, "28", 3.81, -16.51)?;
    assert_pad_size(&wide, "1", 1.6, 1.6)?;
    let wide_pad = pad(&wide, "1")?;
    let wide_drill = wide_pad
        .drill
        .as_ref()
        .ok_or("pic18f2550 dip28 pad 1 needs a drill")?;
    assert!((wide_drill.size.x - 0.8).abs() < 0.001);
    Ok(())
}

/// C04-007B PDIP-18: 7.62 mm row span and 2.54 mm pitch.
#[test]
fn pic16f628a_dip18_matches_the_c04_007b_land_pattern() -> Result<(), String> {
    let part = make("pic16f628a", "dip18")?;
    assert_at(&part, "1", -3.81, -10.16)?;
    assert_at(&part, "9", -3.81, 10.16)?;
    assert_at(&part, "10", 3.81, 10.16)?;
    assert_at(&part, "18", 3.81, -10.16)?;
    let size = pad(&part, "1")?.size;
    assert_eq!((size.x, size.y), (1.6, 1.6));
    let pad_one = pad(&part, "1")?;
    let drill = pad_one
        .drill
        .as_ref()
        .ok_or("pic16f628a dip18 pad 1 needs a drill")?;
    assert!((drill.size.x - 0.8).abs() < 0.001);
    Ok(())
}

/// C04-051B SOIC-18: 9.33 mm row span, 1.27 mm pitch, 1.67 by 0.60 mm pads.
#[test]
fn pic16f628a_soic18_matches_the_c04_051b_land_pattern() -> Result<(), String> {
    let part = make("pic16f628a", "soic18")?;
    assert_at(&part, "1", -4.665, -5.08)?;
    assert_at(&part, "9", -4.665, 5.08)?;
    assert_at(&part, "10", 4.665, 5.08)?;
    assert_at(&part, "18", 4.665, -5.08)?;
    let size = pad(&part, "1")?.size;
    assert_eq!((size.x, size.y), (1.67, 0.6));
    Ok(())
}

/// C04-052B SOIC-28: 9.33 mm row span, 1.27 mm pitch, 1.67 by 0.60 mm pads.
#[test]
fn pic18f2550_soic28_matches_the_c04_052b_land_pattern() -> Result<(), String> {
    let part = make("pic18f2550", "soic28")?;
    assert_at(&part, "1", -4.665, -8.255)?;
    assert_at(&part, "14", -4.665, 8.255)?;
    assert_at(&part, "15", 4.665, 8.255)?;
    assert_at(&part, "28", 4.665, -8.255)?;
    assert_pad_size(&part, "1", 1.67, 0.6)
}

#[test]
fn pic_land_test_uses_builtin_catalog_not_hand_list() -> Result<(), String> {
    let listings = catalog_listings()?;
    let ids = pic_ids_for_land_tests(listings)?;
    for row in listings.iter().filter(|row| row.id.starts_with("pic")) {
        assert!(
            ids.iter().any(|id| id == &row.id),
            "PIC catalog includes {}",
            row.id
        );
    }
    for want in ["pic12f675", "pic16f628a", "pic18f2550"] {
        assert!(
            ids.iter().any(|id| id == want),
            "catalog lists PIC family {want}"
        );
    }
    Ok(())
}

#[test]
fn pic_land_test_fails_when_catalog_selection_empty() -> Result<(), String> {
    let Err(said) = pic_ids_for_land_tests(&[]) else {
        return Err("empty PIC catalog must fail".into());
    };
    assert!(said.contains("PIC"), "message names PIC parts: {said}");
    Ok(())
}

#[test]
fn pic_land_test_fails_when_part_has_no_land_rule() -> Result<(), String> {
    let file = load_builtin("pic12f675")?;
    let mut pkg = file
        .package
        .first()
        .ok_or("pic12f675 needs a package")?
        .clone();
    pkg.drawing = "UNKNOWN-DRAWING".into();
    let part = make("pic12f675", &pkg.id)?;
    let Err(said) = assert_land_matches_drawing("pic12f675", &pkg, &part) else {
        return Err("a drawing with no land rule must fail".into());
    };
    assert!(
        said.contains("pic12f675") || said.contains("land"),
        "message names the failure: {said}"
    );
    Ok(())
}

#[test]
fn each_pic_land_matches_its_cited_drawing() -> Result<(), String> {
    for id in pic_ids_from_catalog()? {
        let file = load_builtin(&id)?;
        for pkg in &file.package {
            let part = make(&id, &pkg.id)?;
            assert_land_matches_drawing(&id, pkg, &part).map_err(|e| {
                format!(
                    "{id} {} ({}, basis {:?}): {e}",
                    pkg.id, pkg.drawing, pkg.land.basis
                )
            })?;
        }
    }
    Ok(())
}

#[test]
fn the_fabrication_outline_follows_the_turned_package_body() -> Result<(), String> {
    let part = make("pic12f675", "dip8")?;
    let file = load_builtin("pic12f675")?;
    let pkg = file
        .package
        .iter()
        .find(|p| p.id == "dip8")
        .ok_or_else(|| "no dip8 package".to_owned())?;
    // Pads run along y; the cited body width is between rows and length down the pins.
    let half_l = pkg.body_width_mm / 2.0;
    let half_w = pkg.body_length_mm / 2.0;
    let rect = part
        .footprint
        .graphics
        .iter()
        .find_map(|g| match g {
            Graphic::Rectangle {
                layer, start, end, ..
            } if layer == "F.Fab" => Some((start, end)),
            _ => None,
        })
        .ok_or_else(|| "no F.Fab rectangle".to_owned())?;
    let (start, end) = rect;
    assert!((start.x + half_l).abs() < 0.001 && (end.x - half_l).abs() < 0.001);
    assert!((start.y + half_w).abs() < 0.001 && (end.y - half_w).abs() < 0.001);
    Ok(())
}

#[test]
fn a_part_file_without_a_datasheet_url_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/pic12f675.toml").replace(
        "url = \"https://ww1.microchip.com/downloads/en/devicedoc/41190g.pdf\"",
        "url = \"\"",
    );
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet url must be refused".into());
    };
    assert!(said.contains("datasheet url"), "message names url");
    Ok(())
}

/// Pads must turn counterclockwise in fabrication coordinates (+y up), or the
/// part only fits from underneath.
fn ccw_twice_area(points: &[pcbcraft_geom::Point]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum()
}

#[test]
fn no_footprint_is_mirrored_on_the_board() -> Result<(), String> {
    const BOARD_HEIGHT: f64 = 100.0;
    const PLACE: pcbcraft_geom::Point = pcbcraft_geom::Point { x: 40.0, y: 30.0 };
    for id in pcbcraft_library::builtin_ids() {
        let file = load_builtin(id)?;
        for pkg in &file.package {
            let part = generate_builtin_part(&file, &pkg.id)?;
            let pads = &part.footprint.pads;
            if pads.iter().all(|p| p.position.y.abs() < 0.001) {
                continue;
            }
            let fab: Vec<_> = pads
                .iter()
                .map(|pad| {
                    let board = PLACE.offset(pad.position);
                    pcbcraft_geom::Point::new(board.x, BOARD_HEIGHT - board.y)
                })
                .collect();
            let twice_area = ccw_twice_area(&fab);
            assert!(twice_area > 0.0, "{id} {} is mirrored", pkg.id);
        }
    }
    Ok(())
}
