//! A footprint that repeats a pad number, as a module with a split ground pad
//! does: placed, netted, routed, checked, exported, saved and imported.
//!
//! # Dependencies
//! - crates/library/tests/fixtures/multi_pad/WROOM-like_Module.kicad_mod
use super::*;
use pcbcraft_library::online_import::generic_symbol_for;

const MODULE: &str =
    include_str!("../../library/tests/fixtures/multi_pad/WROOM-like_Module.kicad_mod");
const GROUND: &str = "39";

fn gone() -> Error {
    Error::Invalid("expected object is missing".into())
}

/// The module on the board at (30, 30), its ground pin on a net.
fn placed() -> Result<(Session, Id, Id), Error> {
    let definition = pcbcraft_library::read_footprint(MODULE).map_err(|e| gone_with(&e))?;
    let symbol = generic_symbol_for(&definition).map_err(|e| gone_with(&e))?;
    let mut s = Session::default();
    s.execute(
        "library.place_online",
        json!({"symbol":symbol,"footprint":definition,"target":"layout","position":{"x":30,"y":30}}),
        None,
    )?;
    let footprint = s.project.board.footprints.first().ok_or_else(gone)?;
    let (footprint, component) = (footprint.id, footprint.component);
    let net = s.execute("net.create", json!({"name":"GND"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(gone)?;
    s.execute(
        "net.connect",
        json!({"net":net,"pins":[{"component":component,"pin":GROUND}]}),
        None,
    )?;
    Ok((s, footprint, net))
}

fn gone_with(e: &dyn std::fmt::Display) -> Error {
    Error::Invalid(e.to_string())
}

fn ground_points(s: &Session, footprint: Id) -> Result<Vec<Point>, Error> {
    let f = s.project.footprint(footprint).ok_or_else(gone)?;
    Ok(f.pads_numbered(GROUND)
        .map(|pad| f.pad_world_position(pad))
        .collect())
}

fn unrouted(s: &Session) -> usize {
    pcbcraft_rules::drc(&s.project)
        .iter()
        .filter(|f| f.code == "unrouted")
        .count()
}

/// Tracks joining the nine ground pads row by row and then down the middle.
fn join(s: &mut Session, net: Id, points: &[Point], pairs: &[(usize, usize)]) -> Result<(), Error> {
    for &(a, b) in pairs {
        let (start, end) = (
            points.get(a).ok_or_else(gone)?,
            points.get(b).ok_or_else(gone)?,
        );
        s.execute(
            "track.add",
            json!({"net":net,"start":start,"end":end,"width":0.3}),
            None,
        )?;
    }
    Ok(())
}

const ALL: [(usize, usize); 8] = [
    (0, 1),
    (1, 2),
    (3, 4),
    (4, 5),
    (6, 7),
    (7, 8),
    (1, 4),
    (4, 7),
];

#[test]
fn all_pads_of_one_number_take_the_net_of_the_pin() -> Result<(), Error> {
    let (s, footprint, net) = placed()?;
    let f = s.project.footprint(footprint).ok_or_else(gone)?;
    assert_eq!(f.pads.len(), 47);
    assert_eq!(f.pads_numbered(GROUND).count(), 9);
    assert!(f.pads_numbered(GROUND).all(|p| p.net == Some(net)));
    let component = s.project.component(f.component).ok_or_else(gone)?;
    assert_eq!(component.pins.len(), 39);
    s.project.validate().map_err(Error::Invalid)?;
    Ok(())
}

#[test]
fn a_pad_no_copper_reaches_is_not_connected() -> Result<(), Error> {
    let (mut s, footprint, net) = placed()?;
    let points = ground_points(&s, footprint)?;
    assert_eq!(unrouted(&s), 8, "nine islands need eight connections");
    join(&mut s, net, &points, &ALL[..7])?;
    assert_eq!(unrouted(&s), 1, "the pad left out still shows");
    join(&mut s, net, &points, &ALL[7..])?;
    assert_eq!(unrouted(&s), 0);
    Ok(())
}

#[test]
fn a_route_starts_on_the_pad_that_was_named() -> Result<(), Error> {
    let (mut s, footprint, _) = placed()?;
    let points = ground_points(&s, footprint)?;
    let (from, to) = (points[8], points[7]);
    s.execute(
        "track.route",
        json!({"from":{"footprint":footprint,"pad":GROUND,"near":from},
               "to":{"footprint":footprint,"pad":GROUND,"near":to}}),
        None,
    )?;
    let ends: Vec<Point> = s
        .project
        .board
        .tracks
        .iter()
        .flat_map(|t| [t.start, t.end])
        .collect();
    assert!(ends.iter().any(|p| p.distance(from) < 1e-6), "{ends:?}");
    assert!(ends.iter().any(|p| p.distance(to) < 1e-6), "{ends:?}");
    assert_eq!(unrouted(&s), 7);
    Ok(())
}

#[test]
fn every_pad_reaches_the_fabrication_files() -> Result<(), Error> {
    let (s, footprint, _) = placed()?;
    let points = ground_points(&s, footprint)?;
    let p = &s.project;
    for text in [
        pcbcraft_io::gerber_copper(p, Layer::Front),
        pcbcraft_io::gerber_mask(p, Layer::Front),
        pcbcraft_io::gerber_paste(p, Layer::Front),
    ] {
        let text = text.map_err(Error::Invalid)?;
        let flashes = text.lines().filter(|l| l.ends_with("D03*")).count();
        assert_eq!(flashes, 47, "one opening per pad");
        let distinct: std::collections::BTreeSet<&str> =
            text.lines().filter(|l| l.ends_with("D03*")).collect();
        assert_eq!(distinct.len(), 47, "no pad is drawn on another");
    }
    assert_eq!(points.len(), 9);
    let dsn = pcbcraft_io::specctra_dsn(p).map_err(Error::Invalid)?;
    assert!(dsn.contains("\"39@8\""), "each pad has its own pin name");
    Ok(())
}

#[test]
fn flipping_and_saving_keep_the_nine_places() -> Result<(), Error> {
    let (mut s, footprint, net) = placed()?;
    let before = s
        .project
        .footprint(footprint)
        .ok_or_else(gone)?
        .pads
        .clone();
    s.execute("footprint.flip", json!({"id":footprint}), None)?;
    let points = ground_points(&s, footprint)?;
    let distinct: std::collections::BTreeSet<String> =
        points.iter().map(|p| format!("{p:?}")).collect();
    assert_eq!(distinct.len(), 9, "flipped pads stay apart: {points:?}");
    s.execute("footprint.flip", json!({"id":footprint}), None)?;
    let after = &s.project.footprint(footprint).ok_or_else(gone)?.pads;
    assert_eq!(*after, before);
    let text = serde_json::to_string(&s.project).map_err(|e| gone_with(&e))?;
    let loaded: Project = serde_json::from_str(&text).map_err(|e| gone_with(&e))?;
    loaded.validate().map_err(Error::Invalid)?;
    let f = loaded.footprint(footprint).ok_or_else(gone)?;
    assert_eq!(f.pads_numbered(GROUND).count(), 9);
    assert!(f.pads_numbered(GROUND).all(|p| p.net == Some(net)));
    Ok(())
}

#[test]
fn a_board_file_keeps_the_repeated_number_on_the_way_back_in() -> Result<(), Error> {
    let (s, _, _) = placed()?;
    let text = pcbcraft_io::kicad_board(&s.project).map_err(Error::Invalid)?;
    let back = pcbcraft_io::read_board_interchange(&text).map_err(Error::Invalid)?;
    let f = back.board.footprints.first().ok_or_else(gone)?;
    assert_eq!(f.pads.len(), 47);
    assert_eq!(f.pads_numbered(GROUND).count(), 9);
    assert!(f.pads_numbered(GROUND).all(|p| p.net.is_some()));
    Ok(())
}

#[test]
fn renumbering_and_removing_act_on_the_whole_pin() -> Result<(), Error> {
    // A part read from a board file has no schematic symbol to hold its pins
    // in place, so its pads can be renumbered.
    let (placed, _, _) = placed()?;
    let text = pcbcraft_io::kicad_board(&placed.project).map_err(Error::Invalid)?;
    let mut s = Session {
        project: pcbcraft_io::read_board_interchange(&text).map_err(Error::Invalid)?,
        ..Session::default()
    };
    let footprint = s.project.board.footprints.first().ok_or_else(gone)?.id;
    s.execute(
        "pad.edit",
        json!({"id":footprint,"pad":GROUND,"number":"EP","width":1.2,"height":1.2}),
        None,
    )?;
    let f = s.project.footprint(footprint).ok_or_else(gone)?;
    assert_eq!(f.pads_numbered("EP").count(), 9);
    assert!(f.pads_numbered("EP").all(|p| p.net.is_some()));
    s.execute("pad.remove", json!({"id":footprint,"pad":"EP"}), None)?;
    let f = s.project.footprint(footprint).ok_or_else(gone)?;
    assert_eq!(f.pads.len(), 38);
    Ok(())
}
