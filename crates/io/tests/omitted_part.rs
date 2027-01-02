//! Assembly exports for parts a build leaves off (issue 1345).
//!
//! # Dependencies
//! - crates/io/src/lib.rs for grouped bill rows and CSV
//! - crates/library/src/omitted_part.rs

use pcbcraft_doc::{Component, ComponentField, Pin, Sheet, SheetInstance, Variant};
use pcbcraft_geom::Point;
use pcbcraft_io::{BomDnp, bom_artifact_csv, bom_rows, bom_xlsx};
use pcbcraft_library::OmittedPartRecord;
use std::collections::BTreeMap;

fn sample_resistor(id: u64, reference: &str) -> Component {
    Component {
        sourcing: Default::default(),
        sheet: 0,
        instance: None,
        prototype: None,
        id,
        reference: reference.into(),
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
        fields: vec![
            ComponentField {
                key: "Manufacturer".into(),
                value: "Acme".into(),
            },
            ComponentField {
                key: "MPN".into(),
                value: "AC-10K-0603".into(),
            },
        ],
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        part: None,
    }
}

fn board_with_dnp_part() -> Result<pcbcraft_doc::Project, String> {
    let mut project = pcbcraft_doc::Project::default();
    project.components.push(sample_resistor(1, "R1"));
    project.components.push(sample_resistor(2, "R2"));
    let mut omitted = BTreeMap::new();
    omitted.insert(
        2,
        OmittedPartRecord {
            reason: Some("optional pull-down".into()),
            first_value: Some("47k".into()),
            risk: Some("bus floats high".into()),
        },
    );
    project.variants.push(Variant {
        name: "Bench".into(),
        note: None,
        dnp: vec![2],
        omitted_parts: omitted,
        footprints: vec![],
    });
    project.validate()?;
    Ok(project)
}

#[test]
fn omitted_part_records_reason_and_value() -> Result<(), String> {
    let project = board_with_dnp_part()?;
    let artifact = bom_rows(&project, &[], Some("Bench"))?;
    assert_eq!(artifact.dnp_lines.len(), 1, "R2 is the only DNP line");
    let line = &artifact.dnp_lines[0];
    assert_eq!(line.omit_reason, "optional pull-down");
    assert_eq!(line.omit_first_value, "47k");
    assert_eq!(line.omit_risk, "bus floats high");
    Ok(())
}

#[test]
fn assembly_output_includes_placement_info() -> Result<(), String> {
    let project = board_with_dnp_part()?;
    let csv = bom_artifact_csv(&project, &[], Some("Bench"), BomDnp::List)?;
    assert!(
        csv.contains("Reason"),
        "the grouped bill names the reason column"
    );
    assert!(
        csv.contains("optional pull-down"),
        "the reason is written for the omitted part"
    );
    assert!(csv.contains("47k"), "the first value to try is written");
    assert!(csv.contains("bus floats high"), "the risk is written");
    Ok(())
}

fn board_with_two_grouped_dnp_resistors(
    r2_note: Option<OmittedPartRecord>,
    r3_note: Option<OmittedPartRecord>,
) -> Result<pcbcraft_doc::Project, String> {
    let mut project = pcbcraft_doc::Project::default();
    project.components.push(sample_resistor(1, "R1"));
    project.components.push(sample_resistor(2, "R2"));
    project.components.push(sample_resistor(3, "R3"));
    let mut omitted = BTreeMap::new();
    if let Some(rec) = r2_note {
        omitted.insert(2, rec);
    }
    if let Some(rec) = r3_note {
        omitted.insert(3, rec);
    }
    project.variants.push(Variant {
        name: "Bench".into(),
        note: None,
        dnp: vec![2, 3],
        omitted_parts: omitted,
        footprints: vec![],
    });
    project.validate()?;
    Ok(project)
}

