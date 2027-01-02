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

fn r1206_board() -> FootprintDefinition {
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

#[test]
fn segments_wholly_inside_pad_do_not_add_extra_width() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(r1206_board(), "R1", at)?;
    let pad1 = Point::new(at.x - 0.75, at.y);
    let pad2 = Point::new(at.x + 0.75, at.y);
    p.board
        .tracks
        .push(thin_track(31, 1, pad1, Point::new(pad1.x - 5.0, pad1.y)));
    p.board
        .tracks
        .push(thin_track(32, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    for (id, x0, x1) in [
        (40, 25.55, 25.62),
        (41, 25.62, 25.69),
        (42, 25.69, 25.76),
        (43, 25.76, 25.83),
        (44, 25.83, 25.90),
    ] {
        p.board.tracks.push(thin_track(
            id,
            2,
            Point::new(x0, at.y),
            Point::new(x1, at.y),
        ));
    }
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "stubs wholly inside pad 2 must not inflate its joined copper width; summing every touching segment would warn here"
    );
    Ok(())
}

#[test]
fn count_reflects_copper_that_leaves_the_pad() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(r1206_board(), "R1", at)?;
    let pad1 = Point::new(at.x - 0.75, at.y);
    let pad2 = Point::new(at.x + 0.75, at.y);
    let thin = 0.1;
    let heavy = 0.25;
    p.board.tracks.push(Track {
        width: thin,
        ..thin_track(31, 1, pad1, Point::new(pad1.x - 5.0, pad1.y))
    });
    p.board.tracks.push(Track {
        width: heavy,
        ..thin_track(32, 2, pad2, Point::new(pad2.x + 5.0, pad2.y))
    });
    for (id, x0, x1) in [(40, 25.55, 25.62), (41, 25.62, 25.69), (42, 25.69, 25.76)] {
        p.board.tracks.push(Track {
            width: heavy,
            ..thin_track(id, 2, Point::new(x0, at.y), Point::new(x1, at.y))
        });
    }
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "only the exit track width should count toward pad 2, not inside stubs"
    );
    Ok(())
}

#[test]
fn short_segments_inside_pad_matches_single_segment() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let mut single = chip_board(r1206_board(), "R1", at)?;
    let pad1 = Point::new(at.x - 0.75, at.y);
    let pad2 = Point::new(at.x + 0.75, at.y);
    single
        .board
        .tracks
        .push(thin_track(31, 1, pad1, Point::new(pad1.x - 5.0, pad1.y)));
    single
        .board
        .tracks
        .push(thin_track(32, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));

    let mut split = chip_board(r1206_board(), "R1", at)?;
    split
        .board
        .tracks
        .push(thin_track(31, 1, pad1, Point::new(pad1.x - 5.0, pad1.y)));
    let inside_chain = [
        (pad2, Point::new(25.90, at.y)),
        (Point::new(25.90, at.y), Point::new(25.97, at.y)),
        (Point::new(25.97, at.y), Point::new(26.04, at.y)),
        (Point::new(26.04, at.y), Point::new(26.11, at.y)),
        (Point::new(26.11, at.y), Point::new(26.18, at.y)),
    ];
    for (id, (a, b)) in inside_chain.iter().enumerate() {
        split
            .board
            .tracks
            .push(thin_track(50 + id as u64, 2, *a, *b));
    }
    split.board.tracks.push(thin_track(
        56,
        2,
        Point::new(26.18, at.y),
        Point::new(pad2.x + 5.0, pad2.y),
    ));
    single.validate().map_err(|e| e.to_string())?;
    split.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&single)).is_empty(),
        "one exit track on each pad should stay quiet"
    );
    assert!(
        imbalance_hits(&drc(&split)).is_empty(),
        "many short segments wholly inside pad 2 should match one exit; summing every touching segment would warn here"
    );
    Ok(())
}

#[test]
fn track_passing_through_pad_has_expected_count() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(r1206_board(), "R1", at)?;
    let pad1 = Point::new(at.x - 0.75, at.y);
    let through_w = 0.25;
    let light = 0.1;
    p.board.tracks.push(Track {
        width: light,
        ..thin_track(30, 1, pad1, Point::new(pad1.x - 5.0, pad1.y))
    });
    let pad2 = Point::new(at.x + 0.75, at.y);
    p.board.tracks.push(Track {
        width: through_w,
        ..thin_track(31, 2, Point::new(22.0, at.y), pad2)
    });
    p.board.tracks.push(Track {
        width: through_w,
        ..thin_track(32, 2, pad2, Point::new(29.0, at.y))
    });
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "a through path split in two should count once at {through_w} mm, not {through_w} mm twice"
    );
    Ok(())
}

