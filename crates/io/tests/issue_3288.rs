//! Regression checks for issue #3288: the nested zone cutout test documents
//! why the SVG paint order assertion is needed.

const RASTER: &str = include_str!("../src/raster.rs");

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

fn comment_lines_immediately_above_paint_order_assertion(body: &str) -> Result<String, String> {
    const NEEDLE: &str = "even_odd_host_painted_before_inner_pour(&svg";
    let assert_start = body
        .find(NEEDLE)
        .ok_or("nested zone cutout test must call even_odd_host_painted_before_inner_pour")?;
    let before = &body[..assert_start];
    let Some(line_start) = before.rfind('\n') else {
        return Err("paint order assertion must not be the first line of the test".into());
    };
    let above = &before[..line_start];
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
fn paint_order_comment_is_present_above_even_odd_host_assertion() -> Result<(), String> {
    let body = cutout_listed_first_test_body()?;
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
