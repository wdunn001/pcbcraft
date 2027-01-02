//! Regression checks for issue #2513: doc comments on custom pad and keepout readers.

const SRC: &str = include_str!("../src/reader.rs");

const ANTENNA_MODULE: &str = include_str!("fixtures/footprint_keepout/Antenna_Module.kicad_mod");

fn doc_before_in(src: &str, needle: &str) -> Result<String, String> {
    let src = src.replace("\r\n", "\n");
    let idx = src
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &src[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(head[start..].to_owned())
}

fn doc_before(needle: &str) -> Result<String, String> {
    doc_before_in(SRC, needle)
}

fn assert_custom_pad_doc(doc: &str) -> Result<(), String> {
    if !doc.contains("A custom pad is supported when its primitives are exactly one filled") {
        return Err(
            "custom_pad_polygon doc must describe the single filled zero-width polygon rule".into(),
        );
    }
    if doc.contains("keepout area a footprint") {
        return Err("custom_pad_polygon doc block must not include keepout text".into());
    }
    Ok(())
}

fn assert_keepout_doc(doc: &str) -> Result<(), String> {
    if !doc.contains("The keepout area a footprint `zone` node states.") {
        return Err("footprint_keepout doc must open with the keepout zone description".into());
    }
    if doc.contains("A custom pad is supported when its primitives") {
        return Err(
            "footprint_keepout doc must not include the custom pad primitives paragraph".into(),
        );
    }
    if !doc.contains("# Rules") {
        return Err("footprint_keepout doc is missing a Rules section".into());
    }
    Ok(())
}

#[test]
fn doc_before_normalizes_crlf_before_searching_for_blank_lines() -> Result<(), String> {
    let raw = "top\r\n\r\n/// doc paragraph\r\nfn custom_pad_polygon(\r\n";
    let doc = doc_before_in(raw, "fn custom_pad_polygon(")?;
    if doc.starts_with("top") {
        return Err("doc_before must not start at the file top when blank lines use CRLF".into());
    }
    if !doc.contains("/// doc paragraph") {
        return Err("doc_before must return the doc block above the needle".into());
    }
    Ok(())
}

#[test]
fn custom_pad_docs_sit_above_custom_pad_polygon() -> Result<(), String> {
    assert_custom_pad_doc(&doc_before("fn custom_pad_polygon(")?)
}

#[test]
fn custom_pad_docs_sit_above_custom_pad_polygon_on_crlf_source() -> Result<(), String> {
    let crlf = SRC.replace("\r\n", "\n").replace('\n', "\r\n");
    assert_custom_pad_doc(&doc_before_in(&crlf, "fn custom_pad_polygon(")?)
}

#[test]
fn footprint_keepout_docs_describe_only_keepout() -> Result<(), String> {
    assert_keepout_doc(&doc_before("fn footprint_keepout(")?)
}

#[test]
fn footprint_keepout_docs_describe_only_keepout_on_crlf_source() -> Result<(), String> {
    let crlf = SRC.replace("\r\n", "\n").replace('\n', "\r\n");
    assert_keepout_doc(&doc_before_in(&crlf, "fn footprint_keepout(")?)
}

#[test]
fn merged_doc_blocks_still_fail_custom_pad_and_keepout_placement() -> Result<(), String> {
    const MERGED: &str = "\
prefix\n\n\
/// A custom pad is supported when its primitives are exactly one filled,\n\
/// zero-width polygon that contains the pad's anchor. Its copper is then that\n\
/// polygon alone. Anything else is recorded as unsupported.\n\
///\n\
/// The keepout area a footprint `zone` node states.\n\
///\n\
/// # Rules\n\
/// - example\n\
fn custom_pad_polygon(\n\
\n\
fn footprint_keepout(\n\
";
    let custom_doc = doc_before_in(MERGED, "fn custom_pad_polygon(")?;
    if assert_custom_pad_doc(&custom_doc).is_ok() {
        return Err("merged doc block must fail the custom pad placement checks".into());
    }
    let keepout_doc = doc_before_in(MERGED, "fn footprint_keepout(")?;
    if assert_keepout_doc(&keepout_doc).is_ok() {
        return Err("merged doc block must fail the keepout placement checks".into());
    }
    Ok(())
}

#[test]
fn no_behavior_change_after_doc_move() -> Result<(), String> {
    use pcbcraft_library::{PadShape, read_footprint};
    let shaped = read_footprint(
        r#"(footprint "ShapedPads" (version 20240108) (generator "test")
  (layer "F.Cu")
  (pad "2" smd custom (at 1.5 0) (size 0.4 0.4) (layers "F.Cu" "F.Mask")
    (options (clearance outline) (anchor rect))
    (primitives
      (gr_poly (pts (xy -0.6 -0.8) (xy 0.6 -0.8) (xy 0.6 0.8) (xy 0 0.4) (xy -0.6 0.8)) (width 0) (fill yes))))
)"#,
    )
    .map_err(|e| e.to_string())?;
    let two = shaped
        .pads
        .iter()
        .find(|p| p.number == "2")
        .ok_or_else(|| "missing pad 2".to_string())?;
    if two.polygon.len() != 5 {
        return Err(format!("pad 2 polygon vertex count {}", two.polygon.len()));
    }
    if !matches!(two.shape_kind(), PadShape::Custom { polygon } if polygon.len() == 5) {
        return Err("pad 2 must stay a custom polygon pad".into());
    }
    let fp = read_footprint(ANTENNA_MODULE).map_err(|e| e.to_string())?;
    if !fp.unsupported.is_empty() {
        return Err(format!("antenna fixture unsupported {:?}", fp.unsupported));
    }
    let rules = fp.rules.ok_or_else(|| "missing rules".to_string())?;
    let area = rules
        .keepouts
        .first()
        .ok_or_else(|| "missing keepout".to_string())?;
    if area.name != "antenna" || area.outline.len() != 4 {
        return Err("antenna keepout outline must stay unchanged".into());
    }
    Ok(())
}
