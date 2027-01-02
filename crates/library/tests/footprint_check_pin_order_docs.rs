//! Regression checks for issue #2848: pin-order skip wording on `check_pin_order`.

const SRC: &str = include_str!("../src/footprint_check.rs");

/// Strips `///` line markers and collapses whitespace for phrase checks on doc comments.
fn normalize_doc_comment(raw: &str) -> String {
    raw.lines()
        .map(|line| {
            let trimmed = line.trim();
            trimmed
                .strip_prefix("///")
                .map(str::trim)
                .unwrap_or(trimmed)
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn doc_before_check_pin_order() -> Result<&'static str, String> {
    let needle = "fn check_pin_order(";
    let idx = SRC
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &SRC[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

fn normalized_doc_before_check_pin_order() -> Result<String, String> {
    Ok(normalize_doc_comment(doc_before_check_pin_order()?))
}

fn assert_tab_skip_condition(doc: &str) -> Result<(), String> {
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

fn assert_not_skip_all_claim(doc: &str) -> Result<(), String> {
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

#[test]
fn normalized_doc_strips_triple_slash_markers() {
    let got = normalize_doc_comment("/// line one\n/// line two");
    assert_eq!(got, "line one line two");
}

#[test]
fn normalized_doc_collapses_whitespace() {
    let got = normalize_doc_comment("///   many   spaces   here");
    assert_eq!(got, "many spaces here");
}

#[test]
fn rewrapped_comment_without_word_changes_still_matches_required_phrases() -> Result<(), String> {
    let sample = "\
/// strictly between the lowest and highest pin
/// number; see `is_lead_row_plus_tab` (highest-number
/// tabs are checked like any other layout).";
    let doc = normalize_doc_comment(sample);
    assert_tab_skip_condition(&doc)?;
    assert_not_skip_all_claim(&doc)?;
    Ok(())
}

#[test]
fn skip_all_claim_split_across_lines_is_still_rejected() {
    let sample = "\
/// Pin order notes.
/// one lead row plus a tab are
/// skipped for every layout.
/// highest-number tabs are checked.";
    let doc = normalize_doc_comment(sample);
    assert!(assert_not_skip_all_claim(&doc).is_err());
}

#[test]
fn missing_tab_skip_condition_still_fails() {
    let sample = "\
/// see `is_lead_row_plus_tab` (highest-number tabs are checked like any other layout).";
    let doc = normalize_doc_comment(sample);
    assert!(assert_tab_skip_condition(&doc).is_err());
}

#[test]
fn missing_highest_number_tab_note_still_fails() {
    let sample = "\
/// strictly between the lowest and highest pin number; see `is_lead_row_plus_tab`.";
    let doc = normalize_doc_comment(sample);
    assert!(assert_not_skip_all_claim(&doc).is_err());
}

#[test]
fn a_reader_sees_pin_order_skip_only_when_tab_number_is_between_low_and_high_pins()
-> Result<(), String> {
    assert_tab_skip_condition(&normalized_doc_before_check_pin_order()?)
}

#[test]
fn a_reader_does_not_think_every_lead_row_plus_tab_layout_is_skipped() -> Result<(), String> {
    assert_not_skip_all_claim(&normalized_doc_before_check_pin_order()?)
}
