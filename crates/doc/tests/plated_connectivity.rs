//! Via inner-layer connectivity for unused pad removal (issue #2036, #3325).
use std::path::PathBuf;

use pcbcraft_doc::fill::plated_item_connected_on_layer;
use pcbcraft_doc::{CopperZone, Layer, Net, Project, Track, Via};
use pcbcraft_geom::Point;

fn fill_rs_source() -> Result<String, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/fill.rs");
    std::fs::read_to_string(&path).map_err(|e| e.to_string())
}

fn net_one() -> Project {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "sig".into(),
        ..Default::default()
    });
    p
}

#[test]
fn pad_branch_gone_from_plated_item_connected_on_layer() -> Result<(), String> {
    let source = fill_rs_source()?;
    assert!(
        !source.contains("PlatedConnectKind::Pad"),
        "the pad branch must not remain in fill.rs"
    );
    assert!(
        !source.contains("PlatedConnectKind"),
        "PlatedConnectKind must be removed from fill.rs"
    );
    Ok(())
}

#[test]
fn plated_connect_kind_dropped_when_only_via_remains() -> Result<(), String> {
    let source = fill_rs_source()?;
    assert!(
        !source.contains("enum PlatedConnectKind"),
        "the connect kind enum must be gone from the plated via helper"
    );
    Ok(())
}

#[test]
fn plated_item_connected_on_layer_docs_match_via_only() -> Result<(), String> {
    let source = fill_rs_source()?;
    let needle = "pub fn plated_item_connected_on_layer";
    let start = source
        .find(needle)
        .ok_or_else(|| "missing plated_item_connected_on_layer".to_string())?;
    let doc_start = source[..start]
        .rfind("/// Whether")
        .ok_or_else(|| "missing doc block for plated_item_connected_on_layer".to_string())?;
    let doc = &source[doc_start..start];
    assert!(
        doc.contains("via"),
        "the doc comment should describe via connectivity only"
    );
    assert!(
        !doc.to_ascii_lowercase().contains("pad"),
        "the doc comment should not mention pads"
    );
    Ok(())
}

#[test]
fn a_via_on_an_arc_track_counts_as_connected_not_the_chord() -> Result<(), String> {
    let mut project = net_one();
    project.board.tracks.push(Track {
        id: 2,
        net: 1,
        start: Point::new(10.0, 0.0),
        end: Point::new(14.0, 0.0),
        width: 0.4,
        layer: Layer::Front,
        arc: Some(Point::new(12.0, 2.0)),
        preserved: Default::default(),
    });
    let at = Point::new(12.0, 1.4);
    let contact_radius = 0.4;
    let chord_gap = at.y;
    let track_limit = 0.4 / 2.0 + 0.01;
    assert!(
        chord_gap > 0.4 + track_limit,
        "the via pad must sit beyond straight chord reach"
    );
    assert!(
        plated_item_connected_on_layer(&project, 1, at, contact_radius, Layer::Front),
        "copper along the arc should tie the via pad on this layer"
    );
    Ok(())
}

#[test]
fn a_zone_that_reaches_via_copper_counts_when_the_centre_is_outside() -> Result<(), String> {
    let mut project = net_one();
    project.board.zones.push(CopperZone {
        id: 3,
        net: 1,
        layer: Layer::Front,
        outline: vec![
            Point::new(9.0, 9.0),
            Point::new(10.5, 9.0),
            Point::new(10.5, 11.0),
            Point::new(9.0, 11.0),
            Point::new(9.0, 9.0),
        ],
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: None,
        preserved: Default::default(),
    });
    let at = Point::new(10.8, 10.0);
    let contact_radius = 0.8;
    assert!(
        !pcbcraft_geom::point_in_polygon(at, &project.board.zones[0].outline),
        "fixture: via centre stays outside the zone outline"
    );
    assert!(
        plated_item_connected_on_layer(&project, 1, at, contact_radius, Layer::Front),
        "zone copper overlapping the via disc should count as connected"
    );
    Ok(())
}

#[test]
fn via_plated_connectivity_unchanged_after_cleanup() -> Result<(), String> {
    let mut project = net_one();
    let position = Point::new(5.0, 5.0);
    let diameter = 0.6;
    project.board.vias.push(Via {
        id: 4,
        net: 1,
        position,
        diameter,
        drill: 0.3,
        preserved: Default::default(),
        from_layer: None,
        to_layer: None,
        covering: None,
        covering_bottom: None,
        backdrill: None,
    });
    assert!(
        !plated_item_connected_on_layer(&project, 1, position, diameter / 2.0, Layer::Front,),
        "a via alone must not count as connected to its own barrel"
    );
    project.board.tracks.push(Track {
        id: 5,
        net: 1,
        start: Point::new(0.0, 5.0),
        end: Point::new(4.6, 5.0),
        width: 0.2,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    assert!(
        plated_item_connected_on_layer(&project, 1, position, diameter / 2.0, Layer::Front,),
        "same-net copper on the layer should still tie the via pad"
    );
    Ok(())
}
