//! Gerber X2 aperture and file function fidelity (issue #336).
use pcbcraft_doc::{
    ArtKind, ArtLayer, ArtShape, Component, CopperZone, Footprint, Layer, LayerRecord, Net, Pad,
    Project, Via, ViaCovering, ZoneConnect, ZonePour,
};
use pcbcraft_geom::Point;
use pcbcraft_library::{Drill, FootprintPad};

fn smdef_pad() -> FootprintPad {
    FootprintPad {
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
    }
}

/// The part a placed footprint belongs to: one pin on `net`, with the pad's
/// geometry embedded so the project validates.
fn part_for(id: u64, net: u64, pad: &FootprintPad) -> Component {
    Component {
        id,
        reference: format!("U{id}"),
        value: "part".into(),
        kind: "connector".into(),
        pins: vec![pcbcraft_doc::Pin {
            net: Some(net),
            ..pcbcraft_doc::Pin::default()
        }],
        library_footprint: Some(pcbcraft_doc::LibraryFootprint {
            library: "Test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "T".into(),
                pads: vec![pad.clone()],
                ..Default::default()
            },
        }),
        ..Default::default()
    }
}

#[test]
fn a_mask_defined_pad_uses_smdef_for_copper_and_mask() -> Result<(), String> {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "N1".into(),
        ..Default::default()
    });
    p.components.push(part_for(3, 1, &smdef_pad()));
    p.board.footprints.push(Footprint {
        id: 2,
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
            geometry: Some(smdef_pad()),
        }],
        preserved: Default::default(),
    });
    p.validate()?;
    let files = pcbcraft_io::gerber_files(&p)?;
    let cu = files.get("pcb-F.Cu.gbr").ok_or("missing front copper")?;
    let mask = files.get("pcb-F.Mask.gbr").ok_or("missing front mask")?;
    assert!(
        cu.contains("%TA.AperFunction,SMDPad,SMDef*%"),
        "copper names mask-defined pad"
    );
    assert!(
        mask.contains("%TA.AperFunction,SMDPad,SMDef*%"),
        "mask names mask-defined pad"
    );
    Ok(())
}

fn aperture_functions_for_polarity(
    text: &str,
) -> Result<std::collections::BTreeMap<u32, String>, String> {
    let mut map = std::collections::BTreeMap::new();
    let mut pending: Option<String> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("%TA.AperFunction,") {
            let f = rest.trim_end_matches("*%").to_string();
            pending = Some(f);
            continue;
        }
        if let Some(rest) = line.strip_prefix("%ADD") {
            let code = rest
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .map_err(|_| "aperture code in ADD")?;
            if let Some(f) = pending.take() {
                map.insert(code, f);
            }
        }
    }
    Ok(map)
}

/// Count the flashes of one aperture function, and refuse any that could add
/// copper (dark polarity) or erase it (written after a pour region).
fn harmless_flashes(text: &str, function: &str) -> Result<usize, String> {
    let functions = aperture_functions_for_polarity(text)?;
    let mut dark = true;
    let mut poured = false;
    let mut current = 0u32;
    let mut count = 0;
    for line in text.lines() {
        match line {
            "%LPC*%" => dark = false,
            "%LPD*%" => dark = true,
            "G36*" => poured = true,
            _ => {}
        }
        if let Some(code) = line
            .strip_prefix('D')
            .and_then(|rest| rest.strip_suffix('*'))
            .and_then(|num| num.parse::<u32>().ok())
        {
            current = code;
        }
        if line.ends_with("D03*") && functions.get(&current).is_some_and(|f| f == function) {
            if dark {
                return Err(format!("{function} flash adds copper: {line}"));
            }
            if poured {
                return Err(format!("{function} flash can erase a pour: {line}"));
            }
            count += 1;
        }
    }
    Ok(count)
}

