//! Placing both LED pinouts keeps two library definitions because each name carries the pinout.

use pcbcraft_engine::Session;
use pcbcraft_library::{POLAR_PINOUTS, generate_led};
use serde_json::json;

#[test]
fn placing_both_led_pinouts_keeps_two_symbols_and_footprints() -> Result<(), String> {
    let mut s = Session::default();
    for (i, pinout) in POLAR_PINOUTS.iter().enumerate() {
        let part = generate_led("Green", "green", "0603", pinout.id)?;
        s.execute(
            "part.place",
            json!({
                "target": "schematic",
                "position": {"x": 20.0 + 30.0 * i as f64, "y": 20.0},
                "symbol": part.symbol,
                "footprint": part.footprint,
                "value": part.value,
                "parameters": part.parameters,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    assert_eq!(s.project.library.symbols.len(), 2);
    assert_eq!(s.project.library.footprints.len(), 2);
    Ok(())
}

#[test]
fn placing_a_generated_led_keeps_its_parameters_on_the_component() -> Result<(), String> {
    let mut s = Session::default();
    let part = generate_led("Green", "green", "0603", POLAR_PINOUTS[0].id)?;
    s.execute(
        "part.place",
        json!({
            "target": "schematic",
            "position": {"x": 10.0, "y": 10.0},
            "symbol": part.symbol,
            "footprint": part.footprint,
            "value": part.value,
            "parameters": part.parameters,
        }),
        None,
    )
    .map_err(|e| e.to_string())?;
    let component = s.project.components.last().ok_or("a part was placed")?;
    let colour = component
        .fields
        .iter()
        .find(|f| f.key == "colour")
        .ok_or("colour field missing")?;
    assert_eq!(colour.value, "green");
    Ok(())
}
