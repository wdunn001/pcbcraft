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

fn curved_module() -> Result<String, Error> {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../library/tests/fixtures/footprint_keepout/Curved_Antenna_Module.kicad_mod"),
    )
    .map_err(|e| gone_with(&e))
}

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

#[test]
fn fixture_with_curved_keepout_and_copper_zone_places_and_round_trips_board_file()
-> Result<(), Error> {
    for flipped in [false, true] {
        let curved_source = curved_module()?;
        let (mut s, id, net) = placed(&curved_source)?;
        // Inside the curved bulge at y = 62.5 (past the straight chord at y = 61)
        // is forbidden; outside the arc at y = 65 is allowed.
        assert!(forbidden(&s, net, "F.Cu", 50.0, 62.5)?);
        assert!(!forbidden(&s, net, "F.Cu", 50.0, 65.0)?);
        // A ground plane pour respects the curved keepout bulge too.
        let mut pour_probe = s.clone();
        plane(&mut pour_probe, net, Layer::Front);
        assert!(!poured(&pour_probe, 0, 50.0, 62.5)?);
        assert!(poured(&pour_probe, 0, 50.0, 65.0)?);

        s.execute("footprint.rotate", json!({"id":id,"degrees":90}), None)?;
        if flipped {
            s.execute("footprint.flip", json!({"id":id}), None)?;
        }

        let placed_def = s
            .project
            .components
            .first()
            .and_then(|c| c.library_footprint.as_ref())
            .ok_or_else(gone)?
            .definition
            .clone();
        let orig_rules = placed_def.rules.as_ref().ok_or_else(gone)?;
        assert_eq!(orig_rules.keepouts.len(), 1);
        assert_eq!(orig_rules.zones.len(), 1);

        // Save and reload project JSON.
        let json_text = serde_json::to_string(&s.project).map_err(|e| gone_with(&e))?;
        let loaded_proj: Project = serde_json::from_str(&json_text).map_err(|e| gone_with(&e))?;
        loaded_proj.validate().map_err(Error::Invalid)?;
        let json_rules = loaded_proj
            .components
            .first()
            .and_then(|c| c.library_footprint.as_ref())
            .and_then(|l| l.definition.rules.as_ref())
            .ok_or_else(gone)?;
        assert_eq!(json_rules.keepouts, orig_rules.keepouts);
        assert_eq!(json_rules.zones, orig_rules.zones);

        // Export to board file (.kicad_pcb) and reload.
        let board_text = pcbcraft_io::kicad_board(&s.project).map_err(Error::Invalid)?;
        assert!(
            board_text.contains("(arc (start "),
            "board file must preserve curved keepout arc"
        );
        let back = Session {
            project: pcbcraft_io::read_board_interchange(&board_text).map_err(Error::Invalid)?,
            ..Session::default()
        };
        let back_fp = back.project.board.footprints.first().ok_or_else(gone)?;
        assert!(
            !back_fp
                .preserved
                .nodes
                .iter()
                .any(|n| n.starts_with("(zone")),
            "read zones should not remain as preserved nodes: {:?}",
            back_fp.preserved.nodes
        );
        let back_rules = back
            .project
            .components
            .first()
            .and_then(|c| c.library_footprint.as_ref())
            .and_then(|l| l.definition.rules.as_ref())
            .ok_or_else(gone)?;
        assert_eq!(back_rules.keepouts.len(), 1);
        assert_eq!(back_rules.zones.len(), 1);

        let ko_a = &orig_rules.keepouts[0];
        let ko_b = &back_rules.keepouts[0];
        assert_eq!(ko_a.name, ko_b.name);
        assert_eq!(ko_a.layers, ko_b.layers);
        assert_eq!(ko_a.outline.len(), ko_b.outline.len());
        assert_eq!(ko_a.arcs.len(), ko_b.arcs.len());
        for (p, q) in ko_a.outline.iter().zip(&ko_b.outline) {
            assert!(p.distance(*q) < 1e-3, "flipped {flipped}: {p:?} {q:?}");
        }
        for (a, b) in ko_a.arcs.iter().zip(&ko_b.arcs) {
            match (a, b) {
                (Some(p), Some(q)) => {
                    assert!(p.distance(*q) < 1e-3, "flipped {flipped}: {p:?} {q:?}")
                }
                _ => assert_eq!(a, b),
            }
        }

        let z_a = &orig_rules.zones[0];
        let z_b = &back_rules.zones[0];
        assert_eq!(z_a.name, z_b.name);
        assert_eq!(z_a.layers, z_b.layers);
        assert_eq!(z_a.filled, z_b.filled);
        assert_eq!(z_a.clearance, z_b.clearance);
        assert_eq!(z_a.min_thickness, z_b.min_thickness);
        assert_eq!(z_a.thermal_gap, z_b.thermal_gap);
        assert_eq!(z_a.thermal_bridge_width, z_b.thermal_bridge_width);
        assert_eq!(z_a.outline.len(), z_b.outline.len());
        for (p, q) in z_a.outline.iter().zip(&z_b.outline) {
            assert!(p.distance(*q) < 1e-3, "flipped {flipped}: {p:?} {q:?}");
        }

        // Re-exporting the reloaded board writes each zone once.
        let again = pcbcraft_io::kicad_board(&back.project).map_err(Error::Invalid)?;
        assert_eq!(again.matches("(keepout").count(), 1, "keepout written once");
        assert_eq!(
            again.matches("(name \"shield\")").count(),
            1,
            "copper zone written once"
        );
    }
    Ok(())
}