/// Whether the written pour regions leave copper at a point: the last region
/// that covers it decides.
fn poured_at(text: &str, x: f64, y: f64) -> Result<bool, String> {
    let layer = pcbcraft_io::parse_gerber_layer(text, "pour")?;
    let mut copper = false;
    for (ring, clear) in layer.regions.iter().zip(&layer.region_clear) {
        let ring: Vec<Point> = ring.iter().map(|(x, y)| Point::new(*x, *y)).collect();
        if pcbcraft_geom::point_in_polygon(Point::new(x, y), &ring) {
            copper = !clear;
        }
    }
    Ok(copper)
}

fn six_layer_plane_board() -> Result<Project, String> {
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
            name: "L3".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: None,
            ..Default::default()
        },
        LayerRecord {
            name: "B.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: None,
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
        covering: None,
        backdrill: Default::default(),
        covering_bottom: Default::default(),
        preserved: Default::default(),
    });
    p.validate()?;
    Ok(p)
}

#[test]
fn plane_layers_write_antipad_and_thermal_relief_pad() -> Result<(), String> {
    let p = six_layer_plane_board()?;
    let files = pcbcraft_io::gerber_files(&p)?;
    let l2 = files.get("pcb-L2.gbr").ok_or("missing L2 copper")?;
    assert!(
        l2.contains("%TA.AperFunction,AntiPad*%"),
        "foreign via clears antipad on plane layer"
    );
    assert!(
        l2.contains("%TA.AperFunction,ThermalReliefPad*%"),
        "same-net via uses thermal relief on plane layer"
    );
    assert_eq!(harmless_flashes(l2, "AntiPad")?, 1, "one foreign via");
    assert_eq!(
        harmless_flashes(l2, "ThermalReliefPad")?,
        1,
        "one via on spokes"
    );
    assert!(
        poured_at(l2, 25.0, 15.0)?,
        "the plane is poured away from the vias"
    );
    assert!(
        !poured_at(l2, 20.35, 15.0)?,
        "the clearance round the foreign via holds no copper"
    );
    assert!(
        !poured_at(l2, 12.375, 12.0)?,
        "the relief gap between spokes holds no copper"
    );
    assert!(
        poured_at(l2, 12.265, 12.265)?,
        "a spoke still crosses the relief gap"
    );
    Ok(())
}

