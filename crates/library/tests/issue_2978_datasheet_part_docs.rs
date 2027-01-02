//! Issue #2978: `docs/library-tab.md` documents circuit compare ticks for datasheet parts.

fn making_a_part_from_datasheet_section() -> Result<String, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/library-tab.md");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let start = text
        .find("## Making a part from its datasheet")
        .ok_or("missing Making a part from its datasheet section")?;
    let rest = &text[start..];
    let end = rest[1..]
        .find("\n## ")
        .map(|idx| idx + 1)
        .unwrap_or(rest.len());
    Ok(rest[..end].to_string())
}

#[test]
fn read_with_assistant_documents_circuit_question_after_sizes_when_code_matches()
-> Result<(), String> {
    let section = making_a_part_from_datasheet_section()?;
    let needle = "then the circuit as a third question after the sizes";
    if !section.contains(needle) {
        return Err(format!(
            "library-tab.md should say the assistant asks {needle}"
        ));
    }
    Ok(())
}

#[test]
fn making_a_part_from_datasheet_never_implies_three_ticks_always_suffice() -> Result<(), String> {
    let section = making_a_part_from_datasheet_section()?;
    for bad in [
        "all three pages are ticked as compared",
        "the three ticks are still yours",
        "all three pages are ticked",
    ] {
        if section.contains(bad) {
            return Err(format!(
                "library-tab.md must not imply three ticks always suffice ({bad})"
            ));
        }
    }
    let with_circuit = "A part with a circuit also needs the **Circuit** tick";
    let without_circuit =
        "A part with no circuit needs the **Pins**, **Package** and **Pads** ticks";
    if !section.contains(with_circuit) || !section.contains(without_circuit) {
        return Err(
            "library-tab.md must spell out circuit vs no-circuit compare ticks before Save part"
                .into(),
        );
    }
    Ok(())
}
