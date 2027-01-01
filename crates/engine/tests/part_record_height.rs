//! Project library part height is reconciled from component body fields on load and update.
//!
//! Context: issue #3057.

use pcbcraft_doc::{Component, ComponentField, Project};
use pcbcraft_engine::{Error, Session};
use pcbcraft_geom::Point;
use pcbcraft_library::{FootprintSource, MpnSource, PackageFamily, PackageKey, Part, Verification};
use serde_json::json;

type Outcome = Result<(), String>;

fn sample_part(id: u64, height_mm: f64) -> Part {
    Part {
        id,
        manufacturer: "M".into(),
        mpn: "P".into(),
        base_mpn: String::new(),
        orderables: Vec::new(),
        family: None,
        category: String::new(),
        lifecycle: String::new(),
        msl: None,
        datasheet: None,
        symbol: "S".into(),
        footprint: "F".into(),
        package_key: PackageKey {
            family: PackageFamily::Sot,
            pin_count: 5,
            pitch_mm: 0.95,
            body_length_mm: 2.9,
            body_width_mm: 1.6,
            lead_span_mm: 1.6,
            exposed_pad_mm: 0.0,
            height_mm,
            courtyard_half_x: None,
            courtyard_half_y: None,
        },
        footprint_source: FootprintSource::Generated,
        model3d: None,
        pins: vec![],
        limits: Default::default(),
        requirements: vec![],
        layout_notes: vec![],
        circuit: None,
        verification: Verification::default(),
        mpn_source: MpnSource::Distributor,
        attribution: vec![],
        import_warnings: vec![],
    }
}

fn linked_component(part_id: u64, body_h: f64) -> Component {
    Component {
        id: 2,
        reference: "U1".into(),
        value: String::new(),
        kind: "ic".into(),
        position: Point::default(),
        rotation: 0.0,
        pins: vec![],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        part: Some(part_id),
        fields: vec![ComponentField {
            key: "body".into(),
            value: serde_json::json!({
                "family": "sot",
                "height_mm": body_h,
                "size_mm": [1.6, 2.9],
            })
            .to_string(),
        }],
        include_in_bom: true,
        include_in_placement: true,
        sourcing: Default::default(),
        compliance: Default::default(),
        sheet: 0,
        instance: None,
        prototype: None,
    }
}

fn project_with_split_heights() -> Project {
    let mut project = Project::default();
    project.library.parts.push(sample_part(1, 1.0));
    project.components.push(linked_component(1, 1.45));
    project
}

#[test]
fn opening_a_saved_project_raises_typical_part_height_from_component_body() -> Outcome {
    let mut project = project_with_split_heights();
    pcbcraft_io::migrate_loaded_project(&mut project, None)?;
    assert_eq!(project.library.parts[0].package_key.height_mm, 1.45);
    Ok(())
}

#[test]
fn part_set_raises_typical_height_from_linked_component_body() -> Result<(), Error> {
    let mut session = Session::default();
    session.project = project_with_split_heights();
    session.project.library.parts[0].package_key.height_mm = 1.45;
    let mut lowered = sample_part(1, 1.0);
    session.execute("part.set", json!({"part": lowered}), None)?;
    assert_eq!(
        session.project.library.parts[0].package_key.height_mm, 1.45,
        "part.set should reconcile from the placed component body"
    );
    lowered.package_key.height_mm = 1.0;
    session.execute("part.set", json!({"part": lowered}), None)?;
    assert_eq!(session.project.library.parts[0].package_key.height_mm, 1.45);
    Ok(())
}
