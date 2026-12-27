use pcbcraft_library::{
    auto_fill, builtin_ids, generate_builtin_part, load_builtin, parse_part_file,
    validate_pin_pad_map,
};

fn every_package_maps(id: &str) -> Result<(), String> {
    let file = load_builtin(id)?;
    for pkg in &file.package {
        let made = generate_builtin_part(&file, &pkg.id)?;
        let map = auto_fill(&made.symbol, &made.footprint);
        let findings = validate_pin_pad_map(&made.symbol, &made.footprint, &map);
        if !findings.is_empty() {
            return Err(format!(
                "{id} package {}: pin pad findings: {:?}",
                pkg.id, findings
            ));
        }
        for pin in &made.symbol.pins {
            if pin.electrical_type.is_empty() {
                return Err(format!(
                    "{id} package {} pin {} has no electrical type",
                    pkg.id, pin.number
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn pic12f675_symbol_pins_match_footprint_pads_on_every_package() -> Result<(), String> {
    every_package_maps("pic12f675")
}

#[test]
fn pic16f628a_symbol_pins_match_footprint_pads_on_every_package() -> Result<(), String> {
    every_package_maps("pic16f628a")
}

#[test]
fn pic18f2550_symbol_pins_match_footprint_pads_on_every_package() -> Result<(), String> {
    every_package_maps("pic18f2550")
}

#[test]
fn a_part_file_without_a_datasheet_revision_is_refused() -> Result<(), String> {
    let mut text = include_str!("../data/parts/pic12f675.toml").to_owned();
    text = text.replace("revision = \"DS41190G\"", "revision = \"\"");
    let parsed = parse_part_file(&text);
    assert!(
        parsed.is_err(),
        "empty datasheet revision must be refused, got {:?}",
        parsed.ok()
    );
    assert!(
        parsed.unwrap_err().contains("datasheet revision"),
        "message names revision"
    );
    Ok(())
}

#[test]
fn embedded_pic_parts_are_three_families() -> Result<(), String> {
    assert_eq!(
        builtin_ids(),
        ["pic12f675", "pic16f628a", "pic18f2550"],
        "catalog order"
    );
    Ok(())
}
