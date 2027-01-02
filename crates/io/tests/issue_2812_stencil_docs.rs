//! Regression checks for issue #2812: turned-part stencil test doc placement.

const SRC: &str = include_str!("../src/stencil.rs");

const TURNED_PART_DOC: &str = "The offset of a pad counts once and the part's rotation counts too";

fn doc_window_before(needle: &str) -> Result<&'static str, String> {
    let idx = SRC
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &SRC[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

#[test]
fn turned_part_opening_comment_sits_directly_above_a_turned_part_gets_its_opening_on_the_pad()
-> Result<(), String> {
    let doc = doc_window_before("fn a_turned_part_gets_its_opening_on_the_pad(")?;
    if !doc.contains(TURNED_PART_DOC) {
        return Err("turned-part test must keep the pad offset and rotation doc".into());
    }
    if !doc.contains("a 1.2 by 0.8 pad, 2 mm right of a part turned a quarter") {
        return Err("turned-part test doc second line must stay unchanged".into());
    }
    Ok(())
}

#[test]
fn stencil_kerf_must_stay_between_zero_and_half_a_millimetre_has_no_turned_part_doc_comment()
-> Result<(), String> {
    let doc = doc_window_before("fn stencil_kerf_must_stay_between_zero_and_half_a_millimetre(")?;
    if doc.contains(TURNED_PART_DOC) {
        return Err("kerf test must not carry the turned-part pad offset doc".into());
    }
    Ok(())
}

#[test]
fn stencil_kerf_and_turned_part_tests_run_without_logic_changes() -> Result<(), String> {
    const KERF_BODY: &str = r#"fn stencil_kerf_must_stay_between_zero_and_half_a_millimetre() -> Result<(), String> {
        const MSG: &str = "stencil kerf must be 0 to 0.5 mm";
        for bad in [-0.01, 0.51, f64::NAN, f64::INFINITY] {
            let refused = validate_stencil_kerf_mm(bad);
            if !refused.as_ref().is_err_and(|e| e == MSG) {
                return Err(format!(
                    "kerf {bad} must be refused with {MSG:?}, got {refused:?}"
                ));
            }
        }
        validate_stencil_kerf_mm(0.0)?;
        validate_stencil_kerf_mm(0.5)?;
        Ok(())
    }"#;
    const TURNED_BODY: &str = r#"fn a_turned_part_gets_its_opening_on_the_pad() -> Result<(), String> {
        let mut p = smd_fixture_at(Point::new(2.0, 0.0))?;
        let fp = p.board.footprints.first_mut().ok_or("no footprint")?;
        fp.side = None;
        fp.rotation = 90.0;
        let svg = stencil_cut_svg(&p, Layer::Front, &StencilOptions::default())?;
        assert!(svg.contains("scale(1,-1)"), "{svg}");
        assert!(svg.contains("viewBox=\"29.6 -22.6 0.8 1.2\""), "{svg}");
        let kerfed = StencilOptions {
            kerf_mm: 0.2,
            ..StencilOptions::default()
        };
        let svg = stencil_cut_svg(&p, Layer::Front, &kerfed)?;
        assert!(svg.contains("viewBox=\"29.7 -22.5 0.6 1\""), "{svg}");
        Ok(())
    }"#;
    if !SRC.contains(KERF_BODY) {
        return Err("stencil kerf test body changed".into());
    }
    if !SRC.contains(TURNED_BODY) {
        return Err("turned-part opening test body changed".into());
    }
    Ok(())
}
