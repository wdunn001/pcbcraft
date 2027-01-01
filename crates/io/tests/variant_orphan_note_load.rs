//! Orphan variant omitted-part notes from main-era deletes must still load (issue 2253).
//!
//! # Dependencies
//! - crates/io/src/migrate.rs `read_project`
//! - crates/io/src/lib.rs `archive_project`, `zip_entries`

use pcbcraft_doc::{Component, ComponentField, Pin, Project, Variant};
use pcbcraft_geom::Point;
use pcbcraft_io::{archive_project, read_project, zip_entries};
use pcbcraft_library::OmittedPartRecord;
use std::collections::BTreeMap;

const GHOST: u64 = 99;

fn lone_resistor() -> Component {
    Component {
        sourcing: Default::default(),
        sheet: 0,
        instance: None,
        prototype: None,
        id: 1,
        reference: "R1".into(),
        value: "10k".into(),
        kind: "resistor".into(),
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        pins: vec![
            Pin {
                number: "1".into(),
                offset: Point::new(-1.0, 0.0),
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                appearances: vec![],
                name: String::new(),
                unit: 1,
            },
            Pin {
                number: "2".into(),
                name: String::new(),
                offset: Point::new(1.0, 0.0),
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: vec![],
            },
        ],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![ComponentField {
            key: "DNP".into(),
            value: "yes".into(),
        }],
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        part: None,
    }
}

fn text_with_orphan_omitted_note() -> Result<String, String> {
    let mut omitted = BTreeMap::new();
    omitted.insert(
        GHOST,
        OmittedPartRecord {
            reason: Some("leftover from a deleted part".into()),
            first_value: None,
            risk: None,
        },
    );
    let project = Project {
        components: vec![lone_resistor()],
        variants: vec![Variant {
            name: "Bench".into(),
            note: None,
            dnp: vec![GHOST],
            omitted_parts: omitted,
            footprints: vec![],
        }],
        ..Project::default()
    };
    serde_json::to_string(&project).map_err(|e| e.to_string())
}

#[test]
fn read_project_prunes_orphan_omitted_part_notes() -> Result<(), String> {
    let loaded = read_project(&text_with_orphan_omitted_note()?)?;
    assert!(
        loaded.variants[0].omitted_parts.is_empty(),
        "a note for a missing component is dropped on read"
    );
    assert!(
        loaded.variants[0].dnp.is_empty(),
        "a DNP id for a missing component is dropped on read"
    );
    Ok(())
}

#[test]
fn archive_project_prunes_orphan_omitted_part_notes() -> Result<(), String> {
    let zip = zip_entries(&[(
        "design.json".into(),
        text_with_orphan_omitted_note()?.into_bytes(),
    )])?;
    let loaded = archive_project(&zip)?;
    assert!(
        loaded.variants[0].omitted_parts.is_empty(),
        "a note for a missing component is dropped when a ZIP archive is read"
    );
    Ok(())
}
