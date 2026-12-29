//! Eye diagram estimate for Analyze screens.
//!
//! Context: issue #414. Wraps the pure calculator in `pcbcraft-calc` so UI and
//! engine callers never add a new dependency on the calc crate.
//!
//! # Dependencies
//! - crates/calc/src/eye.rs
//!
//! # Do not
//! - Reimplement PRBS or folding here.

pub use pcbcraft_calc::eye::{
    EyeDensity, EyeEstimateInput, EyeEstimateOutput, EyeMask, eye_estimate,
    usb_high_speed_teaching_mask,
};
use pcbcraft_calc::impedance::Rlgc;

/// Build a bounded estimate input from the eye panel fields.
pub fn eye_input_from_controls(
    prbs_order: u8,
    bit_rate_hz: f64,
    channel_length_mm: f64,
    trace_width_mm: f64,
    dielectric_mm: f64,
) -> EyeEstimateInput {
    EyeEstimateInput {
        prbs_order,
        bit_rate_hz,
        channel_length_mm,
        trace: Rlgc {
            width: trace_width_mm,
            height: dielectric_mm,
            er: 4.5,
            df: 0.02,
            copper_weight: 1.0,
            frequency: 0.0,
        },
        v_high: 0.2,
        v_low: -0.2,
        samples_per_ui: 32,
        intervals: 48,
    }
}

#[cfg(test)]
mod tests {
    use super::{eye_estimate, eye_input_from_controls};

    #[test]
    fn default_eye_panel_controls_are_not_always_pass_or_fail() -> Result<(), pcbcraft_calc::Error>
    {
        let pass_input = eye_input_from_controls(7, 480.0e6, 80.0, 0.2, 1.6);
        let pass = eye_estimate(&pass_input)?;
        assert!(
            pass.passed,
            "default controls should pass: height {}",
            pass.eye_height_v
        );

        let fail_input = eye_input_from_controls(7, 10.0e9, 2000.0, 0.2, 1.6);
        let fail = eye_estimate(&fail_input)?;
        assert!(
            !fail.passed,
            "a lossy long channel should fail: height {}",
            fail.eye_height_v
        );
        Ok(())
    }
}
