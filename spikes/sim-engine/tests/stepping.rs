//! Criterion 4: advance to a picosecond time, change a source, read nets,
//! continue.
#![cfg(not(target_arch = "wasm32"))]

use sim_engine_trial::{Engine, Stepping, Trace, dune::Dune, seconds, sindr_engine::Sindr};

const MS: u64 = 1_000_000_000;

/// (name, deck, net, step, stop, voltage scale)
const CIRCUITS: [(&str, &str, &str, f64, f64, f64); 5] = [
    (
        "rc",
        "rc\nV1 1 0 PULSE(0 5 0 1u 1u 1 2)\nR1 1 2 1k\nC1 2 0 1u\n.end\n",
        "2",
        1e-5,
        5e-3,
        5.0,
    ),
    (
        "lc",
        "lc\nV1 1 0 PULSE(0 1 0 1n 1n 1 2)\nL1 1 2 1m\nC1 2 0 1u\n.end\n",
        "2",
        1e-6,
        2e-3,
        1.0,
    ),
    (
        "rlc",
        "rlc\nV1 1 0 PULSE(0 1 0 1n 1n 1 2)\nR1 1 2 1\nL1 2 3 1m\nC1 3 0 1u\n.end\n",
        "3",
        1e-6,
        2e-3,
        1.0,
    ),
    (
        "rectifier",
        "rect\nV1 a 0 SIN(0 5 1k)\nD1 a out DM\nR1 out 0 10k\nC1 out 0 1u\n.model DM D(IS=4n N=1.9 RS=0.6 CJO=4p)\n.end\n",
        "out",
        2e-6,
        5e-3,
        5.0,
    ),
    (
        "amplifier",
        "amp\nVCC vcc 0 10\nVIN in 0 SIN(0 0.02 1k)\nC1 in b 1u\nR1 vcc b 100k\nR2 b 0 22k\nRC vcc c 4.7k\nRE e 0 1k\nQ1 c b e QM\n.model QM NPN(IS=1e-14 BF=200)\n.end\n",
        "c",
        2e-6,
        4e-3,
        1.0,
    ),
];

/// Advance in `n` equal slices, reading `net` at each, and return the largest
/// difference from the unsliced trace.
fn worst(s: &mut dyn Stepping, whole: &Trace, net: &str, stop: f64, n: u64) -> Result<f64, String> {
    let stop_ps = (stop * 1e12).round() as u64;
    let mut worst = 0.0_f64;
    for k in 1..=n {
        let ps = stop_ps * k / n;
        s.advance_to(ps)?;
        assert!(
            (s.time() - seconds(ps)).abs() <= 1e-9,
            "stopped at {}",
            s.time()
        );
        let v = s.volts(net).ok_or("no net")?;
        worst = worst.max((v - whole.at(seconds(ps))).abs());
    }
    Ok(worst)
}

