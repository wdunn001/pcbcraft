//! Library timing card summaries must match generator frequency limits (issue #1897).

use pcbcraft_library::{
    CrystalPinout, OscillatorPinout, TIMING_FREQUENCY_MAX_HZ, TIMING_FREQUENCY_MIN_HZ, TimingKind,
    TimingPackage, generate_timing_part,
};

const EN: &str = include_str!("../../text/strings/en.json");

fn english_timing_summary(key: &str) -> Result<String, String> {
    let catalog: serde_json::Value =
        serde_json::from_str(EN).map_err(|e| format!("en.json must parse: {e}"))?;
    catalog
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .ok_or_else(|| format!("en.json must define {key}"))
}

fn english_summary_band() -> String {
    let min_khz = (TIMING_FREQUENCY_MIN_HZ / 1_000.0).round() as u64;
    let max_mhz = (TIMING_FREQUENCY_MAX_HZ / 1_000_000.0).round() as u64;
    format!("{min_khz} kHz to {max_mhz} MHz")
}

#[test]
fn timing_card_summaries_agree_with_the_generator_frequency_limits() -> Result<(), String> {
    let band = english_summary_band();
    for key in [
        "library.dock.timing.crystal.summary",
        "library.dock.timing.osc.summary",
    ] {
        let summary = english_timing_summary(key)?;
        assert!(
            summary.contains(&band),
            "the English summary for {key} must mention {band}, got: {summary}"
        );
    }
    generate_timing_part(
        TimingKind::Crystal,
        TIMING_FREQUENCY_MAX_HZ,
        TimingPackage::Chip3225,
        "18 pF",
        "",
        CrystalPinout::CaseOn13,
        OscillatorPinout::VddOnPin1,
    )?;
    generate_timing_part(
        TimingKind::Oscillator,
        TIMING_FREQUENCY_MAX_HZ,
        TimingPackage::Chip3225,
        "",
        "3.3 V",
        CrystalPinout::CaseOn13,
        OscillatorPinout::VddOnPin1,
    )?;
    Ok(())
}
