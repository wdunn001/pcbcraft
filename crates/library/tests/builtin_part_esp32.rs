//! Pin tables and pad layouts of the built-in Espressif parts, typed from the datasheets.
mod esp32_pin_consts;

use esp32_pin_consts::pin_names::{
    ESP32_C3_QFN32, ESP32_QFN48_5MM, ESP32_QFN48_6MM, ESP32_S3_QFN56, ESP32_S3_WROOM_1_MODULE,
};
use esp32_pin_consts::wroom::{
    WROOM_ANTENNA_ZONE_MM, WROOM_BODY_LENGTH_MM, WROOM_BODY_OFFSET_Y_MM, WROOM_BODY_WIDTH_MM,
    WROOM_EXPOSED_CENTER_X_MM, WROOM_EXPOSED_CENTER_Y_MM, WROOM_EXPOSED_LENGTH_MM,
    WROOM_EXPOSED_WIDTH_MM, WROOM_KEEPOUT_X_MAX_MM, WROOM_KEEPOUT_X_MIN_MM, WROOM_KEEPOUT_Y_MAX_MM,
    WROOM_KEEPOUT_Y_MIN_MM, WROOM_LAND_DRAWING,
};
use pcbcraft_geom::Point;
use pcbcraft_library::{
    GeneratedBuiltinPart, Graphic, PinKind, auto_fill, check_footprint, generate_builtin_part,
    load_builtin, parse_part_file, validate_pin_pad_map,
};

fn wroom_module_package() -> Result<pcbcraft_library::PackageVariant, String> {
    let file = load_builtin("esp32-s3-wroom-1")?;
    file.package
        .into_iter()
        .find(|pkg| pkg.id == "module")
        .ok_or_else(|| "esp32-s3-wroom-1 is missing its module package".into())
}

fn make(id: &str, package: &str) -> Result<GeneratedBuiltinPart, String> {
    generate_builtin_part(&load_builtin(id)?, package)
}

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

#[test]
fn esp32_c3_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("esp32-c3", "qfn32", ESP32_C3_QFN32)
}

#[test]
fn esp32_s3_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("esp32-s3", "qfn56", ESP32_S3_QFN56)
}

fn enable_pin_name(name: &str) -> bool {
    matches!(name, "CHIP_PU" | "CHIP_EN" | "EN")
}

/// Chip enable and power-up pins are inputs so checks can flag the wrong driver.
#[test]
fn esp32_enable_pins_are_inputs() -> Result<(), String> {
    const PACKAGES: &[(&str, &str)] = &[
        ("esp32", "qfn48_5mm"),
        ("esp32", "qfn48_6mm"),
        ("esp32-c3", "qfn32"),
        ("esp32-s3", "qfn56"),
        ("esp32-s3-wroom-1", "module"),
    ];
    for (id, package) in PACKAGES {
        let file = load_builtin(id)?;
        for variant in &file.package {
            if variant.id != *package {
                continue;
            }
            for pin in &variant.pin {
                if enable_pin_name(pin.name.as_str()) {
                    assert_eq!(
                        pin.kind,
                        PinKind::Input,
                        "{id} {package} pin {} in the part file",
                        pin.name
                    );
                }
            }
        }
        let part = make(id, package)?;
        for pin in &part.symbol.pins {
            if enable_pin_name(pin.name.as_str()) {
                assert_eq!(
                    pin.electrical_type.as_str(),
                    "input",
                    "{id} {package} generated pin {}",
                    pin.name
                );
            }
        }
    }
    Ok(())
}

#[test]
fn esp32_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("esp32", "qfn48_5mm", ESP32_QFN48_5MM)?;
    assert_pinout("esp32", "qfn48_6mm", ESP32_QFN48_6MM)
}

#[test]
fn esp32_s3_wroom_1_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("esp32-s3-wroom-1", "module", ESP32_S3_WROOM_1_MODULE)
}

const PAD_EPS: f64 = 0.02;

fn pad_center(
    footprint: &pcbcraft_library::FootprintDefinition,
    number: &str,
) -> Result<Point, String> {
    footprint
        .pads
        .iter()
        .find(|pad| pad.number == number)
        .map(|pad| pad.position)
        .ok_or_else(|| format!("footprint is missing pad {number}"))
}

