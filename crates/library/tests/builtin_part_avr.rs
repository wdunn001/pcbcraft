//! Pin tables and pad layouts of the built-in AVR parts, typed from the datasheets.
use pcbcraft_library::{
    FootprintPad, GeneratedBuiltinPart, auto_fill, builtin_ids, generate_builtin_part,
    load_builtin, parse_part_file, validate_pin_pad_map,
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

const SELF_SRC: &str = include_str!("builtin_part_avr.rs");

fn test_doc_comment(fn_name: &str) -> Result<String, String> {
    let needle = format!("fn {fn_name}");
    let start = SELF_SRC
        .find(&needle)
        .ok_or_else(|| format!("builtin_part_avr.rs is missing {fn_name}"))?;
    let before = &SELF_SRC[..start];
    let mut lines = Vec::new();
    for line in before.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("#[") {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("///") else {
            break;
        };
        lines.push(rest.trim());
    }
    lines.reverse();
    if lines.is_empty() {
        return Err(format!("{fn_name} must have a doc comment"));
    }
    Ok(lines.join(" "))
}

// 2586Q-AVR-08/2013, figure 1-1, page 2 (ATtiny25/45/85).
const ATTINY25: &str = "PB5/PCINT5/~RESET/ADC0/dW PB3/PCINT3/XTAL1/CLKI/~OC1B/ADC3 \
    PB4/PCINT4/XTAL2/CLKO/OC1B/ADC2 GND PB0/MOSI/DI/SDA/AIN0/OC0A/~OC1A/AREF/PCINT0 \
    PB1/MISO/DO/AIN1/OC0B/OC1A/PCINT1 PB2/SCK/USCK/SCL/ADC1/T0/INT0/PCINT2 VCC";

// 2586Q-AVR-08/2013, figure 1-1, page 2.
const ATTINY85: &str = "PB5/PCINT5/~RESET/ADC0/dW PB3/PCINT3/XTAL1/CLKI/~OC1B/ADC3 \
    PB4/PCINT4/XTAL2/CLKO/OC1B/ADC2 GND PB0/MOSI/DI/SDA/AIN0/OC0A/~OC1A/AREF/PCINT0 \
    PB1/MISO/DO/AIN1/OC0B/OC1A/PCINT1 PB2/SCK/USCK/SCL/ADC1/T0/INT0/PCINT2 VCC";

// DS40002061B, figure 1-1, 28 SPDIP, page 12.
const ATMEGA328P_DIP: &str = "PC6/PCINT14/~RESET PD0/PCINT16/RXD PD1/PCINT17/TXD \
    PD2/PCINT18/INT0 PD3/PCINT19/OC2B/INT1 PD4/PCINT20/XCK/T0 VCC GND PB6/PCINT6/XTAL1/TOSC1 \
    PB7/PCINT7/XTAL2/TOSC2 PD5/PCINT21/OC0B/T1 PD6/PCINT22/OC0A/AIN0 PD7/PCINT23/AIN1 \
    PB0/PCINT0/CLKO/ICP1 PB1/OC1A/PCINT1 PB2/~SS/OC1B/PCINT2 PB3/MOSI/OC2A/PCINT3 \
    PB4/MISO/PCINT4 PB5/SCK/PCINT5 AVCC AREF GND PC0/ADC0/PCINT8 PC1/ADC1/PCINT9 \
    PC2/ADC2/PCINT10 PC3/ADC3/PCINT11 PC4/ADC4/SDA/PCINT12 PC5/ADC5/SCL/PCINT13";

// DS40002061B, figure 1-1, 32 TQFP, page 12.
const ATMEGA328P_TQFP: &str = "PD3/PCINT19/OC2B/INT1 PD4/PCINT20/XCK/T0 GND VCC GND VCC \
    PB6/PCINT6/XTAL1/TOSC1 PB7/PCINT7/XTAL2/TOSC2 PD5/PCINT21/OC0B/T1 PD6/PCINT22/OC0A/AIN0 \
    PD7/PCINT23/AIN1 PB0/PCINT0/CLKO/ICP1 PB1/OC1A/PCINT1 PB2/~SS/OC1B/PCINT2 \
    PB3/MOSI/OC2A/PCINT3 PB4/MISO/PCINT4 PB5/SCK/PCINT5 AVCC ADC6 AREF GND ADC7 \
    PC0/ADC0/PCINT8 PC1/ADC1/PCINT9 PC2/ADC2/PCINT10 PC3/ADC3/PCINT11 PC4/ADC4/SDA/PCINT12 \
    PC5/ADC5/SCL/PCINT13 PC6/PCINT14/~RESET PD0/PCINT16/RXD PD1/PCINT17/TXD PD2/PCINT18/INT0";

#[test]
fn attiny25_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("attiny25", "dip8", ATTINY25)?;
    assert_pinout("attiny25", "soic8_208", ATTINY25)
}