#[test]
fn a_mixed_layer_pour_writes_antipad_for_foreign_nets() -> Result<(), String> {
    let mut p = Project::default();
    p.board.layer_records = vec![
        LayerRecord {
            name: "F.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: Some("mixed".into()),
            ..Default::default()
        },
        LayerRecord {
            name: "B.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            ..Default::default()
        },
    ];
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
    p.board.zones.push(CopperZone {
        id: 11,
        net: 1,
        layer: Layer::Front,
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
        pour: Some(ZonePour::default()),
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
    p.validate()?;
    let files = pcbcraft_io::gerber_files(&p)?;
    let front = files.get("pcb-F.Cu.gbr").ok_or("missing front copper")?;
    assert_eq!(
        harmless_flashes(front, "AntiPad")?,
        1,
        "a pour on a mixed layer tags foreign-net clearance"
    );
    assert!(
        !poured_at(front, 20.35, 15.0)?,
        "the clearance round the foreign via holds no copper"
    );
    Ok(())
}

#[test]
fn inner_through_hole_pads_are_component_pads() -> Result<(), String> {
    let mut p = six_layer_plane_board()?;
    let through = FootprintPad {
        number: "1".into(),
        pad_type: "thru_hole".into(),
        shape: "circle".into(),
        position: Point::default(),
        rotation: 0.0,
        size: Point::new(1.6, 1.6),
        layers: vec!["*.Cu".into()],
        drill: Some(Drill {
            size: Point::new(0.8, 0.8),
            offset: Point::default(),
        }),
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    };
    p.components.push(part_for(5, 1, &through));
    p.board.footprints.push(Footprint {
        id: 4,
        component: 5,
        position: Point::new(5.0, 5.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 1.6,
            net: Some(1),
            castellated: None,
            geometry: Some(FootprintPad {
                number: "1".into(),
                pad_type: "thru_hole".into(),
                shape: "circle".into(),
                position: Point::default(),
                rotation: 0.0,
                size: Point::new(1.6, 1.6),
                layers: vec!["*.Cu".into()],
                drill: Some(Drill {
                    size: Point::new(0.8, 0.8),
                    offset: Point::default(),
                }),
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
        }],
        preserved: Default::default(),
    });
    p.validate()?;
    let files = pcbcraft_io::gerber_files(&p)?;
    let inner = files.get("pcb-L2.gbr").ok_or("missing inner copper")?;
    assert!(
        inner.contains("%TA.AperFunction,ComponentPad*%"),
        "through-hole pad on inner layer"
    );
    Ok(())
}

#[test]
fn each_mask_variant_gets_its_file_function_and_outward_index() -> Result<(), String> {
    let mut p = Project::default();
    p.board.layer_records = vec![
        LayerRecord {
            name: "F.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            ..Default::default()
        },
        LayerRecord {
            name: "B.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            ..Default::default()
        },
        LayerRecord {
            name: "F.Mask".into(),
            kind: "soldermask".into(),
            thickness: 0.01,
            side: Some("top".into()),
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
            name: "B.Mask".into(),
            kind: "soldermask".into(),
            thickness: 0.01,
            ..Default::default()
        },
    ];
    p.validate()?;
    let files = pcbcraft_io::gerber_files(&p)?;
    let top_soldermask = files.get("pcb-F.Mask.gbr").ok_or("top soldermask row")?;
    assert!(
        !files.contains_key("pcb-F-Mask.gbr"),
        "one top soldermask file under the canonical F.Mask name"
    );
    assert!(
        top_soldermask.contains("%TF.FileFunction,Soldermask,Top,2*%"),
        "soldermask keeps canonical name when a nearer peelable mask has outward 1"
    );
    let peel = files.get("pcb-F-Peel.gbr").ok_or("peelable mask row")?;
    assert!(
        peel.contains("%TF.FileFunction,Peelablemask,Top,1*%"),
        "peelable mask next to the board"
    );
    let bot = files.get("pcb-B.Mask.gbr").ok_or("bottom mask row")?;
    assert!(
        !files.contains_key("pcb-B-Mask.gbr"),
        "one bottom soldermask file when B.Mask sits below copper without an explicit side"
    );
    assert!(
        bot.contains("%TF.FileFunction,Soldermask,Bot,1*%"),
        "bottom soldermask index"
    );
    Ok(())
}

#[test]
fn a_bottom_smd_pad_opens_the_stack_soldermask_on_a_four_layer_board() -> Result<(), String> {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "N1".into(),
        ..Default::default()
    });
    p.board.layer_records = [
        ("F.Mask", "soldermask", 0.01),
        ("F.Cu", "copper", 0.035),
        ("In1.Cu", "copper", 0.035),
        ("In2.Cu", "copper", 0.035),
        ("B.Cu", "copper", 0.035),
        ("B.Mask", "soldermask", 0.01),
    ]
    .into_iter()
    .map(|(name, kind, thickness)| LayerRecord {
        name: name.into(),
        kind: kind.into(),
        thickness,
        ..Default::default()
    })
    .collect();
    let pad = FootprintPad {
        layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
        ..smdef_pad()
    };
    p.components.push(part_for(3, 1, &pad));
    p.board.footprints.push(Footprint {
        id: 2,
        component: 3,
        position: Point::new(12.0, 8.0),
        rotation: 0.0,
        locked: None,
        side: Some(Layer::Back),
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 0.6,
            net: Some(1),
            castellated: None,
            geometry: Some(pad),
        }],
        preserved: Default::default(),
    });
    p.validate()?;
    assert_eq!(p.copper_layer_count(), 4);
    let files = pcbcraft_io::gerber_files(&p)?;
    let flash = "X12000000Y8000000D03*";
    let bottom = files.get("pcb-B.Mask.gbr").ok_or("bottom soldermask")?;
    assert!(
        bottom.contains("%TF.FileFunction,Soldermask,Bot,1*%"),
        "the bottom mask comes from the stack row: {bottom}"
    );
    assert!(
        bottom.contains("R,1.1X0.7*%") && bottom.contains(flash),
        "the bottom pad has its opening, grown by the mask margin: {bottom}"
    );
    let top = files.get("pcb-F.Mask.gbr").ok_or("top soldermask")?;
    assert!(
        !top.contains(flash),
        "a bottom pad opens nothing in the top mask: {top}"
    );
    Ok(())
}

