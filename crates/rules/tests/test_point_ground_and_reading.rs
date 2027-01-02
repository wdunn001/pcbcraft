//! Test points need ground nearby and may name an expected reading in volts.
//!
//! Story: a designer places signal test points for bring-up. A point far from any ground pad or
//! via is hard to probe, and the checklist should say so. A wrong expected reading field should
//! be caught before the board ships.
//!
//! # Dependencies
//! - crates/rules/src/testpoint.rs
//! - crates/doc (project model)
//!
//! # Do not
//! - Weaken distance checks to make a fixture pass.

use pcbcraft_doc::{
    Component, ComponentField, EXPECTED_READING_FIELD, Footprint, Net, Pad, Project, Via,
};
use pcbcraft_geom::Point;
use pcbcraft_rules::{Finding, drc};

type T = Result<(), String>;

const GROUND_CODE: &str = "testpoint_ground";
const FORMAT_CODE: &str = "testpoint_expected_reading";

fn board_with_test_point(ground_x: Option<f64>) -> Result<Project, String> {
    let mut p = Project::default();
    p.board.width = 40.0;
    p.board.height = 30.0;
    for (id, name) in [(1, "GND"), (2, "SIG")] {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
    }
    p.components.push(Component {
        id: 10,
        reference: "TP1".into(),
        value: "TP".into(),
        kind: "test_point".into(),
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        pins: vec![pcbcraft_doc::Pin {
            number: "1".into(),
            name: "1".into(),
            offset: Point::default(),
            net: Some(2),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: vec![],
        }],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        sheet: 0,
        compliance: Default::default(),
        part: None,
        sourcing: Default::default(),
        instance: Default::default(),
        prototype: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
    });
    p.board.footprints.push(Footprint {
        id: 20,
        component: 10,
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 1.2,
            net: Some(2),
            castellated: None,
            geometry: None,
        }],
        preserved: Default::default(),
    });
    if let Some(x) = ground_x {
        p.board.vias.push(Via {
            id: 30,
            net: 1,
            position: Point::new(x, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
    }
    p.validate()?;
    Ok(p)
}

fn findings_code(p: &Project, code: &str) -> Vec<Finding> {
    drc(p).into_iter().filter(|f| f.code == code).collect()
}

#[test]
fn board_with_no_ground_net_and_no_test_points_has_no_testpoint_ground_finding() -> T {
    let mut p = Project::default();
    p.board.width = 40.0;
    p.board.height = 30.0;
    p.nets.push(Net {
        id: 2,
        name: "SIG".into(),
        ..Default::default()
    });
    p.validate()?;
    assert!(findings_code(&p, GROUND_CODE).is_empty());
    Ok(())
}

#[test]
fn ground_warning_still_requires_placed_test_point() -> T {
    let p = board_with_test_point(None)?;
    assert_eq!(findings_code(&p, GROUND_CODE).len(), 1);
    Ok(())
}

#[test]
fn test_point_without_nearby_ground_reports_finding() -> T {
    let p = board_with_test_point(None)?;
    let found = findings_code(&p, GROUND_CODE);
    assert_eq!(found.len(), 1);
    assert!(found[0].message.contains("TP1"), "{}", found[0].message);
    assert!(found[0].message.contains("SIG"), "{}", found[0].message);
    Ok(())
}

#[test]
fn no_ground_net_test_point_without_nonzero_net_pad_emits_no_testpoint_ground_finding() -> T {
    let mut p = Project::default();
    p.board.width = 40.0;
    p.board.height = 30.0;
    p.nets.push(Net {
        id: 2,
        name: "SIG".into(),
        ..Default::default()
    });
    p.components.push(Component {
        id: 10,
        reference: "TP1".into(),
        value: "TP".into(),
        kind: "test_point".into(),
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        pins: vec![pcbcraft_doc::Pin {
            number: "1".into(),
            name: "1".into(),
            offset: Point::default(),
            net: None,
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: vec![],
        }],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        sheet: 0,
        compliance: Default::default(),
        part: None,
        sourcing: Default::default(),
        instance: Default::default(),
        prototype: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
    });
    p.board.footprints.push(Footprint {
        id: 20,
        component: 10,
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 1.2,
            net: None,
            castellated: None,
            geometry: None,
        }],
        preserved: Default::default(),
    });
    p.validate()?;
    assert!(findings_code(&p, GROUND_CODE).is_empty());
    Ok(())
}

#[test]
fn no_ground_net_test_point_with_nonzero_net_pad_emits_could_not_run_testpoint_ground_finding() -> T
{
    let mut p = board_with_test_point(None)?;
    let gnd = p
        .nets
        .iter_mut()
        .find(|n| n.id == 1)
        .ok_or("fixture net GND missing")?;
    gnd.name = "PWR".into();
    p.validate()?;
    let found = findings_code(&p, GROUND_CODE);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].message.contains("could not run"),
        "{}",
        found[0].message
    );
    Ok(())
}

#[test]
fn test_point_ground_check_reports_when_no_ground_net_is_named() -> T {
    let mut p = board_with_test_point(None)?;
    let gnd = p
        .nets
        .iter_mut()
        .find(|n| n.id == 1)
        .ok_or("fixture net GND missing")?;
    gnd.name = "PWR".into();
    p.validate()?;
    let found = findings_code(&p, GROUND_CODE);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].message.contains("could not run"),
        "{}",
        found[0].message
    );
    Ok(())
}

#[test]
fn a_nearby_ground_via_clears_the_test_point_ground_finding() -> T {
    let p = board_with_test_point(Some(11.5))?;
    assert!(findings_code(&p, GROUND_CODE).is_empty());
    Ok(())
}

#[test]
fn the_test_point_ground_limit_follows_the_project_setting() -> T {
    let mut p = board_with_test_point(Some(12.5))?;
    assert_eq!(findings_code(&p, GROUND_CODE).len(), 1);
    p.testpoint_ground_distance_mm = 3.0;
    p.validate()?;
    assert!(findings_code(&p, GROUND_CODE).is_empty());
    Ok(())
}

#[test]
fn test_point_with_expected_reading_validates_when_the_field_is_numeric() -> T {
    let mut p = board_with_test_point(Some(11.0))?;
    p.components[0].fields.push(ComponentField {
        key: EXPECTED_READING_FIELD.into(),
        value: "3.3 V".into(),
    });
    p.validate()?;
    assert!(findings_code(&p, FORMAT_CODE).is_empty());
    Ok(())
}

#[test]
fn a_non_numeric_expected_reading_loads_and_reports_a_format_finding() -> Result<(), String> {
    let mut p = board_with_test_point(Some(11.0))?;
    p.components[0].fields.push(ComponentField {
        key: EXPECTED_READING_FIELD.into(),
        value: "high".into(),
    });
    p.validate()?;
    let found = findings_code(&p, FORMAT_CODE);
    assert_eq!(found.len(), 1, "expected one format finding");
    assert!(found[0].message.contains("TP1"), "{}", found[0].message);
    Ok(())
}
