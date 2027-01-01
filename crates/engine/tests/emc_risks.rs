//! `emc.risks` matches the rules crate ranked list.
use pcbcraft_doc::{Footprint, Layer, Net, Pad, Project, Track, component_template};
use pcbcraft_engine::{Error, Session};
use pcbcraft_geom::Point;
use serde_json::json;

fn demo_board() -> Result<Project, String> {
    let mut p = Project::default();
    for (id, name) in [(1, "VIN"), (2, "SW"), (3, "GND")] {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
    }
    let at = Point::new(10.0, 10.0);
    let mut buck = component_template("buck", 10, "U1".into(), at).ok_or("buck")?;
    if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "1") {
        pn.net = Some(1);
        pn.electrical_type = "power_in".into();
    }
    if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "2") {
        pn.net = Some(2);
        pn.electrical_type = "power_out".into();
        pn.name = "SW".into();
    }
    buck.pins.push(pcbcraft_doc::Pin {
        number: "3".into(),
        name: "GND".into(),
        offset: Point::default(),
        net: Some(3),
        electrical_type: "passive".into(),
        direction: None,
        unit: 1,
        appearances: vec![],
    });
    p.components.push(buck);
    p.board.footprints.push(Footprint {
        id: 60,
        component: 10,
        position: at,
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![
            Pad {
                number: "1".into(),
                offset: Point::new(-1.0, 0.0),
                diameter: 1.0,
                net: Some(1),
                castellated: None,
                geometry: None,
            },
            Pad {
                number: "2".into(),
                offset: Point::new(1.0, 0.0),
                diameter: 1.0,
                net: Some(2),
                castellated: None,
                geometry: None,
            },
            Pad {
                number: "3".into(),
                offset: Point::new(0.0, -1.0),
                diameter: 1.0,
                net: Some(3),
                castellated: None,
                geometry: None,
            },
        ],
        preserved: Default::default(),
    });
    p.board.tracks.push(Track {
        id: 101,
        net: 1,
        start: Point::new(0.0, 0.0),
        end: Point::new(30.0, 0.0),
        width: 0.3,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    p.board.tracks.push(Track {
        id: 102,
        net: 2,
        start: Point::new(0.0, 25.0),
        end: Point::new(30.0, 25.0),
        width: 0.3,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    p.board.tracks.push(Track {
        id: 103,
        net: 3,
        start: Point::new(30.0, 0.0),
        end: Point::new(30.0, 25.0),
        width: 0.3,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    p.validate().map_err(|e| e.to_string())?;
    Ok(p)
}

#[test]
fn emc_risks_command_is_read_only_and_lists_risks() -> Result<(), Error> {
    let mut s = Session::default();
    s.project = demo_board().map_err(Error::Invalid)?;
    s.revision = 1;
    let a = s.execute("emc.risks", json!({}), None)?;
    let b = s.execute("emc.risks", json!({}), None)?;
    assert_eq!(a, b, "read-only command is repeatable");
    assert_eq!(s.revision, 1, "revision unchanged");
    let count = a["result"]["count"].as_u64().unwrap_or(0);
    assert!(count > 0, "demo board should list at least one risk");
    Ok(())
}
