//! Placing both LED pinouts keeps two library definitions because each name carries the pinout.

use pcbcraft_engine::Session;
use pcbcraft_library::{POLAR_PINOUTS, generate_led};
use serde_json::json;

#[test]
fn placing_both_led_pinouts_keeps_two_symbols_and_footprints() -> Result<(), String> {
    let mut s = Session::default();
    for (i, pinout) in POLAR_PINOUTS.iter().enumerate() {
        let part = generate_led("Green", "0603", pinout.id)?;
        s.execute(
            "part.place",
            json!({
                "target": "schematic",
                "position": {"x": 20.0 + 30.0 * i as f64, "y": 20.0},
                "symbol": part.symbol,
                "footprint": part.footprint,
                "value": part.value,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    assert_eq!(s.project.library.symbols.len(), 2);
    assert_eq!(s.project.library.footprints.len(), 2);
    Ok(())
}
