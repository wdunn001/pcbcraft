//! A newcomer changes the crosstalk limits of a project and sees the findings change.
//!
//! Story: "As a designer I want to set the crosstalk gap and edge fraction, so the checks match
//! how careful my board has to be."
//!
//! # Dependencies
//! - crates/rules/src/parallel_crosstalk.rs (reads the limits)
//! - crates/doc/src/lib.rs (`crosstalk_gap_widths`, `crosstalk_edge_fraction`)

use pcbcraft_doc::{Layer, Net, NetClass, Project, Track};
use pcbcraft_geom::Point;
use serde_json::json;

/// Two 0.2 mm wide, 40 mm long parallel tracks with a 0.4 mm gap, two widths, and a 1 ns edge.
/// The edge is about 170 mm long, so one sixth of it is about 29 mm.
fn clock_pair() -> Result<Project, String> {
    let mut p = Project::default();
    for (id, name, y) in [(1, "CLK", 0.0), (2, "DATA", 0.6)] {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
        p.board.tracks.push(Track {
            id: id + 10,
            net: id,
            start: Point::new(0.0, y),
            end: Point::new(40.0, y),
            width: 0.2,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
    }
    let class: NetClass = serde_json::from_value(json!({
        "id": 50, "name": "Clock", "clearance": 0.2, "width": 0.2, "nets": [1, 2],
        "rise_time": 1e-9,
    }))
    .map_err(|e| e.to_string())?;
    p.net_classes.push(class);
    Ok(p)
}

fn count(p: &Project, code: &str) -> Result<usize, String> {
    p.validate()?;
    Ok(pcbcraft_rules::drc(p)
        .into_iter()
        .filter(|f| f.code == code)
        .count())
}

#[test]
fn a_newcomer_changes_the_crosstalk_limits() -> Result<(), String> {
    let mut p = clock_pair()?;
    assert_eq!(
        count(&p, "parallel_crosstalk")?,
        1,
        "two widths is under three"
    );
    assert_eq!(
        count(&p, "net_electrically_long")?,
        2,
        "40 mm is over one sixth"
    );

    p.crosstalk_gap_widths = 1.5;
    assert_eq!(
        count(&p, "parallel_crosstalk")?,
        0,
        "two widths is now enough"
    );
    assert_eq!(count(&p, "net_electrically_long")?, 2);

    p.crosstalk_gap_widths = 3.0;
    p.crosstalk_edge_fraction = 0.5;
    assert_eq!(
        count(&p, "parallel_crosstalk")?,
        0,
        "40 mm is under half the edge"
    );
    assert_eq!(count(&p, "net_electrically_long")?, 0);
    Ok(())
}
