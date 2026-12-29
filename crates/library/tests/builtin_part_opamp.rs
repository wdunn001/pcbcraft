//! Pin tables and pad layouts of the built-in op amps and comparators, typed from the datasheets.
use pcbcraft_library::{
    GeneratedBuiltinPart, PinKind, auto_fill, builtin_ids, generate_builtin_part, load_builtin,
    parse_part_file, validate_pin_pad_map,
};

fn make(id: &str, package: &str) -> Result<GeneratedBuiltinPart, String> {
    generate_builtin_part(&load_builtin(id)?, package)
}

/// `names` lists pin 1 first, with `_` for a space inside a name.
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
        .map(|(i, name)| format!("{}={}", i + 1, name.replace('_', " ")))
        .collect();
    assert_eq!(got, want, "{id} {package}");
    let map = auto_fill(&part.symbol, &part.footprint);
    let findings = validate_pin_pad_map(&part.symbol, &part.footprint, &map);
    assert!(findings.is_empty(), "{id} {package}: {findings:?}");
    Ok(())
}

// SNOSBJ1E, pin configuration, page 20.
const LM311: &str = "GND IN+ IN- V- BALANCE BALANCE/STROBE OUTPUT V+";

// SLOS080W, pin configuration, page 3.
const TL071: &str = "OFFSET_N1 IN- IN+ V- OFFSET_N2 OUT V+ NC";

// SNOSC25D, pin configuration, page 3.
const LM741: &str = "OFFSET_N1 IN- IN+ V- OFFSET_N2 OUT V+ NC";

// SLOS068AB, pin configuration, page 3.
const LM358: &str = "OUTA INA- INA+ GND INB+ INB- OUTB VCC";

// SLOS080W, pin configuration, page 5.
const TL072: &str = "OUTA INA- INA+ V- INB+ INB- OUTB V+";

// SLCS005AH, pin configuration, page 3.
const LM393: &str = "OUTA INA- INA+ GND INB+ INB- OUTB VCC";

// SLOS066AE, pin configuration, page 3.
const LM324: &str = "OUT1 IN1- IN1+ VCC IN2+ IN2- OUT2 OUT3 IN3- IN3+ GND IN4+ IN4- OUT4";

// SLOS080W, pin configuration, page 8.
const TL074: &str = "OUT1 IN1- IN1+ V+ IN2+ IN2- OUT2 OUT3 IN3- IN3+ V- IN4+ IN4- OUT4";

#[test]
fn lm311_pins_match_snosbj1e_on_every_package() -> Result<(), String> {
    assert_pinout("lm311", "dip8", LM311)?;
    assert_pinout("lm311", "soic8", LM311)
}

#[test]
fn tl071_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("tl071", "dip8", TL071)?;
    assert_pinout("tl071", "soic8", TL071)
}

#[test]
fn lm741_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("lm741", "dip8", LM741)
}

#[test]
fn lm358_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("lm358", "dip8", LM358)?;
    assert_pinout("lm358", "soic8", LM358)
}

#[test]
fn tl072_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("tl072", "dip8", TL072)?;
    assert_pinout("tl072", "soic8", TL072)
}

#[test]
fn lm393_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("lm393", "dip8", LM393)?;
    assert_pinout("lm393", "soic8", LM393)
}

#[test]
fn lm324_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("lm324", "dip14", LM324)?;
    assert_pinout("lm324", "soic14", LM324)
}

#[test]
fn tl074_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("tl074", "dip14", TL074)?;
    assert_pinout("tl074", "soic14", TL074)
}

#[test]
fn an_opamp_part_file_without_a_datasheet_url_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/lm358.toml").replace(
        "url = \"https://www.ti.com/lit/ds/symlink/lm358.pdf\"",
        "url = \"\"",
    );
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet url must be refused".into());
    };
    assert!(said.contains("datasheet url"), "message names url");
    Ok(())
}

#[test]
fn embedded_opamp_parts_use_the_analog_dock_category() -> Result<(), String> {
    const OPAMP_PARTS: &[&str] = &[
        "lm741", "tl071", "lm358", "tl072", "lm324", "tl074", "lm393", "lm311",
    ];
    let ids: Vec<_> = builtin_ids().to_vec();
    for part in OPAMP_PARTS {
        assert!(ids.contains(part), "catalog lists {part}");
    }
    for id in OPAMP_PARTS {
        let file = load_builtin(id)?;
        assert_eq!(file.part.dock_category, "ic_analog", "{id} dock category");
    }
    Ok(())
}

/// Supply pins take power, unused pins stay unconnected and outputs are not inputs.
#[test]
fn opamp_pin_kinds_follow_their_names() -> Result<(), String> {
    for id in [
        "lm741", "tl071", "lm358", "tl072", "lm324", "tl074", "lm393", "lm311",
    ] {
        for package in &load_builtin(id)?.package {
            for pin in &package.pin {
                let name = pin.name.as_str();
                let ok = if ["V+", "V-", "VCC", "GND"].contains(&name) {
                    pin.kind == PinKind::PowerIn
                } else if name == "NC" {
                    pin.kind == PinKind::NoConnect
                } else if name.starts_with("OUT") {
                    matches!(pin.kind, PinKind::Output | PinKind::OpenCollector)
                } else {
                    true
                };
                assert!(ok, "{id} {} pin {name} is {:?}", package.id, pin.kind);
            }
        }
    }
    Ok(())
}
