//! Inner-layer pad export when connectivity is judged from the pad outline.
use pcbcraft_doc::fill::pad_exports_on_layer;
use pcbcraft_doc::{Component, Footprint, Layer, Net, Pad, Pin, Project, Track};
use pcbcraft_geom::Point;
use pcbcraft_library::{Drill, FootprintPad};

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
