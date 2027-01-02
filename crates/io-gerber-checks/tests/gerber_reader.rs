//! Minimal Gerber reader smoke tests: file attributes, flash counts, and X2 fidelity.
use pcbcraft_doc::{
    Component, CopperZone, Footprint, Layer, LayerRecord, Net, Pad, Project, Via, ViaCovering,
    ZoneConnect, ZonePour,
};
use pcbcraft_geom::Point;
use pcbcraft_library::FootprintPad;
use std::collections::BTreeMap;
use std::io::BufReader;

fn flashes_per_aperture(text: &str) -> BTreeMap<u32, usize> {
    let mut counts = BTreeMap::new();
    let mut current = 0u32;
    for line in text.lines() {
        // A bare aperture select such as `D12*` chooses the aperture for the
        // flashes that follow it.
        if let Some(rest) = line.strip_prefix('D')
            && let Some(code) = rest.strip_suffix('*')
            && let Ok(code) = code.parse::<u32>()
        {
            current = code;
            continue;
        }
        if line.ends_with("D03*") {
            // An older writer put the select in front of the coordinates.
            let inline = line
                .strip_prefix('D')
                .and_then(|rest| rest.split('X').next())
                .and_then(|code| code.parse::<u32>().ok());
            let code = inline.unwrap_or(current);
            if code != 0 {
                *counts.entry(code).or_default() += 1;
            }
        }
    }
    counts
}

#[test]
fn gerber_minimal_reader_counts_flashes_per_aperture_on_sample_board() -> Result<(), String> {
    let mut project = Project::default();
    project.nets.push(pcbcraft_doc::Net {
        id: 1,
        name: "NET1".into(),
        ..Default::default()
    });
    project.board.tracks.push(pcbcraft_doc::Track {
        id: 2,
        net: 1,
        start: Point::new(10.0, 10.0),
        end: Point::new(20.0, 10.0),
        width: 0.25,
        layer: pcbcraft_doc::Layer::Front,
        arc: None,

        preserved: pcbcraft_doc::PreservedSource::default(),
    });
    project.board.vias.push(pcbcraft_doc::Via {
        id: 3,
        net: 1,
        position: Point::new(20.0, 10.0),
        diameter: 0.6,
        drill: 0.3,
        from_layer: None,
        to_layer: None,
        covering: None,

        preserved: pcbcraft_doc::PreservedSource::default(),
        backdrill: Default::default(),
        covering_bottom: Default::default(),
    });
    project.validate()?;
    let files = pcbcraft_io::gerber_files(&project)?;
    let front = &files["pcb-F.Cu.gbr"];
    assert!(front.contains("%TF.FileFunction,Copper,L1,Top*%"));
    let counts = flashes_per_aperture(front);
    assert!(
        counts.values().sum::<usize>() >= 1,
        "at least one pad or via flash on front copper"
    );
    Ok(())
}

fn gerber_parser_accepts(text: &str, name: &str) -> Result<(), String> {
    let reader = BufReader::new(text.as_bytes());
    let doc = match gerber_parser::parse(reader) {
        Ok(doc) => doc,
        Err((_partial, err)) => return Err(format!("{name} failed gerber_parser: {err:?}")),
    };
    let errors: Vec<_> = doc
        .errors()
        .into_iter()
        .filter(|e| {
            !matches!(
                e.error,
                gerber_parser::ContentError::UnsupportedApertureAttribute { .. }
            )
        })
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{name} document errors besides unsupported aperture attributes: {:?}",
            errors.first()
        ))
    }
}

fn aperture_functions(text: &str, name: &str) -> Result<Vec<String>, String> {
    let layer = pcbcraft_io::parse_gerber_layer(text, name)?;
    Ok(layer
        .apertures
        .into_iter()
        .filter_map(|a| a.function)
        .collect())
}

