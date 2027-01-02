//! Thermal imbalance on small two-pad parts with unequal joined copper.
//!
//! Covers solid pours, thermal relief pours, and tracks through `drc`.
//!
//! # Dependencies
//! - crates/rules/src/thermal_imbalance.rs (via `drc`)
//!
//! # Do not
//! - Assert without naming the code and the footprint id.

use pcbcraft_doc::{
    CopperZone, Footprint, Layer, LibraryFootprint, Net, Pad, Project, Track, ZoneConnect,
    ZonePour, component_template,
};
use pcbcraft_geom::Point;
use pcbcraft_library::{FootprintDefinition, FootprintPad};
use pcbcraft_rules::{Finding, drc};

const CODE: &str = "thermal_imbalance";
const FP: u64 = 10;
const THIN: f64 = 0.2;
/// Wide enough to imbalance against [`THIN`] when counted once, not per chord.
const MODERATE: f64 = 0.25;
/// Wide enough to imbalance against [`THIN`] when an arc counts once for the pad.
const HEAVY: f64 = 1.0;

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

fn relief_pour(spokes: u8, spoke_width: f64) -> ZonePour {
    ZonePour {
        pad_connect: ZoneConnect::Relief,
        spokes,
        spoke_width,
        ..ZonePour::default()
    }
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

fn arc_track(id: u64, net: u64, start: Point, mid: Point, end: Point, width: f64) -> Track {
    Track {
        id,
        net,
        start,
        end,
        width,
        layer: Layer::Front,
        arc: Some(mid),
        preserved: pcbcraft_doc::PreservedSource::default(),
    }
}

fn r1206_chip(_at: Point) -> FootprintDefinition {
    FootprintDefinition {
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
    }
}

fn pads_at(at: Point) -> (Point, Point) {
    (Point::new(at.x - 0.75, at.y), Point::new(at.x + 0.75, at.y))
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

#[test]
fn a_newcomer_is_warned_when_one_pad_joins_a_ground_pour_through_thermal_relief()
-> Result<(), String> {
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
        pour: Some(relief_pour(4, 0.3)),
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
        "four 0.3 mm spokes on pad 1 outweigh a 0.2 mm signal track: {hits:?}"
    );
    assert_eq!(hits[0].objects, vec![FP]);
    Ok(())
}

#[test]
fn a_newcomer_is_warned_when_relief_spoke_credit_crosses_the_warning_ratio() -> Result<(), String> {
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
        pour: Some(relief_pour(4, 0.3)),
        preserved: Default::default(),
    });
    let pad2 = Point::new(at.x + 0.75, at.y);
    let w = 0.21;
    p.board.tracks.push(Track {
        width: w,
        ..thin_track(30, 2, pad2, Point::new(pad2.x + 5.0, pad2.y))
    });
    p.validate().map_err(|e| e.to_string())?;
    let findings = drc(&p);
    let hits = imbalance_hits(&findings);
    assert_eq!(
        hits.len(),
        1,
        "1.2 mm spoke credit on pad 1 over a 0.21 mm track should warn: {hits:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_gets_no_warning_when_relief_spoke_credit_stays_below_the_ratio() -> Result<(), String>
{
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
        pour: Some(relief_pour(2, 0.3)),
        preserved: Default::default(),
    });
    let pad2 = Point::new(at.x + 0.75, at.y);
    p.board
        .tracks
        .push(thin_track(30, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "two 0.3 mm spokes (0.6 mm credit) beside a 0.2 mm track stay under the 5:1 ratio"
    );
    Ok(())
}

#[test]
fn arc_that_starts_on_a_pad_is_counted_for_thermal_imbalance() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let (pad1, pad2) = pads_at(at);
    let mut p = chip_board(r1206_chip(at), "R1", at)?;
    let far = Point::new(pad1.x - 8.0, pad1.y);
    let mid = Point::new(pad1.x - 4.0, pad1.y + 2.5);
    p.board.tracks.push(arc_track(40, 1, pad1, mid, far, HEAVY));
    p.board
        .tracks
        .push(thin_track(41, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    let findings = drc(&p);
    let hits = imbalance_hits(&findings);
    assert_eq!(
        hits.len(),
        1,
        "arc leaving pad 1 should count like a straight track: {hits:?}"
    );
    assert_eq!(hits[0].objects, vec![FP]);
    Ok(())
}

#[test]
fn arc_that_ends_on_a_pad_is_counted_for_thermal_imbalance() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let (pad1, pad2) = pads_at(at);
    let mut p = chip_board(r1206_chip(at), "R1", at)?;
    let far = Point::new(pad1.x - 8.0, pad1.y);
    let mid = Point::new(pad1.x - 4.0, pad1.y + 2.5);
    p.board.tracks.push(arc_track(40, 1, far, mid, pad1, HEAVY));
    p.board
        .tracks
        .push(thin_track(41, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    let findings = drc(&p);
    let hits = imbalance_hits(&findings);
    assert_eq!(
        hits.len(),
        1,
        "arc landing on pad 1 must use chords beyond the first sample: {hits:?}"
    );
    assert_eq!(hits[0].objects, vec![FP]);
    Ok(())
}

#[test]
fn all_chords_of_an_arc_are_tested_for_contact_with_the_pad() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let (pad1, pad2) = pads_at(at);
    let mut p = chip_board(r1206_chip(at), "R1", at)?;
    let far = Point::new(pad1.x - 8.0, pad1.y);
    let mid = Point::new(pad1.x - 4.0, pad1.y + 2.5);
    p.board.tracks.push(arc_track(40, 1, far, mid, pad1, HEAVY));
    p.board
        .tracks
        .push(thin_track(41, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        !imbalance_hits(&drc(&p)).is_empty(),
        "only the last arc chords touch pad 1; every chord sample must be tried"
    );
    Ok(())
}

#[test]
fn an_arc_counts_at_most_once_per_pad() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let (pad1, pad2) = pads_at(at);
    let left = Point::new(pad1.x - 1.5, pad1.y);
    let mid = Point::new(pad1.x - 0.75, pad1.y + 0.35);
    let mut moderate = chip_board(r1206_chip(at), "R1", at)?;
    moderate
        .board
        .tracks
        .push(arc_track(40, 1, pad1, mid, left, MODERATE));
    moderate
        .board
        .tracks
        .push(thin_track(41, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    moderate.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&moderate)).is_empty(),
        "several arc chords touch pad 1 but 0.25 mm counted once stays below the ratio against 0.2 mm on pad 2"
    );
    let mut heavy = chip_board(r1206_chip(at), "R1", at)?;
    heavy
        .board
        .tracks
        .push(arc_track(40, 1, pad1, mid, left, HEAVY));
    heavy
        .board
        .tracks
        .push(thin_track(41, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    heavy.validate().map_err(|e| e.to_string())?;
    assert_eq!(
        imbalance_hits(&drc(&heavy)).len(),
        1,
        "same arc at heavy width must join pad 1 and imbalance against the thin pad 2 track"
    );
    Ok(())
}
