//! Pin tables and pad layouts of the built-in regulators, typed from the datasheets.
use pcbcraft_library::{
    FootprintPad, GeneratedBuiltinPart, Graphic, auto_fill, generate_builtin_part, load_builtin,
    parse_part_file, validate_pin_pad_map,
};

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

// SNOSBT0L, TO-220 pin functions, page 3.
#[test]
fn lm7805_pins_are_input_ground_output() -> Result<(), String> {
    assert_pinout("lm7805", "to220", "INPUT GND OUTPUT")
}

// SLVS044Z, figure 5-2, page 5.
#[test]
fn lm317_pins_are_adjust_output_input() -> Result<(), String> {
    assert_pinout("lm317", "to220", "ADJUST OUTPUT INPUT")
}

// SNOS412Q, table 6-1, page 3. Pin 4 is the tab.
#[test]
fn lm1117_33_pins_include_the_output_tab() -> Result<(), String> {
    assert_pinout("lm1117-33", "sot223", "ADJ/GND VOUT VIN VOUT")?;
    let part = make("lm1117-33", "sot223")?;
    assert_at(&part, "1", -2.9, -2.3)?;
    assert_at(&part, "3", -2.9, 2.3)?;
    assert_at(&part, "4", 2.9, 0.0)?;
    let tab = pad(&part, "4")?.size;
    assert_eq!((tab.x, tab.y), (2.15, 3.25));
    Ok(())
}

// DS39724 Rev. 2 - 2, SOT25 pin assignments, pages 1 and 2.
#[test]
fn ap2112k_33_pins_put_output_above_input() -> Result<(), String> {
    assert_pinout("ap2112k-33", "sot235", "VIN GND EN NC VOUT")?;
    let part = make("ap2112k-33", "sot235")?;
    assert_at(&part, "1", -1.2, -0.95)?;
    assert_at(&part, "3", -1.2, 0.95)?;
    assert_at(&part, "4", 1.2, 0.95)?;
    assert_at(&part, "5", 1.2, -0.95)
}

#[test]
fn to220_pins_run_left_to_right() -> Result<(), String> {
    let part = make("lm7805", "to220")?;
    assert_at(&part, "1", -2.54, 0.0)?;
    assert_at(&part, "3", 2.54, 0.0)
}

#[test]
fn every_to220_pin_one_dot_sits_outside_the_body_outline() -> Result<(), String> {
    let body_l = 10.16;
    let body_w = 4.7;
    for id in ["lm7805", "lm317"] {
        let part = make(id, "to220")?;
        let (at, ink) = part
            .footprint
            .graphics
            .iter()
            .find_map(|graphic| match graphic {
                Graphic::Circle {
                    center,
                    radius,
                    width,
                    ..
                } => Some((*center, radius + width / 2.0)),
                _ => None,
            })
            .ok_or_else(|| format!("{id} to220: there is no pin 1 dot"))?;
        assert!(
            at.x.abs() - ink > body_l / 2.0 || at.y.abs() - ink > body_w / 2.0,
            "{id} to220: the dot is under the body outline"
        );
        assert!(
            at.x < 0.0 && at.y < 0.0,
            "{id} to220: the dot should sit by pad 1"
        );
    }
    Ok(())
}

#[test]
fn a_regulator_part_file_without_a_datasheet_url_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/lm7805.toml").replace(
        "url = \"https://www.ti.com/lit/ds/symlink/lm340.pdf\"",
        "url = \"\"",
    );
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet url must be refused".into());
    };
    assert!(said.contains("datasheet url"), "message names url");
    Ok(())
}

#[test]
fn embedded_regulator_parts_follow_pic_families_in_the_catalog() -> Result<(), String> {
    use pcbcraft_library::builtin_ids;
    let ids: Vec<_> = builtin_ids().to_vec();
    for part in ["lm7805", "lm1117-33", "lm317", "ap2112k-33"] {
        assert!(ids.contains(&part), "catalog lists {part}");
    }
    for id in ["lm7805", "lm1117-33", "lm317", "ap2112k-33"] {
        let file = load_builtin(id)?;
        assert_eq!(
            file.part.dock_category, "ic_regulator",
            "{id} dock category"
        );
    }
    Ok(())
}
