//! The dielectric an impedance estimate reads beside a copper layer.

use pcbcraft_doc::{LayerRecord, Project};

fn row(name: &str, kind: &str, thickness: f64) -> LayerRecord {
    LayerRecord {
        name: name.into(),
        kind: kind.into(),
        thickness,
        ..LayerRecord::default()
    }
}

#[test]
fn a_dielectric_row_without_permittivity_keeps_its_thickness() {
    let mut project = Project::default();
    project.board.er = 4.3;
    project.board.layer_records = vec![
        row("F.Cu", "copper", 0.035),
        row("Prepreg 1", "prepreg", 0.2104),
        row("In1.Cu", "copper", 0.0152),
    ];
    assert_eq!(project.dielectric_beside("F.Cu"), Some((0.2104, 4.3)));
}
