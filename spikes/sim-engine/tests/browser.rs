//! Criterion 2: a transient, sliced, inside a headless browser.
#![cfg(target_arch = "wasm32")]

use sim_engine_trial::{Engine, dune::Dune, sindr_engine::Sindr};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

fn pin<E: Engine>() -> Result<(), String> {
    let mut s = E::session(
        "pin\nVPIN pin 0 0\nR1 pin out 1k\nC1 out 0 1u\n.end\n",
        1e-6,
        4e-3,
    )?;
    s.advance_to(1_000_000_000)?;
    s.set_source("VPIN", 5.0)?;
    s.advance_to(2_000_000_000)?;
    let got = s.volts("out").ok_or("no net")?;
    let want = 5.0 * (1.0 - (-1.0f64).exp());
    assert!((got - want).abs() < 1e-3, "{}: {got}", E::NAME);
    let lc = E::tran(
        "lc\nV1 1 0 PULSE(0 1 0 1n 1n 1 2)\nL1 1 2 1m\nC1 2 0 1u\n.end\n",
        1e-6,
        1e-3,
        "2",
    )?;
    assert!(lc.time.len() > 1000, "{}", lc.time.len());
    Ok(())
}

#[wasm_bindgen_test]
fn dune_runs_in_the_browser() -> Result<(), String> {
    pin::<Dune>()
}

#[wasm_bindgen_test]
fn sindr_runs_in_the_browser() -> Result<(), String> {
    pin::<Sindr>()
}
