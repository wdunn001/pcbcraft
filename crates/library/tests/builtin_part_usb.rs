//! Pin and pad checks for built-in USB connectors and serial bridge parts.
use pcbcraft_geom::Point;
use pcbcraft_library::{
    FindingSeverity, FootprintPad, GeneratedBuiltinPart, auto_fill, builtin_ids, catalog_listings,
    check_footprint, generate_builtin_part, load_builtin, parse_part_file, validate_pin_pad_map,
};

fn make(id: &str, package: &str) -> Result<GeneratedBuiltinPart, String> {
    generate_builtin_part(&load_builtin(id)?, package)
}

fn pad_named<'a>(part: &'a GeneratedBuiltinPart, number: &str) -> Result<&'a FootprintPad, String> {
    part.footprint
        .pads
        .iter()
        .find(|p| p.number == number)
        .ok_or_else(|| format!("pad {number} is missing"))
}

fn assert_pin_pad_map(id: &str, package: &str) -> Result<(), String> {
    let part = make(id, package)?;
    let map = auto_fill(&part.symbol, &part.footprint);
    let findings = validate_pin_pad_map(&part.symbol, &part.footprint, &map);
    assert!(
        findings.is_empty(),
        "{id} {package} pin pad map: {findings:?}"
    );
    Ok(())
}

#[test]
fn the_catalog_lists_usb_connectors_and_serial_bridges() -> Result<(), String> {
    let list = catalog_listings()?;
    for (id, cat) in [
        ("usb4105-gf-a", "connector"),
        ("cp2102n", "ic_logic"),
        ("ft232rl", "ic_logic"),
        ("ch340g", "ic_logic"),
    ] {
        let row = list
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| format!("catalog missing {id}"))?;
        assert_eq!(row.dock_category, cat, "{id} category");
    }
    Ok(())
}

/// The library dock reads the catalog on every frame, so a read must not parse the files again.
#[test]
fn reading_the_catalog_again_returns_the_rows_already_parsed() -> Result<(), String> {
    let (first, second) = (catalog_listings()?, catalog_listings()?);
    assert_eq!(first.len(), builtin_ids().len(), "one row per part");
    assert!(
        std::ptr::eq(first, second),
        "the second read parsed the part files again"
    );
    Ok(())
}

#[test]
fn usb_type_c_receptacle_pins_match_its_footprint_pads() -> Result<(), String> {
    assert_pin_pad_map("usb4105-gf-a", "smt_top")
}

/// USB4105 revision B4, sheet 1, recommended PCB layout seen from the component side:
/// solder tails at the top, board edge at the bottom, contacts listed left to right.
#[test]
fn usb_type_c_contacts_follow_the_maker_layout_from_a1_on_the_left() -> Result<(), String> {
    let part = make("usb4105-gf-a", "smt_top")?;
    let front = pad_named(&part, "14")?.position;
    for (number, name, x) in [
        ("1", "GND", -3.2),
        ("2", "VBUS", -2.4),
        ("3", "SBU2", -1.75),
        ("4", "CC1", -1.25),
        ("5", "D-", -0.75),
        ("6", "D+", -0.25),
        ("7", "D-", 0.25),
        ("8", "D+", 0.75),
        ("9", "SBU1", 1.25),
        ("10", "CC2", 1.75),
        ("11", "VBUS", 2.4),
        ("12", "GND", 3.2),
    ] {
        let pin = part
            .symbol
            .pins
            .iter()
            .find(|p| p.number == number)
            .ok_or_else(|| format!("pin {number} is missing"))?;
        assert_eq!(pin.name, name, "signal on contact {number}");
        let at = pad_named(&part, number)?.position;
        assert!(
            (at.x - x).abs() < 0.001,
            "contact {number} ({name}) sits at x {}, the drawing has {x}",
            at.x
        );
        // Contact edge 4.18 behind the front stakes, plus half of the 1.15 pad.
        assert!(
            (front.y - at.y - 4.755).abs() < 0.001,
            "contact {number} ({name}) is not on the tail side of the front stakes"
        );
    }
    Ok(())
}

