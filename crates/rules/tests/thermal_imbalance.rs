//! Thermal imbalance on small two-pad parts with unequal joined copper.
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
use pcbcraft_rules::{Finding, drc, thermal_imbalance_bench};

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

fn r1206_def() -> FootprintDefinition {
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

fn place_chip(
    p: &mut Project,
    def: &FootprintDefinition,
    reference: &str,
    at: Point,
    component_id: u64,
    footprint_id: u64,
) -> Result<(), String> {
    let mut p_single = chip_board(def.clone(), reference, at)?;
    let component = p_single
        .components
        .pop()
        .ok_or("component missing from chip board")?;
    let mut footprint = p_single
        .board
        .footprints
        .pop()
        .ok_or("footprint missing from chip board")?;
    let mut component = component;
    component.id = component_id;
    footprint.id = footprint_id;
    footprint.component = component_id;
    p.components.push(component);
    p.board.footprints.push(footprint);
    Ok(())
}

fn large_poured_board(chip_count: usize, zone_count: u64) -> Result<Project, String> {
    let def = r1206_def();
    let mut p = Project::default();
    p.board.width = 200.0;
    p.board.height = 200.0;
    for (id, name) in [(1, "GND"), (2, "SIG")] {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
    }
    let strip = p.board.height / zone_count as f64;
    for z in 0..zone_count {
        let y0 = z as f64 * strip;
        let y1 = y0 + strip - 1.0;
        p.board.zones.push(CopperZone {
            id: 50 + z,
            net: 1,
            layer: Layer::Front,
            outline: square(5.0, y0, 195.0, y1),
            cutouts: vec![],
            filled: true,
            kind: None,
            pour: Some(ZonePour {
                pad_connect: ZoneConnect::Solid,
                ..ZonePour::default()
            }),
            preserved: Default::default(),
        });
    }
    let cols = 8usize;
    for i in 0..chip_count {
        let row = i / cols;
        let col = i % cols;
        let at = Point::new(12.0 + col as f64 * 10.0, 12.0 + row as f64 * 8.0);
        let comp_id = 100 + i as u64;
        let fp_id = 200 + i as u64;
        place_chip(&mut p, &def, &format!("R{}", i + 1), at, comp_id, fp_id)?;
        let pad2 = Point::new(at.x + 0.75, at.y);
        p.board.tracks.push(thin_track(
            3000 + i as u64,
            2,
            pad2,
            Point::new(pad2.x + 4.0, pad2.y),
        ));
    }
    for t in 0..600 {
        let x = (t % 30) as f64 * 6.0;
        let y = (t / 30) as f64 * 6.0;
        p.board.tracks.push(thin_track(
            4000 + t as u64,
            if t % 2 == 0 { 1 } else { 2 },
            Point::new(x, y),
            Point::new(x + 3.0, y),
        ));
    }
    p.validate().map_err(|e| e.to_string())?;
    Ok(p)
}

#[test]
fn each_zone_filled_at_most_once_per_thermal_imbalance_run() -> Result<(), String> {
    const ZONES: u64 = 4;
    let project = large_poured_board(24, ZONES)?;
    let bench = thermal_imbalance_bench(&project)?;
    assert_eq!(
        bench.zone_fill_computes, ZONES as usize,
        "every zone is poured once per pass, not once per pad"
    );
    Ok(())
}

#[test]
fn track_copper_lookup_avoids_full_scan_per_track() -> Result<(), String> {
    let project = large_poured_board(32, 3)?;
    let bench = thermal_imbalance_bench(&project)?;
    assert!(
        bench.copper_item_count > 100,
        "the bench board should carry a large copper list"
    );
    assert!(
        bench.track_copper_lookups <= bench.matching_track_checks,
        "each candidate track costs one index lookup"
    );
    let linear_cost = bench
        .matching_track_checks
        .saturating_mul(bench.copper_item_count);
    assert!(
        bench.track_copper_lookups * 20 < linear_cost,
        "indexed lookups should stay far below scanning all copper per track"
    );
    Ok(())
}

#[test]
fn large_board_with_pours_thermal_imbalance_timing_is_measured() -> Result<(), String> {
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(30);
    let project = large_poured_board(48, 5)?;
    assert!(project.board.zones.len() >= 5 && project.board.footprints.len() >= 40);
    #[expect(
        clippy::disallowed_methods,
        reason = "host-only timing guard for issue 3742"
    )]
    let started = std::time::Instant::now();
    let bench = thermal_imbalance_bench(&project)?;
    pcbcraft_clock::time_limit(
        "thermal imbalance on a large poured board",
        started.elapsed(),
        LIMIT,
    );
    assert!(
        bench.zone_fill_computes <= project.board.zones.len(),
        "zone fills stay bounded by zone count"
    );
    Ok(())
}

#[test]
fn existing_thermal_imbalance_tests_still_pass() -> Result<(), String> {
    a_newcomer_is_warned_when_one_pad_sits_in_a_solid_pour()?;
    a_newcomer_gets_no_warning_for_two_equal_tracks()?;
    a_newcomer_gets_no_warning_on_a_large_part()?;
    a_newcomer_can_silence_the_imbalance_warning()?;
    Ok(())
}
