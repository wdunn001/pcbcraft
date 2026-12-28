//! The simulation engine runs as wasm: a sliced transient with a source changed at a pause.
//! Run with `cargo xtask sim-wasm`.
#![cfg(target_arch = "wasm32")]

use pcbcraft_sim::{Dune, Element, Netlist, Simulator};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn a_sliced_transient_runs_as_wasm() -> Result<(), String> {
    let mut net = Netlist::new(3)?;
    net.add(Element::VoltageSource {
        name: "PIN".to_string(),
        plus: 1,
        minus: 0,
        volts: 0.0,
    })?;
    net.add(Element::Resistor {
        name: "R1".to_string(),
        a: 1,
        b: 2,
        ohms: 1000.0,
    })?;
    net.add(Element::Capacitor {
        name: "C1".to_string(),
        a: 2,
        b: 0,
        farads: 1e-6,
    })?;
    let mut run = Dune
        .transient(&net, 1_000_000, 4_000_000_000)
        .map_err(|e| e.to_string())?;
    run.advance_to(1_000_000_000).map_err(|e| e.to_string())?;
    run.set_source("PIN", 5.0).map_err(|e| e.to_string())?;
    run.advance_to(2_000_000_000).map_err(|e| e.to_string())?;
    let got = run.node_volts(2).ok_or("no node 2")?;
    let want = 5.0 * (1.0 - (-1.0f64).exp());
    if (got - want).abs() < 1e-3 {
        Ok(())
    } else {
        Err(format!("{got}, wanted {want}"))
    }
}