/// Shortest distance from `point` to the copper rectangle of an unrotated pad.
fn distance_to_pad(point: Point, pad: &FootprintPad) -> f64 {
    let dx = ((point.x - pad.position.x).abs() - pad.size.x / 2.0).max(0.0);
    let dy = ((point.y - pad.position.y).abs() - pad.size.y / 2.0).max(0.0);
    dx.hypot(dy)
}

#[test]
fn no_unplated_hole_cuts_into_a_pad() -> Result<(), String> {
    for id in builtin_ids() {
        let file = load_builtin(id)?;
        for pkg in &file.package {
            let part = generate_builtin_part(&file, &pkg.id)?;
            let (holes, copper): (Vec<_>, Vec<_>) = part
                .footprint
                .pads
                .iter()
                .partition(|p| p.pad_type == "unplated");
            for hole in holes {
                let drill = hole
                    .drill
                    .as_ref()
                    .ok_or_else(|| format!("{id} {} has a hole with no drill", pkg.id))?;
                let radius = drill.size.x.max(drill.size.y) / 2.0;
                for pad in &copper {
                    assert!(
                        distance_to_pad(hole.position, pad) > radius,
                        "{id} {}: the hole at {:?} cuts into pad {}",
                        pkg.id,
                        hole.position,
                        pad.number
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn usb_type_c_shell_stakes_keep_the_cited_oval_size_and_slot_drill() -> Result<(), String> {
    let part = make("usb4105-gf-a", "smt_top")?;
    let stake = pad_named(&part, "13")?;
    if stake.size != Point::new(1.0, 2.1) {
        return Err(format!("stake 13 copper size {:?}", stake.size));
    }
    if stake.shape != "oval" {
        return Err("stake 13 must be oval".into());
    }
    let drill = stake.drill.as_ref().ok_or("stake 13 needs a drill")?;
    if drill.size != Point::new(0.6, 1.7) {
        return Err(format!("stake 13 drill {:?}", drill.size));
    }
    Ok(())
}

#[test]
fn usb_type_c_has_two_locating_holes_from_the_maker_drawing() -> Result<(), String> {
    let part = make("usb4105-gf-a", "smt_top")?;
    let holes: Vec<_> = part
        .footprint
        .pads
        .iter()
        .filter(|p| p.pad_type == "unplated" && p.number.is_empty())
        .collect();
    if holes.len() != 2 {
        return Err(format!("expected two locating holes, got {}", holes.len()));
    }
    // The drawing puts the pegs 5.78 apart and 3.68 behind the front stakes.
    let front = pad_named(&part, "14")?.position;
    for hole in holes {
        let drill = hole.drill.as_ref().ok_or("a locating hole needs a drill")?;
        if drill.size != Point::new(0.65, 0.65) {
            return Err(format!("locating hole drill {:?}", drill.size));
        }
        if hole.size != Point::default() {
            return Err(format!("a locating hole has no land, got {:?}", hole.size));
        }
        let at = hole.position;
        if (at.x.abs() - 2.89).abs() > 0.001 || (front.y - at.y - 3.68).abs() > 0.001 {
            return Err(format!("locating hole position {at:?}"));
        }
    }
    Ok(())
}

#[test]
fn cp2102n_qfn24_pins_match_its_footprint_pads() -> Result<(), String> {
    assert_pin_pad_map("cp2102n", "gqfn24")
}

#[test]
fn cp2102n_qfn24_land_pads_do_not_overlap() -> Result<(), String> {
    let part = make("cp2102n", "gqfn24")?;
    let overlap = check_footprint(&part.footprint)
        .into_iter()
        .any(|f| f.code == "lib_pad_overlap" && f.severity == FindingSeverity::Error);
    assert!(!overlap, "cp2102n gqfn24 pads must not share copper");
    Ok(())
}

#[test]
fn ft232rl_ssop28_pins_match_its_footprint_pads() -> Result<(), String> {
    assert_pin_pad_map("ft232rl", "ssop28")
}

#[test]
fn ch340g_sop16_pins_match_its_footprint_pads() -> Result<(), String> {
    assert_pin_pad_map("ch340g", "sop16")
}

#[test]
fn a_part_file_without_a_datasheet_revision_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/usb4105-gf-a.toml")
        .replace("revision = \"USB4105-B4\"", "revision = \"\"");
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet revision must be refused".into());
    };
    assert!(
        said.contains("datasheet revision"),
        "message names revision"
    );
    Ok(())
}