#[test]
fn attiny85_pins_carry_the_datasheet_names() -> Result<(), String> {
    assert_pinout("attiny85", "dip8", ATTINY85)?;
    assert_pinout("attiny85", "soic8_208", ATTINY85)
}

#[test]
fn atmega168pa_pins_carry_the_datasheet_names_per_package() -> Result<(), String> {
    assert_pinout("atmega168pa", "dip28", ATMEGA328P_DIP)?;
    assert_pinout("atmega168pa", "tqfp32", ATMEGA328P_TQFP)
}

#[test]
fn atmega328p_pins_carry_the_datasheet_names_per_package() -> Result<(), String> {
    assert_pinout("atmega328p", "dip28", ATMEGA328P_DIP)?;
    assert_pinout("atmega328p", "tqfp32", ATMEGA328P_TQFP)
}

#[test]
fn tqfp32_pads_run_counterclockwise_on_the_land_pattern() -> Result<(), String> {
    // C04-2074B: rows 8.50 apart, pads 0.55 by 1.60 at 0.80 pitch.
    for id in ["atmega168pa", "atmega328p"] {
        let part = make(id, "tqfp32")?;
        assert_at(&part, "1", -4.25, -2.8)?;
        assert_at(&part, "9", -2.8, 4.25)?;
        assert_at(&part, "17", 4.25, 2.8)?;
        assert_at(&part, "25", 2.8, -4.25)?;
        assert_pad_size(&part, "1", 1.6, 0.55)?;
    }
    Ok(())
}

/// 28P3 / C04-070B: 7.62 mm row span, 2.54 mm pitch, 1.6 mm square pads, 0.8 mm drill.
#[test]
fn atmega_dip28_matches_the_28p3_land_pattern() -> Result<(), String> {
    for id in ["atmega168pa", "atmega328p"] {
        let part = make(id, "dip28")?;
        assert_at(&part, "1", -3.81, -16.51)?;
        assert_at(&part, "14", -3.81, 16.51)?;
        assert_at(&part, "15", 3.81, 16.51)?;
        assert_at(&part, "28", 3.81, -16.51)?;
        assert_pad_size(&part, "1", 1.6, 1.6)?;
        let pad1 = pad(&part, "1")?;
        let drill = pad1
            .drill
            .as_ref()
            .ok_or_else(|| format!("{id} dip28 pad 1 needs a drill"))?;
        assert!((drill.size.x - 0.8).abs() < 0.001);
    }
    Ok(())
}

#[test]
fn eight_p3_land_comment_cites_page_207() -> Result<(), String> {
    let comment = test_doc_comment("attiny_dip8_matches_the_8p3_land_pattern")?;
    if !comment.contains("page 207") {
        return Err("8P3 land test comment must cite page 207".into());
    }
    if comment.to_ascii_lowercase().contains("figure 1-1") {
        return Err("8P3 land test comment must not cite figure 1-1".into());
    }
    Ok(())
}

