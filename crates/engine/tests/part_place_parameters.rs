//! `part.place` keeps generator ratings in the library part record and on the instance.

use pcbcraft_engine::Session;
use pcbcraft_library::{
    BipolarPackage, BipolarPolarity, BipolarRatings, BridgePackage, BridgeRatings, NetworkRatings,
    PART_SIDECAR_FORMAT, PART_SIDECAR_VERSION, PartSidecar, bjt_pinouts_for_package,
    bridge_pinouts, generate_bipolar, generate_bridge, generate_isolated_network, isolated_pinouts,
};
use serde_json::json;

#[test]
fn placing_a_generated_bipolar_keeps_ratings_as_part_fields() -> Result<(), String> {
    let mut s = Session::default();
    let ratings = BipolarRatings {
        vceo_v: 45.0,
        ic_a: 0.3,
        gain: 150.0,
    };
    let part = generate_bipolar(
        BipolarPolarity::Npn,
        BipolarPackage::Sot23,
        bjt_pinouts_for_package(BipolarPackage::Sot23)[0],
        &ratings,
    )?;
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
    let placed = s
        .project
        .components
        .last()
        .ok_or("placed component missing")?;
    assert_eq!(placed.field("Vceo"), Some("45"));
    assert_eq!(placed.field("Ic"), Some("0.3"));
    assert_eq!(placed.field("hFE"), Some("150"));
    Ok(())
}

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

#[test]
fn part_place_with_a_kind_does_not_drop_parameters() -> Result<(), String> {
    let mut s = Session::default();
    let before = s.project.components.len();
    s.execute(
        "part.place",
        json!({
            "target": "schematic",
            "position": {"x": 20.0, "y": 20.0},
            "kind": "resistor",
            "parameters": {"Manufacturer": "Acme", "MPN": "R-1K"},
        }),
        None,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(s.project.components.len(), before + 1);
    let placed = s
        .project
        .components
        .last()
        .ok_or("placed component missing")?;
    assert_eq!(placed.field("Manufacturer"), Some("Acme"));
    assert_eq!(placed.field("MPN"), Some("R-1K"));
    Ok(())
}

#[test]
fn placing_past_the_part_record_cap_says_why() -> Result<(), String> {
    let mut s = Session::default();
    for index in 0..256 {
        s.project.library.part_sidecars.push(PartSidecar {
            format: PART_SIDECAR_FORMAT.into(),
            version: PART_SIDECAR_VERSION,
            symbol: format!("CAP-SYMBOL-{index}"),
            footprint: String::new(),
            value: String::new(),
            kind: String::new(),
            fields: Vec::new(),
            alternates: Vec::new(),
            provenance: None,
        });
    }
    let ratings = NetworkRatings {
        resistance_ohms: 10_000.0,
        tolerance_pct: 5,
        power_w: 0.125,
    };
    let part = generate_isolated_network(isolated_pinouts()[0], &ratings)?;
    let before_components = s.project.components.len();
    let before_symbols = s.project.library.symbols.len();
    let error = s
        .execute(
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
        .map_err(|e| e.to_string());
    assert!(
        error.is_err(),
        "expected the part record cap to refuse placement"
    );
    let message = error.unwrap_err();
    assert!(
        message.contains("256 part records"),
        "expected a clear cap message, got {message}"
    );
    assert_eq!(s.project.components.len(), before_components);
    assert_eq!(s.project.library.symbols.len(), before_symbols);
    Ok(())
}

#[test]
fn bridge_parameters_are_stored_by_part_place() -> Result<(), String> {
    let mut s = Session::default();
    let ratings = BridgeRatings {
        vrrm_v: 600.0,
        if_a: 1.5,
    };
    let part = generate_bridge(BridgePackage::Dip4, bridge_pinouts()[0], &ratings)?;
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
    assert_eq!(field("Vrrm"), Some("600"));
    assert_eq!(field("If"), Some("1.5"));
    let placed = s
        .project
        .components
        .last()
        .ok_or("placed component missing")?;
    assert_eq!(placed.field("Vrrm"), Some("600"));
    assert_eq!(placed.field("If"), Some("1.5"));
    Ok(())
}
