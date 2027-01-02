//! A part support circuit survives project save and reload.

use pcbcraft_doc::Project;
use pcbcraft_io::{read_project, save_bytes};
use pcbcraft_library::circuit::Circuit;
use pcbcraft_library::{FootprintSource, MpnSource, PackageFamily, PackageKey, Part, Verification};

fn sample_circuit() -> Result<Circuit, String> {
    let text = include_str!("../fixtures/part_draft/ina180a1-circuit.json");
    let circuit: Circuit = serde_json::from_str(text).map_err(|e| e.to_string())?;
    circuit.validate()?;
    Ok(circuit)
}

fn part_with_circuit(id: u64, circuit: Circuit) -> Part {
    Part {
        id,
        manufacturer: "Acme".into(),
        mpn: "INA180A1".into(),
        base_mpn: String::new(),
        orderables: Vec::new(),
        family: None,
        category: "amplifier".into(),
        lifecycle: String::new(),
        msl: None,
        datasheet: None,
        symbol: "U1".into(),
        footprint: "SOT23".into(),
        package_key: PackageKey {
            family: PackageFamily::Sot,
            pin_count: 5,
            pitch_mm: 0.95,
            body_length_mm: 2.9,
            body_width_mm: 1.6,
            lead_span_mm: 1.6,
            exposed_pad_mm: 0.0,
            height_mm: 1.1,
            courtyard_half_x: None,
            courtyard_half_y: None,
        },
        footprint_source: FootprintSource::Library,
        model3d: None,
        pins: vec![],
        limits: Default::default(),
        requirements: vec![],
        layout_notes: vec![],
        circuit: Some(circuit),
        verification: Verification::default(),
        mpn_source: MpnSource::Library,
        attribution: vec![],
        import_warnings: vec![],
    }
}

#[test]
fn part_circuit_round_trips_through_project_save_and_load() -> Result<(), String> {
    let circuit = sample_circuit()?;
    let mut project = Project::default();
    project
        .library
        .parts
        .push(part_with_circuit(1, circuit.clone()));

    let bytes = save_bytes(&project)?;
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let loaded = read_project(text)?;

    assert_eq!(loaded.library.parts.len(), 1, "part count changed");
    assert_eq!(
        loaded.library.parts[0].circuit,
        Some(circuit),
        "circuit changed after save and load"
    );
    Ok(())
}