/// Export bundle used to check both MD5 verification and plot parsing accept the
/// new X2 aperture and file functions from issue #336.
fn fidelity_export_project() -> Result<Project, String> {
    let smdef = FootprintPad {
        number: "1".into(),
        pad_type: "smd".into(),
        shape: "rect".into(),
        position: Point::default(),
        rotation: 0.0,
        size: Point::new(1.0, 0.6),
        layers: vec!["F.Mask".into(), "F.Paste".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    };
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "GND".into(),
        ..Default::default()
    });
    p.nets.push(Net {
        id: 2,
        name: "SIG".into(),
        ..Default::default()
    });
    p.board.layer_records = vec![
        LayerRecord {
            name: "F.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: None,
            ..Default::default()
        },
        LayerRecord {
            name: "L2".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: Some("plane".into()),
            ..Default::default()
        },
        LayerRecord {
            name: "B.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: None,
            ..Default::default()
        },
        LayerRecord {
            name: "F.Peel".into(),
            kind: "peelable_mask".into(),
            thickness: 0.01,
            side: Some("top".into()),
            ..Default::default()
        },
        LayerRecord {
            name: "F.Mask".into(),
            kind: "soldermask".into(),
            thickness: 0.01,
            side: Some("top".into()),
            ..Default::default()
        },
    ];
    p.board.zones.push(CopperZone {
        id: 11,
        net: 1,
        layer: Layer::from_index(1)?,
        outline: vec![
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 30.0),
            Point::new(0.0, 30.0),
            Point::new(0.0, 0.0),
        ],
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: Some(ZonePour {
            via_connect: ZoneConnect::Relief,
            ..Default::default()
        }),
        preserved: Default::default(),
    });
    p.board.vias.push(Via {
        id: 12,
        net: 2,
        position: Point::new(20.0, 15.0),
        diameter: 0.6,
        drill: 0.3,
        from_layer: None,
        to_layer: None,
        covering: None,
        backdrill: Default::default(),
        covering_bottom: Default::default(),
        preserved: Default::default(),
    });
    p.board.vias.push(Via {
        id: 13,
        net: 1,
        position: Point::new(12.0, 12.0),
        diameter: 0.5,
        drill: 0.25,
        from_layer: None,
        to_layer: None,
        covering: Some(ViaCovering::Filled),
        backdrill: Default::default(),
        covering_bottom: Default::default(),
        preserved: Default::default(),
    });
    p.components.push(Component {
        id: 3,
        reference: "U3".into(),
        value: "part".into(),
        kind: "connector".into(),
        pins: vec![pcbcraft_doc::Pin {
            net: Some(1),
            ..pcbcraft_doc::Pin::default()
        }],
        library_footprint: Some(pcbcraft_doc::LibraryFootprint {
            library: "Test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "T".into(),
                pads: vec![smdef.clone()],
                ..Default::default()
            },
        }),
        ..Default::default()
    });
    p.board.footprints.push(Footprint {
        id: 4,
        component: 3,
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 0.6,
            net: Some(1),
            castellated: None,
            geometry: Some(smdef),
        }],
        preserved: Default::default(),
    });
    p.validate()?;
    Ok(p)
}

#[test]
fn the_plot_and_gerber_parser_accept_fidelity_x2_on_every_export_layer() -> Result<(), String> {
    let p = fidelity_export_project()?;
    let files = pcbcraft_io::gerber_files(&p)?;
    for (name, text) in &files {
        if !name.ends_with(".gbr") {
            continue;
        }
        pcbcraft_io::assert_gerber_md5_valid(text)?;
        gerber_parser_accepts(text, name)?;
        let _layer = pcbcraft_io::parse_gerber_layer(text, name)?;
    }
    let l2 = files.get("pcb-L2.gbr").ok_or("missing plane copper")?;
    let l2_fn = aperture_functions(l2, "pcb-L2.gbr")?;
    assert!(
        l2_fn.iter().any(|f| f == "AntiPad"),
        "plot reader kept antipad aperture function: {l2_fn:?}"
    );
    assert!(
        l2_fn.iter().any(|f| f == "ThermalReliefPad"),
        "plot reader kept thermal relief aperture function: {l2_fn:?}"
    );
    let front = files.get("pcb-F.Cu.gbr").ok_or("missing front copper")?;
    let front_fn = aperture_functions(front, "pcb-F.Cu.gbr")?;
    assert!(
        front_fn.iter().any(|f| f == "SMDPad,SMDef"),
        "plot reader kept mask-defined pad function: {front_fn:?}"
    );
    let peel = files.get("pcb-F-Peel.gbr").ok_or("missing peelable mask")?;
    assert!(
        peel.contains("%TF.FileFunction,Peelablemask,Top,2*%"),
        "peelable mask file function stayed intact"
    );
    let fill = files.get("pcb-Viafill.gbr").ok_or("missing viafill")?;
    assert!(fill.contains("%TF.FileFunction,Viafill*%"));
    Ok(())
}
