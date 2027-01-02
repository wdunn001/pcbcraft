//! Feeder planning when a pick and place profile lists feeder-map rows but no feeder banks.
//!
//! # Dependencies
//! - crates/doc/src/placement_machine.rs (`plan_placement`)
//!
//! # Do not
//! - Duplicate the banked-feeder cases covered in crates/io/tests/neoden_nozzles.rs.

use pcbcraft_doc::{
    Component, ComponentField, FIELD_FEEDER, FeederMapRow, Footprint, LibraryFootprint, NozzleRow,
    Pad, PickPlaceSection, PlacementRuleRow, Project, plan_placement,
};
use pcbcraft_geom::Point;
use pcbcraft_library::{FootprintDefinition, FootprintPad};

type T = Result<(), String>;

fn smd_pad(number: &str, x: f64, y: f64) -> FootprintPad {
    FootprintPad {
        number: number.into(),
        shape: "rect".into(),
        pad_type: "smd".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(0.8, 0.9),
        layers: vec!["F.Cu".into(), "F.Mask".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn pp_no_banks(feeder_map: Vec<FeederMapRow>) -> PickPlaceSection {
    PickPlaceSection {
        feeders: vec![],
        feeder_map,
        nozzle: vec![NozzleRow {
            id: "N1".into(),
            diameter_mm: 1.0,
            outer_diameter_mm: 0.0,
            packages: vec![],
        }],
        placement_rule: vec![PlacementRuleRow {
            package: String::new(),
            nozzle: "N1".into(),
            speed_pct: 50,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn mount_part(
    p: &mut Project,
    reference: &str,
    value: &str,
    footprint_name: &str,
    fields: Vec<ComponentField>,
) -> T {
    let component_id = p.components.len() as u64 + 1;
    let footprint_id = p.board.footprints.len() as u64 + 10;
    let def = FootprintDefinition {
        name: footprint_name.into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![smd_pad("1", -0.5, 0.0), smd_pad("2", 0.5, 0.0)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let mut component = Component {
        id: component_id,
        reference: reference.into(),
        value: value.into(),
        kind: footprint_name.into(),
        fields,
        ..Component::default()
    };
    component.library_footprint = Some(LibraryFootprint {
        library: "test".into(),
        definition: def.clone(),
    });
    p.components.push(component);
    p.board.footprints.push(Footprint {
        id: footprint_id,
        component: component_id,
        position: Point::default(),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: def
            .pads
            .iter()
            .map(|pad| Pad {
                number: pad.number.clone(),
                offset: pad.position,
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: Some(pad.clone()),
            })
            .collect(),
        preserved: Default::default(),
    });
    Ok(())
}

fn feeder_problems(plan: &pcbcraft_doc::PlacementPlan) -> Vec<&pcbcraft_doc::PlanProblem> {
    plan.problems
        .iter()
        .filter(|q| q.code == "placement_feeders")
        .collect()
}

#[test]
fn empty_feeders_matching_feeder_map_row_sets_planned_feeder() -> T {
    let mut p = Project::default();
    mount_part(&mut p, "R1", "10k", "0603", vec![])?;
    let pp = pp_no_banks(vec![FeederMapRow {
        comment: String::new(),
        footprint: "0603".into(),
        feeder_no: 42,
        nozzle: String::new(),
    }]);
    let plan = plan_placement(&p, &pp, None);
    let r1 = plan
        .parts
        .iter()
        .find(|q| q.reference == "R1")
        .ok_or("R1")?;
    assert_eq!(r1.feeder, Some(42));
    assert!(feeder_problems(&plan).is_empty());
    Ok(())
}

#[test]
fn empty_feeders_no_feeder_map_row_leaves_feeder_unset_and_clean() -> T {
    let mut p = Project::default();
    mount_part(&mut p, "U1", "part", "SOT23", vec![])?;
    let plan = plan_placement(&p, &pp_no_banks(vec![]), None);
    let u1 = plan
        .parts
        .iter()
        .find(|q| q.reference == "U1")
        .ok_or("U1")?;
    assert_eq!(u1.feeder, None);
    assert!(feeder_problems(&plan).is_empty());
    Ok(())
}

#[test]
fn empty_feeders_part_feeder_preserved_without_bank_complaint() -> T {
    let mut p = Project::default();
    mount_part(
        &mut p,
        "R1",
        "10k",
        "0603",
        vec![ComponentField {
            key: FIELD_FEEDER.into(),
            value: "7".into(),
        }],
    )?;
    let pp = pp_no_banks(vec![FeederMapRow {
        comment: String::new(),
        footprint: "0603".into(),
        feeder_no: 42,
        nozzle: String::new(),
    }]);
    let plan = plan_placement(&p, &pp, None);
    let r1 = plan
        .parts
        .iter()
        .find(|q| q.reference == "R1")
        .ok_or("R1")?;
    assert_eq!(r1.feeder, Some(7));
    assert!(feeder_problems(&plan).is_empty());
    Ok(())
}

#[test]
fn nonempty_feeder_map_with_empty_feeders_is_covered() -> T {
    let mut p = Project::default();
    mount_part(&mut p, "R1", "10k", "0603", vec![])?;
    mount_part(&mut p, "R2", "10k", "0805", vec![])?;
    let pp = pp_no_banks(vec![
        FeederMapRow {
            comment: "10k".into(),
            footprint: "0603".into(),
            feeder_no: 3,
            nozzle: String::new(),
        },
        FeederMapRow {
            comment: String::new(),
            footprint: "0805".into(),
            feeder_no: 4,
            nozzle: String::new(),
        },
    ]);
    let plan = plan_placement(&p, &pp, None);
    let r1 = plan
        .parts
        .iter()
        .find(|q| q.reference == "R1")
        .ok_or("R1")?;
    let r2 = plan
        .parts
        .iter()
        .find(|q| q.reference == "R2")
        .ok_or("R2")?;
    assert_eq!(r1.feeder, Some(3));
    assert_eq!(r2.feeder, Some(4));
    assert!(feeder_problems(&plan).is_empty());
    Ok(())
}
