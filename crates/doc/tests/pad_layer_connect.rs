//! Inner-layer pad export when connectivity is judged from the pad outline.
use pcbcraft_doc::fill::pad_exports_on_layer;
use pcbcraft_doc::{Component, CopperZone, Footprint, Layer, Net, Pad, Pin, Project, Track, Via};
use pcbcraft_geom::Point;
use pcbcraft_library::{Drill, FootprintPad};

const OVAL_PAD_LONG_HALF_MM: f64 = 1.5;
const FOOTPRINT_CENTER: Point = Point { x: 12.0, y: 10.0 };
const FOOTPRINT_ROTATION_DEG: f64 = 90.0;

fn stack_layers(count: u8) -> Project {
    let mut p = Project::default();
    for i in 1..=count {
        p.board.layer_records.push(pcbcraft_doc::LayerRecord {
            name: format!("L{i}"),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: None,
            ..Default::default()
        });
        if i < count {
            p.board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: format!("P{i}"),
                kind: "prepreg".into(),
                thickness: 0.2,
                copper_role: None,
                ..Default::default()
            });
        }
    }
    p
}

fn oval_tht_pad(number: &str, net: u64) -> Pad {
    Pad {
        number: number.into(),
        net: Some(net),
        diameter: 1.0,
        geometry: Some(FootprintPad {
            number: number.into(),
            pad_type: "thru_hole".into(),
            shape: "oval".into(),
            size: Point::new(3.0, 1.0),
            layers: vec!["*.Cu".into(), "*.Mask".into()],
            drill: Some(Drill {
                size: Point::new(0.8, 0.8),
                offset: Point::default(),
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Fails when the via centre sits inside the pad centre disc expanded by the via radius.
fn via_centre_clear_of_pad_centre_disc(
    pad_centre: Point,
    via_centre: Point,
    pad_radius_mm: f64,
    via_radius_mm: f64,
) -> Result<(), String> {
    let limit_mm = pad_radius_mm + via_radius_mm;
    let distance_mm = pad_centre.distance(via_centre);
    if distance_mm > limit_mm {
        Ok(())
    } else {
        Err(format!(
            "fixture: via centre must be more than {limit_mm} mm from pad centre (pad plus via radius), got {distance_mm} mm"
        ))
    }
}

/// World point at the long end of the rotated oval fixture; a centre-disc check misses it.
fn rotated_oval_long_end_world() -> Point {
    let local_long_end = Point::new(OVAL_PAD_LONG_HALF_MM, 0.0);
    FOOTPRINT_CENTER
        .offset(Point::new(local_long_end.x, -local_long_end.y).rotate(FOOTPRINT_ROTATION_DEG))
}

fn rotated_oval_fixture(net: u64) -> Result<(Project, Footprint, Pad, Layer), String> {
    let mut project = stack_layers(6);
    project.nets.push(Net {
        id: net,
        name: "SIG".into(),
        ..Default::default()
    });
    let pad = oval_tht_pad("1", net);
    project.components.push(Component {
        id: 10,
        reference: "J1".into(),
        value: "CONN".into(),
        pins: vec![Pin {
            number: "1".into(),
            net: Some(net),
            ..Default::default()
        }],
        library_footprint: Some(pcbcraft_doc::LibraryFootprint {
            library: "Test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "OVAL".into(),
                pads: pad.geometry.iter().cloned().collect(),
                ..Default::default()
            },
        }),
        ..Default::default()
    });
    let footprint = Footprint {
        id: 1010,
        component: 10,
        position: FOOTPRINT_CENTER,
        rotation: FOOTPRINT_ROTATION_DEG,
        pads: vec![pad.clone()],
        ..Default::default()
    };
    project.board.footprints.push(footprint.clone());
    let inner = Layer::from_index(2)?;
    Ok((project, footprint, pad, inner))
}

#[test]
fn an_oval_pad_reached_at_its_long_end_still_exports_on_an_inner_layer() -> Result<(), String> {
    let mut project = stack_layers(6);
    let net = 1u64;
    project.nets.push(Net {
        id: net,
        name: "SIG".into(),
        ..Default::default()
    });
    let pad = oval_tht_pad("1", net);
    project.components.push(Component {
        id: 10,
        reference: "J1".into(),
        value: "CONN".into(),
        pins: vec![Pin {
            number: "1".into(),
            net: Some(net),
            ..Default::default()
        }],
        library_footprint: Some(pcbcraft_doc::LibraryFootprint {
            library: "Test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "OVAL".into(),
                pads: pad.geometry.iter().cloned().collect(),
                ..Default::default()
            },
        }),
        ..Default::default()
    });
    let footprint = Footprint {
        id: 1010,
        component: 10,
        position: Point::new(12.0, 10.0),
        pads: vec![pad.clone()],
        ..Default::default()
    };
    project.board.footprints.push(footprint.clone());
    let inner = Layer::from_index(2)?;
    // The track meets only the long end; a centre-disc test would miss it.
    project.board.tracks.push(Track {
        id: 20,
        net,
        start: Point::new(13.5, 10.0),
        end: Point::new(15.0, 10.0),
        width: 0.25,
        layer: inner,
        arc: None,
        preserved: Default::default(),
    });
    project.validate()?;
    assert!(
        pad_exports_on_layer(&project, &footprint, &pad, inner),
        "the inner layer should keep the pad when copper reaches the outline"
    );
    Ok(())
}

#[test]
fn a_rotated_oval_pad_reached_at_its_long_end_by_a_track_still_exports_on_an_inner_layer(
) -> Result<(), String> {
    let net = 1u64;
    let (mut project, footprint, pad, inner) = rotated_oval_fixture(net)?;
    let long_end = rotated_oval_long_end_world();
    project.board.tracks.push(Track {
        id: 20,
        net,
        start: long_end,
        end: Point::new(long_end.x, long_end.y + 2.0),
        width: 0.25,
        layer: inner,
        arc: None,
        preserved: Default::default(),
    });
    project.validate()?;
    assert!(
        long_end.distance(FOOTPRINT_CENTER) > OVAL_PAD_LONG_HALF_MM * 0.9,
        "fixture: copper must sit past a centre disc on the short axis"
    );
    assert!(
        pad_exports_on_layer(&project, &footprint, &pad, inner),
        "the inner layer should keep the pad when a track reaches the rotated outline"
    );
    Ok(())
}

#[test]
fn a_rotated_oval_pad_reached_at_its_long_end_by_a_zone_still_exports_on_an_inner_layer(
) -> Result<(), String> {
    let net = 1u64;
    let (mut project, footprint, pad, inner) = rotated_oval_fixture(net)?;
    let long_end = rotated_oval_long_end_world();
    let half = 0.35;
    project.board.zones.push(CopperZone {
        id: 30,
        net,
        layer: inner,
        outline: vec![
            Point::new(long_end.x - half, long_end.y - 0.05),
            Point::new(long_end.x + half, long_end.y - 0.05),
            Point::new(long_end.x + half, long_end.y + 0.9),
            Point::new(long_end.x - half, long_end.y + 0.9),
            Point::new(long_end.x - half, long_end.y - 0.05),
        ],
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: None,
        preserved: Default::default(),
    });
    assert!(
        !pcbcraft_geom::point_in_polygon(FOOTPRINT_CENTER, &project.board.zones[0].outline),
        "fixture: pad centre stays outside the zone outline"
    );
    project.validate()?;
    assert!(
        pad_exports_on_layer(&project, &footprint, &pad, inner),
        "the inner layer should keep the pad when zone copper reaches the rotated outline"
    );
    Ok(())
}

#[test]
fn guard_requires_distance_beyond_pad_radius_plus_via_radius() -> Result<(), String> {
    let pad = oval_tht_pad("1", 1);
    let pad_radius_mm = pad.diameter / 2.0;
    const VIA_DIAMETER_MM: f64 = 0.6;
    let via_radius_mm = VIA_DIAMETER_MM / 2.0;
    let via_centre = rotated_oval_long_end_world();
    via_centre_clear_of_pad_centre_disc(
        FOOTPRINT_CENTER,
        via_centre,
        pad_radius_mm,
        via_radius_mm,
    )?;
    Ok(())
}

#[test]
fn guard_fails_when_via_centre_is_0_7_mm_from_pad_centre() -> Result<(), String> {
    let pad = oval_tht_pad("1", 1);
    let pad_radius_mm = pad.diameter / 2.0;
    const VIA_DIAMETER_MM: f64 = 0.6;
    let via_radius_mm = VIA_DIAMETER_MM / 2.0;
    let via_centre = Point::new(FOOTPRINT_CENTER.x + 0.7, FOOTPRINT_CENTER.y);
    let guard = via_centre_clear_of_pad_centre_disc(
        FOOTPRINT_CENTER,
        via_centre,
        pad_radius_mm,
        via_radius_mm,
    );
    if guard.is_ok() {
        return Err("fixture guard must reject a via centre 0.7 mm from the pad centre".into());
    }
    Ok(())
}

#[test]
fn a_rotated_oval_pad_reached_at_its_long_end_by_a_via_still_exports_on_an_inner_layer(
) -> Result<(), String> {
    let net = 1u64;
    let (mut project, footprint, pad, inner) = rotated_oval_fixture(net)?;
    let long_end = rotated_oval_long_end_world();
    const VIA_DIAMETER_MM: f64 = 0.6;
    project.board.vias.push(Via {
        id: 40,
        net,
        position: long_end,
        diameter: VIA_DIAMETER_MM,
        drill: 0.3,
        from_layer: None,
        to_layer: None,
        covering: None,
        covering_bottom: None,
        backdrill: None,
        preserved: Default::default(),
    });
    via_centre_clear_of_pad_centre_disc(
        FOOTPRINT_CENTER,
        long_end,
        pad.diameter / 2.0,
        VIA_DIAMETER_MM / 2.0,
    )?;
    project.validate()?;
    assert!(
        pad_exports_on_layer(&project, &footprint, &pad, inner),
        "the inner layer should keep the pad when a same-net via reaches the rotated outline"
    );
    Ok(())
}
