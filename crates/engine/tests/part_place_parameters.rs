//! `part.place` keeps generator ratings in the library part record and on the instance.

use pcbcraft_engine::Session;
use pcbcraft_library::{NetworkRatings, generate_isolated_network, isolated_pinouts};
use serde_json::json;

#[test]
fn placing_a_generated_network_keeps_tolerance_and_power_as_part_data() -> Result<(), String> {
    let mut s = Session::default();
    let ratings = NetworkRatings {
        resistance_ohms: 10_000.0,
        tolerance_pct: 5,
        power_w: 0.125,
    };
    let part = generate_isolated_network(isolated_pinouts()[0], &ratings)?;
    s.execute(
        "part.place",
        json!({
            "target": "schematic",
            "position": {"x": 20.0, "y": 20.0},
            "symbol": part.symbol,
            "footprint": part.footprint,
            "value": part.symbol.value,
            "parameters": part.parameters,
        }),
        None,
    )
    .map_err(|e| e.to_string())?;
    let sidecar = s
        .project
        .library
        .part_sidecars
        .iter()
        .find(|p| p.symbol == part.catalog_name)
        .ok_or("library part record missing")?;
    let field = |key: &str| {
        sidecar
            .fields
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
    };
    assert_eq!(field("R"), Some("10000"));
    assert_eq!(field("Tol"), Some("5%"));
    assert_eq!(field("P"), Some("0.125W"));
    let placed = s
        .project
        .components
        .last()
        .ok_or("placed component missing")?;
    assert_eq!(placed.field("Tol"), Some("5%"));
    assert_eq!(placed.field("P"), Some("0.125W"));
    Ok(())
}

#[test]
fn placing_the_same_part_again_keeps_fields_from_part_save() -> Result<(), String> {
    let mut s = Session::default();
    let ratings = NetworkRatings {
        resistance_ohms: 10_000.0,
        tolerance_pct: 5,
        power_w: 0.125,
    };
    let part = generate_isolated_network(isolated_pinouts()[0], &ratings)?;
    let place_payload = json!({
        "target": "schematic",
        "position": {"x": 20.0, "y": 20.0},
        "symbol": part.symbol,
        "footprint": part.footprint,
        "value": part.symbol.value,
        "parameters": part.parameters,
    });
    s.execute("part.place", place_payload.clone(), None)
        .map_err(|e| e.to_string())?;
    let id = s
        .project
        .components
        .last()
        .ok_or("placed component missing")?
        .id;
    s.execute(
        "component.field",
        json!({"id": id, "key": "Manufacturer", "value": "Acme"}),
        None,
    )
    .map_err(|e| e.to_string())?;
    s.execute(
        "component.field",
        json!({"id": id, "key": "MPN", "value": "NET-10K"}),
        None,
    )
    .map_err(|e| e.to_string())?;
    s.execute("part.save", json!({"id": id, "target": "project"}), None)
        .map_err(|e| e.to_string())?;
    s.execute("part.place", place_payload, None)
        .map_err(|e| e.to_string())?;
    let sidecar = s
        .project
        .library
        .part_sidecars
        .iter()
        .find(|p| p.symbol == part.catalog_name)
        .ok_or("library part record missing")?;
    let field = |key: &str| {
        sidecar
            .fields
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
    };
    assert_eq!(field("R"), Some("10000"));
    assert_eq!(field("Tol"), Some("5%"));
    assert_eq!(field("P"), Some("0.125W"));
    assert_eq!(field("Manufacturer"), Some("Acme"));
    assert_eq!(field("MPN"), Some("NET-10K"));
    Ok(())
}