#[test]
fn fan_out_exits_from_pad_center_each_count_toward_width() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(r1206_board(), "R1", at)?;
    let pad1 = Point::new(at.x - 0.75, at.y);
    let pad2 = Point::new(at.x + 0.75, at.y);
    let thin = 0.1;
    p.board.tracks.push(Track {
        width: thin,
        ..thin_track(30, 1, pad1, Point::new(pad1.x - 5.0, pad1.y))
    });
    let w = THIN;
    let centre = pad2;
    let len = 5.0;
    for (id, degrees) in [(31, 0.0_f64), (32, 120.0_f64), (33, 240.0_f64)] {
        let rad = degrees.to_radians();
        let end = Point::new(centre.x + len * rad.cos(), centre.y + len * rad.sin());
        p.board.tracks.push(Track {
            width: w,
            ..thin_track(id, 2, centre, end)
        });
    }
    p.validate().map_err(|e| e.to_string())?;
    assert_eq!(
        imbalance_hits(&drc(&p)).len(),
        1,
        "three equal exits from pad 2 should sum to 0.6 mm against 0.1 mm; pairing obtuse fans would silence the warning"
    );
    Ok(())
}

#[test]
fn single_segment_through_pad_counts_toward_width() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(r1206_board(), "R1", at)?;
    p.board.zones.push(solid_ground(vec![]));
    // Starts in the gap between the pads, so it does not short ground pad 1.
    p.board.tracks.push(thin_track(
        30,
        2,
        Point::new(25.0, at.y),
        Point::new(29.0, at.y),
    ));
    p.validate().map_err(|e| e.to_string())?;
    assert_eq!(
        imbalance_hits(&drc(&p)).len(),
        1,
        "one track through pad 2 with endpoints outside should count its width against the ground pour on pad 1"
    );
    Ok(())
}

fn solid_ground(cutouts: Vec<Vec<Point>>) -> CopperZone {
    CopperZone {
        id: 20,
        net: 1,
        layer: Layer::Front,
        outline: square(5.0, 5.0, 45.0, 45.0),
        cutouts,
        filled: true,
        kind: None,
        pour: Some(ZonePour {
            pad_connect: ZoneConnect::Solid,
            ..ZonePour::default()
        }),
        preserved: Default::default(),
    }
}

#[test]
fn pad_inside_a_zone_cutout_gets_no_pour_width() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let mut p = chip_board(r1206_board(), "R1", at)?;
    p.board
        .zones
        .push(solid_ground(vec![square(23.0, 23.0, 27.0, 27.0)]));
    let pad1 = Point::new(at.x - 0.75, at.y);
    let pad2 = Point::new(at.x + 0.75, at.y);
    p.board
        .tracks
        .push(thin_track(30, 1, pad1, Point::new(pad1.x - 5.0, pad1.y)));
    p.board
        .tracks
        .push(thin_track(31, 2, pad2, Point::new(pad2.x + 5.0, pad2.y)));
    p.validate().map_err(|e| e.to_string())?;
    assert!(
        imbalance_hits(&drc(&p)).is_empty(),
        "the ground pour is cut away around pad 1, so both pads only have one equal track"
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
fn track_reaching_the_pad_only_by_its_width_counts() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    // Pad 2 spans x 25.3 to 26.2 and y 24.5 to 25.5; each track is 0.2 mm wide
    // and starts less than 0.1 mm outside that outline.
    for (start, end) in [
        (Point::new(26.25, 25.0), Point::new(30.0, 25.0)),
        (Point::new(25.75, 25.58), Point::new(25.75, 30.0)),
    ] {
        let mut p = chip_board(r1206_board(), "R1", at)?;
        p.board.zones.push(solid_ground(vec![]));
        p.board.tracks.push(thin_track(30, 2, start, end));
        p.validate().map_err(|e| e.to_string())?;
        assert_eq!(
            imbalance_hits(&drc(&p)).len(),
            1,
            "a track from {start:?} overlaps pad 2 by its width and should count against the pour on pad 1"
        );
    }
    Ok(())
}

#[test]
fn track_split_just_outside_the_pad_counts_once() -> Result<(), String> {
    let at = Point::new(25.0, 25.0);
    let pad1 = Point::new(at.x - 0.75, at.y);
    // The first track starts at the centre of pad 2, then just outside its edge.
    // The joint is outside too, but close enough for both tracks to overlap the pad.
    for (start_x, joint_x) in [(25.75, 26.22), (26.25, 26.28)] {
        let mut p = chip_board(r1206_board(), "R1", at)?;
        p.board.tracks.push(Track {
            width: 0.1,
            ..thin_track(30, 1, pad1, Point::new(pad1.x - 5.0, pad1.y))
        });
        let joint = Point::new(joint_x, at.y);
        for (id, a, b) in [
            (31, Point::new(start_x, at.y), joint),
            (32, joint, Point::new(30.0, at.y)),
        ] {
            p.board.tracks.push(Track {
                width: 0.3,
                ..thin_track(id, 2, a, b)
            });
        }
        p.validate().map_err(|e| e.to_string())?;
        assert!(
            imbalance_hits(&drc(&p)).is_empty(),
            "a 0.3 mm track split at x {joint_x} is one contact, not 0.6 mm against 0.1 mm"
        );
    }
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
