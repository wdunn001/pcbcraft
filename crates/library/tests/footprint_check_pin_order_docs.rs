//! Regression checks for issue #2848: pin-order skip wording on `check_pin_order`.

const SRC: &str = include_str!("../src/footprint_check.rs");

fn doc_before_check_pin_order() -> Result<&'static str, String> {
    let needle = "fn check_pin_order(";
    let idx = SRC
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &SRC[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

#[test]
fn a_reader_sees_pin_order_skip_only_when_tab_number_is_between_low_and_high_pins()
-> Result<(), String> {
    let doc = doc_before_check_pin_order()?;
    if !doc.contains("strictly between the lowest and highest pin number") {
        return Err(
            "check_pin_order doc must say the tab skip needs a tab number strictly between low and high pins"
                .into(),
        );
    }
    if !doc.contains("is_lead_row_plus_tab") {
        return Err("check_pin_order doc must point readers at is_lead_row_plus_tab".into());
    }
    Ok(())
}

#[test]
fn a_reader_does_not_think_every_lead_row_plus_tab_layout_is_skipped() -> Result<(), String> {
    let doc = doc_before_check_pin_order()?;
    if doc.contains("one lead row plus a tab are skipped") {
        return Err(
            "check_pin_order doc still claims every lead row plus tab layout is skipped".into(),
        );
    }
    if !doc.contains("highest-number tabs") {
        return Err(
            "check_pin_order doc must say highest-number tabs still get the normal check".into(),
        );
    }
    Ok(())
}
