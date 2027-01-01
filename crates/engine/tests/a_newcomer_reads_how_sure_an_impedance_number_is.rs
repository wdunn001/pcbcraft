//! Story: a newcomer reads how sure an impedance number is (issue 647).
//!
//! # Dependencies
//! - crates/engine/src/tuning.rs
//! - `net.impedance`
//! - crates/engine/src/tuning.rs
//! - `impedance.calc`
//! - crates/geom/src/impedance.rs (uncertainty constants)

use pcbcraft_engine::{Error, Session};
use pcbcraft_geom::impedance::{
    COUPLED_MICROSTRIP_UNCERTAINTY_PCT, MICROSTRIP_UNCERTAINTY_PCT, STRIPLINE_UNCERTAINTY_PCT,
};
use serde_json::{Value, json};

fn id_of(out: &Value) -> Result<u64, Error> {
    out["result"]["id"]
        .as_u64()
        .ok_or_else(|| Error::Invalid("missing net id in command result".into()))
}

#[test]
fn a_newcomer_reads_how_sure_an_impedance_number_is() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute(
        "board.set_stackup",
        json!({"thickness": 1.6, "er": 4.5}),
        None,
    )?;

    let net_p = id_of(&s.execute("net.create", json!({"name": "D_P"}), None)?)?;
    let net_n = id_of(&s.execute("net.create", json!({"name": "D_N"}), None)?)?;
    s.execute(
        "track.add",
        json!({"net": net_p, "layer": "F.Cu", "start": {"x": 10.0, "y": 20.0}, "end": {"x": 40.0, "y": 20.0}, "width": 0.3}),
        None,
    )?;
    s.execute(
        "track.add",
        json!({"net": net_n, "layer": "F.Cu", "start": {"x": 10.0, "y": 20.6}, "end": {"x": 40.0, "y": 20.6}, "width": 0.3}),
        None,
    )?;
    s.execute(
        "board.set_diffpair",
        json!({"name": "USB", "net_p": net_p, "net_n": net_n, "gap": 0.3}),
        None,
    )?;

    let net_out = s.execute("net.impedance", json!({"net": net_p}), None)?;
    let rows = net_out["result"]["rows"]
        .as_array()
        .ok_or_else(|| Error::Invalid("net.impedance did not return a rows array".into()))?;
    assert_eq!(
        rows.len(),
        1,
        "expected one impedance row for the requested net"
    );

    let row = &rows[0];
    assert_eq!(
        row["method"].as_str(),
        Some("hammerstad-microstrip"),
        "single-ended net impedance row should state the hammerstad-microstrip method"
    );
    assert_eq!(
        row["uncertainty_pct"].as_f64(),
        Some(MICROSTRIP_UNCERTAINTY_PCT),
        "single-ended net impedance row should report the microstrip uncertainty percentage"
    );

    let diff = &row["diff"];
    assert_eq!(
        diff["method"].as_str(),
        Some("hammerstad-coupled"),
        "differential impedance block should state the hammerstad-coupled method"
    );
    assert_eq!(
        diff["uncertainty_pct"].as_f64(),
        Some(COUPLED_MICROSTRIP_UNCERTAINTY_PCT),
        "differential impedance block should report the coupled microstrip uncertainty percentage"
    );

    let microstrip = s.execute(
        "impedance.calc",
        json!({"geometry": "microstrip", "width": 1.6, "height": 1.6, "er": 4.5}),
        None,
    )?["result"]
        .clone();
    assert_eq!(
        microstrip["method"].as_str(),
        Some("hammerstad-microstrip"),
        "microstrip calc result should state the hammerstad-microstrip method"
    );
    assert_eq!(
        microstrip["uncertainty_pct"].as_f64(),
        Some(MICROSTRIP_UNCERTAINTY_PCT),
        "microstrip calc result should report the microstrip uncertainty percentage"
    );

    let coupled = s.execute(
        "impedance.calc",
        json!({"geometry": "coupled", "width": 0.8, "gap": 0.8, "height": 1.6, "er": 4.5}),
        None,
    )?["result"]
        .clone();
    assert_eq!(
        coupled["method"].as_str(),
        Some("hammerstad-coupled"),
        "coupled calc result should state the hammerstad-coupled method"
    );
    assert_eq!(
        coupled["uncertainty_pct"].as_f64(),
        Some(COUPLED_MICROSTRIP_UNCERTAINTY_PCT),
        "coupled calc result should report the coupled microstrip uncertainty percentage"
    );

    let stripline = s.execute(
        "impedance.calc",
        json!({"geometry": "stripline", "width": 0.28, "height": 1.68, "er": 4.5}),
        None,
    )?["result"]
        .clone();
    assert_eq!(
        stripline["method"].as_str(),
        Some("zero-thickness-stripline"),
        "stripline calc result should state the zero-thickness-stripline method"
    );
    assert_eq!(
        stripline["uncertainty_pct"].as_f64(),
        Some(STRIPLINE_UNCERTAINTY_PCT),
        "stripline calc result should report the stripline uncertainty percentage"
    );

    Ok(())
}
