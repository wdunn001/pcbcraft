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

/// Default PRBS order on the eye panel.
pub const EYE_PANEL_DEFAULT_PRBS_ORDER: u8 = 7;
/// Default data rate on the eye panel, in hertz.
pub const EYE_PANEL_DEFAULT_BIT_RATE_HZ: f64 = 480.0e6;
/// Default channel length on the eye panel, in millimetres.
pub const EYE_PANEL_DEFAULT_CHANNEL_LENGTH_MM: f64 = 80.0;
/// Default trace width on the eye panel, in millimetres.
pub const EYE_PANEL_DEFAULT_TRACE_WIDTH_MM: f64 = 0.2;
/// Default dielectric height on the eye panel, in millimetres.
pub const EYE_PANEL_DEFAULT_DIELECTRIC_MM: f64 = 1.6;

/// Build estimate input from the eye panel defaults.
pub fn eye_input_from_default_panel() -> EyeEstimateInput {
    eye_input_from_controls(
        EYE_PANEL_DEFAULT_PRBS_ORDER,
        EYE_PANEL_DEFAULT_BIT_RATE_HZ,
        EYE_PANEL_DEFAULT_CHANNEL_LENGTH_MM,
        EYE_PANEL_DEFAULT_TRACE_WIDTH_MM,
        EYE_PANEL_DEFAULT_DIELECTRIC_MM,
    )
}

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
    use super::{eye_estimate, eye_input_from_controls, eye_input_from_default_panel};

    #[test]
    fn default_eye_panel_controls_are_not_always_pass_or_fail() -> Result<(), pcbcraft_calc::Error>
    {
        let pass = eye_estimate(&eye_input_from_default_panel())?;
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
