//! Unused inner pad connectivity: arc tracks and zone overlap (issue #2036).
use pcbcraft_doc::fill::{PlatedConnectKind, plated_item_connected_on_layer};
use pcbcraft_doc::{CopperZone, Layer, Net, Project, Track};
use pcbcraft_geom::Point;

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
fn an_arc_track_on_the_bulge_counts_as_connected_not_the_chord() -> Result<(), String> {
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
    let pad = Point::new(12.0, 1.4);
    let chord_gap = pad.y;
    let track_limit = 0.4 / 2.0 + 0.01;
    assert!(
        chord_gap > 0.4 + track_limit,
        "the pad must sit beyond straight chord reach"
    );
    assert!(
        plated_item_connected_on_layer(&project, 1, pad, 0.4, Layer::Front, PlatedConnectKind::Pad,),
        "copper along the arc should tie the plated pad on this layer"
    );
    Ok(())
}

#[test]
fn a_zone_that_reaches_pad_copper_counts_when_the_centre_is_outside() -> Result<(), String> {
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
    let pad_at = Point::new(10.8, 10.0);
    let pad_radius = 0.8;
    assert!(
        !pcbcraft_geom::point_in_polygon(pad_at, &project.board.zones[0].outline),
        "fixture: pad centre stays outside the zone outline"
    );
    assert!(
        plated_item_connected_on_layer(
            &project,
            1,
            pad_at,
            pad_radius,
            Layer::Front,
            PlatedConnectKind::Pad,
        ),
        "zone copper overlapping the pad disc should count as connected"
    );
    Ok(())
}
