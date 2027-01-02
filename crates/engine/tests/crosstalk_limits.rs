//! The `rules.crosstalk_limits` command: saving, undo and refusals.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs
//! - `rules.crosstalk_limits`

use pcbcraft_engine::Session;
use serde_json::{Value, json};

fn saved(session: &Session) -> Result<String, String> {
    serde_json::to_string(&session.project).map_err(|e| e.to_string())
}

fn set(session: &mut Session, params: Value) -> Result<(), String> {
    session
        .execute("rules.crosstalk_limits", params, None)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn crosstalk_limits_round_trip_and_refuse_bad_values() -> Result<(), String> {
    let mut s = Session::default();
    assert!(
        !saved(&s)?.contains("crosstalk_"),
        "the defaults are not written to the file"
    );
    set(&mut s, json!({"gap_widths": 4.0, "edge_fraction": 0.25}))?;
    let loaded: pcbcraft_doc::Project =
        serde_json::from_str(&saved(&s)?).map_err(|e| e.to_string())?;
    assert!((loaded.crosstalk_gap_widths - 4.0).abs() < 1e-9);
    assert!((loaded.crosstalk_edge_fraction - 0.25).abs() < 1e-9);

    set(&mut s, json!({"gap_widths": 2.0}))?;
    assert!(
        (s.project.crosstalk_edge_fraction - 0.25).abs() < 1e-9,
        "a limit that is not given stays as it was"
    );
    s.undo().map_err(|e| e.to_string())?;
    assert!(
        (s.project.crosstalk_gap_widths - 4.0).abs() < 1e-9,
        "one undo restores the limit"
    );

    let before = saved(&s)?;
    for bad in [
        json!({}),
        json!({"gap_widths": 0.5}),
        json!({"gap_widths": 11.0}),
        json!({"edge_fraction": 0.01}),
        json!({"gap_widths": 3.0, "edge_fraction": 1.5}),
    ] {
        assert!(set(&mut s, bad.clone()).is_err(), "{bad} is refused");
        assert_eq!(saved(&s)?, before, "a refusal changes nothing");
    }
    Ok(())
}
