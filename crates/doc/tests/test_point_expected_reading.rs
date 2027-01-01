//! Non-voltage `Expected reading` text must load; rules warn after open (#2345).

use pcbcraft_doc::{Component, ComponentField, EXPECTED_READING_FIELD, Project};

#[test]
fn a_test_point_with_non_voltage_expected_reading_loads_and_validates() -> Result<(), String> {
    let mut project = Project::default();
    project.components.push(Component {
        id: 1,
        reference: "TP1".into(),
        value: "TP".into(),
        kind: "test_point".into(),
        position: Default::default(),
        rotation: 0.0,
        pins: vec![],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![ComponentField {
            key: EXPECTED_READING_FIELD.into(),
            value: "high".into(),
        }],
        sheet: 0,
        compliance: Default::default(),
        part: None,
        sourcing: Default::default(),
        instance: Default::default(),
        prototype: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
    });
    project.validate()?;
    let json = serde_json::to_string(&project).map_err(|e| e.to_string())?;
    let loaded: Project = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    loaded.validate()?;
    let field = loaded.components[0]
        .fields
        .iter()
        .find(|f| f.key == EXPECTED_READING_FIELD)
        .ok_or("expected reading field missing after load")?;
    assert_eq!(field.value, "high");
    Ok(())
}
