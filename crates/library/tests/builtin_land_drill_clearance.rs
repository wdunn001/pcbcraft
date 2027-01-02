//! Drill clearance rules for derived DIP and TO-220 land helpers.
#[path = "support/builtin_land_drill.rs"]
mod builtin_land_drill;

use builtin_land_drill::assert_drill_clears_lead;

fn expect_clearance_err(
    drill_mm: f64,
    lead_max_mm: f64,
    lead_label: &str,
) -> Result<String, String> {
    match assert_drill_clears_lead(drill_mm, lead_max_mm, lead_label) {
        Err(message) => Ok(message),
        Ok(()) => Err("expected drill clearance to fail".into()),
    }
}

#[test]
fn a_drill_that_passes_pitch_and_pad_checks_can_still_fail_clearance() -> Result<(), String> {
    let err = expect_clearance_err(0.65, 0.51, "C04 lead b max")?;
    assert!(
        err.contains("does not clear") && err.contains("0.51"),
        "unexpected message: {err}"
    );
    Ok(())
}

#[test]
fn a_drill_smaller_than_lead_maximum_plus_slack_is_rejected_with_clearance_message()
-> Result<(), String> {
    let err = expect_clearance_err(0.50, 0.51, "C04 lead b max")?;
    assert!(
        err.contains("drill 0.5 mm does not clear C04 lead b max 0.51 mm"),
        "unexpected message: {err}"
    );
    Ok(())
}
