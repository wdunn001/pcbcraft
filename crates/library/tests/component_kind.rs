use pcbcraft_geom::Point;
use pcbcraft_library::{FootprintDefinition, SymbolDefinition, SymbolPin, infer_component_kind};

fn three_pin_symbol(keywords: &str) -> SymbolDefinition {
    SymbolDefinition {
        name: "PART".into(),
        reference: "U".into(),
        value: "PART".into(),
        description: String::new(),
        keywords: keywords.into(),
        footprint: String::new(),
        set: String::new(),
        pins: (1..=3)
            .map(|n| SymbolPin {
                number: n.to_string(),
                name: format!("P{n}"),
                position: Point::new(n as f64, 0.0),
                angle: 0.0,
                length: 2.54,
                electrical_type: "passive".into(),
                unit: 1,
                body_style: 0,
                graphical_style: "line".into(),
                visible: true,
            })
            .collect(),
        graphics: vec![],
        extends: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    }
}

#[test]
fn ldo_keyword_maps_to_ldo_kind() {
    let sym = three_pin_symbol("LDO linear regulator");
    assert_eq!(infer_component_kind(&sym, None), "ldo");
}

#[test]
fn bare_three_pin_defaults_to_ic() {
    let sym = three_pin_symbol("");
    assert_eq!(infer_component_kind(&sym, None), "ic");
}

#[test]
fn igbt_transistor_keywords_still_map_to_mosfet() {
    let sym = three_pin_symbol("IGBT transistor power switch");
    assert_eq!(infer_component_kind(&sym, None), "mosfet");
}

#[test]
fn phototransistor_sensor_keywords_still_map_to_sensor() {
    let sym = three_pin_symbol("phototransistor sensor optical");
    assert_eq!(infer_component_kind(&sym, None), "sensor");
}

#[test]
fn generic_npn_transistor_maps_to_transistor() {
    let sym = three_pin_symbol("generic transistor bjt npn sot-23");
    assert_eq!(infer_component_kind(&sym, None), "transistor");
}

#[test]
fn transistor_only_in_footprint_text_does_not_change_kind() {
    let sym = three_pin_symbol("high-side switch");
    let fp = FootprintDefinition {
        name: "SOT-23-5_N".into(),
        description: "Small-outline transistor package".into(),
        keywords: String::new(),
        pads: vec![],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    assert_eq!(infer_component_kind(&sym, Some(&fp)), "ic");
}