fn pad_center_matches(
    footprint: &pcbcraft_library::FootprintDefinition,
    number: &str,
    want: Point,
) -> Result<(), String> {
    let got = pad_center(footprint, number)?;
    let close = |a: f64, b: f64| (a - b).abs() <= PAD_EPS;
    if close(got.x, want.x) && close(got.y, want.y) {
        Ok(())
    } else {
        Err(format!(
            "pad {number} centre was ({}, {}), want ({}, {})",
            got.x, got.y, want.x, want.y
        ))
    }
}

fn antenna_keepout_matches(
    footprint: &pcbcraft_library::FootprintDefinition,
    start: Point,
    end: Point,
) -> Result<(), String> {
    let matches = footprint.graphics.iter().any(|graphic| {
        matches!(
            graphic,
            Graphic::Rectangle {
                start: got_start,
                end: got_end,
                layer,
                ..
            } if layer == "pcbcraft.courtyard"
                && *got_start == start
                && *got_end == end
        )
    });
    if matches {
        Ok(())
    } else {
        Err("module footprint is missing the cited antenna keep-out rectangle".into())
    }
}

#[test]
fn esp32_s3_wroom_1_footprint_marks_the_antenna_keepout() -> Result<(), String> {
    let part = make("esp32-s3-wroom-1", "module")?;
    antenna_keepout_matches(
        &part.footprint,
        Point::new(WROOM_KEEPOUT_X_MIN_MM, WROOM_KEEPOUT_Y_MIN_MM),
        Point::new(WROOM_KEEPOUT_X_MAX_MM, WROOM_KEEPOUT_Y_MAX_MM),
    )
}

fn rectangles_on(
    footprint: &pcbcraft_library::FootprintDefinition,
    on: &str,
) -> Vec<(Point, Point)> {
    footprint
        .graphics
        .iter()
        .filter_map(|graphic| match graphic {
            Graphic::Rectangle {
                start, end, layer, ..
            } if layer == on => Some((*start, *end)),
            _ => None,
        })
        .collect()
}

/// The body outline has the given y limits, holds the keep-out and sits inside the courtyard.
fn assert_module_outline(id: &str, top: f64, bottom: f64) -> Result<(), String> {
    const EPS: f64 = 1e-6;
    let part = make(id, "module")?;
    let fab = rectangles_on(&part.footprint, "F.Fab");
    let [(body_min, body_max)] = fab.as_slice() else {
        return Err(format!("{id} needs one body outline, got {fab:?}"));
    };
    assert!(
        (body_min.y - top).abs() < EPS && (body_max.y - bottom).abs() < EPS,
        "{id} body runs from {} to {}, want {top} to {bottom}",
        body_min.y,
        body_max.y
    );
    let inside = |inner: (Point, Point), outer: (Point, Point)| {
        inner.0.x >= outer.0.x - EPS
            && inner.0.y >= outer.0.y - EPS
            && inner.1.x <= outer.1.x + EPS
            && inner.1.y <= outer.1.y + EPS
    };
    let body = (*body_min, *body_max);
    let yards = rectangles_on(&part.footprint, "pcbcraft.courtyard");
    let [courtyard, keepout] = yards.as_slice() else {
        return Err(format!(
            "{id} needs a courtyard and a keep-out, got {yards:?}"
        ));
    };
    assert!(
        inside(*keepout, body),
        "{id} keep-out {keepout:?} leaves the body {body:?}"
    );
    assert!(
        inside(body, *courtyard),
        "{id} body {body:?} leaves the courtyard {courtyard:?}"
    );
    let artwork: Vec<_> = check_footprint(&part.footprint)
        .into_iter()
        .filter(|finding| {
            finding.code.starts_with("lib_courtyard") || finding.code.starts_with("lib_silk")
        })
        .collect();
    assert!(artwork.is_empty(), "{id} artwork is wrong: {artwork:?}");
    Ok(())
}

#[test]
fn module_outlines_reach_over_the_antenna_end() -> Result<(), String> {
    assert_module_outline("esp32-s3-wroom-1", -15.75, 9.75)
}

#[test]
fn a_body_offset_on_a_centred_package_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/esp32-c3.toml").replacen(
        "body_width_mm",
        "body_offset_y_mm = 1.0\nbody_width_mm",
        1,
    );
    let Err(said) = parse_part_file(&text) else {
        return Err("a quad package must not take a body offset".into());
    };
    assert!(said.contains("body_offset_y_mm"), "message was: {said}");
    Ok(())
}

