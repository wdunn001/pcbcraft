//! Rule copper for back-drilled via holes (issue #2851).

use pcbcraft_doc::{
    BackDrill, BackDrillFrom, CopperZone, Id, Layer, LayerRecord, Net, NetClass, Project, Track,
    Via,
};
use pcbcraft_geom::Point;
use pcbcraft_rules::layer_anchor;

type T = Result<(), String>;

const COPPER: f64 = 0.035;

fn stack(n: u8) -> Result<Project, String> {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "VIA".into(),
        ..Default::default()
    });
    p.nets.push(Net {
        id: 2,
        name: "ROUTE".into(),
        ..Default::default()
    });
    for i in 0..n {
        p.board.layer_records.push(LayerRecord {
            name: format!("L{}", i + 1),
            kind: "copper".into(),
            thickness: COPPER,
            ..Default::default()
        });
        if i + 1 < n {
            p.board.layer_records.push(LayerRecord {
                name: format!("D{}", i + 1),
                kind: "prepreg".into(),
                thickness: 0.2,
                ..Default::default()
            });
        }
    }
    Ok(p)
}

fn backdrill_via(id: Id) -> Result<Via, String> {
    Ok(Via {
        id,
        net: 1,
        position: Point::new(12.1, 10.0),
        diameter: 1.4,
        drill: 0.4,
        from_layer: None,
        to_layer: None,
        covering: None,
        covering_bottom: None,
        backdrill: Some(BackDrill {
            from: BackDrillFrom::Bottom,
            must_not_cut: Layer::from_index(2)?,
            max_stub: 0.5,
            diameter: 0.5,
        }),
        preserved: Default::default(),
    })
}

