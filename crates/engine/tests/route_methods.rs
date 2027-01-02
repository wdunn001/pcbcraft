//! `route.auto` names its routing method, and naming the default changes nothing.

#[path = "support/routing_boards.rs"]
mod routing_boards;

use routing_boards::BOARDS;
use serde_json::{Value, json};

fn route(method: Option<&str>) -> Result<(Value, Value, Value), String> {
    let (_, build) = BOARDS
        .into_iter()
        .find(|(name, _)| *name == "obstacles")
        .ok_or("no obstacles board")?;
    let mut s = build()?;
    let mut params = json!({"scope":"board","improve":false});
    if let Some(method) = method {
        params["method"] = json!(method);
    }
    let out = s
        .execute("route.auto", params, None)
        .map_err(|e| e.to_string())?;
    Ok((
        out["result"].clone(),
        json!(s.project.board.tracks),
        json!(s.project.board.vias),
    ))
}

#[test]
fn naming_walkaround_changes_nothing() -> Result<(), String> {
    let (report, copper, vias) = route(None)?;
    assert_eq!(report["method"], json!("walkaround"));
    assert_eq!((report, copper, vias), route(Some("walkaround"))?);
    Ok(())
}

#[test]
fn a_method_that_is_not_there_is_refused_and_changes_nothing() -> Result<(), String> {
    let (_, build) = BOARDS.into_iter().next().ok_or("no board")?;
    let mut s = build()?;
    let before = json!(s.project);
    for (method, sentence) in [
        ("topological", "not built yet"),
        ("teleport", "unknown method"),
    ] {
        let refused = s.execute("route.auto", json!({"scope":"board","method":method}), None);
        let text = refused.err().ok_or("accepted")?.to_string();
        assert!(text.contains(sentence), "{text}");
        assert_eq!(json!(s.project), before);
    }
    Ok(())
}