#[test]
fn wroom_1_part_file_geometry_matches_the_land_pattern_figure() -> Result<(), String> {
    let pkg = wroom_module_package()?;
    assert_eq!(pkg.drawing, WROOM_LAND_DRAWING);
    assert_eq!(pkg.body_length_mm, WROOM_BODY_LENGTH_MM);
    assert_eq!(pkg.body_width_mm, WROOM_BODY_WIDTH_MM);
    assert_eq!(pkg.body_offset_y_mm, WROOM_BODY_OFFSET_Y_MM);
    assert_eq!(pkg.land.tab_x_mm, WROOM_EXPOSED_CENTER_X_MM);
    assert_eq!(pkg.land.tab_y_mm, WROOM_EXPOSED_CENTER_Y_MM);
    let ko = pkg
        .antenna_keepout
        .as_ref()
        .ok_or("module package must cite antenna keep-out")?;
    assert_eq!(ko.drawing, WROOM_LAND_DRAWING);
    assert_eq!(ko.x_min_mm, WROOM_KEEPOUT_X_MIN_MM);
    assert_eq!(ko.x_max_mm, WROOM_KEEPOUT_X_MAX_MM);
    assert_eq!(ko.y_min_mm, WROOM_KEEPOUT_Y_MIN_MM);
    assert_eq!(ko.y_max_mm, WROOM_KEEPOUT_Y_MAX_MM);
    assert!(
        (WROOM_KEEPOUT_Y_MAX_MM - WROOM_KEEPOUT_Y_MIN_MM - WROOM_ANTENNA_ZONE_MM).abs() < 1e-6,
        "antenna zone depth should match the figure"
    );
    Ok(())
}

#[test]
fn wroom_1_exposed_pad_matches_the_land_pattern_figure() -> Result<(), String> {
    let part = make("esp32-s3-wroom-1", "module")?;
    pad_center_matches(
        &part.footprint,
        "41",
        Point::new(WROOM_EXPOSED_CENTER_X_MM, WROOM_EXPOSED_CENTER_Y_MM),
    )?;
    let pad = part
        .footprint
        .pads
        .iter()
        .find(|pad| pad.number == "41")
        .ok_or("missing exposed pad")?;
    let close = |a: f64, b: f64| (a - b).abs() <= PAD_EPS;
    if !close(pad.size.x, WROOM_EXPOSED_WIDTH_MM) || !close(pad.size.y, WROOM_EXPOSED_LENGTH_MM) {
        return Err(format!(
            "exposed pad size was ({}, {}), want ({}, {}) on {WROOM_LAND_DRAWING}",
            pad.size.x, pad.size.y, WROOM_EXPOSED_WIDTH_MM, WROOM_EXPOSED_LENGTH_MM
        ));
    }
    Ok(())
}

#[test]
fn esp32_s3_wroom_1_module_pads_match_the_land_pattern_figure() -> Result<(), String> {
    let part = make("esp32-s3-wroom-1", "module")?;
    pad_center_matches(&part.footprint, "1", Point::new(-8.75, -8.26))?;
    pad_center_matches(&part.footprint, "14", Point::new(-8.75, 8.25))?;
    pad_center_matches(&part.footprint, "15", Point::new(-6.985, 9.5))?;
    pad_center_matches(&part.footprint, "26", Point::new(6.985, 9.5))?;
    pad_center_matches(&part.footprint, "27", Point::new(8.75, 8.25))?;
    pad_center_matches(&part.footprint, "40", Point::new(8.75, -8.26))?;
    Ok(())
}

#[test]
fn esp32_builtin_packages_do_not_short_adjacent_pads() -> Result<(), String> {
    let packages = [
        ("esp32-c3", "qfn32"),
        ("esp32-s3", "qfn56"),
        ("esp32", "qfn48_5mm"),
        ("esp32", "qfn48_6mm"),
        ("esp32-s3-wroom-1", "module"),
    ];
    for (id, package) in packages {
        let part = make(id, package)?;
        let overlaps = check_footprint(&part.footprint)
            .into_iter()
            .filter(|finding| finding.code == "lib_pad_overlap")
            .collect::<Vec<_>>();
        assert!(
            overlaps.is_empty(),
            "{id} {package} has overlapping pads: {overlaps:?}"
        );
    }
    Ok(())
}

#[test]
fn an_esp32_part_file_without_a_datasheet_url_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/esp32-c3.toml").replace(
        "url = \"https://www.espressif.com/sites/default/files/documentation/esp32-c3_datasheet_en.pdf\"",
        "url = \"\"",
    );
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet url must be refused".into());
    };
    assert!(said.contains("datasheet url"), "message names url");
    Ok(())
}
