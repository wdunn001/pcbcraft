//! A footprint that carries a keepout area, as a radio module does for its antenna:
//! placed, moved, turned over, checked, poured around, exported, saved and imported.
//!
//! # Dependencies
//! - crates/library/tests/fixtures/footprint_keepout/Antenna_Module.kicad_mod
use super::*;
use pcbcraft_library::online_import::generic_symbol_for;

const MODULE: &str =
    include_str!("../../library/tests/fixtures/footprint_keepout/Antenna_Module.kicad_mod");
const AREA_LAYERS: &str = r#""F.Cu" "B.Cu" "In1.Cu" "In2.Cu""#;

fn gone() -> Error {
    Error::Invalid("expected object is missing".into())
}
fn gone_with(e: &dyn std::fmt::Display) -> Error {
    Error::Invalid(e.to_string())
}

/// The module at (50, 50) on a 100 by 100 mm board, and a net. The area then spans
/// x 36 to 60 and y 57 to 65.
fn placed(source: &str) -> Result<(Session, Id, Id), Error> {
    let definition = pcbcraft_library::read_footprint(source).map_err(|e| gone_with(&e))?;
    let symbol = generic_symbol_for(&definition).map_err(|e| gone_with(&e))?;
    let mut s = Session::default();
    s.project.board.width = 100.0;
    s.project.board.height = 100.0;
    s.execute(
        "library.place_online",
        json!({"symbol":symbol,"footprint":definition,"target":"layout","position":{"x":50,"y":50}}),
        None,
    )?;
    let footprint = s.project.board.footprints.first().ok_or_else(gone)?.id;
    let net = s.execute("net.create", json!({"name":"SIG"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(gone)?;
    Ok((s, footprint, net))
}

fn keepout_messages(s: &Session) -> Vec<String> {
    pcbcraft_rules::drc(&s.project)
        .into_iter()
        .filter(|f| f.code == "keepout")
        .map(|f| f.message)
        .collect()
}

/// Whether a short track at this place is reported. The board is left as it was.
fn forbidden(s: &Session, net: Id, layer: &str, x: f64, y: f64) -> Result<bool, Error> {
    let mut probe = s.clone();
    probe.execute(
        "track.add",
        json!({"net":net,"start":{"x":x,"y":y},"end":{"x":x + 0.4,"y":y},"width":0.2,"layer":layer}),
        None,
    )?;
    Ok(!keepout_messages(&probe).is_empty())
}

fn outline(s: &Session) -> Result<Vec<Point>, Error> {
    Ok(pcbcraft_doc::keepout_shapes(&s.project)
        .first()
        .ok_or_else(gone)?
        .outline
        .clone())
}

#[test]
fn a_track_or_via_in_the_area_is_reported_and_the_modules_own_pads_are_not() -> Result<(), Error> {
    let (mut s, _, net) = placed(MODULE)?;
    assert!(keepout_messages(&s).is_empty());
    for layer in ["F.Cu", "B.Cu"] {
        assert!(forbidden(&s, net, layer, 37.0, 61.0)?, "{layer}");
        assert!(!forbidden(&s, net, layer, 63.0, 61.0)?, "{layer} beside it");
    }
    s.execute(
        "via.place",
        json!({"net":net,"position":{"x":50,"y":61},"diameter":0.6,"drill":0.3}),
        None,
    )?;
    let reference = s
        .project
        .components
        .first()
        .ok_or_else(gone)?
        .reference
        .clone();
    let found = keepout_messages(&s);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(&format!("the keepout area of {reference}")),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn the_area_moves_turns_and_flips_with_the_part_and_goes_with_it() -> Result<(), Error> {
    let (mut s, id, net) = placed(MODULE)?;
    s.execute("footprint.rotate", json!({"id":id,"degrees":90}), None)?;
    // A quarter turn counter clockwise puts the antenna on the left.
    assert!(forbidden(&s, net, "F.Cu", 39.0, 37.0)?);
    assert!(!forbidden(&s, net, "F.Cu", 37.0, 61.0)?);
    s.execute("footprint.rotate", json!({"id":id,"degrees":0}), None)?;
    s.execute("footprint.flip", json!({"id":id}), None)?;
    // Turned over, the long end of the area is on the other side.
    assert!(forbidden(&s, net, "B.Cu", 63.0, 61.0)?);
    assert!(!forbidden(&s, net, "B.Cu", 37.0, 61.0)?);
    s.execute("footprint.flip", json!({"id":id}), None)?;
    s.execute(
        "footprint.move",
        json!({"id":id,"position":{"x":50,"y":30}}),
        None,
    )?;
    assert!(forbidden(&s, net, "F.Cu", 37.0, 41.0)?);
    assert!(!forbidden(&s, net, "F.Cu", 37.0, 61.0)?);
    s.project.board.footprints.clear();
    assert!(pcbcraft_doc::keepout_shapes(&s.project).is_empty());
    Ok(())
}

#[test]
fn an_area_on_one_side_changes_side_with_the_part() -> Result<(), Error> {
    let (mut s, id, net) = placed(&MODULE.replace(AREA_LAYERS, "\"F.Cu\""))?;
    assert!(forbidden(&s, net, "F.Cu", 50.0, 61.0)?);
    assert!(!forbidden(&s, net, "B.Cu", 50.0, 61.0)?);
    s.execute("footprint.flip", json!({"id":id}), None)?;
    assert!(!forbidden(&s, net, "F.Cu", 50.0, 61.0)?);
    assert!(forbidden(&s, net, "B.Cu", 50.0, 61.0)?);
    Ok(())
}

/// A ground plane over the whole board on one side.
fn plane(s: &mut Session, net: Id, layer: Layer) {
    s.project.board.zones.push(pcbcraft_doc::CopperZone {
        id: 9_000 + u64::from(layer.index()),
        net,
        layer,
        outline: vec![
            Point::new(1.0, 1.0),
            Point::new(99.0, 1.0),
            Point::new(99.0, 99.0),
            Point::new(1.0, 99.0),
            Point::new(1.0, 1.0),
        ],
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: None,
        preserved: Default::default(),
    });
}

fn poured(s: &Session, index: usize, x: f64, y: f64) -> Result<bool, Error> {
    let zone = s.project.board.zones.get(index).ok_or_else(gone)?;
    let fill = pcbcraft_doc::zone_fill(&s.project, zone).map_err(Error::Invalid)?;
    Ok(fill.contains(Point::new(x, y)))
}

#[test]
fn a_ground_plane_is_cut_out_of_the_area_and_is_no_finding() -> Result<(), Error> {
    let (mut s, id, net) = placed(MODULE)?;
    plane(&mut s, net, Layer::Front);
    plane(&mut s, net, Layer::Back);
    for index in [0, 1] {
        assert!(!poured(&s, index, 37.0, 61.0)?);
        assert!(poured(&s, index, 37.0, 80.0)?);
    }
    assert!(keepout_messages(&s).is_empty());
    s.execute(
        "footprint.move",
        json!({"id":id,"position":{"x":50,"y":30}}),
        None,
    )?;
    assert!(poured(&s, 1, 37.0, 61.0)?, "the pour follows the move");
    assert!(!poured(&s, 1, 37.0, 41.0)?);
    // An area that lets pours in leaves the plane whole.
    let (mut open, _, net) =
        placed(&MODULE.replace("(copperpour not_allowed)", "(copperpour allowed)"))?;
    plane(&mut open, net, Layer::Back);
    assert!(poured(&open, 0, 37.0, 61.0)?);
    Ok(())
}

#[test]
fn a_rule_area_bound_to_a_part_is_cut_out_of_the_pour_where_the_part_is() -> Result<(), Error> {
    let (mut s, _, net) = placed(MODULE)?;
    let reference = s
        .project
        .components
        .first()
        .ok_or_else(gone)?
        .reference
        .clone();
    s.execute(
        "rules.area_add",
        json!({"clearance":0.2,"x":14.0,"y":14.0,"width":6.0,"height":6.0,
               "forbid":"all_copper","footprint_ref":reference}),
        None,
    )?;
    plane(&mut s, net, Layer::Back);
    assert!(!poured(&s, 0, 67.0, 33.0)?, "below and right of the part");
    assert!(poured(&s, 0, 17.0, 17.0)?, "not at the board corner");
    Ok(())
}

#[test]
fn the_area_reaches_the_autorouter_file() -> Result<(), Error> {
    let (s, _, _) = placed(MODULE)?;
    let dsn = pcbcraft_io::specctra_dsn(&s.project).map_err(Error::Invalid)?;
    for layer in ["F.Cu", "B.Cu"] {
        let line = format!(
            "(keepout (layer {layer}) (net 0) (polygon (36000 57000) (60000 57000) (60000 65000) (36000 65000)))"
        );
        assert!(dsn.contains(&line), "{layer}");
    }
    let vias_only = MODULE.replace("(tracks not_allowed)", "(tracks allowed)");
    let (s, _, _) = placed(&vias_only)?;
    let dsn = pcbcraft_io::specctra_dsn(&s.project).map_err(Error::Invalid)?;
    assert!(dsn.contains("(via_keepout (layer F.Cu)"));
    assert!(!dsn.contains("(keepout "));
    Ok(())
}

#[test]
fn a_board_file_and_a_saved_design_bring_the_area_back_in_place() -> Result<(), Error> {
    for flipped in [false, true] {
        let (mut s, id, _) = placed(MODULE)?;
        s.execute("footprint.rotate", json!({"id":id,"degrees":90}), None)?;
        if flipped {
            s.execute("footprint.flip", json!({"id":id}), None)?;
        }
        let want = outline(&s)?;
        let text = serde_json::to_string(&s.project).map_err(|e| gone_with(&e))?;
        let loaded: Project = serde_json::from_str(&text).map_err(|e| gone_with(&e))?;
        loaded.validate().map_err(Error::Invalid)?;
        assert_eq!(pcbcraft_doc::keepout_shapes(&loaded)[0].outline, want);

        let text = pcbcraft_io::kicad_board(&s.project).map_err(Error::Invalid)?;
        assert!(
            text.contains("(41 \"Cmts.User\" user)"),
            "the note layer the footprint draws on is declared"
        );
        assert!(!text.contains("Eco1.User"));
        let back = Session {
            project: pcbcraft_io::read_board_interchange(&text).map_err(Error::Invalid)?,
            ..Session::default()
        };
        // The board may come back at another origin, so measure from the part.
        let from_part = |s: &Session| -> Result<Vec<Point>, Error> {
            let at = s
                .project
                .board
                .footprints
                .first()
                .ok_or_else(gone)?
                .position;
            Ok(outline(s)?
                .iter()
                .map(|p| Point::new(p.x - at.x, p.y - at.y))
                .collect())
        };
        let (a, b) = (from_part(&s)?, from_part(&back)?);
        assert_eq!(a.len(), b.len());
        assert!(
            a.iter().zip(&b).all(|(a, b)| a.distance(*b) < 1e-3),
            "flipped {flipped}: {a:?} {b:?}"
        );
        let again = pcbcraft_io::kicad_board(&back.project).map_err(Error::Invalid)?;
        assert_eq!(again.matches("(keepout").count(), 1, "written once");
    }
    Ok(())
}

#[test]
fn library_edits_and_the_footprint_file_keep_the_area() -> Result<(), Error> {
    let definition = pcbcraft_library::read_footprint(MODULE).map_err(|e| gone_with(&e))?;
    let name = definition.name.clone();
    let mut s = Session::default();
    s.project.library.footprints.push(definition);
    let area = |s: &Session| -> Result<pcbcraft_library::FootprintKeepout, Error> {
        s.project
            .library
            .footprints
            .first()
            .and_then(|f| f.rules.as_ref())
            .and_then(|r| r.keepouts.first())
            .cloned()
            .ok_or_else(gone)
    };
    let first = area(&s)?;
    s.execute(
        "library.footprint.set_rules",
        json!({"name":name,"clearance":0.3}),
        None,
    )?;
    assert_eq!(area(&s)?, first);
    s.execute("library.footprint.clear_rules", json!({"name":name}), None)?;
    assert_eq!(
        area(&s)?,
        first,
        "clearing overrides leaves the land pattern"
    );
    s.execute(
        "library.footprint.recenter",
        json!({"name":name,"delta":{"x":1.0,"y":2.0}}),
        None,
    )?;
    assert_eq!(area(&s)?.outline[0], Point::new(-13.0, -5.0));
    s.execute(
        "library.footprint.mirror",
        json!({"name":name,"axis":"y"}),
        None,
    )?;
    assert_eq!(area(&s)?.outline[0], Point::new(13.0, -5.0));
    let edited = s.project.library.footprints.first().ok_or_else(gone)?;
    let text = pcbcraft_io::footprint_library_text(edited).map_err(Error::Invalid)?;
    let back = pcbcraft_library::read_footprint(&text).map_err(|e| gone_with(&e))?;
    assert!(back.unsupported.is_empty(), "{:?}", back.unsupported);
    assert_eq!(back.rules, edited.rules);
    Ok(())
}

const CURVED_FIXTURE: &str = include_str!(
    "../../library/tests/fixtures/footprint_curved_keepout/Curved_Keepout_Copper.kicad_mod"
);

#[test]
fn fixture_with_curved_keepout_and_copper_zone_places_and_round_trips_board_file()
-> Result<(), Error> {
    let definition = pcbcraft_library::read_footprint(CURVED_FIXTURE).map_err(|e| gone_with(&e))?;
    assert!(
        definition.unsupported.is_empty(),
        "{:?}",
        definition.unsupported
    );
    pcbcraft_doc::validate_footprint_support(&definition).map_err(Error::Invalid)?;
    let rules = definition.rules.as_ref().ok_or_else(gone)?;
    assert_eq!(rules.keepouts.len(), 1);
    assert!(
        rules.keepouts[0].outline_arcs.iter().any(Option::is_some),
        "keepout needs a curved side"
    );
    assert_eq!(rules.copper_zones.len(), 1);
    assert_eq!(rules.copper_zones[0].net_name, "GND");

    let symbol = pcbcraft_library::online_import::generic_symbol_for(&definition)
        .map_err(|e| gone_with(&e))?;
    let mut s = Session::default();
    s.project.board.width = 100.0;
    s.project.board.height = 100.0;
    s.execute(
        "library.place_online",
        json!({"symbol":symbol,"footprint":definition,"target":"layout","position":{"x":50,"y":50}}),
        None,
    )?;
    let stored = s
        .project
        .components
        .first()
        .and_then(|c| c.library_footprint.as_ref())
        .and_then(|l| l.definition.rules.as_ref())
        .ok_or_else(gone)?;
    assert!(stored.keepouts[0].outline_arcs.iter().any(Option::is_some));
    assert_eq!(stored.copper_zones.len(), 1);

    let text = pcbcraft_io::kicad_board(&s.project).map_err(Error::Invalid)?;
    let back = Session {
        project: pcbcraft_io::read_board_interchange(&text).map_err(Error::Invalid)?,
        ..Session::default()
    };
    let round = back
        .project
        .components
        .first()
        .and_then(|c| c.library_footprint.as_ref())
        .and_then(|l| l.definition.rules.as_ref())
        .ok_or_else(gone)?;
    assert_eq!(round.keepouts.len(), stored.keepouts.len());
    assert_eq!(round.copper_zones.len(), stored.copper_zones.len());
    assert!(
        round.keepouts[0]
            .outline_arcs
            .iter()
            .zip(&stored.keepouts[0].outline_arcs)
            .all(|(a, b)| match (a, b) {
                (None, None) => true,
                (Some(p), Some(q)) => p.distance(*q) < 1e-3,
                _ => false,
            })
    );
    assert_eq!(round.copper_zones[0].name, stored.copper_zones[0].name);
    assert_eq!(
        round.copper_zones[0].net_name,
        stored.copper_zones[0].net_name
    );

    let once = pcbcraft_io::kicad_board(&s.project).map_err(Error::Invalid)?;
    let reloaded = Session {
        project: pcbcraft_io::read_board_interchange(&once).map_err(Error::Invalid)?,
        ..Session::default()
    };
    let again = pcbcraft_io::kicad_board(&reloaded.project).map_err(Error::Invalid)?;
    let copper_zone_nodes = |text: &str| -> usize { text.matches("(name \"fill\")").count() };
    assert_eq!(copper_zone_nodes(&once), 1, "copper zone written once");
    assert_eq!(
        copper_zone_nodes(&again),
        copper_zone_nodes(&once),
        "export then import then export does not duplicate the copper zone"
    );
    Ok(())
}

#[test]
fn library_rotate_moves_curved_keepout_arcs_and_copper_zone_with_pads() -> Result<(), Error> {
    let definition = pcbcraft_library::read_footprint(CURVED_FIXTURE).map_err(|e| gone_with(&e))?;
    let name = definition.name.clone();
    let rules = definition.rules.as_ref().ok_or_else(gone)?;
    let arc_before = rules.keepouts[0]
        .outline_arcs
        .iter()
        .find_map(|m| *m)
        .ok_or_else(gone)?;
    let zone_before = rules.copper_zones[0].outline[0];
    let mut s = Session::default();
    s.project.library.footprints.push(definition);
    s.execute(
        "library.footprint.rotate",
        json!({"name":name,"degrees":90}),
        None,
    )?;
    let footprint = s.project.library.footprints.first().ok_or_else(gone)?;
    let edited = footprint.rules.as_ref().ok_or_else(gone)?;
    let arc_after = edited.keepouts[0]
        .outline_arcs
        .iter()
        .find_map(|m| *m)
        .ok_or_else(gone)?;
    assert!(
        arc_before.distance(arc_after) > 1e-3,
        "the keepout arc midpoint turned with the footprint"
    );
    assert!(
        zone_before.distance(edited.copper_zones[0].outline[0]) > 1e-3,
        "the copper zone outline turned with the pads"
    );
    footprint
        .validate()
        .map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(())
}

#[test]
fn library_shift_scale_and_mirror_carry_arcs_and_copper_zones() -> Result<(), Error> {
    let definition = pcbcraft_library::read_footprint(CURVED_FIXTURE).map_err(|e| gone_with(&e))?;
    let name = definition.name.clone();
    let mut s = Session::default();
    s.project.library.footprints.push(definition);
    // The fixture has its arc middle at (4.2, -1) and a zone corner at (-1.2, -0.6).
    for (command, params, arc, corner) in [
        (
            "library.footprint.recenter",
            json!({"name":name,"delta":{"x":1.0,"y":2.0}}),
            Point::new(5.2, 1.0),
            Point::new(-0.2, 1.4),
        ),
        (
            "library.footprint.scale",
            json!({"name":name,"factor":2.0}),
            Point::new(10.4, 2.0),
            Point::new(-0.4, 2.8),
        ),
        (
            "library.footprint.mirror",
            json!({"name":name,"axis":"y"}),
            Point::new(-10.4, 2.0),
            Point::new(0.4, 2.8),
        ),
    ] {
        s.execute(command, params, None)?;
        let edited = s.project.library.footprints.first().ok_or_else(gone)?;
        let rules = edited.rules.as_ref().ok_or_else(gone)?;
        let middle = rules.keepouts[0]
            .outline_arcs
            .iter()
            .find_map(|m| *m)
            .ok_or_else(gone)?;
        assert!(middle.distance(arc) < 1e-9, "{command}: {middle:?}");
        let moved = rules.copper_zones[0].outline[0];
        assert!(moved.distance(corner) < 1e-9, "{command}: {moved:?}");
    }
    Ok(())
}

#[test]
fn a_zone_the_reader_refuses_does_not_double_the_others_on_export() -> Result<(), Error> {
    let (s, _, _) = placed(CURVED_FIXTURE)?;
    let text = pcbcraft_io::kicad_board(&s.project).map_err(Error::Invalid)?;
    let fill = "(zone (layers \"F.Cu\") (name \"fill\")";
    assert_eq!(text.matches(fill).count(), 1);
    // An outline that crosses itself is kept as text only.
    let odd = "(zone (layers \"F.Cu\") (name \"odd\") (fill yes) (polygon (pts (xy 0 0) (xy 5 5) (xy 5 0) (xy 0 5))))";
    let mut text = text.replace(fill, &format!("{odd}\n  {fill}"));
    for _ in 0..2 {
        let project = pcbcraft_io::read_board_interchange(&text).map_err(Error::Invalid)?;
        text = pcbcraft_io::kicad_board(&project).map_err(Error::Invalid)?;
        for name in ["(name \"fill\")", "(name \"odd\")", "(name \"shield\")"] {
            assert_eq!(text.matches(name).count(), 1, "{name}");
        }
    }
    Ok(())
}

/// Filled regions in the front copper file of the fabrication package.
fn front_regions(s: &Session) -> Result<usize, Error> {
    let files = pcbcraft_io::gerber_files(&s.project).map_err(Error::Invalid)?;
    let front = files.get("pcb-F.Cu.gbr").ok_or_else(gone)?;
    Ok(front.matches("G36*").count())
}

#[test]
fn footprint_copper_zone_is_poured_the_same_in_checks_and_gerber() -> Result<(), Error> {
    // The zone moved off the pads: x 48.8 to 51.2 and y 45 to 49 on the board.
    let corners = "(xy -1.2 -0.6) (xy 1.2 -0.6) (xy 1.2 0.6) (xy -1.2 0.6)";
    assert!(CURVED_FIXTURE.contains(corners));
    let source = CURVED_FIXTURE.replace(corners, "(xy -1.2 1) (xy 1.2 1) (xy 1.2 5) (xy -1.2 5)");
    let (mut s, _, sig) = placed(&source)?;
    let gnd = s.execute("net.create", json!({"name":"GND"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(gone)?;
    let on_zone = |s: &Session, y: f64| -> Result<bool, Error> {
        Ok(pcbcraft_doc::footprint_zone_fills(&s.project, Layer::Front)
            .map_err(Error::Invalid)?
            .iter()
            .any(|fill| fill.net == gnd && fill.contains(Point::new(50.0, y))))
    };
    let checked = |s: &Session| {
        pcbcraft_rules::obstacles(&s.project, Layer::Front)
            .iter()
            .filter(|o| o.net == gnd)
            .count()
    };
    assert!(on_zone(&s, 47.0)?);
    assert_eq!(checked(&s), 1, "the checks see the zone copper");
    assert_eq!(front_regions(&s)?, 1, "the Gerber holds the zone copper");

    // A plane of another net gives way to the zone, not the zone to the plane.
    let mut flooded = s.clone();
    plane(&mut flooded, sig, Layer::Front);
    assert!(!poured(&flooded, 0, 50.0, 47.0)?);
    assert!(on_zone(&flooded, 47.0)?);

    // A track of another net splits the zone in the checks and in the Gerber alike.
    s.execute(
        "track.add",
        json!({"net":sig,"start":{"x":47,"y":47},"end":{"x":53,"y":47},"width":0.2,"layer":"F.Cu"}),
        None,
    )?;
    assert!(!on_zone(&s, 47.0)?, "the zone keeps clear of the track");
    assert!(on_zone(&s, 46.0)? && on_zone(&s, 48.0)?);
    assert_eq!(checked(&s), 2);
    assert_eq!(front_regions(&s)?, 2);
    assert!(
        !pcbcraft_rules::drc(&s.project)
            .iter()
            .any(|f| f.code == "clearance" || f.code == "copper_short"),
        "a track the zone keeps clear of is no finding"
    );
    Ok(())
}
