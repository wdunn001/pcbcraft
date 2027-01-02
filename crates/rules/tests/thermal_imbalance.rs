//! Thermal imbalance on small two-pad parts with unequal joined copper.
//!
//! # Dependencies
//! - crates/rules/src/thermal_imbalance.rs (via `drc`)
//!
//! # Do not
//! - Assert without naming the code and the footprint id.

use pcbcraft_doc::{
    CopperZone, Footprint, Layer, LibraryFootprint, Net, Pad, Project, Track, ZoneConnect,
    ZonePour, component_template, zone_fill,
};
use pcbcraft_geom::Point;
use pcbcraft_library::{FootprintDefinition, FootprintPad};
use pcbcraft_rules::{Finding, drc};

const CODE: &str = "thermal_imbalance";
const FP: u64 = 10;
const THIN: f64 = 0.2;

fn smd_pad(number: &str, x: f64) -> FootprintPad {
    FootprintPad {
        number: number.into(),
        shape: "rect".into(),
        pad_type: "smd".into(),
        position: Point::new(x, 0.0),
        rotation: 0.0,
        size: Point::new(0.9, 1.0),
        layers: vec!["F.Cu".into(), "F.Mask".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn large_smd_pad(number: &str, x: f64) -> FootprintPad {
    FootprintPad {
        size: Point::new(2.0, 2.5),
        ..smd_pad(number, x)
    }
}

fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
        Point::new(x0, y0),
    ]
}

fn chip_board(def: FootprintDefinition, reference: &str, at: Point) -> Result<Project, String> {
    let mut p = Project::default();
    p.board.width = 50.0;
    p.board.height = 50.0;
    for (id, name) in [(1, "GND"), (2, "SIG")] {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
    }
    let mut component =
        component_template("resistor", 3, reference.into(), at).ok_or("component template")?;
    component.pins[0].net = Some(1);
    component.pins[1].net = Some(2);
    component.library_footprint = Some(LibraryFootprint {
        library: "test".into(),
        definition: def.clone(),
    });
    p.components.push(component);
    let pads: Vec<Pad> = ["1", "2"]
        .iter()
        .map(|n| {
            let g = def
                .pads
                .iter()
                .find(|p| p.number == *n)
                .ok_or("pad missing")?;
            let net = if *n == "1" { 1 } else { 2 };
            let diameter = g.size.x.min(g.size.y);
            Ok(Pad {
                number: (*n).into(),
                offset: g.position,
                diameter,
                net: Some(net),
                castellated: None,
                geometry: Some(g.clone()),
            })
        })
        .collect::<Result<_, String>>()?;
    p.board.footprints.push(Footprint {
        id: FP,
        component: 3,
        position: at,
        rotation: 0.0,
        locked: None,
        side: None,
        pads,
        preserved: Default::default(),
    });
    p.validate().map_err(|e| e.to_string())?;
    Ok(p)
}

fn thin_track(id: u64, net: u64, start: Point, end: Point) -> Track {
    Track {
        id,
        net,
        start,
        end,
        width: THIN,
        layer: Layer::Front,
        arc: None,
        preserved: pcbcraft_doc::PreservedSource::default(),
    }
}

fn imbalance_hits(findings: &[Finding]) -> Vec<&Finding> {
    findings.iter().filter(|f| f.code == CODE).collect()
}

#[test]
fn a_newcomer_is_warned_when_one_pad_sits_in_a_solid_pour() -> Result<(), String> {
    let def = FootprintDefinition {
        name: "R_1206".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![smd_pad("1", -0.75), smd_pad("2", 0.75)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(def, "R1", at)?;
    p.board.zones.push(CopperZone {
        id: 20,
        net: 1,
        layer: Layer::Front,
        outline: square(5.0, 5.0, 45.0, 45.0),
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: Some(ZonePour {
            pad_connect: ZoneConnect::Solid,
            ..ZonePour::default()
        }),
        preserved: Default::default(),
    });
    let pad2 = Point::new(at.x + 0.75, at.y);
    p.board
        .tracks
        .push(thin_track(30, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    let findings = drc(&p);
    let hits = imbalance_hits(&findings);
    assert_eq!(
        hits.len(),
        1,
        "solid ground pour beside a thin signal track should warn: {hits:?}"
    );
    assert_eq!(hits[0].objects, vec![FP]);
    assert!(
        hits[0].message.contains("R1"),
        "message names the part: {}",
        hits[0].message
    );
    Ok(())
}

#[test]
fn a_newcomer_gets_no_warning_for_two_equal_tracks() -> Result<(), String> {
    let def = FootprintDefinition {
        name: "R_1206".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![smd_pad("1", -0.75), smd_pad("2", 0.75)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(def, "R1", at)?;
    let pad1 = Point::new(at.x - 0.75, at.y);
    let pad2 = Point::new(at.x + 0.75, at.y);
    let w = 0.25;
    p.board.tracks.push(Track {
        width: w,
        ..thin_track(31, 1, pad1, Point::new(pad1.x - 5.0, pad1.y))
    });
    p.board.tracks.push(Track {
        width: w,
        ..thin_track(32, 2, pad2, Point::new(pad2.x + 5.0, pad2.y))
    });
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "two matching thin tracks should stay quiet"
    );
    Ok(())
}

#[test]
fn a_newcomer_gets_no_warning_on_a_large_part() -> Result<(), String> {
    let def = FootprintDefinition {
        name: "R_2512".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![large_smd_pad("1", -3.0), large_smd_pad("2", 3.0)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(def, "R1", at)?;
    p.board.zones.push(CopperZone {
        id: 20,
        net: 1,
        layer: Layer::Front,
        outline: square(5.0, 5.0, 45.0, 45.0),
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: Some(ZonePour {
            pad_connect: ZoneConnect::Solid,
            ..ZonePour::default()
        }),
        preserved: Default::default(),
    });
    let pad2 = Point::new(at.x + 3.0, at.y);
    p.board
        .tracks
        .push(thin_track(30, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "large two-pad parts are outside the small-chip envelope"
    );
    Ok(())
}

fn relief_zone(mut project: Project) -> Result<Project, String> {
    project.board.zones.push(CopperZone {
        id: 20,
        net: 1,
        layer: Layer::Front,
        outline: square(5.0, 5.0, 45.0, 45.0),
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: Some(ZonePour::default()),
        preserved: Default::default(),
    });
    project.validate().map_err(|e| e.to_string())?;
    Ok(project)
}

fn pad1_centre(at: Point) -> Point {
    Point::new(at.x - 0.75, at.y)
}

#[test]
fn relief_credit_counts_only_spokes_that_reach_the_pour() -> Result<(), String> {
    let def = FootprintDefinition {
        name: "R_1206".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![smd_pad("1", -0.75), smd_pad("2", 0.75)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let at = Point::new(25.0, 25.0);
    let p = relief_zone(chip_board(def, "R1", at)?)?;
    let zone = p.board.zones.first().ok_or("no zone")?;
    let fill = zone_fill(&p, zone)?;
    assert_eq!(
        fill.relief_spokes_at(pad1_centre(at)),
        4,
        "default relief in open pour keeps four spokes"
    );
    Ok(())
}

#[test]
fn a_pad_with_blocked_spokes_gets_less_credit() -> Result<(), String> {
    let def = FootprintDefinition {
        name: "R_1206".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![smd_pad("1", -0.75), smd_pad("2", 0.75)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let at = Point::new(20.0, 20.0);
    let mut p = relief_zone(chip_board(def, "R1", at)?)?;
    let pad1 = pad1_centre(at);
    let full = {
        let zone = p.board.zones.first().ok_or("no zone")?;
        zone_fill(&p, zone)?.relief_spokes_at(pad1)
    };
    {
        let zone = p.board.zones.first_mut().ok_or("no zone")?;
        zone.cutouts.push(square(pad1.x + 0.3, 5.0, 35.0, 35.0));
        zone.cutouts
            .push(square(5.0, pad1.y + 0.3, pad1.x + 0.3, 35.0));
    }
    p.validate().map_err(|e| e.to_string())?;
    let blocked = {
        let zone = p.board.zones.first().ok_or("no zone")?;
        zone_fill(&p, zone)?.relief_spokes_at(pad1)
    };
    assert_eq!(full, 4, "open pour should keep four spokes before cutouts");
    assert!(
        blocked < full,
        "cutouts beside pad1 should drop spoke credit ({blocked} vs {full})"
    );
    Ok(())
}

#[test]
fn blocked_relief_credit_at_drc_uses_reachable_spokes_not_configured_count() -> Result<(), String> {
    let def = FootprintDefinition {
        name: "R_1206".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![smd_pad("1", -0.75), smd_pad("2", 0.75)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let at = Point::new(20.0, 20.0);
    let mut p = relief_zone(chip_board(def, "R1", at)?)?;
    let pad1 = pad1_centre(at);
    {
        let zone = p.board.zones.first_mut().ok_or("no zone")?;
        zone.cutouts.push(square(pad1.x + 0.3, 5.0, 35.0, 35.0));
        zone.cutouts
            .push(square(5.0, pad1.y + 0.3, pad1.x + 0.3, 35.0));
    }
    p.validate().map_err(|e| e.to_string())?;
    let reachable = {
        let zone = p.board.zones.first().ok_or("no zone")?;
        zone_fill(&p, zone)?.relief_spokes_at(pad1)
    };
    assert!(
        reachable >= 1,
        "pad1 should still have at least one spoke into the pour ({reachable})"
    );
    assert!(
        reachable <= 2,
        "cutouts should leave at most two spokes for this scenario ({reachable})"
    );
    let pad2 = Point::new(at.x + 0.75, at.y);
    p.board.tracks.push(Track {
        width: 0.15,
        ..thin_track(30, 2, pad2, Point::new(pad2.x + 5.0, pad2.y))
    });
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "reachable spoke credit keeps imbalance quiet opposite a 0.15 mm track"
    );
    Ok(())
}

#[test]
fn default_relief_opposite_0_2_mm_track_warning_matches_expectation() -> Result<(), String> {
    let def = FootprintDefinition {
        name: "R_1206".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![smd_pad("1", -0.75), smd_pad("2", 0.75)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let at = Point::new(25.0, 25.0);
    let mut p = relief_zone(chip_board(def, "R1", at)?)?;
    let pad2 = Point::new(at.x + 0.75, at.y);
    p.board
        .tracks
        .push(thin_track(30, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "default relief opposite a 0.2 mm track should stay quiet"
    );
    Ok(())
}

#[test]
fn a_newcomer_can_silence_the_imbalance_warning() -> Result<(), String> {
    let def = FootprintDefinition {
        name: "R_1206".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![smd_pad("1", -0.75), smd_pad("2", 0.75)],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(def, "R1", at)?;
    p.board.zones.push(CopperZone {
        id: 20,
        net: 1,
        layer: Layer::Front,
        outline: square(5.0, 5.0, 45.0, 45.0),
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: Some(ZonePour {
            pad_connect: ZoneConnect::Solid,
            ..ZonePour::default()
        }),
        preserved: Default::default(),
    });
    let pad2 = Point::new(at.x + 0.75, at.y);
    p.board
        .tracks
        .push(thin_track(30, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    assert_eq!(imbalance_hits(&drc(&p)).len(), 1);
    p.rule_severity.insert(CODE.into(), "off".into());
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "severity off silences the check like other rules"
    );
    Ok(())
}
