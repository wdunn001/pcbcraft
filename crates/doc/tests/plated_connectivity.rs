//! Via inner-layer connectivity for unused pad removal (issue #2036, #3325, #3372).
use std::path::PathBuf;

use pcbcraft_doc::fill::plated_item_connected_on_layer;
use pcbcraft_doc::{CopperZone, Layer, Net, Project, Track, Via, ZoneConnect, ZonePour};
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

fn poured_zone_with_square_cutout() -> CopperZone {
    CopperZone {
        id: 3,
        net: 1,
        layer: Layer::Front,
        outline: vec![
            Point::new(0.0, 0.0),
            Point::new(20.0, 0.0),
            Point::new(20.0, 20.0),
            Point::new(0.0, 20.0),
            Point::new(0.0, 0.0),
        ],
        cutouts: vec![vec![
            Point::new(8.0, 8.0),
            Point::new(12.0, 8.0),
            Point::new(12.0, 12.0),
            Point::new(8.0, 12.0),
            Point::new(8.0, 8.0),
        ]],
        filled: true,
        kind: None,
        pour: None,
        preserved: Default::default(),
    }
}

fn bulge_arc_track(project: &mut Project) {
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
}

#[test]
fn disc_fully_inside_zone_cutout_is_not_connected() -> Result<(), String> {
    let mut project = net_one();
    project.board.zones.push(poured_zone_with_square_cutout());
    let at = Point::new(10.0, 10.0);
    let contact_radius = 0.5;
    let cutout = &project.board.zones[0].cutouts[0];
    assert!(
        pcbcraft_geom::point_in_polygon(at, cutout),
        "fixture: disc centre stays inside the cutout"
    );
    assert!(
        !plated_item_connected_on_layer(&project, 1, at, contact_radius, Layer::Front,),
        "copper wholly inside a cutout should not tie to the zone fill"
    );
    Ok(())
}

#[test]
fn disc_crossing_cutout_edge_into_zone_copper_is_connected() -> Result<(), String> {
    let mut project = net_one();
    project.board.zones.push(poured_zone_with_square_cutout());
    let at = Point::new(11.5, 10.0);
    let contact_radius = 0.6;
    assert!(
        pcbcraft_geom::point_in_polygon(at, &project.board.zones[0].cutouts[0]),
        "fixture: disc centre stays inside the cutout"
    );
    assert!(
        at.x + contact_radius > 12.0,
        "fixture: part of the disc must sit in poured zone copper"
    );
    assert!(
        plated_item_connected_on_layer(&project, 1, at, contact_radius, Layer::Front,),
        "zone copper crossing into the disc should count as connected"
    );
    Ok(())
}

#[test]
fn disc_on_zone_with_via_connect_none_is_not_connected() -> Result<(), String> {
    let mut project = net_one();
    let mut zone = poured_zone_with_square_cutout();
    zone.outline = vec![
        Point::new(9.0, 9.0),
        Point::new(11.0, 9.0),
        Point::new(11.0, 11.0),
        Point::new(9.0, 11.0),
        Point::new(9.0, 9.0),
    ];
    zone.cutouts.clear();
    zone.pour = Some(ZonePour {
        via_connect: ZoneConnect::None,
        ..ZonePour::default()
    });
    project.board.zones.push(zone);
    let at = Point::new(10.0, 10.0);
    let contact_radius = 0.8;
    assert!(
        !plated_item_connected_on_layer(&project, 1, at, contact_radius, Layer::Front,),
        "zone copper with via connect none should not tie the plated via pad"
    );
    Ok(())
}

#[test]
fn point_past_arc_endpoint_within_reach_is_connected() -> Result<(), String> {
    let mut project = net_one();
    bulge_arc_track(&mut project);
    let track = &project.board.tracks[0];
    let arc = track
        .curve()
        .ok_or_else(|| "fixture: bulge track must define an arc".to_string())?;
    let contact_radius = 0.4;
    let endpoint_reach = contact_radius + 0.01 + track.width / 2.0;
    let at = Point::new(10.0, -0.5);
    let probe_angle = (at.y - arc.center.y).atan2(at.x - arc.center.x);
    let wrap = |a: f64| {
        let mut a = a % (2.0 * std::f64::consts::PI);
        if a < 0.0 {
            a += 2.0 * std::f64::consts::PI;
        }
        a
    };
    let span = wrap(arc.start_angle + arc.sweep - arc.start_angle);
    let on = wrap(probe_angle - arc.start_angle);
    let on_arc = if arc.sweep >= 0.0 {
        on <= span + 1e-9
    } else {
        on >= span - 1e-9
    };
    assert!(
        !on_arc,
        "fixture: probe angle sits outside the arc sweep, so endpoint reach must apply"
    );
    assert!(
        at.distance(track.start) <= endpoint_reach,
        "fixture: probe stays within straight endpoint reach"
    );
    assert!(
        plated_item_connected_on_layer(&project, 1, at, contact_radius, Layer::Front,),
        "copper within endpoint reach should tie the plated via pad on this layer"
    );
    Ok(())
}

#[test]
fn point_on_arc_circle_beyond_endpoints_is_not_connected() -> Result<(), String> {
    let mut project = net_one();
    bulge_arc_track(&mut project);
    let track = &project.board.tracks[0];
    let arc = track
        .curve()
        .ok_or_else(|| "fixture: bulge track must define an arc".to_string())?;
    let contact_radius = 0.4;
    let endpoint_reach = contact_radius + 0.01 + track.width / 2.0;
    let angle = arc.start_angle + arc.sweep * 0.5 + std::f64::consts::PI;
    let at = Point::new(
        arc.center.x + arc.radius * angle.cos(),
        arc.center.y + arc.radius * angle.sin(),
    );
    assert!(
        at.distance(arc.point_at(0.0)) > endpoint_reach
            && at.distance(arc.point_at(1.0)) > endpoint_reach,
        "fixture: probe sits on the circle but outside endpoint reach"
    );
    assert!(
        !plated_item_connected_on_layer(&project, 1, at, contact_radius, Layer::Front,),
        "copper on the circle beyond the arc span should not tie the via pad"
    );
    Ok(())
}
