//! Polar capacitor placement keeps value, voltage and package on the placed part.

use pcbcraft_engine::Session;
use pcbcraft_library::{POLAR_CAP_PINOUTS, generate_electrolytic, generate_tantalum};
use serde_json::json;

#[test]
fn placing_a_generated_electrolytic_keeps_ratings_on_the_component() -> Result<(), String> {
    let mut s = Session::default();
    let part = generate_electrolytic(4.7e-6, "25 V", "P5.0", POLAR_CAP_PINOUTS[0].id)?;
    s.execute(
        "part.place",
        json!({
            "target": "schematic",
            "position": {"x": 10.0, "y": 10.0},
            "symbol": part.symbol,
            "footprint": part.footprint,
            "value": "4.7 uF 25 V",
            "parameters": part.parameters,
        }),
        None,
    )
    .map_err(|e| e.to_string())?;
    let component = s.project.components.last().ok_or("a part was placed")?;
    assert_eq!(
        component.field("value_f"),
        part.parameters.get("value_f").map(|s| s.as_str())
    );
    assert_eq!(
        component.field("voltage_rating"),
        part.parameters.get("voltage_rating").map(|s| s.as_str())
    );
    assert_eq!(
        component.field("package"),
        part.parameters.get("package").map(|s| s.as_str())
    );
    Ok(())
}

#[test]
fn placing_a_generated_tantalum_keeps_ratings_on_the_component() -> Result<(), String> {
    let mut s = Session::default();
    let part = generate_tantalum(1e-6, "35 V", "C", POLAR_CAP_PINOUTS[0].id)?;
    s.execute(
        "part.place",
        json!({
            "target": "schematic",
            "position": {"x": 12.0, "y": 12.0},
            "symbol": part.symbol,
            "footprint": part.footprint,
            "value": "1 uF 35 V",
            "parameters": part.parameters,
        }),
        None,
    )
    .map_err(|e| e.to_string())?;
    let component = s.project.components.last().ok_or("a part was placed")?;
    assert_eq!(component.field("voltage_rating"), Some("35 V"));
    assert_eq!(component.field("package"), Some("C"));
    Ok(())
}
