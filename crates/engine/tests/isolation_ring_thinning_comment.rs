//! Regression for issue #3713: isolation ring thinning comment in `toolpath_gap_findings`.

const LIB: &str = include_str!("../src/lib.rs");

fn thinning_comment_block() -> Result<&'static str, String> {
    let after = LIB
        .split_once("fn toolpath_gap_findings(")
        .ok_or_else(|| "could not find toolpath_gap_findings".to_string())?
        .1;
    let start = after
        .find("// The preview rings")
        .ok_or_else(|| "could not find the thinning comment".to_string())?;
    let end = after
        .find("let keep_every")
        .ok_or_else(|| "could not find keep_every".to_string())?;
    Ok(&after[start..end])
}

#[test]
fn isolation_ring_thinning_comment_omits_segment_limit() -> Result<(), String> {
    let block = thinning_comment_block()?;
    if block.to_ascii_lowercase().contains("segment limit") {
        return Err("the thinning comment must not mention a segment limit".into());
    }
    Ok(())
}

#[test]
fn isolation_ring_thinning_comment_states_current_reason() -> Result<(), String> {
    let block = thinning_comment_block()?;
    if block.contains("is enough for") {
        return Err(
            "the thinning comment must state why points are dropped, not only that spacing is accurate enough".into(),
        );
    }
    if !block.contains("number of segments") || !block.contains("pair check") {
        return Err(
            "the thinning comment must say thinning cuts segment count for the pair check".into(),
        );
    }
    if !LIB.contains("opts.tool.diameter_mm / 8.0") {
        return Err("keep_every must still use diameter_mm / 8.0 beside the comment".into());
    }
    Ok(())
}