#[test]
fn rule_reports_track_entering_back_drill_hole_or_its_clearance() -> T {
    let mut p = stack(6)?;
    let via_id = 30;
    p.board.vias.push(backdrill_via(via_id)?);
    p.board.tracks.push(Track {
        id: 31,
        net: 1,
        start: Point::new(11.0, 10.0),
        end: Point::new(13.0, 10.0),
        width: 0.25,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    p.board.tracks.push(Track {
        id: 32,
        net: 1,
        start: Point::new(11.0, 10.0),
        end: Point::new(13.0, 10.0),
        width: 0.25,
        layer: Layer::from_index(5)?,
        arc: None,
        preserved: Default::default(),
    });
    let track_id = 40;
    let drilled = Layer::from_index(4)?;
    p.board.tracks.push(Track {
        id: track_id,
        net: 2,
        start: Point::new(11.0, 10.35),
        end: Point::new(13.0, 10.35),
        width: 0.25,
        layer: drilled,
        arc: None,
        preserved: Default::default(),
    });
    p.validate()?;
    let findings = pcbcraft_rules::drc(&p);
    assert!(
        findings.iter().any(|f| {
            (f.code == "clearance" || f.code == "copper_short")
                && f.objects.contains(&via_id)
                && f.objects.contains(&track_id)
        }),
        "foreign track beside the back-drill hole is reported: {findings:?}"
    );
    Ok(())
}

#[test]
fn foreign_track_next_to_back_drilled_via_is_reported_by_copper_rules() -> T {
    let mut p = stack(6)?;
    let via_id = 20;
    let track_id = 21;
    p.board.vias.push(backdrill_via(via_id)?);
    p.board.tracks.push(Track {
        id: track_id,
        net: 2,
        start: Point::new(11.0, 10.35),
        end: Point::new(13.0, 10.35),
        width: 0.25,
        layer: Layer::from_index(3)?,
        arc: None,
        preserved: Default::default(),
    });
    p.validate()?;
    let findings = pcbcraft_rules::drc(&p);
    assert!(
        findings.iter().any(|f| {
            (f.code == "clearance" || f.code == "copper_short")
                && f.objects.contains(&via_id)
                && f.objects.contains(&track_id)
        }),
        "clearance checks see the back-drill obstacle: {findings:?}"
    );
    Ok(())
}

#[test]
fn layer_anchor_does_not_treat_back_drill_hole_as_copper_on_drilled_layer() -> T {
    let mut p = stack(6)?;
    let via_id = 33;
    let via = backdrill_via(via_id)?;
    let at = via.position;
    let drilled = Layer::from_index(4)?;
    p.board.vias.push(via);
    p.validate()?;
    assert_eq!(
        layer_anchor(&p, at, 1, drilled),
        None,
        "no conducting pad remains on the drilled layer"
    );
    Ok(())
}

#[test]
fn same_net_track_crossing_back_drill_hole_is_reported() -> T {
    let mut p = stack(6)?;
    let via_id = 34;
    let track_id = 35;
    p.board.vias.push(backdrill_via(via_id)?);
    let drilled = Layer::from_index(4)?;
    p.board.tracks.push(Track {
        id: track_id,
        net: 1,
        start: Point::new(11.0, 10.0),
        end: Point::new(13.2, 10.0),
        width: 0.25,
        layer: drilled,
        arc: None,
        preserved: Default::default(),
    });
    p.validate()?;
    let findings = pcbcraft_rules::drc(&p);
    assert!(
        findings.iter().any(|f| {
            (f.code == "clearance" || f.code == "copper_short")
                && f.objects.contains(&via_id)
                && f.objects.contains(&track_id)
        }),
        "same-net track through the netless hole is reported: {findings:?}"
    );
    Ok(())
}

#[test]
fn same_net_track_honours_class_clearance_to_back_drill_hole() -> T {
    let mut p = stack(6)?;
    p.board.clearance = 0.2;
    p.net_classes.push(NetClass {
        id: 10,
        name: "wide".into(),
        clearance: 0.5,
        width: 0.25,
        min_width: None,
        max_width: None,
        target_length: None,
        length_tolerance: None,
        max_length: None,
        max_stub: None,
        max_vias: None,
        via_diameter: None,
        via_drill: None,
        backdrill: None,
        pair_width: None,
        pair_gap: None,
        target_impedance: None,
        nets: vec![1],
        profile: None,
        impedance_target: None,
        impedance_tolerance_pct: None,
        line_structure: None,
        reference_layers: Vec::new(),
        current: None,
        temperature_rise: None,
        working_voltage: None,
        insulation: None,
        return_path_rule: None,
        fast: false,
        rise_time: None,
        min_radius: None,
        corner_radius: None,
    });
    let via_id = 36;
    let track_id = 37;
    p.board.vias.push(backdrill_via(via_id)?);
    let drilled = Layer::from_index(4)?;
    p.board.tracks.push(Track {
        id: track_id,
        net: 1,
        start: Point::new(11.0, 10.6),
        end: Point::new(13.2, 10.6),
        width: 0.25,
        layer: drilled,
        arc: None,
        preserved: Default::default(),
    });
    p.validate()?;
    let findings = pcbcraft_rules::drc(&p);
    assert!(
        !findings.iter().any(|f| {
            f.code == "clearance" && f.objects.contains(&via_id) && f.objects.contains(&track_id)
        }),
        "same-net track outside the class clearance band is clean: {findings:?}"
    );
    let track = p
        .board
        .tracks
        .iter_mut()
        .find(|t| t.id == track_id)
        .ok_or("track")?;
    track.start.y = 10.4;
    track.end.y = 10.4;
    p.validate()?;
    let findings = pcbcraft_rules::drc(&p);
    assert!(
        findings.iter().any(|f| {
            f.code == "clearance" && f.objects.contains(&via_id) && f.objects.contains(&track_id)
        }),
        "same-net track inside the class clearance band is reported: {findings:?}"
    );
    Ok(())
}

#[test]
fn same_net_filled_pour_with_class_clearance_passes_drc_at_back_drill_hole() -> T {
    let mut p = stack(6)?;
    p.board.clearance = 0.2;
    p.net_classes.push(NetClass {
        id: 10,
        name: "wide".into(),
        clearance: 0.5,
        width: 0.25,
        min_width: None,
        max_width: None,
        target_length: None,
        length_tolerance: None,
        max_length: None,
        max_stub: None,
        max_vias: None,
        via_diameter: None,
        via_drill: None,
        backdrill: None,
        pair_width: None,
        pair_gap: None,
        target_impedance: None,
        nets: vec![1],
        profile: None,
        impedance_target: None,
        impedance_tolerance_pct: None,
        line_structure: None,
        reference_layers: Vec::new(),
        current: None,
        temperature_rise: None,
        working_voltage: None,
        insulation: None,
        return_path_rule: None,
        fast: false,
        rise_time: None,
        min_radius: None,
        corner_radius: None,
    });
    let via_id = 38;
    let zone_id = 39;
    p.board.vias.push(backdrill_via(via_id)?);
    let drilled = Layer::from_index(4)?;
    p.board.zones.push(CopperZone {
        preserved: Default::default(),
        id: zone_id,
        net: 1,
        layer: drilled,
        outline: vec![
            Point::new(5.0, 5.0),
            Point::new(35.0, 5.0),
            Point::new(35.0, 15.0),
            Point::new(5.0, 15.0),
            Point::new(5.0, 5.0),
        ],
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: None,
    });
    p.validate()?;
    let findings = pcbcraft_rules::drc(&p);
    assert!(
        !findings.iter().any(|f| {
            f.code == "clearance" && f.objects.contains(&via_id) && f.objects.contains(&zone_id)
        }),
        "same-net pour refilled with class clearance must not false-report the back-drill hole: {findings:?}"
    );
    Ok(())
}

#[test]
fn non_back_drilled_layers_unchanged_for_pour_and_copper_rules() -> T {
    let mut p = stack(6)?;
    let via_id = 22;
    p.board.vias.push(backdrill_via(via_id)?);
    p.board.tracks.push(Track {
        id: 23,
        net: 1,
        start: Point::new(11.0, 10.0),
        end: Point::new(13.0, 10.0),
        width: 0.25,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    p.board.tracks.push(Track {
        id: 24,
        net: 1,
        start: Point::new(11.0, 10.0),
        end: Point::new(13.0, 10.0),
        width: 0.25,
        layer: Layer::from_index(2)?,
        arc: None,
        preserved: Default::default(),
    });
    let kept = Layer::from_index(2)?;
    let track_id = 25;
    p.board.tracks.push(Track {
        id: track_id,
        net: 2,
        start: Point::new(11.0, 10.35),
        end: Point::new(13.0, 10.35),
        width: 0.25,
        layer: kept,
        arc: None,
        preserved: Default::default(),
    });
    p.validate()?;
    let findings = pcbcraft_rules::drc(&p);
    assert!(
        findings.iter().any(|f| {
            (f.code == "clearance" || f.code == "copper_short")
                && f.objects.contains(&via_id)
                && f.objects.contains(&track_id)
        }),
        "kept inner layer still uses the via land for clearance: {findings:?}"
    );
    Ok(())
}