#[test]
fn library_edits_and_footprint_file_preserve_curved_keepout_and_copper_zone() -> Result<(), Error> {
    let curved_source = curved_module()?;
    let definition = pcbcraft_library::read_footprint(&curved_source).map_err(|e| gone_with(&e))?;
    let name = definition.name.clone();
    let mut s = Session::default();
    s.project.library.footprints.push(definition);

    s.execute(
        "library.footprint.set_rules",
        json!({"name":name,"clearance":0.3}),
        None,
    )?;
    s.execute("library.footprint.clear_rules", json!({"name":name}), None)?;
    s.execute(
        "library.footprint.recenter",
        json!({"name":name,"delta":{"x":1.0,"y":2.0}}),
        None,
    )?;
    s.execute(
        "library.footprint.mirror",
        json!({"name":name,"axis":"y"}),
        None,
    )?;
    s.execute(
        "library.footprint.rotate",
        json!({"name":name,"degrees":90}),
        None,
    )?;

    let edited = s.project.library.footprints.first().ok_or_else(gone)?;
    let rules = edited.rules.as_ref().ok_or_else(gone)?;
    assert_eq!(rules.keepouts.len(), 1);
    assert_eq!(rules.zones.len(), 1);
    let text = pcbcraft_io::footprint_library_text(edited).map_err(Error::Invalid)?;
    let back = pcbcraft_library::read_footprint(&text).map_err(|e| gone_with(&e))?;
    assert!(back.unsupported.is_empty(), "{:?}", back.unsupported);
    let back_rules = back.rules.as_ref().ok_or_else(gone)?;
    assert_eq!(back_rules.keepouts.len(), 1);
    assert_eq!(back_rules.zones.len(), 1);
    for (p, q) in rules.keepouts[0]
        .outline
        .iter()
        .zip(&back_rules.keepouts[0].outline)
    {
        assert!(p.distance(*q) < 1e-6, "{p:?} {q:?}");
    }
    for (a, b) in rules.keepouts[0]
        .arcs
        .iter()
        .zip(&back_rules.keepouts[0].arcs)
    {
        match (a, b) {
            (Some(p), Some(q)) => assert!(p.distance(*q) < 1e-6, "{p:?} {q:?}"),
            _ => assert_eq!(a, b),
        }
    }
    for (p, q) in rules.zones[0]
        .outline
        .iter()
        .zip(&back_rules.zones[0].outline)
    {
        assert!(p.distance(*q) < 1e-6, "{p:?} {q:?}");
    }
    Ok(())
}
