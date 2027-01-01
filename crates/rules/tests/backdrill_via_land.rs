//! Back-drilled via lands in rule copper (issue #2849).

use pcbcraft_doc::{
    BackDrill, BackDrillFrom, CopperZone, FabRules, Id, Layer, LayerRecord, Net, Project, Track,
    Via, layer_obstacles,
};
use pcbcraft_geom::Point;

type T = Result<(), String>;

fn six_layers() -> Project {
    let mut p = Project::default();
    for i in 1..=6 {
        p.board.layer_records.push(LayerRecord {
            name: format!("L{i}"),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: None,
            ..Default::default()
        });
        if i < 6 {
            p.board.layer_records.push(LayerRecord {
                name: format!("P{i}"),
                kind: "prepreg".into(),
                thickness: 0.2,
                copper_role: None,
                ..Default::default()
            });
        }
    }
    p.nets.push(Net {
        id: 1,
        name: "N1".into(),
        ..Default::default()
    });
    p.nets.push(Net {
        id: 2,
        name: "N2".into(),
        ..Default::default()
    });
    p
}

fn backdrilled_fixture(pad_removal: bool) -> Result<Project, String> {
    let mut p = six_layers();
    p.board.width = 40.0;
    p.board.height = 40.0;
    p.board.rules = Some(FabRules {
        remove_unused_inner_pads: Some(pad_removal),
        ..Default::default()
    });
    let via_id = 30;
    let zone_id = 40;
    let plane = Layer::from_index(4)?;
    let must_not_cut = Layer::from_index(2)?;
    p.board.vias.push(Via {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: via_id,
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
            must_not_cut,
            max_stub: 0.5,
            diameter: 0.5,
        }),
    });
    p.board.tracks.push(Track {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: 31,
        net: 1,
        start: Point::new(11.0, 10.0),
        end: Point::new(13.0, 10.0),
        width: 0.25,
        layer: Layer::from_index(0)?,
        arc: None,
    });
    p.board.tracks.push(Track {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: 32,
        net: 1,
        start: Point::new(11.0, 10.0),
        end: Point::new(13.0, 10.0),
        width: 0.25,
        layer: Layer::from_index(5)?,
        arc: None,
    });
    p.board.zones.push(CopperZone {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: zone_id,
        net: 2,
        layer: plane,
        outline: vec![
            Point::new(5.0, 5.0),
            Point::new(35.0, 5.0),
            Point::new(35.0, 35.0),
            Point::new(5.0, 35.0),
            Point::new(5.0, 5.0),
        ],
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: None,
    });
    p.validate()?;
    Ok(p)
}

fn short_against_zone(p: &Project, via: Id, zone: Id) -> bool {
    pcbcraft_rules::drc(p)
        .iter()
        .any(|f| f.code == "copper_short" && f.objects.contains(&via) && f.objects.contains(&zone))
}

#[test]
fn pad_removal_off_back_drilled_via_no_short_under_foreign_pour() -> T {
    let p = backdrilled_fixture(false)?;
    assert!(
        !short_against_zone(&p, 30, 40),
        "back-drilled layer must not short against a foreign pour when inner pads are kept"
    );
    Ok(())
}

#[test]
fn pad_removal_on_and_off_back_drill_via_land() -> T {
    for pad_removal in [false, true] {
        let p = backdrilled_fixture(pad_removal)?;
        let drilled = Layer::from_index(4)?;
        assert!(
            !layer_obstacles(&p, drilled)?.contains(&30),
            "pour should ignore the via on a back-drilled layer (pad removal {pad_removal})"
        );
        let top = Layer::from_index(0)?;
        assert!(
            layer_obstacles(&p, top)?.contains(&30),
            "top layer should still clear around the via (pad removal {pad_removal})"
        );
        assert!(
            !short_against_zone(&p, 30, 40),
            "no false short on the drilled layer (pad removal {pad_removal})"
        );
    }
    Ok(())
}

#[test]
fn foreign_track_through_back_drilled_via_layer_fails_drc() -> T {
    let mut p = backdrilled_fixture(false)?;
    let via_id = 30;
    let track_id = 41;
    let drilled = Layer::from_index(4)?;
    p.board.tracks.push(Track {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: track_id,
        net: 2,
        start: Point::new(11.0, 10.0),
        end: Point::new(13.0, 10.0),
        width: 0.25,
        layer: drilled,
        arc: None,
    });
    p.board.rules = Some(FabRules {
        hole_to_copper_via: Some(0.6),
        remove_unused_inner_pads: Some(false),
        ..Default::default()
    });
    p.validate()?;
    let findings = pcbcraft_rules::drc(&p);
    assert!(
        findings.iter().any(|f| {
            (f.code == "clearance" || f.code == "copper_short")
                && f.objects.contains(&via_id)
                && f.objects.contains(&track_id)
        }),
        "a foreign track through a back-drilled layer should fail clearance: {findings:?}"
    );
    assert!(
        !short_against_zone(&p, via_id, 40),
        "the keep-out must not reintroduce a false pour short on the drilled layer"
    );
    Ok(())
}

#[test]
fn non_back_drilled_layers_keep_via_land() -> T {
    let p = backdrilled_fixture(false)?;
    let kept = Layer::from_index(2)?;
    assert!(
        layer_obstacles(&p, kept)?.contains(&30),
        "a conducting layer inside the kept span should still see the via land"
    );
    Ok(())
}
