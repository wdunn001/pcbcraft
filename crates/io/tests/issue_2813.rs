//! Regression checks for issue #2813: `validate_stencil_kerf_mm` doc comment.

const SRC: &str = include_str!("../src/stencil.rs");

fn validate_stencil_kerf_doc_comment() -> Result<String, String> {
    let needle = "pub fn validate_stencil_kerf_mm";
    let fn_start = SRC
        .find(needle)
        .ok_or("stencil.rs is missing validate_stencil_kerf_mm")?;
    let mut doc_lines: Vec<&str> = Vec::new();
    for line in SRC[..fn_start].lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if doc_lines.is_empty() {
                continue;
            }
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("///") {
            doc_lines.push(rest.trim());
            continue;
        }
        break;
    }
    if doc_lines.is_empty() {
        return Err("validate_stencil_kerf_mm has no doc comment".into());
    }
    doc_lines.reverse();
    Ok(doc_lines.join(" "))
}

#[test]
fn doc_comment_says_kerfs_outside_shared_range_are_refused() -> Result<(), String> {
    let joined = validate_stencil_kerf_doc_comment()?;
    if !joined.contains("0 to 0.5 mm") {
        return Err("doc comment must name the 0 to 0.5 mm shared range".into());
    }
    if !joined.contains("fiber laser") {
        return Err("doc comment must mention fiber laser export".into());
    }
    if !joined.contains("stencil cut") {
        return Err("doc comment must mention stencil cut export".into());
    }
    if !joined.contains("outside") && !joined.contains("non-finite") {
        return Err(
            "doc comment must say non-finite or out-of-range kerf values are refused".into(),
        );
    }
    if joined.contains("Refuse kerf values the") {
        return Err("doc comment must not refuse values the exports accept".into());
    }
    Ok(())
}

#[test]
fn validate_stencil_kerf_mm_still_rejects_non_finite_and_out_of_range() -> Result<(), String> {
    const MSG: &str = "stencil kerf must be 0 to 0.5 mm";
    for bad in [-0.01, 0.51, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let refused = pcbcraft_io::validate_stencil_kerf_mm(bad);
        if !refused.as_ref().is_err_and(|e| e == MSG) {
            return Err(format!(
                "kerf {bad} must be refused with {MSG:?}, got {refused:?}"
            ));
        }
    }
    pcbcraft_io::validate_stencil_kerf_mm(0.0)?;
    pcbcraft_io::validate_stencil_kerf_mm(0.5)?;
    Ok(())
}
