//! A bare pad is copper, not a part: flat in 3D with its mask opening and hole, with no
//! body, and left out of the bill of materials, placement and board model bodies.
//!
//! # Dependencies
//! - crates/engine/src/pads.rs
//! - `pad.add`
//! - crates/doc/src/lib.rs (`Component::is_bare_pad`)
//! - crates/io/src/board_mesh.rs
//! - crates/io/src/part_bodies.rs

use pcbcraft_doc::{Component, ComponentField, Project};
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use pcbcraft_io::{
    COPPER_THICKNESS, MeshLayers, MeshPart, PartKind, board_mesh, part_boxes, parts_table_csv,
    parts_table_csv_layout, placement_rows,
};
use serde_json::{Value, json};

fn with_pad(mut params: Value) -> Result<Project, String> {
    let mut s = Session::default();
    params["position"] = json!({"x": 10.0, "y": 10.0});
    s.execute("pad.add", params, None)
        .map_err(|e| e.to_string())?;
    Ok(s.project.clone())
}

fn area(ring: &[Point]) -> f64 {
    let n = ring.len();
    let twice: f64 = (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    (twice / 2.0).abs()
}

/// Signed volume of a closed solid wound outward.
fn volume(part: &MeshPart) -> f64 {
    part.indices
        .chunks(3)
        .map(|t| {
            let at = |i: usize| {
                part.positions
                    .get(t[i] as usize)
                    .copied()
                    .unwrap_or_default()
            };
            let (a, b, c) = (at(0), at(1), at(2));
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}

fn shapes() -> Vec<Value> {
    vec![
        json!({"shape":"circle","width":1.6}),
        json!({"shape":"rect","width":2.0,"height":1.0}),
        json!({"shape":"oval","width":3.0,"height":1.2}),
        json!({"shape":"roundrect","width":2.0,"height":1.4}),
        json!({"kind":"notched","width":2.0,"height":2.0}),
        json!({"kind":"exposed","shape":"rect","width":3.0,"height":3.0}),
        json!({"shape":"circle","width":2.4,"side":"through","drill":1.1}),
    ]
}

#[test]
fn a_bare_pad_is_flat_copper_of_its_own_shape_with_no_body() -> Result<(), String> {
    for params in shapes() {
        let p = with_pad(params.clone())?;
        let mesh = board_mesh(&p, MeshLayers::default())?;
        assert!(
            mesh.parts.iter().all(|m| m.kind != PartKind::Body),
            "no body over a bare pad: {params}"
        );
        let pad = &p.board.footprints[0].pads[0];
        let expected = area(&pad.outline_points()) - area(&pad.drill_outline_points());
        let copper = mesh
            .parts
            .iter()
            .find(|m| m.kind == PartKind::CopperTop)
            .ok_or("no top copper")?;
        let got = volume(copper) / COPPER_THICKNESS;
        assert!(
            (got - expected).abs() < 1e-3,
            "copper area {got} is the pad's {expected}: {params}"
        );
        assert!(part_boxes(&p).is_empty(), "no board model body: {params}");
    }
    Ok(())
}

#[test]
fn a_bare_pad_is_not_a_part_in_the_bill_or_the_placement() -> Result<(), String> {
    let p = with_pad(json!({"shape":"circle","width":1.6}))?;
    let c = p.components.first().ok_or("no pad")?;
    assert!(c.is_bare_pad());
    assert!(!c.in_bom());
    assert!(!c.in_placement());
    assert!(!parts_table_csv(&p, &[], None, false)?.contains("TP1"));
    assert!(!parts_table_csv_layout(&p, None)?.contains("TP1"));
    assert!(placement_rows(&p)?.iter().all(|row| row.reference != "TP1"));
    Ok(())
}

#[test]
fn a_pad_with_a_maker_a_part_number_or_a_body_is_still_a_part() -> Result<(), String> {
    let p = with_pad(json!({"shape":"circle","width":1.6}))?;
    let pad: &Component = p.components.first().ok_or("no pad")?;
    let mut number = pad.clone();
    number.sourcing.mpn = "LOOP-1".into();
    let mut maker = pad.clone();
    maker.sourcing.manufacturer = "Maker".into();
    let mut body = pad.clone();
    body.fields.push(ComponentField {
        key: "body".into(),
        value: "loop".into(),
    });
    for part in [number, maker, body] {
        assert!(!part.is_bare_pad());
        let mut with_part = p.clone();
        with_part.components = vec![part];
        assert!(parts_table_csv(&with_part, &[], None, false)?.contains("TP1"));
        assert!(parts_table_csv_layout(&with_part, None)?.contains("TP1"));
        assert!(
            placement_rows(&with_part)?
                .iter()
                .any(|row| row.reference == "TP1")
        );
    }
    Ok(())
}
