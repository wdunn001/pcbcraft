//! Scope command skeleton tests for SIM-3-16 and SIM-3-17.

use pcbcraft_engine::{Error, Session};
use serde_json::json;

#[test]
#[ignore = "built in SIM-3-16, #539"]
fn scope_configure_refuses_bad_scale() -> Result<(), Error> {
    let mut session = Session::default();
    session.execute(
        "scope.configure",
        json!({
            "channels":[{"index":0,"enabled":true,"volts_per_div":0.5,"offset_volts":0.0,"coupling":"dc"}],
            "timebase":{"seconds_per_div":1e-3,"visible_columns":1000,"sample_count":1024}
        }),
        None,
    )?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-16, #539"]
fn scope_measure_rc_fixture() -> Result<(), Error> {
    let mut session = Session::default();
    session.execute(
        "scope.measure",
        json!({"channel":0,"measurements":["vpp","rms","rise_time"]}),
        None,
    )?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-17, #540"]
fn probe_reads_mid_net() -> Result<(), Error> {
    let mut session = Session::default();
    session.execute("net.create", json!({"name":"MID"}), None)?;
    let net = session
        .project
        .nets
        .iter()
        .find(|n| n.name == "MID")
        .map(|n| n.id)
        .ok_or_else(|| Error::Invalid("missing net MID".into()))?;
    session.execute("scope.probe_set", json!({"channel":0,"net":net}), None)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-17, #540"]
fn probe_roundtrips_in_project() -> Result<(), Error> {
    let mut session = Session::default();
    session.execute("net.create", json!({"name":"MID"}), None)?;
    let net = session
        .project
        .nets
        .iter()
        .find(|n| n.name == "MID")
        .map(|n| n.id)
        .ok_or_else(|| Error::Invalid("missing net MID".into()))?;
    session.execute("scope.probe_set", json!({"channel":0,"net":net}), None)?;
    session.execute("scope.probe_clear", json!({"channel":0}), None)?;
    Ok(())
}
