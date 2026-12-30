//! Generated test points stay out of BOM and placement output; bought ones stay in.

use pcbcraft_engine::Session;
use pcbcraft_library::{
    FootprintBoxBody, GeneratedTestPoint, TestPointPinout, TestPointStyle, generate_test_point,
};
use serde_json::{Value, json};

#[test]
fn a_generated_test_point_placed_on_the_schematic_skips_bom_and_placement_lists()
-> Result<(), String> {
    let part = generate_test_point(TestPointStyle::RoundSmd, 1.0, TestPointPinout::Pin1)?;
    let (bom, placement) = placed_outputs(part)?;
    assert!(!bom, "a bare test pad is not a line item to buy");
    assert!(!placement, "a bare test pad is not a placement pick");
    Ok(())
}

#[test]
fn a_test_point_with_a_declared_body_stays_in_bom_and_placement_lists() -> Result<(), String> {
    let mut part = generate_test_point(TestPointStyle::RoundThru, 1.0, TestPointPinout::Pin1)?;
    part.footprint.box_body = Some(FootprintBoxBody {
        width: 2.0,
        depth: 2.0,
        height: 3.0,
    });
    let (bom, placement) = placed_outputs(part)?;
    assert!(bom, "a test loop with a body is bought");
    assert!(placement, "a test loop with a body is mounted");
    Ok(())
}

/// Place the part and say whether it is in the BOM and in the placement list.
fn placed_outputs(part: GeneratedTestPoint) -> Result<(bool, bool), String> {
    let symbol: Value = serde_json::to_value(part.symbol).map_err(|e| e.to_string())?;
    let footprint: Value = serde_json::to_value(part.footprint).map_err(|e| e.to_string())?;
    let mut session = Session::default();
    let out = session
        .execute(
            "part.place",
            json!({
                "target": "schematic",
                "position": {"x": 10.0, "y": 10.0},
                "symbol": symbol,
                "footprint": footprint,
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let id = out["result"]["id"]
        .as_u64()
        .ok_or("placement returns an id")?;
    let placed = session.project.component(id).ok_or("part missing")?;
    assert_eq!(placed.kind, "test_point");
    Ok((placed.in_bom(), placed.in_placement()))
}
