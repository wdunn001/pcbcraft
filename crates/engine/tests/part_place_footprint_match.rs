//! `part.place` must not succeed when footprint pads disagree with symbol pins.

use pcbcraft_engine::Session;
use pcbcraft_library::timing_generator::{
    CrystalPinout, OscillatorPinout, TimingKind, TimingPackage, generate_timing_part,
};
use serde_json::json;

#[test]
fn placing_a_generated_crystal_with_mismatched_footprint_pads_fails() -> Result<(), String> {
    let mut session = Session::default();
    let before = session.project.components.len();
    let mut made = generate_timing_part(
        TimingKind::Crystal,
        16e6,
        TimingPackage::Chip3225,
        "18 pF",
        "",
        CrystalPinout::CaseOn24,
        OscillatorPinout::VddOnPin4,
    )?;
    made.footprint.pads[0].number = "9".into();
    let err = session
        .execute(
            "part.place",
            json!({
                "target": "schematic",
                "position": {"x": 10.0, "y": 10.0},
                "symbol": made.symbol,
                "footprint": made.footprint,
                "value": "16 MHz",
            }),
            None,
        )
        .err()
        .ok_or("part.place should refuse a footprint whose pads do not match")?;
    assert!(
        err.to_string().contains("footprint pad numbers must match"),
        "the failure names the pad mismatch: {err}"
    );
    assert_eq!(
        session.project.components.len(),
        before,
        "a failed footprint assignment must not leave a part on the schematic"
    );
    Ok(())
}
