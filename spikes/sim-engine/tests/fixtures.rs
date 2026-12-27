//! Criterion 1: the reference values of `crates/sim/tests` (RC, LC, RLC,
//! sources, DC), taken through both engines.
#![cfg(not(target_arch = "wasm32"))]

use sim_engine_trial::{Engine, Trace, dune::Dune, sindr_engine::Sindr};

fn near(what: &str, got: f64, want: f64, tolerance: f64) -> Result<(), String> {
    println!(
        "{what}: got {got:.9}, wanted {want}, off by {:.3e}",
        got - want
    );
    if (got - want).abs() <= tolerance {
        Ok(())
    } else {
        Err(format!("{what}: {got}, wanted {want}"))
    }
}

const RC: &str = "rc\nV1 1 0 PULSE(0 5 0 1p 1p 1 2)\nR1 1 2 1k\nC1 2 0 1u\n.end\n";
const LC: &str = "lc\nV1 1 0 PULSE(0 1 0 1p 1p 1 2)\nL1 1 2 1m\nC1 2 0 1u\n.end\n";
const RLC: &str = "rlc\nV1 1 0 PULSE(0 1 0 1p 1p 1 2)\nR1 1 2 1\nL1 2 3 1m\nC1 3 0 1u\n.end\n";

fn rc<E: Engine>() -> Result<(), String> {
    let v = E::tran(RC, 1e-5, 5e-3, "2")?;
    near("rc 1 ms", v.at(1e-3), 3.160_602_794, 2e-3)?;
    near("rc 5 ms", v.at(5e-3), 4.966_310_265, 2e-3)
}

fn period(v: &Trace) -> Result<f64, String> {
    let rising: Vec<f64> = (1..v.time.len())
        .filter(|&k| v.volts[k - 1] < 1.0 && v.volts[k] >= 1.0)
        .map(|k| {
            let f = (1.0 - v.volts[k - 1]) / (v.volts[k] - v.volts[k - 1]);
            v.time[k - 1] + f * (v.time[k] - v.time[k - 1])
        })
        .collect();
    match rising.as_slice() {
        [a, b, ..] => Ok(b - a),
        _ => Err("fewer than two crossings".into()),
    }
}

fn lc<E: Engine>() -> Result<(), String> {
    let v = E::tran(LC, 1e-6, 1e-3, "2")?;
    near("lc period", period(&v)?, 198.69e-6, 1.9869e-6)
}

fn rlc<E: Engine>() -> Result<(), String> {
    let v = E::tran(RLC, 1e-6, 2.1e-3, "3")?;
    let left = v
        .time
        .iter()
        .zip(&v.volts)
        .filter(|(t, _)| (1.95e-3..=2.05e-3).contains(*t))
        .fold(0.0_f64, |m, (_, v)| m.max((v - 1.0).abs()));
    near(
        "rlc envelope 2 ms",
        left,
        (-1.0f64).exp(),
        0.03 * (-1.0f64).exp(),
    )
}

fn sources<E: Engine>() -> Result<(), String> {
    let sine = E::tran(
        "sine\nV1 a 0 SIN(0 1 1k)\nR1 a 0 1k\n.end\n",
        1e-6,
        1e-3,
        "a",
    )?;
    near("sine quarter", sine.at(250e-6), 1.0, 1e-4)?;
    near("sine half", sine.at(500e-6), 0.0, 1e-4)?;
    let pulse = E::tran(
        "pulse\nV1 a 0 PULSE(0 3.3 0 10n 10n 500n 1u)\nR1 a 0 1k\n.end\n",
        1e-9,
        4e-6,
        "a",
    )?;
    near("pulse midrise", pulse.at(5e-9), 1.65, 1e-3)?;
    near("pulse high", pulse.at(100e-9), 3.3, 1e-9)?;
    near("pulse train midrise", pulse.at(3.005e-6), 1.65, 1e-3)?;
    let pwl = E::tran(
        "pwl\nV1 a 0 PWL(0 0 1m 5)\nR1 a 0 1k\n.end\n",
        1e-5,
        2e-3,
        "a",
    )?;
    near("pwl half", pwl.at(0.5e-3), 2.5, 1e-6)?;
    near("pwl held", pwl.at(1.5e-3), 5.0, 1e-9)
}

fn dc<E: Engine>() -> Result<(), String> {
    let open = E::op("cap\nV1 1 0 10\nR1 1 2 1k\nR2 2 0 1k\nC1 2 0 1u\n.end\n")?;
    let cap = near("capacitor open", open["2"], 5.0, 1e-6);
    let short = E::op("ind\nV1 1 0 10\nL1 1 2 1m\nR1 2 0 1k\n.end\n")?;
    cap.and(near("inductor short", short["2"], 10.0, 1e-6))
}

/// Not asserted: the app keeps its own topology checks and error sentences.
fn refusals<E: Engine>() {
    for (what, deck) in [
        (
            "source and inductor loop",
            "loop\nV1 1 0 1\nL1 1 0 1m\n.end\n",
        ),
        (
            "floating node",
            "float\nV1 1 0 10\nR1 1 0 1k\nC2 1 2 1u\n.end\n",
        ),
        ("zero ohm resistor", "zero\nV1 1 0 1\nR1 1 0 0\n.end\n"),
    ] {
        println!("{} {what}: {:?}", E::NAME, E::op(deck));
    }
}

fn same_bytes<E: Engine>() -> Result<(), String> {
    let bytes = || -> Result<Vec<u64>, String> {
        Ok(E::tran(RC, 1e-5, 1e-3, "2")?
            .volts
            .iter()
            .map(|v| v.to_bits())
            .collect())
    };
    assert!(bytes()? == bytes()?, "two runs differ");
    Ok(())
}

macro_rules! both {
    ($($name:ident)*) => {$(
        mod $name {
            use super::*;
            #[test]
            fn dune() -> Result<(), String> { super::$name::<Dune>() }
            #[test]
            fn sindr() -> Result<(), String> { super::$name::<Sindr>() }
        }
    )*};
}
both!(rc lc rlc sources dc same_bytes);

#[test]
fn what_each_engine_says_about_bad_circuits() {
    refusals::<Dune>();
    refusals::<Sindr>();
}
