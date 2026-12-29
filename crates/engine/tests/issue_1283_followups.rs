//! Regression checks from issue #1283 (moving placed items follow-ups).

use pcbcraft_engine::{Error, Session};
use pcbcraft_geom::Point;
use serde_json::{Value, json};

const J1: u64 = 10;

fn missing() -> Error {
    Error::Invalid("missing".into())
}

fn run(s: &mut Session, id: &str, params: Value) -> Result<Value, Error> {
    Ok(s.execute(id, params, None)?["result"].clone())
}

fn route(s: &mut Session, from: (u64, &str), to: (u64, &str)) -> Result<(), Error> {
    run(
        s,
        "track.route",
        json!({"from":{"footprint":from.0,"pad":from.1},
               "to":{"footprint":to.0,"pad":to.1},"mode":"octilinear"}),
    )?;
    Ok(())
}

fn pad(s: &Session, footprint: u64, number: &str) -> Result<Point, Error> {
    s.project
        .board
        .footprints
        .iter()
        .find(|f| f.id == footprint)
        .and_then(|f| f.pad_position(number))
        .ok_or_else(missing)
}

fn net(s: &Session, name: &str) -> Result<u64, Error> {
    s.project
        .nets
        .iter()
        .find(|n| n.name == name)
        .map(|n| n.id)
        .ok_or_else(missing)
}

fn unrouted_findings(s: &Session) -> Vec<String> {
    s.checks()["drc"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["code"].as_str() == Some("unrouted"))
        .filter_map(|f| f["message"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_failed_copper_follow_shows_unrouted_in_findings() -> Result<(), Error> {
    let mut s = Session::sample()?;
    route(&mut s, (J1, "1"), (11, "1"))?;
    let led = net(&s, "LED")?;
    let vcc = net(&s, "VCC")?;
    let at = pad(&s, J1, "1")?;
    let mut cover = s.project.board.tracks.first().ok_or_else(missing)?.clone();
    cover.id = 9000;
    cover.net = led;
    // Copper of another net on the routed layer leaves no way back to the pad.
    cover.layer = s
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.net == vcc)
        .map(|t| t.layer)
        .ok_or_else(missing)?;
    cover.width = 12.0;
    cover.start = Point::new(at.x - 6.0, at.y);
    cover.end = Point::new(at.x + 6.0, at.y);
    s.project.board.tracks.push(cover);
    let result = run(
        &mut s,
        "footprint.move",
        json!({"id":J1,"position":{"x":11.5,"y":29.5}}),
    )?;
    assert!(
        result["unfollowed"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "{result}"
    );
    let open: Vec<u64> = s.checks()["airwires"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["net"].as_u64())
        .collect();
    assert!(
        open.contains(&vcc),
        "ratsnest should list the open net: {open:?}"
    );
    let unrouted = unrouted_findings(&s);
    assert!(
        unrouted.iter().any(|m| m.contains("VCC")),
        "Findings should list an unrouted row for VCC: {unrouted:?}"
    );
    Ok(())
}