#[test]
fn grouped_dnp_parts_with_different_notes_stay_on_separate_rows() -> Result<(), String> {
    let project = board_with_two_grouped_dnp_resistors(
        Some(OmittedPartRecord {
            reason: Some("pull-down for bus A".into()),
            first_value: None,
            risk: None,
        }),
        Some(OmittedPartRecord {
            reason: Some("pull-down for bus B".into()),
            first_value: None,
            risk: None,
        }),
    )?;
    let artifact = bom_rows(&project, &[], Some("Bench"))?;
    assert_eq!(
        artifact.dnp_lines.len(),
        2,
        "same value and MPN but different notes must not merge"
    );
    let mut reasons: Vec<_> = artifact
        .dnp_lines
        .iter()
        .map(|line| line.omit_reason.as_str())
        .collect();
    reasons.sort();
    assert_eq!(
        reasons,
        vec!["pull-down for bus A", "pull-down for bus B"],
        "each row keeps its own reason"
    );
    Ok(())
}

#[test]
fn empty_left_off_note_groups_with_missing_note() -> Result<(), String> {
    let project = board_with_two_grouped_dnp_resistors(None, Some(OmittedPartRecord::default()))?;
    let artifact = bom_rows(&project, &[], Some("Bench"))?;
    assert_eq!(
        artifact.dnp_lines.len(),
        1,
        "an empty omitted-part record must not split identical DNP parts"
    );
    assert_eq!(
        artifact.dnp_lines[0].quantity, 2,
        "R2 and R3 share one grouped row"
    );
    Ok(())
}

#[test]
fn grouped_dnp_second_part_note_is_not_dropped_when_first_has_none() -> Result<(), String> {
    let project = board_with_two_grouped_dnp_resistors(
        None,
        Some(OmittedPartRecord {
            reason: Some("optional on this rev".into()),
            first_value: Some("DNP".into()),
            risk: Some("wrong population".into()),
        }),
    )?;
    let artifact = bom_rows(&project, &[], Some("Bench"))?;
    assert_eq!(
        artifact.dnp_lines.len(),
        2,
        "a part without notes must not merge with one that has notes"
    );
    let noted = artifact
        .dnp_lines
        .iter()
        .find(|line| line.omit_reason == "optional on this rev")
        .ok_or("the second part's reason must appear on its own row")?;
    assert_eq!(noted.omit_first_value, "DNP");
    assert_eq!(noted.omit_risk, "wrong population");
    assert_eq!(noted.quantity, 1, "the noted part is alone on its row");
    Ok(())
}

fn board_with_duplicate_reference_instanced_dnp(
    omitted: BTreeMap<u64, OmittedPartRecord>,
) -> Result<pcbcraft_doc::Project, String> {
    const TEMPLATE_SHEET: u64 = 30;
    const INSTANCE_A: u64 = 50;
    const INSTANCE_B: u64 = 51;
    const PROTO_ID: u64 = 10;
    let mut project = pcbcraft_doc::Project::default();
    project.sheets.push(Sheet {
        id: TEMPLATE_SHEET,
        name: "channel".into(),
        parent: Some(0),
        entry: None,
        interchange_uuid: None,
    });
    let mut proto = sample_resistor(PROTO_ID, "R2");
    proto.sheet = TEMPLATE_SHEET;
    proto.include_in_bom = false;
    project.components.push(proto);
    project.sheet_instances.push(SheetInstance {
        id: INSTANCE_A,
        sheet: TEMPLATE_SHEET,
        name: "A".into(),
        reference_offset: 0,
        parent: 0,
        entry: Point::new(50.0, 50.0),
    });
    project.sheet_instances.push(SheetInstance {
        id: INSTANCE_B,
        sheet: TEMPLATE_SHEET,
        name: "B".into(),
        reference_offset: 0,
        parent: 0,
        entry: Point::new(60.0, 50.0),
    });
    project.components.push(sample_resistor(1, "R1"));
    let mut instanced_a = sample_resistor(2, "R2");
    instanced_a.instance = Some(INSTANCE_A);
    instanced_a.prototype = Some(PROTO_ID);
    project.components.push(instanced_a);
    let mut instanced_b = sample_resistor(3, "R2");
    instanced_b.instance = Some(INSTANCE_B);
    instanced_b.prototype = Some(PROTO_ID);
    project.components.push(instanced_b);
    project.variants.push(Variant {
        name: "Bench".into(),
        note: None,
        dnp: vec![2, 3],
        omitted_parts: omitted,
        footprints: vec![],
    });
    project.validate()?;
    Ok(project)
}

