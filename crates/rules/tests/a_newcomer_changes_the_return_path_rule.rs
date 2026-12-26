//! A newcomer changes the return path rule of a fast net and sees the findings change.
//!
//! Story: "As a designer I want the return path rule I choose on a net to decide what the check
//! reports, so a stricter rule really is stricter."
//!
//! # Dependencies
//! - crates/rules/src/return_path.rs (reads the rule)
//! - crates/doc/src/net_properties.rs (`net_effective_return_path_rule`)

use pcbcraft_doc::{CopperZone, Id, Layer, Net, NetClass, Project, Track};
use pcbcraft_geom::Point;
use serde_json::json;

fn square(x0: f64, x1: f64) -> Vec<Point> {
    vec![
        Point::new(x0, 0.0),
        Point::new(x1, 0.0),
        Point::new(x1, 40.0),
        Point::new(x0, 40.0),
        Point::new(x0, 0.0),
    ]
}

fn pour(id: Id, net: Id, x0: f64, x1: f64) -> CopperZone {
    CopperZone {
        id,
        net,
        layer: Layer::Back,
        outline: square(x0, x1),
        cutouts: vec![],
        filled: true,
        kind: None,
        pour: None,
        preserved: Default::default(),
    }
}

fn track(id: Id, from: f64, to: f64, y: f64) -> Track {
    Track {
        id,
        net: 3,
        start: Point::new(from, y),
        end: Point::new(to, y),
        width: 0.25,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    }
}

/// A fast net `SIG` over two back copper pour outlines that touch at x = 20. The left pour is on `GND`;
/// the right one is on net `right`, where 1 is `GND` and 2 is `AGND`.
fn board(right: Id) -> Result<Project, String> {
    let mut p = Project::default();
    p.board.width = 40.0;
    p.board.height = 40.0;
    for (id, name) in [(1, "GND"), (2, "AGND"), (3, "SIG")] {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
    }
    let class: NetClass = serde_json::from_value(json!({
        "id": 50, "name": "Fast", "clearance": 0.2, "width": 0.25, "nets": [3], "fast": true,
    }))
    .map_err(|e| e.to_string())?;
    p.net_classes.push(class);
    p.board.zones.push(pour(10, 1, 0.0, 20.0));
    p.board.zones.push(pour(11, right, 20.0, 40.0));
    Ok(p)
}

/// The return path messages for the board with `rule` recorded on the signal net.
fn findings(p: &mut Project, rule: Option<&str>) -> Result<Vec<String>, String> {
    for net in &mut p.nets {
        if net.name == "SIG" {
            net.return_path_rule = rule.map(str::to_string);
        }
    }
    p.validate()?;
    Ok(pcbcraft_rules::drc(p)
        .into_iter()
        .filter(|f| f.code == "return_path")
        .map(|f| f.message)
        .collect())
}

#[test]
fn a_newcomer_changes_the_return_path_rule_and_the_findings_change() -> Result<(), String> {
    // One track steps between two GND pieces.
    let mut p = board(1)?;
    p.board.tracks.push(track(20, 10.1, 30.1, 10.0));
    let unset = findings(&mut p, None)?;
    assert!(unset.is_empty(), "every point is over ground: {unset:?}");
    let continuous = findings(&mut p, Some("continuous"))?;
    assert!(continuous.is_empty(), "the same as unset: {continuous:?}");
    let no_split = findings(&mut p, Some("no_split"))?;
    assert_eq!(no_split.len(), 1, "{no_split:?}");
    assert!(no_split[0].contains("no_split"), "{no_split:?}");

    // One track over GND and one over AGND. Pours of different nets keep a gap between them,
    // so a single track cannot cross from one to the other without a gap finding.
    let mut p = board(2)?;
    p.board.tracks.push(track(20, 2.0, 15.0, 10.0));
    p.board.tracks.push(track(21, 25.0, 38.0, 20.0));
    assert!(findings(&mut p, Some("continuous"))?.is_empty());
    let same = findings(&mut p, Some("same_net_plane"))?;
    assert_eq!(same.len(), 1, "{same:?}");
    assert!(same[0].contains("same_net_plane"), "{same:?}");
    Ok(())
}

#[test]
fn no_split_reports_a_step_between_pieces() -> Result<(), String> {
    let mut p = board(1)?;
    p.board.tracks.push(track(20, 10.1, 30.1, 10.0));
    assert!(findings(&mut p, Some("continuous"))?.is_empty());
    let same = findings(&mut p, Some("same_net_plane"))?;
    assert!(same.is_empty(), "both pieces are GND: {same:?}");
    assert_eq!(findings(&mut p, Some("no_split"))?.len(), 1);

    p.board.tracks.clear();
    p.board.tracks.push(track(20, 2.0, 15.0, 10.0));
    let held = findings(&mut p, Some("no_split"))?;
    assert!(held.is_empty(), "one piece holds the track: {held:?}");
    Ok(())
}

#[test]
fn same_net_plane_reports_a_change_of_ground_net() -> Result<(), String> {
    let mut p = board(2)?;
    // Two tracks, each wholly over one pour, on different ground nets.
    p.board.tracks.push(track(20, 2.0, 15.0, 10.0));
    p.board.tracks.push(track(21, 25.0, 38.0, 20.0));
    assert!(findings(&mut p, Some("continuous"))?.is_empty());
    assert!(findings(&mut p, Some("no_split"))?.is_empty());
    let same = findings(&mut p, Some("same_net_plane"))?;
    assert_eq!(same.len(), 1, "{same:?}");
    assert!(same[0].contains("track 21"), "{same:?}");
    Ok(())
}