#[test]
fn every_gerber_file_carries_an_md5_the_reader_accepts() -> Result<(), String> {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "N1".into(),
        ..Default::default()
    });
    p.board.tracks.push(pcbcraft_doc::Track {
        id: 2,
        net: 1,
        start: Point::new(5.0, 5.0),
        end: Point::new(15.0, 5.0),
        width: 0.25,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    p.board.user_layers.push(ArtLayer {
        id: 20,
        name: "User.Silk".into(),
        kind: ArtKind::Silk,
        dotted: false,
        dot_pitch: 1.0,
        dot_size: 0.5,
        visible: true,
        side: Default::default(),
        shapes: vec![ArtShape::Line {
            start: Point::new(1.0, 1.0),
            end: Point::new(2.0, 2.0),
        }],
    });
    p.validate()?;
    let files = pcbcraft_io::gerber_files(&p)?;
    assert!(
        files.contains_key("user-silk.gbr"),
        "the drawn layer is in the bundle, so its MD5 is checked below"
    );
    for (name, text) in &files {
        if !name.ends_with(".gbr") {
            continue;
        }
        pcbcraft_io::assert_gerber_md5_valid(text)?;
    }
    Ok(())
}

#[test]
fn filled_via_writes_a_viafill_file() -> Result<(), String> {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "N1".into(),
        ..Default::default()
    });
    p.board.vias.push(Via {
        id: 2,
        net: 1,
        position: Point::new(10.0, 10.0),
        diameter: 0.6,
        drill: 0.3,
        from_layer: None,
        to_layer: None,
        covering: Some(ViaCovering::Filled),
        backdrill: Default::default(),
        covering_bottom: Default::default(),
        preserved: Default::default(),
    });
    p.validate()?;
    let files = pcbcraft_io::gerber_files(&p)?;
    let fill = files
        .get("pcb-Viafill.gbr")
        .ok_or("missing viafill layer")?;
    assert!(fill.contains("%TF.FileFunction,Viafill*%"));
    pcbcraft_io::assert_gerber_md5_valid(fill)?;
    Ok(())
}

#[test]
fn a_six_layer_export_holds_one_poured_file_per_inner_layer() -> Result<(), String> {
    let p = six_layer_plane_board()?;
    let files = pcbcraft_io::gerber_preset::gerber_files_with(&p, &Default::default())?;
    let inner: Vec<&String> = files.keys().filter(|n| n.contains(".Cu.gbr")).collect();
    assert_eq!(
        inner.len(),
        4,
        "front, back and two inner layers, no second copy of any: {inner:?}"
    );
    let l2 = files.get("pcb-In1.Cu.gbr").ok_or("inner layer 1")?;
    assert!(
        l2.contains("%TA.AperFunction,AntiPad*%"),
        "the inner file is the poured plane, not a pad-only stub"
    );
    assert!(
        l2.contains("%TF.CreationDate,1980-01-01"),
        "the inner file carries the package date: {l2}"
    );
    assert!(
        !files.keys().any(|n| n == "pcb-L2.gbr"),
        "the layer-name copy is filed under the inner role"
    );
    Ok(())
}