#[test]
fn duplicate_reference_dnp_with_identical_or_missing_notes_groups_to_one_row() -> Result<(), String>
{
    let shared = OmittedPartRecord {
        reason: Some("optional pull-down".into()),
        first_value: Some("47k".into()),
        risk: None,
    };
    let mut omitted = BTreeMap::new();
    omitted.insert(2, shared.clone());
    omitted.insert(3, shared);
    let project = board_with_duplicate_reference_instanced_dnp(omitted)?;
    let artifact = bom_rows(&project, &[], Some("Bench"))?;
    assert_eq!(
        artifact.dnp_lines.len(),
        1,
        "two instanced R2 parts with the same left off note must share one row"
    );
    assert_eq!(
        artifact.dnp_lines[0].quantity, 2,
        "both duplicate-reference DNP parts count toward quantity"
    );

    let project = board_with_duplicate_reference_instanced_dnp(BTreeMap::new())?;
    let artifact = bom_rows(&project, &[], Some("Bench"))?;
    assert_eq!(
        artifact.dnp_lines.len(),
        1,
        "two instanced R2 parts with no left off note must share one row"
    );
    assert_eq!(
        artifact.dnp_lines[0].quantity, 2,
        "missing notes must not split identical DNP parts that share reference text"
    );
    Ok(())
}

#[test]
fn duplicate_reference_text_still_gets_the_right_left_off_note() -> Result<(), String> {
    let mut omitted = BTreeMap::new();
    omitted.insert(
        2,
        OmittedPartRecord {
            reason: Some("note for instance A".into()),
            first_value: None,
            risk: None,
        },
    );
    omitted.insert(
        3,
        OmittedPartRecord {
            reason: Some("note for instance B".into()),
            first_value: None,
            risk: None,
        },
    );
    let project = board_with_duplicate_reference_instanced_dnp(omitted)?;
    let artifact = bom_rows(&project, &[], Some("Bench"))?;
    assert_eq!(
        artifact.dnp_lines.len(),
        2,
        "duplicate reference text with different notes must not merge"
    );
    let mut reasons: Vec<_> = artifact
        .dnp_lines
        .iter()
        .map(|line| line.omit_reason.as_str())
        .collect();
    reasons.sort();
    assert_eq!(
        reasons,
        vec!["note for instance A", "note for instance B"],
        "each row picks up the note for its component id, not the first matching reference"
    );
    Ok(())
}

#[test]
fn existing_parts_list_tests_still_pass() -> Result<(), String> {
    let project = board_with_dnp_part()?;
    let artifact = bom_rows(&project, &[], Some("Bench"))?;
    assert_eq!(
        artifact.lines.len(),
        1,
        "R1 still groups as the populated line"
    );
    assert_eq!(artifact.part_count, 1);
    let csv_off = bom_artifact_csv(&project, &[], Some("Bench"), BomDnp::Exclude)?;
    assert!(
        !csv_off.contains("optional pull-down"),
        "exclude mode still hides DNP rows"
    );
    Ok(())
}

#[test]
fn exclude_mode_drops_omit_columns_when_dnp_rows_are_hidden() -> Result<(), String> {
    let project = board_with_dnp_part()?;
    let csv = bom_artifact_csv(&project, &[], Some("Bench"), BomDnp::Exclude)?;
    assert!(
        !csv.contains("Reason"),
        "exclude mode must not leave empty omit columns in the header"
    );
    assert!(
        !csv.contains("First value to try"),
        "exclude mode must not leave empty omit columns in the header"
    );
    assert!(
        !csv.contains("Risk"),
        "exclude mode must not leave empty omit columns in the header"
    );
    Ok(())
}

#[test]
fn exclude_mode_xlsx_has_no_note_columns_when_left_off_parts_excluded() -> Result<(), String> {
    let project = board_with_dnp_part()?;
    let xlsx = bom_xlsx(&project, &[], Some("Bench"), BomDnp::Exclude)?;
    assert!(xlsx.starts_with(b"PK"), "the workbook is a zip");
    let text = String::from_utf8_lossy(&xlsx).into_owned();
    for forbidden in ["Reason", "First value to try", "Risk"] {
        assert!(
            !text.contains(forbidden),
            "exclude mode must not leave empty omit columns in the XLSX header ({forbidden})"
        );
    }
    assert!(
        text.contains("Designator"),
        "the sheet must still name designators so a failed read cannot pass"
    );
    Ok(())
}