fn sliced<E: Engine>(slices: u64) -> Result<(), String> {
    let mut failures = Vec::new();
    for (name, deck, net, step, stop, scale) in CIRCUITS {
        let outcome = (|| {
            let whole = E::tran(deck, step, stop, net)?;
            let mut s = E::session(deck, step, stop)?;
            worst(s.as_mut(), &whole, net, stop, slices)
        })();
        match outcome {
            Ok(off) => {
                println!(
                    "{} {name} in {slices} slices: worst {off:.3e} V of {scale} V",
                    E::NAME
                );
                if off > 2e-3 * scale {
                    failures.push(format!("{name}: {off}"));
                }
            }
            Err(e) => failures.push(format!("{name}: {e}")),
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

/// Slices shorter than the largest step, as a co-simulation would ask for.
fn many_short_slices<E: Engine>() -> Result<(), String> {
    let (_, deck, net, _, _, _) = CIRCUITS[0];
    let whole = E::tran(deck, 1e-5, 1e-2, net)?;
    let mut s = E::session(deck, 1e-5, 1e-2)?;
    let off = worst(s.as_mut(), &whole, net, 1e-2, 20_000)?;
    println!("{} 20000 slices of 500 ns: worst {off:.3e} V", E::NAME);
    assert!(off <= 1e-2, "{off}");
    Ok(())
}

fn near(what: &str, got: Option<f64>, want: f64, tolerance: f64) -> Result<(), String> {
    let got = got.ok_or("no value")?;
    println!(
        "{what}: got {got:.9}, wanted {want:.9}, off by {:.3e}",
        got - want
    );
    if (got - want).abs() <= tolerance {
        Ok(())
    } else {
        Err(format!("{what}: {got}, wanted {want}"))
    }
}

/// 1k into 1 uF, tau 1 ms. Low until 1 ms, 5 V until 2 ms, then low.
fn changed_source<E: Engine>() -> Result<(), String> {
    let deck = "pin\nVPIN pin 0 0\nR1 pin out 1k\nC1 out 0 1u\n.end\n";
    let e = (-1.0f64).exp();
    let half_at = MS + 693_147_181;
    let mut s = E::session(deck, 1e-6, 4e-3)?;
    s.advance_to(MS)?;
    near("before the change", s.volts("out"), 0.0, 1e-9)?;
    s.set_source("VPIN", 5.0)?;
    s.advance_to(half_at)?;
    near("half the rail at 1 ms + RC ln 2", s.volts("out"), 2.5, 1e-3)?;
    s.advance_to(2 * MS)?;
    near("one tau after", s.volts("out"), 5.0 * (1.0 - e), 1e-3)?;
    near("the source net", s.volts("pin"), 5.0, 1e-9)?;
    s.set_source("VPIN", 0.0)?;
    s.advance_to(3 * MS)?;
    near(
        "one tau after release",
        s.volts("out"),
        5.0 * (1.0 - e) * e,
        1e-3,
    )
}

/// A current source, an inductor, and a source that had a waveform.
fn other_changes<E: Engine>() -> Result<(), String> {
    let mut s = E::session("i\nI1 0 a 1m\nR1 a 0 1k\n.end\n", 1e-6, 1e-3)?;
    s.advance_to(100_000_000)?;
    near("current source before", s.volts("a"), 1.0, 1e-9)?;
    s.set_source("I1", 3e-3)?;
    s.advance_to(200_000_000)?;
    near("current source after", s.volts("a"), 3.0, 1e-9)?;

    // 1 H and 1k: tau 1 ms; the voltage on the inductor is 10 exp(-t/tau).
    let mut s = E::session("lr\nV1 a 0 0\nR1 a b 1k\nL1 b 0 1\n.end\n", 1e-6, 2e-3)?;
    s.advance_to(MS / 2)?;
    s.set_source("V1", 10.0)?;
    s.advance_to(MS / 2 + MS)?;
    near(
        "inductor one tau after",
        s.volts("b"),
        10.0 * (-1.0f64).exp(),
        1e-2,
    )?;

    let mut s = E::session(
        "w\nV1 a 0 PULSE(0 5 0 1u 1u 10u 20u)\nR1 a 0 1k\n.end\n",
        1e-6,
        1e-4,
    )?;
    s.advance_to(5_000_000)?;
    s.set_source("V1", 2.0)?;
    s.advance_to(65_000_000)?;
    near("a held source drops its waveform", s.volts("a"), 2.0, 1e-9)
}

fn misuse<E: Engine>() -> Result<(), String> {
    let mut s = E::session(CIRCUITS[0].1, 1e-5, 5e-3)?;
    s.advance_to(MS)?;
    for (what, result) in [
        ("back in time", s.advance_to(MS / 2)),
        ("past the end", s.advance_to(6 * MS)),
        ("not a source", s.set_source("R1", 1.0)),
        ("no such source", s.set_source("V9", 1.0)),
        ("not finite", s.set_source("V1", f64::NAN)),
    ] {
        println!("{} {what}: {result:?}", E::NAME);
    }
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
both!(many_short_slices changed_source other_changes misuse);

#[test]
fn dune_sliced_matches_unsliced() -> Result<(), String> {
    [1, 7, 100, 1000].into_iter().try_for_each(sliced::<Dune>)
}

#[test]
fn sindr_sliced_matches_unsliced() -> Result<(), String> {
    [1, 7, 100, 1000].into_iter().try_for_each(sliced::<Sindr>)
}

/// One slice up to the end must be the unsliced run, bit for bit.
#[test]
fn dune_one_slice_is_the_plain_run() -> Result<(), String> {
    use sim_engine_trial::dune::load;
    for (name, deck, net, step, stop, _) in CIRCUITS {
        let whole = Dune::tran(deck, step, stop, net)?;
        let mut s = load(deck, &[])?
            .tran_session(&Default::default(), step, stop, Some(step))
            .map_err(|e| e.to_string())?;
        s.advance_to(stop).map_err(|e| e.to_string())?;
        let got = s.take_trace(net);
        assert_eq!(got.len(), whole.time.len(), "{name}");
        for (k, (t, v)) in got.into_iter().enumerate() {
            assert_eq!(t.to_bits(), whole.time[k].to_bits(), "{name} time {k}");
            assert_eq!(v.to_bits(), whole.volts[k].to_bits(), "{name} value {k}");
        }
    }
    Ok(())
}

/// The closest two times a session tells apart.
#[test]
fn dune_time_resolution() -> Result<(), String> {
    use sim_engine_trial::dune::load;
    for step in [1e-9, 1e-6, 1e-3] {
        let s = load(CIRCUITS[0].1, &[])?
            .tran_session(&Default::default(), step, step * 1000.0, Some(step))
            .map_err(|e| e.to_string())?;
        println!("largest step {step:e} s: resolution {:e} s", s.resolution());
    }
    Ok(())
}
