//! Drill clearance checks for derived land helpers.

/// Minimum drill clearance over the widest lead on the cited outline drawing.
const DRILL_OVER_LEAD_MM: f64 = 0.15;

/// Rejects a drill diameter that does not clear the widest lead on the outline drawing.
pub fn assert_drill_clears_lead(
    drill_mm: f64,
    lead_max_mm: f64,
    lead_label: &str,
) -> Result<(), String> {
    let need = lead_max_mm + DRILL_OVER_LEAD_MM;
    if drill_mm < need {
        return Err(format!(
            "drill {drill_mm} mm does not clear {lead_label} {lead_max_mm} mm"
        ));
    }
    Ok(())
}
