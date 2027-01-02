//! Out-of-range timing frequencies must name limits derived from the constants (issue #2957).

use pcbcraft_library::{
    CrystalPinout, OscillatorPinout, TIMING_FREQUENCY_MAX_HZ, TIMING_FREQUENCY_MIN_HZ, TimingKind,
    TimingPackage, generate_timing_part,
};

fn expected_band_from_constants() -> String {
    let min_khz = (TIMING_FREQUENCY_MIN_HZ / 1_000.0).round() as u64;
    let max_mhz = (TIMING_FREQUENCY_MAX_HZ / 1_000_000.0).round() as u64;
    format!("{min_khz} kHz to {max_mhz} MHz")
}

#[test]
fn out_of_range_frequency_error_shows_limits_from_constants() -> Result<(), String> {
    let band = expected_band_from_constants();
    let err = match generate_timing_part(
        TimingKind::Crystal,
        10.0,
        TimingPackage::Chip3225,
        "18 pF",
        "",
        CrystalPinout::CaseOn13,
        OscillatorPinout::VddOnPin1,
    ) {
        Err(message) => message,
        Ok(_) => return Err("out-of-range frequency must be refused".into()),
    };
    if err.contains(&band) {
        Ok(())
    } else {
        Err(format!(
            "error must mention the band derived from the constants, got: {err}"
        ))
    }
}
