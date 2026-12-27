//! The `sim.tran` command on an RC design, built in SIM-0-12.

use pcbcraft_engine::{Error, Session};
use serde_json::{Value, json};

/// 5 V applied at time zero through 1k into 1 uF, as a user would draw it.
fn rc() -> Result<Session, Error> {
    let mut s = Session::default();
    for (reference, x) in [("V1", 0.0), ("R1", 5.0), ("C1", 10.0)] {
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":reference,"position":{"x":x,"y":0.0}}),
            None,
        )?;
    }
    s.execute(
        "netlist.import",
        json!({"nets":[
            {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"C1","pin":"2"}]},
            {"name":"IN","pins":[{"reference":"V1","pin":"1"},{"reference":"R1","pin":"1"}]},
            {"name":"OUT","pins":[{"reference":"R1","pin":"2"},{"reference":"C1","pin":"1"}]},
        ]}),
        None,
    )?;
    for (reference, key, value) in [
        ("V1", "sim.model", "V"),
        ("V1", "sim.value", "5"),
        ("V1", "sim.wave", "step 0 5 0"),
        ("R1", "sim.model", "R"),
        ("R1", "sim.value", "1k"),
        ("C1", "sim.model", "C"),
        ("C1", "sim.value", "1u"),
    ] {
        s.execute(
            "component.field",
            json!({"reference":reference,"key":key,"value":value}),
            None,
        )?;
    }
    Ok(s)
}

fn wave<'a>(answer: &'a Value, id: &str) -> Result<&'a Value, Error> {
    answer["result"]["waves"]
        .as_array()
        .and_then(|list| list.iter().find(|w| w["id"] == id))
        .ok_or_else(|| Error::Invalid(format!("no waveform {id} in {answer}")))
}

#[test]
#[ignore = "built in SIM-0-12, #482"]
fn sim_tran_rc_fixture() -> Result<(), Error> {
    let mut s = rc()?;
    let out = s.execute(
        "sim.tran",
        json!({"t_end":1e-3,"step":1e-5,"probes":["OUT"]}),
        None,
    )?;
    let v = wave(&out, "v:OUT")?;
    let last = v["final"].as_f64().unwrap_or_default();
    assert!((last - 3.151).abs() < 0.01, "v(1 ms) was {last}");
    assert_eq!(v["samples"], 101);
    assert_eq!(out["result"]["steps"], 100);
    assert!(wave(&out, "v:IN").is_err(), "only the probed net was asked");
    Ok(())
}

#[test]
#[ignore = "built in SIM-0-12, #482"]
fn sim_tran_refuses_bad_params() -> Result<(), Error> {
    let mut s = rc()?;
    for (word, params) in [
        ("t_end", json!({"t_end":0,"step":1e-5})),
        ("MAX_STEPS", json!({"t_end":1.0,"step":1e-6})),
        ("NOPE", json!({"t_end":1e-3,"step":1e-5,"probes":["NOPE"]})),
    ] {
        let why = s
            .execute("sim.tran", params, None)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(why.contains(word), "{word}: {why}");
    }
    Ok(())
}

#[test]
#[ignore = "built in SIM-0-12, #482"]
fn sim_tran_does_not_bump_revision() -> Result<(), Error> {
    let mut s = rc()?;
    let revision = s.revision;
    let out = s.execute("sim.tran", json!({"t_end":1e-3,"step":1e-5}), None)?;
    assert_eq!(out["revision"], revision);
    assert_eq!(s.revision, revision);
    Ok(())
}
