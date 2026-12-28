//! The pause and resume patch of the vendored engine: sliced runs against unsliced ones,
//! and a source changed at a pause.
//!
//! # Dependencies
//! - vendor/dune-core/pause-resume.patch

use dune_core::{Circuit, Options, TranSession};

/// name, netlist, net, longest step, end, voltage scale
type Case = (&'static str, &'static str, &'static str, f64, f64, f64);

const CASES: [Case; 5] = [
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

fn load(deck: &str) -> Result<Circuit, String> {
    let parsed = dune_netlist::parse_str("deck.cir", deck);
    if !parsed.is_clean() {
        return Err(format!("{:?}", parsed.diags));
    }
    let (circuit, _) = Circuit::from_netlist(&parsed.netlist).map_err(|e| e.to_string())?;
    Ok(circuit)
}

fn session(deck: &str, step: f64, end: f64) -> Result<TranSession, String> {
    load(deck)?
        .tran_session(&Options::default(), step, end, Some(step))
        .map_err(|e| e.to_string())
}

/// The unsliced run as (time, volts).
fn plain(deck: &str, net: &str, step: f64, end: f64) -> Result<Vec<(f64, f64)>, String> {
    let run = load(deck)?
        .tran(&Options::default(), step, end, 0.0, Some(step), false)
        .map_err(|e| e.to_string())?;
    let column = |name: String| {
        run.solution
            .column(&name)
            .map(<[f64]>::to_vec)
            .ok_or(format!("no column {name}"))
    };
    let time = column("time".to_string())?;
    let volts = column(format!("v({net})"))?;
    Ok(time.into_iter().zip(volts).collect())
}

fn at(trace: &[(f64, f64)], t: f64) -> Result<f64, String> {
    let k = trace.partition_point(|p| p.0 < t);
    let &(t1, v1) = trace.get(k).or(trace.last()).ok_or("empty trace")?;
    let &(t0, v0) = trace.get(k.saturating_sub(1)).ok_or("empty trace")?;
    Ok(if t1 > t0 {
        v0 + (v1 - v0) * (t - t0) / (t1 - t0)
    } else {
        v1
    })
}

/// The largest difference from the unsliced run when advancing in `slices` equal parts.
fn worst(case: Case, slices: u32) -> Result<f64, String> {
    let (_, deck, net, step, end, _) = case;
    let whole = plain(deck, net, step, end)?;
    let mut run = session(deck, step, end)?;
    let mut worst = 0.0_f64;
    for k in 1..=slices {
        let t = end * f64::from(k) / f64::from(slices);
        run.advance_to(t).map_err(|e| e.to_string())?;
        let v = run.voltage(net).ok_or("no net")?;
        worst = worst.max((v - at(&whole, t)?).abs());
    }
    Ok(worst)
}

#[test]
fn one_slice_to_the_end_is_the_unsliced_run_bit_for_bit() -> Result<(), String> {
    for (name, deck, net, step, end, _) in CASES {
        let whole = plain(deck, net, step, end)?;
        let mut run = session(deck, step, end)?;
        run.advance_to(end).map_err(|e| e.to_string())?;
        let got = run.take_points(&[net]);
        if got.len() != whole.len() {
            return Err(format!("{name}: {} points, {}", got.len(), whole.len()));
        }
        for (k, ((t, v), (want_t, want_v))) in got.iter().zip(&whole).enumerate() {
            let v = v.first().copied().unwrap_or(f64::NAN);
            if t.to_bits() != want_t.to_bits() || v.to_bits() != want_v.to_bits() {
                return Err(format!("{name} point {k}: {t} {v}, {want_t} {want_v}"));
            }
        }
    }
    Ok(())
}

/// Sliced runs stay within 0.2 percent of the circuit's voltage scale.
#[test]
fn sliced_runs_stay_close_to_the_unsliced_run() -> Result<(), String> {
    for case in CASES {
        for slices in [1, 7, 100, 1000] {
            let off = worst(case, slices)?;
            if off > 2e-3 * case.5 {
                return Err(format!("{} in {slices} slices: off by {off} V", case.0));
            }
        }
    }
    Ok(())
}

/// Slices shorter than the longest step, as a co-simulation asks for.
#[test]
fn many_slices_shorter_than_the_step_stay_close() -> Result<(), String> {
    let (name, deck, net, step, _, scale) = CASES[0];
    let off = worst((name, deck, net, step, 1e-2, scale), 20_000)?;
    if off <= 1e-2 {
        Ok(())
    } else {
        Err(format!("off by {off} V"))
    }
}

/// A held source drops its waveform, and the change shows from the pause on.
#[test]
fn a_source_changed_at_a_pause_drops_its_waveform() -> Result<(), String> {
    let mut run = session(
        "w\nV1 a 0 PULSE(0 5 0 1u 1u 10u 20u)\nR1 a 0 1k\n.end\n",
        1e-6,
        1e-4,
    )?;
    run.advance_to(5e-6).map_err(|e| e.to_string())?;
    run.set_source("V1", 2.0).map_err(|e| e.to_string())?;
    run.advance_to(65e-6).map_err(|e| e.to_string())?;
    let v = run.voltage("a").ok_or("no net")?;
    if (v - 2.0).abs() <= 1e-9 {
        Ok(())
    } else {
        Err(format!("{v}"))
    }
}
