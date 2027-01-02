//! Pin tables and pad layouts of built-in addressable LEDs, typed from the datasheets.
use pcbcraft_library::{
    FootprintPad, GeneratedBuiltinPart, PinKind, auto_fill, generate_builtin_part, load_builtin,
    parse_part_file, validate_pin_pad_map,
};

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

fn assert_kind(id: &str, package: &str, number: &str, kind: PinKind) -> Result<(), String> {
    let part = make(id, package)?;
    part.symbol
        .pins
        .iter()
        .find(|p| p.number == number)
        .ok_or_else(|| format!("no pin {number}"))?;
    assert_eq!(
        pin_electrical_for(&part, number)?,
        pcbcraft_library::pin_electrical_type_for_kind(kind),
        "{id} pin {number}"
    );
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

fn pin_electrical_for<'a>(part: &'a GeneratedBuiltinPart, number: &str) -> Result<&'a str, String> {
    part.symbol
        .pins
        .iter()
        .find(|p| p.number == number)
        .map(|p| p.electrical_type.as_str())
        .ok_or_else(|| format!("no pin {number}"))
}

const WS2812B_5050: &str = "VDD DOUT VSS DIN";

const WS2812D_F5: &str = "DOUT VDD GND DIN";

#[test]
fn ws2812b_pins_match_the_datasheet_on_every_package() -> Result<(), String> {
    assert_pinout("ws2812b", "led5050", WS2812B_5050)?;
    assert_kind("ws2812b", "led5050", "1", PinKind::PowerIn)?;
    assert_kind("ws2812b", "led5050", "2", PinKind::Output)?;
    assert_kind("ws2812b", "led5050", "4", PinKind::Input)?;
    Ok(())
}

// WS2812B.pdf, solder pad layout, page 2: 4.9 mm between pad centres horizontally,
// 3.2 mm vertically, each pad 1.5 by 1.0 mm.
#[test]
fn ws2812b_5050_pads_match_the_datasheet_layout() -> Result<(), String> {
    let part = make("ws2812b", "led5050")?;
    for (number, x, y) in [
        ("1", -2.45, -1.6),
        ("2", -2.45, 1.6),
        ("3", 2.45, 1.6),
        ("4", 2.45, -1.6),
    ] {
        assert_at(&part, number, x, y)?;
        let size = pad(&part, number)?.size;
        assert_eq!((size.x, size.y), (1.5, 1.0), "pad {number}");
    }
    Ok(())
}

#[test]
fn ws2812d_f5_pins_match_the_datasheet_on_every_package() -> Result<(), String> {
    assert_pinout("ws2812d-f5", "led5mm", WS2812D_F5)?;
    assert_kind("ws2812d-f5", "led5mm", "1", PinKind::Output)?;
    assert_kind("ws2812d-f5", "led5mm", "2", PinKind::PowerIn)?;
    assert_kind("ws2812d-f5", "led5mm", "4", PinKind::Input)?;
    Ok(())
}

#[test]
fn an_led_part_file_without_a_datasheet_url_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/ws2812b.toml").replace(
        "url = \"https://cdn-shop.adafruit.com/datasheets/WS2812B.pdf\"",
        "url = \"\"",
    );
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet url must be refused".into());
    };
    assert!(said.contains("datasheet url"), "message names url");
    Ok(())
}

#[test]
fn embedded_led_parts_use_the_led_dock_category() -> Result<(), String> {
    for id in ["ws2812b", "ws2812d-f5"] {
        let file = load_builtin(id)?;
        assert_eq!(file.part.dock_category, "led", "{id}");
    }
    Ok(())
}
