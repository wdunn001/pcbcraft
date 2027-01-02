//! Zone pour around back-drilled vias (issue #2851).

use pcbcraft_doc::{
    BackDrill, BackDrillFrom, CopperZone, Id, Layer, LayerRecord, Net, NetClass, Project, Via,
    layer_obstacles, zone_fill,
};
use pcbcraft_geom::Point;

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
        name: "POUR".into(),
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
    p.validate()?;
    Ok(p)
}

fn backdrill_via(id: Id) -> Result<Via, String> {
    Ok(Via {
        id,
        net: 1,
        position: Point::new(20.0, 10.0),
        diameter: 0.6,
        drill: 0.3,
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

fn zone_on(layer: u8, net: Id) -> Result<CopperZone, String> {
    Ok(CopperZone {
        preserved: Default::default(),
        id: 50,
        net,
        layer: Layer::from_index(layer)?,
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
    })
}

#[test]
fn pour_keeps_clearance_from_back_drill_diameter_on_back_drilled_layer() -> T {
    let mut p = stack(6)?;
    p.board.vias.push(backdrill_via(10)?);
    let drilled = Layer::from_index(4)?;
    let zone = zone_on(4, 2)?;
    let fill = zone_fill(&p, &zone)?;
    assert!(
        !fill.contains(Point::new(20.0, 10.0)),
        "pour must stay out of the back-drill hole"
    );
    let clearance = p.board.clearance;
    let outside = 0.25 + clearance + 0.05;
    assert!(
        fill.contains(Point::new(20.0 + outside, 10.0)),
        "pour may fill past the back-drill radius plus clearance"
    );
    assert!(
        !layer_obstacles(&p, drilled)?.contains(&10),
        "back-drilled layer omits the via land; the pour still clears the hole in fill"
    );
    Ok(())
}

#[test]
fn foreign_pour_stays_clear_of_back_drilled_via_on_back_drilled_layer() -> T {
    let mut p = stack(6)?;
    p.board.vias.push(backdrill_via(11)?);
    let zone = zone_on(5, 2)?;
    let fill = zone_fill(&p, &zone)?;
    assert!(
        !fill.contains(Point::new(20.0, 10.0)),
        "a foreign pour clears the back-drill hole on another drilled layer"
    );
    Ok(())
}

#[test]
fn pour_uses_net_class_clearance_around_back_drill_hole() -> T {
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
    p.board.vias.push(backdrill_via(13)?);
    let drilled = Layer::from_index(4)?;
    let zone = zone_on(4, 1)?;
    let fill = zone_fill(&p, &zone)?;
    let radius = 0.25;
    let class_clearance = 0.5;
    let inside_band = radius + class_clearance - 0.02;
    let outside_band = radius + class_clearance + 0.05;
    assert!(
        !fill.contains(Point::new(20.0 + inside_band, 10.0)),
        "same-net pour must honour the via net class clearance around the hole"
    );
    assert!(
        fill.contains(Point::new(20.0 + outside_band, 10.0)),
        "pour may fill just outside the class clearance band"
    );
    assert!(
        !layer_obstacles(&p, drilled)?.contains(&13),
        "drilled layer omits the via land; clearance still comes from fill knockouts"
    );
    Ok(())
}

#[test]
fn non_back_drilled_layers_unchanged_for_pour_and_copper_rules() -> T {
    let mut p = stack(6)?;
    p.board.vias.push(backdrill_via(12)?);
    let kept = Layer::from_index(2)?;
    let mut zone = zone_on(2, 2)?;
    let foreign = zone_fill(&p, &zone)?;
    assert!(
        !foreign.contains(Point::new(20.0, 10.0)),
        "foreign pour still clears the conducting via land"
    );
    zone.net = 1;
    let own = zone_fill(&p, &zone)?;
    assert!(
        own.contains(Point::new(20.0, 10.0)),
        "same-net pour still joins the via on a kept layer"
    );
    assert!(
        layer_obstacles(&p, kept)?.contains(&12),
        "kept inner layer still lists the via"
    );
    Ok(())
}
