//! Footprint keepout areas that forbid other parts: body overlap, not only pads.
//!
//! # Dependencies
//! - crates/library/tests/fixtures/footprint_keepout/Antenna_Module.kicad_mod
//! - crates/rules/src/lib.rs (`drc`)
//!
//! # Do not
//! - Assert a keepout hit without naming the violator reference and the module.

use std::collections::BTreeSet;

use pcbcraft_doc::{
    Footprint, Layer, LibraryFootprint, Net, Pad, Pin, Project, component_template,
};
use pcbcraft_geom::Point;
use pcbcraft_library::{FootprintBoxBody, FootprintDefinition, FootprintPad, read_footprint};
use pcbcraft_rules::drc;

const MODULE: &str =
    include_str!("../../library/tests/fixtures/footprint_keepout/Antenna_Module.kicad_mod");

fn module_project() -> Result<Project, String> {
    let definition = read_footprint(MODULE).map_err(|e| e.to_string())?;
    let mut p = Project::default();
    p.board.width = 100.0;
    p.board.height = 100.0;
    let mut component = component_template("ic", 1, "U1".into(), Point::new(50.0, 50.0))
        .ok_or("component template")?;
    let pin_numbers: BTreeSet<String> = definition
        .pads
        .iter()
        .filter(|pad| !pad.number.is_empty())
        .map(|pad| pad.number.clone())
        .collect();
    component.pins = pin_numbers
        .iter()
        .map(|number| Pin {
            number: number.clone(),
            name: number.clone(),
            offset: Point::default(),
            net: None,
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: vec![],
        })
        .collect();
    component.value = definition.name.clone();
    component.library_footprint = Some(LibraryFootprint {
        library: "test".into(),
        definition: definition.clone(),
    });
    p.components.push(component);
    let pads: Vec<Pad> = definition
        .pads
        .iter()
        .map(|pad| Pad {
            number: pad.number.clone(),
            offset: pad.position,
            diameter: pad.size.x.min(pad.size.y),
            net: None,
            castellated: None,
            geometry: Some(pad.clone()),
        })
        .collect();
    p.board.footprints.push(Footprint {
        id: 10,
        component: 1,
        position: Point::new(50.0, 50.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads,
        preserved: Default::default(),
    });
    p.validate()?;
    Ok(p)
}

fn violator_project(at: Point, body: FootprintBoxBody, pad_x: f64) -> Result<Project, String> {
    let mut p = module_project()?;
    const NET: u64 = 100;
    p.nets.push(Net {
        id: NET,
        name: "SIG".into(),
        ..Default::default()
    });
    let def = FootprintDefinition {
        name: "R_BIG".into(),
        pads: vec![
            FootprintPad {
                number: "1".into(),
                position: Point::new(-pad_x, 0.0),
                size: Point::new(0.6, 0.6),
                ..smd_pad_fields()
            },
            FootprintPad {
                number: "2".into(),
                position: Point::new(pad_x, 0.0),
                size: Point::new(0.6, 0.6),
                ..smd_pad_fields()
            },
        ],
        box_body: Some(body),
        ..FootprintDefinition::default()
    };
    let mut component =
        component_template("resistor", 2, "R1".into(), at).ok_or("component template")?;
    component.pins[0].net = Some(NET);
    component.pins[1].net = Some(NET);
    component.library_footprint = Some(LibraryFootprint {
        library: "test".into(),
        definition: def.clone(),
    });
    p.components.push(component);
    let pads: Vec<Pad> = def
        .pads
        .iter()
        .map(|pad| Pad {
            number: pad.number.clone(),
            offset: pad.position,
            diameter: 0.6,
            net: Some(NET),
            castellated: None,
            geometry: Some(pad.clone()),
        })
        .collect();
    p.board.footprints.push(Footprint {
        id: 20,
        component: 2,
        position: at,
        rotation: 0.0,
        locked: None,
        side: None,
        pads,
        preserved: Default::default(),
    });
    p.validate()?;
    Ok(p)
}

fn smd_pad_fields() -> FootprintPad {
    FootprintPad {
        shape: "rect".into(),
        pad_type: "smd".into(),
        rotation: 0.0,
        layers: vec!["F.Cu".into(), "F.Mask".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
        number: String::new(),
        position: Point::new(0.0, 0.0),
        size: Point::new(0.6, 0.6),
    }
}

fn keepout_on_reference(p: &Project, reference: &str) -> bool {
    drc(p).into_iter().any(|f| {
        f.code == "keepout"
            && f.message.contains(reference)
            && f.message.contains("keepout area of U1")
    })
}

#[test]
fn reports_part_body_in_no_other_parts_keepout_when_pads_stay_outside() -> Result<(), String> {
    let body = FootprintBoxBody {
        width: 8.0,
        depth: 8.0,
        height: 1.0,
    };
    // Antenna keepout spans about x 36..60 and y 57..65. The body overlaps that box;
    // pads sit above it at y = 66 so their copper stays outside.
    let p = violator_project(Point::new(52.0, 66.0), body, 4.0)?;
    assert!(
        keepout_on_reference(&p, "R1"),
        "{:?}",
        drc(&p)
            .into_iter()
            .filter(|f| f.code == "keepout")
            .map(|f| f.message.clone())
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn a_pad_in_the_same_area_is_still_reported_when_only_the_pad_intrudes() -> Result<(), String> {
    let body = FootprintBoxBody {
        width: 2.0,
        depth: 2.0,
        height: 1.0,
    };
    // Body clear of the keepout on the right; one pad lands inside at x = 59.
    let p = violator_project(Point::new(68.0, 61.0), body, 9.0)?;
    assert!(
        keepout_on_reference(&p, "R1"),
        "pad-only intrusion {:?}",
        drc(&p)
            .into_iter()
            .filter(|f| f.code == "keepout")
            .map(|f| f.message.clone())
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn a_part_on_the_opposite_side_is_quiet_for_a_one_sided_footprint_keepout() -> Result<(), String> {
    let body = FootprintBoxBody {
        width: 8.0,
        depth: 8.0,
        height: 1.0,
    };
    let mut p = violator_project(Point::new(52.0, 66.0), body, 4.0)?;
    let keepouts = p.components[0]
        .library_footprint
        .as_mut()
        .ok_or("module footprint")?
        .definition
        .rules
        .get_or_insert_with(Default::default)
        .keepouts
        .iter_mut();
    for area in keepouts {
        area.layers = vec!["F.Cu".into()];
    }
    let bottom = p
        .board
        .footprints
        .iter_mut()
        .find(|f| f.component == 2)
        .ok_or("violator footprint")?;
    bottom.side = Some(Layer::Back);
    p.validate()?;
    assert!(
        !keepout_on_reference(&p, "R1"),
        "{:?}",
        drc(&p)
            .into_iter()
            .filter(|f| f.code == "keepout")
            .map(|f| f.message.clone())
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn a_part_whose_body_and_pads_stay_outside_is_quiet() -> Result<(), String> {
    let body = FootprintBoxBody {
        width: 4.0,
        depth: 4.0,
        height: 1.0,
    };
    let p = violator_project(Point::new(75.0, 61.0), body, 3.0)?;
    assert!(
        !drc(&p).into_iter().any(|f| f.code == "keepout"),
        "{:?}",
        drc(&p)
    );
    Ok(())
}
