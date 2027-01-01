//! A newcomer has a track that misses its impedance target, applies the suggested width with one
//! command, sees the finding clear, and undoes the change.
//!
//! Story: "As a designer I want to set the width that meets my impedance target in one step, so I
//! do not have to copy a number from the finding to every track."
//!
//! # Dependencies
//! - crates/engine/src/tuning.rs
//! - `impedance.apply_width`
//! - crates/rules/src/impedance_target.rs (the `impedance_target` finding)
//!
//! # Do not
//! - Build the board by editing the project directly; every step goes through a command.

use pcbcraft_engine::Session;
use serde_json::{Value, json};

fn run(session: &mut Session, command: &str, params: Value) -> Result<Value, String> {
    session
        .execute(command, params, None)
        .map_err(|e| e.to_string())
}

fn id(answer: &Value) -> Result<u64, String> {
    answer["result"]["id"]
        .as_u64()
        .ok_or_else(|| format!("the command answer has no id: {answer}"))
}

fn findings(session: &Session) -> Vec<String> {
    pcbcraft_rules::drc(&session.project)
        .into_iter()
        .filter(|f| f.code == "impedance_target")
        .map(|f| f.hint.unwrap_or_default())
        .collect()
}

fn widths(session: &Session) -> Vec<f64> {
    session
        .project
        .board
        .tracks
        .iter()
        .map(|t| t.width)
        .collect()
}

/// Add a straight track of `width` on the front copper at height `y`.
fn track(s: &mut Session, net: u64, width: f64, y: f64) -> Result<(), String> {
    run(
        s,
        "track.add",
        json!({"net": net, "start": {"x": 10.0, "y": y}, "end": {"x": 30.0, "y": y},
               "width": width, "layer": "F.Cu"}),
    )?;
    Ok(())
}

/// A net with a 50 ohm target and two tracks that are far too narrow for it.
fn board_with_a_narrow_net() -> Result<(Session, u64), String> {
    let mut s = Session::default();
    let sig = id(&run(&mut s, "net.create", json!({"name": "SIG"}))?)?;
    run(
        &mut s,
        "net.set_impedance",
        json!({"id": sig, "target": 50.0}),
    )?;
    track(&mut s, sig, 0.15, 10.0)?;
    track(&mut s, sig, 0.2, 20.0)?;
    Ok((s, sig))
}

/// The command is refused with a message holding `words`, and the design stays as it was.
fn refused(s: &mut Session, net: u64, words: &str) -> Result<(), String> {
    let before = widths(s);
    let message = match s.execute("impedance.apply_width", json!({"net": net}), None) {
        Ok(answer) => return Err(format!("the command should be refused: {answer}")),
        Err(error) => error.to_string(),
    };
    assert!(message.contains(words), "the message says why: {message}");
    assert_eq!(widths(s), before, "a refusal leaves the tracks alone");
    Ok(())
}

#[test]
fn a_newcomer_applies_the_suggested_width_to_fix_an_impedance_finding() -> Result<(), String> {
    let (mut s, sig) = board_with_a_narrow_net()?;
    let hints = findings(&s);
    assert_eq!(hints.len(), 2, "both narrow tracks miss the target");
    assert!(
        hints.iter().all(|h| h.starts_with("Widen the track to ")),
        "a track that reads too high is widened: {hints:?}"
    );
    let before = widths(&s);

    let answer = run(&mut s, "impedance.apply_width", json!({"net": sig}))?;
    assert_eq!(
        answer["result"]["changed"].as_array().map(Vec::len),
        Some(2),
        "{answer}"
    );
    assert!(findings(&s).is_empty(), "the finding is gone");

    s.undo().map_err(|e| e.to_string())?;
    assert_eq!(widths(&s), before, "one undo restores every width");
    Ok(())
}

#[test]
fn apply_width_refuses_a_pair_net() -> Result<(), String> {
    let (mut s, sig) = board_with_a_narrow_net()?;
    let other = id(&run(&mut s, "net.create", json!({"name": "SIG_N"}))?)?;
    run(
        &mut s,
        "board.set_diffpair",
        json!({"name": "USB", "net_p": sig, "net_n": other, "gap": 0.2}),
    )?;
    refused(&mut s, sig, "gap change")
}

#[test]
fn apply_width_refuses_a_net_without_a_target() -> Result<(), String> {
    let mut s = Session::default();
    let net = id(&run(&mut s, "net.create", json!({"name": "PLAIN"}))?)?;
    track(&mut s, net, 0.25, 10.0)?;
    refused(&mut s, net, "no impedance target")?;
    refused(&mut s, net + 1000, "not found")
}
