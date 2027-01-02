//! Regression checks for issue #3288: the nested zone cutout test documents
//! why the SVG paint order assertion is needed and keeps that check in an
//! `assert!`.

const RASTER: &str = include_str!("../src/raster.rs");

const PAINT_ORDER_NEEDLE: &str = "even_odd_host_painted_before_inner_pour(&svg";

fn cutout_listed_first_test_body() -> Result<&'static str, String> {
    const FN: &str = "fn a_zone_inside_a_larger_zones_cutout_still_rasterises_when_listed_first";
    let start = RASTER
        .find(FN)
        .ok_or("raster.rs is missing the nested zone cutout raster test")?;
    let after_fn = &RASTER[start..];
    let open = after_fn
        .find('{')
        .ok_or("nested zone cutout raster test is missing its body")?;
    let mut depth = 0i32;
    let mut end = None;
    for (offset, ch) in after_fn[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(open + offset + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end.ok_or("nested zone cutout raster test body is not closed")?;
    Ok(&after_fn[..end])
}

/// Returns the byte index of the `assert!(` macro whose argument list contains
/// `index`, or an error when no such macro exists.
fn assert_macro_enclosing_index(body: &str, index: usize) -> Result<usize, String> {
    let before = &body[..index];
    let mut search_end = before.len();
    while search_end > 0 {
        let slice = &before[..search_end];
        let Some(rel) = slice.rfind("assert!(") else {
            break;
        };
        if assert_opens_before_index(body, rel, index) {
            return Ok(rel);
        }
        search_end = rel;
    }
    Err(
        "even_odd_host_painted_before_inner_pour must be called inside assert!, not as a discarded statement"
            .into(),
    )
}

fn assert_opens_before_index(body: &str, assert_start: usize, index: usize) -> bool {
    let Some(open_paren_rel) = body[assert_start..].find('(') else {
        return false;
    };
    let open_paren = assert_start + open_paren_rel;
    let mut depth = 0i32;
    for (offset, ch) in body[open_paren..].char_indices() {
        let abs = open_paren + offset;
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return index > open_paren && index < abs;
                }
            }
            _ => {}
        }
    }
    false
}

fn paint_order_call_index(body: &str) -> Result<usize, String> {
    body.find(PAINT_ORDER_NEEDLE).ok_or_else(|| {
        "nested zone cutout test must call even_odd_host_painted_before_inner_pour inside assert!"
            .to_string()
    })
}

fn paint_order_helper_result_must_be_asserted(body: &str) -> Result<(), String> {
    let call_at = paint_order_call_index(body)?;
    assert_macro_enclosing_index(body, call_at)?;
    Ok(())
}

fn comment_lines_immediately_above_paint_order_assertion(body: &str) -> Result<String, String> {
    let call_at = paint_order_call_index(body)?;
    assert_macro_enclosing_index(body, call_at)?;
    let before_call = &body[..call_at];
    let Some(line_start) = before_call.rfind('\n') else {
        return Err("paint order assertion must not be the first line of the test".into());
    };
    let above = &before_call[..line_start];
    let comment_start = above.rfind('\n').map(|i| &above[i + 1..]).unwrap_or(above);
    if !comment_start.trim_start().starts_with("//") {
        return Err(
            "a comment must sit directly above the even_odd_host_painted_before_inner_pour assertion"
                .into(),
        );
    }
    let mut lines = Vec::new();
    for line in above.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("//") {
            lines.push(trimmed);
            continue;
        }
        break;
    }
    lines.reverse();
    if lines.is_empty() {
        return Err(
            "a comment must sit directly above the even_odd_host_painted_before_inner_pour assertion"
                .into(),
        );
    }
    Ok(lines.join(" "))
}

#[test]
fn paint_order_source_guard_fails_when_helper_result_is_discarded() -> Result<(), String> {
    let discarded = r#"
        fn sample() {
            let svg = "";
            even_odd_host_painted_before_inner_pour(&svg, &p, &opts);
        }
    "#;
    paint_order_helper_result_must_be_asserted(discarded)
        .err()
        .ok_or("a bare call without assert! must fail the source guard")?;
    let asserted = r#"
        fn sample() {
            assert!(
                even_odd_host_painted_before_inner_pour(&svg, &p, &opts),
                "msg"
            );
        }
    "#;
    paint_order_helper_result_must_be_asserted(asserted)?;
    Ok(())
}

#[test]
fn paint_order_comment_is_present_above_even_odd_host_assertion() -> Result<(), String> {
    let body = cutout_listed_first_test_body()?;
    paint_order_helper_result_must_be_asserted(body)?;
    let comment = comment_lines_immediately_above_paint_order_assertion(body)?;
    if !comment.contains("only check in this test") {
        return Err(
            "comment must say the paint order assertion is the only check in this test".into(),
        );
    }
    if !comment.contains("paint order") {
        return Err("comment must mention SVG paint order".into());
    }
    if !comment.contains("cutout") {
        return Err("comment must mention the zone cutout probe".into());
    }
    if !comment.contains("even-odd") && !comment.contains("even odd") {
        return Err(
            "comment must say the even-odd host zone does not paint inside its own cutout".into(),
        );
    }
    Ok(())
}
