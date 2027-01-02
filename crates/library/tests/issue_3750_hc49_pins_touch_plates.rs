//! Regression checks for issue #3750: one HC-49 pins-touch-plates unit test.

const SRC: &str = include_str!("../src/timing_generator.rs");

fn extract_braced_body_after(needle: &str) -> Result<&'static str, String> {
    let start = SRC
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let brace = SRC[start..]
        .find('{')
        .ok_or_else(|| format!("could not find opening brace after {needle}"))?
        + start;
    let mut depth = 0usize;
    for (offset, ch) in SRC[brace..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(&SRC[brace + 1..brace + offset]);
                }
            }
            _ => {}
        }
    }
    Err(format!("unclosed brace for {needle}"))
}

fn hc49_pins_touch_plates_test_body() -> Result<&'static str, String> {
    extract_braced_body_after("fn hc49_symbol_pins_touch_the_crystal_plates(")
}

#[test]
fn only_one_hc49_pins_touch_plates_test_remains() -> Result<(), String> {
    if SRC.contains("fn hc49_symbol_pins_touch_the_crystal_plates_passes_with_current_symbol(") {
        return Err(
            "duplicate HC-49 pins-touch-plates test passes_with_current_symbol must be removed"
                .into(),
        );
    }
    let count = SRC
        .matches("fn hc49_symbol_pins_touch_the_crystal_plates(")
        .count();
    if count != 1 {
        return Err(format!(
            "expected exactly one hc49_symbol_pins_touch_the_crystal_plates test, found {count}"
        ));
    }
    Ok(())
}

#[test]
fn remaining_test_calls_assert_hc49_pin_stems_touch_plate_graphics_directly() -> Result<(), String>
{
    let body = hc49_pins_touch_plates_test_body()?;
    if !body.contains("assert_hc49_pin_stems_touch_plate_graphics") {
        return Err(
            "hc49_symbol_pins_touch_the_crystal_plates must call assert_hc49_pin_stems_touch_plate_graphics"
                .into(),
        );
    }
    if body.contains("hc49_symbol_pins_touch_the_crystal_plates_passes_with_current_symbol") {
        return Err(
            "hc49_symbol_pins_touch_the_crystal_plates must not delegate to another test".into(),
        );
    }
    Ok(())
}

#[test]
fn moving_plates_without_moving_pin_stems_fails_still_passes() -> Result<(), String> {
    if !SRC.contains("fn moving_plates_without_moving_pin_stems_fails(") {
        return Err("moving_plates_without_moving_pin_stems_fails test must remain".into());
    }
    let body = extract_braced_body_after("fn moving_plates_without_moving_pin_stems_fails(")?;
    if !body.contains("assert_hc49_pin_stems_touch_plate_graphics") {
        return Err(
            "moving_plates_without_moving_pin_stems_fails must still use assert_hc49_pin_stems_touch_plate_graphics"
                .into(),
        );
    }
    Ok(())
}
