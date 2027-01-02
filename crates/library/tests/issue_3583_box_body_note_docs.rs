//! Regression for issue #3583: `box_body_left_out_note` rustdoc targets `PartModel::missing`.

const SRC: &str = include_str!("../src/part_model.rs");

fn doc_before_box_body_left_out_note() -> Result<&'static str, String> {
    let needle = "fn box_body_left_out_note(";
    let idx = SRC
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &SRC[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

#[test]
fn doc_comment_says_note_is_added_to_part_model_missing() -> Result<(), String> {
    let doc = doc_before_box_body_left_out_note()?;
    if !doc.contains("PartModel::missing") {
        return Err(
            "box_body_left_out_note doc must say the note is added to PartModel::missing".into(),
        );
    }
    if doc.contains("on the footprint") {
        return Err("box_body_left_out_note doc still says the note is on the footprint".into());
    }
    Ok(())
}