#[test]
fn eight_s2_land_comment_cites_page_208() -> Result<(), String> {
    let comment = test_doc_comment("attiny85_soic_is_the_wide_body_the_maker_ships")?;
    if !comment.contains("page 208") {
        return Err("8S2 land test comment must cite page 208".into());
    }
    if comment.to_ascii_lowercase().contains("figure 1-1") {
        return Err("8S2 land test comment must not cite figure 1-1".into());
    }
    Ok(())
}

#[test]
fn pin_name_comments_still_cite_page_2() -> Result<(), String> {
    for name in ["ATTINY25", "ATTINY85"] {
        let needle = format!("const {name}");
        let start = SELF_SRC
            .find(&needle)
            .ok_or_else(|| format!("builtin_part_avr.rs is missing {name}"))?;
        let before = &SELF_SRC[..start];
        let mut found = false;
        for line in before.lines().rev() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Some(rest) = trimmed.strip_prefix("//") else {
                break;
            };
            let text = rest.trim();
            if text.contains("page 2") {
                found = true;
                break;
            }
        }
        if !found {
            return Err(format!("{name} pin table comment must cite page 2"));
        }
    }
    Ok(())
}

/// 8P3 rev. B, page 207: 7.62 mm span, 2.54 mm pitch, 1.6 mm pads, 0.8 mm drill.
#[test]
fn attiny_dip8_matches_the_8p3_land_pattern() -> Result<(), String> {
    for id in ["attiny25", "attiny85"] {
        let part = make(id, "dip8")?;
        assert_at(&part, "1", -3.81, -3.81)?;
        assert_at(&part, "4", -3.81, 3.81)?;
        assert_at(&part, "5", 3.81, 3.81)?;
        assert_at(&part, "8", 3.81, -3.81)?;
        assert_pad_size(&part, "1", 1.6, 1.6)?;
        let pad1 = pad(&part, "1")?;
        let drill = pad1
            .drill
            .as_ref()
            .ok_or_else(|| format!("{id} dip8 pad 1 needs a drill"))?;
        assert!((drill.size.x - 0.8).abs() < 0.001);
    }
    Ok(())
}

#[test]
fn attiny25_soic8_208_matches_the_wide_8s2_land_pattern() -> Result<(), String> {
    let part = make("attiny25", "soic8_208")?;
    assert_at(&part, "1", -3.715, -1.905)?;
    assert_at(&part, "8", 3.715, -1.905)?;
    assert_pad_size(&part, "1", 1.53, 0.6)?;
    Ok(())
}

/// 8S2 rev. F wide body, page 208: pads 1.53 by 0.60 mm.
#[test]
fn attiny85_soic_is_the_wide_body_the_maker_ships() -> Result<(), String> {
    let part = make("attiny85", "soic8_208")?;
    assert_at(&part, "1", -3.715, -1.905)?;
    assert_at(&part, "8", 3.715, -1.905)?;
    assert_pad_size(&part, "1", 1.53, 0.6)
}

#[test]
fn an_avr_part_file_without_a_datasheet_url_is_refused() -> Result<(), String> {
    let text = include_str!("../data/parts/attiny25.toml").replace(
        "url = \"https://ww1.microchip.com/downloads/en/DeviceDoc/Atmel-2586-AVR-8-bit-Microcontroller-ATtiny25-ATtiny45-ATtiny85_Datasheet.pdf\"",
        "url = \"\"",
    );
    let Err(said) = parse_part_file(&text) else {
        return Err("empty datasheet url must be refused".into());
    };
    assert!(said.contains("datasheet url"), "message names url");
    Ok(())
}

#[test]
fn embedded_avr_catalog_lists_four_microcontrollers() -> Result<(), String> {
    const AVR_PARTS: &[&str] = &["attiny25", "attiny85", "atmega168pa", "atmega328p"];
    let ids: Vec<_> = builtin_ids().to_vec();
    for part in AVR_PARTS {
        assert!(ids.contains(part), "catalog lists {part}");
    }
    for id in AVR_PARTS {
        let file = load_builtin(id)?;
        assert_eq!(file.part.dock_category, "ic_mcu", "{id} dock category");
    }
    Ok(())
}
