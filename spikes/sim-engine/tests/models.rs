//! Criterion 3: five model files written in the style part makers publish.
#![cfg(not(target_arch = "wasm32"))]

use sim_engine_trial::{Engine, dune, dune::Dune, sindr_engine, sindr_engine::Sindr};
use std::collections::BTreeMap;

const DIODE: (&str, &str, &str) = (
    "diode",
    include_str!("../models/diode.lib"),
    "V1 in 0 5\nR1 in a 1k\nD1 a 0 DXT4148\n",
);
const BJT: (&str, &str, &str) = (
    "bjt",
    include_str!("../models/bjt.lib"),
    "V1 vcc 0 10\nRB vcc b 1MEG\nRC vcc c 1k\nQ1 c b 0 QXT3904\n",
);
const MOSFET: (&str, &str, &str) = (
    "mosfet",
    include_str!("../models/mosfet.lib"),
    "V1 vcc 0 5\nVG g 0 5\nVOFF goff 0 0\nR1 vcc d 100\nR2 vcc doff 100\nX1 d g 0 MXT7000\nX2 doff goff 0 MXT7000\n",
);
const OPAMP: (&str, &str, &str) = (
    "opamp",
    include_str!("../models/opamp.lib"),
    "VP p 0 12\nVN n 0 -12\nVIN in 0 0.1\nX1 in fb p n out OPXT358\nRF out fb 9k\nRG fb 0 1k\nRL out 0 10k\n",
);
const REGULATOR: (&str, &str, &str) = (
    "regulator",
    include_str!("../models/regulator.lib"),
    "V1 in 0 9\nV2 low 0 6\nX1 in 0 out VRXT7805\nR1 out 0 100\nX2 low 0 sag VRXT7805\nR2 sag 0 100\n",
);

/// The two that use dialect forms, rewritten to what a translator would emit.
const OPAMP_PLAIN: &str = include_str!("../models/opamp_plain.lib");
const REGULATOR_PLAIN: &str = include_str!("../models/regulator_plain.lib");

#[test]
fn dune_opamp_rewritten() -> Result<(), String> {
    run::<Dune>((OPAMP.0, OPAMP_PLAIN, OPAMP.2))
}

#[test]
fn dune_regulator_rewritten() -> Result<(), String> {
    run::<Dune>((REGULATOR.0, REGULATOR_PLAIN, REGULATOR.2))
}

/// One dialect form at a time, to name what each engine cannot read.
#[test]
fn dialect_forms() {
    let sources = "forms\nVA a 0 6\nVB b 0 2\nRA a 0 1k\nRB b 0 1k\n";
    for (what, card, want) in [
        ("E POLY(2)", "E1 o 0 POLY(2) a 0 b 0 0 0.5 0.5\n", 4.0),
        ("E VALUE=", "E1 o 0 VALUE={V(a)-V(b)}\n", 4.0),
        ("G VALUE=", "G1 0 o VALUE={(V(a)-V(b))/1k}\n", 4.0),
        ("E TABLE", "E1 o 0 TABLE {V(a)-V(b)} = (0,0) (10,10)\n", 4.0),
        ("B source", "B1 o 0 V=v(a)-v(b)\n", 4.0),
        (
            "B source min max",
            "B1 o 0 V=max(0, min(v(a)-v(b), 3))\n",
            3.0,
        ),
        (
            "subckt PARAMS:",
            "X1 a o half PARAMS: K=2\n.subckt half in out PARAMS: K=1\nE1 out 0 in 0 {K/3}\n.ends\n",
            4.0,
        ),
    ] {
        let text = format!("{sources}{card}RO o 0 1k\n.end\n");
        println!("{what}, wanted {want}");
        println!("  dune  {:?}", Dune::op(&text).map(|v| v.get("o").copied()));
        println!(
            "  sindr {:?}",
            Sindr::op(&text).map(|v| v.get("o").copied())
        );
    }
}

fn deck(case: (&str, &str, &str)) -> String {
    format!("{}\n{}\n{}.end\n", case.0, case.1, case.2)
}

/// Hand checks on the operating point.
fn check(name: &str, v: &BTreeMap<String, f64>) -> Result<(), String> {
    let between = |net: &str, low: f64, high: f64| {
        let got = *v.get(net).ok_or_else(|| format!("no net {net}: {v:?}"))?;
        println!("  {name} v({net}) = {got:.6}");
        if got >= low && got <= high {
            Ok(())
        } else {
            Err(format!("{net} is {got}, wanted {low} to {high}"))
        }
    };
    match name {
        "diode" => {
            between("a", 0.5, 0.8)?;
            // Shockley with series resistance at 27 C.
            let vf = v["a"];
            let amps = (5.0 - vf) / 1000.0;
            let by_hand = 1.906 * 0.025_864_9 * (amps / 4.35e-9 + 1.0).ln() + amps * 0.6458;
            println!("  diode by hand {by_hand:.6}");
            if (vf - by_hand).abs() < 2e-3 {
                Ok(())
            } else {
                Err(format!("{vf} against {by_hand}"))
            }
        }
        "bjt" => between("b", 0.55, 0.75).and_then(|()| between("c", 4.0, 9.0)),
        "mosfet" => between("d", 0.0, 1.5).and_then(|()| between("doff", 4.99, 5.001)),
        // Gain 10 of 0.1 V; bias current into 900 ohm adds under 1 mV.
        "opamp" => between("out", 0.99, 1.01),
        _ => between("out", 4.95, 5.01).and_then(|()| between("sag", 3.95, 4.01)),
    }
}

fn run<E: Engine>(case: (&str, &str, &str)) -> Result<(), String> {
    check(case.0, &E::op(&deck(case))?)
}

macro_rules! models {
    ($($name:ident $case:ident)*) => {$(
        mod $name {
            use super::*;
            #[test]
            fn dune() -> Result<(), String> { run::<Dune>($case) }
            #[test]
            fn sindr() -> Result<(), String> { run::<Sindr>($case) }
        }
    )*};
}
models!(diode DIODE bjt BJT mosfet MOSFET opamp OPAMP regulator REGULATOR);

/// A transient of each, so a loaded model is also integrated.
#[test]
fn transient_of_each_model() {
    for case in [DIODE, BJT, MOSFET, OPAMP, REGULATOR] {
        let net = case.2.split_whitespace().nth(1).unwrap_or("in");
        let text = deck(case);
        for (engine, result) in [
            ("dune", Dune::tran(&text, 1e-7, 2e-5, net)),
            ("sindr", Sindr::tran(&text, 1e-7, 2e-5, net)),
        ] {
            println!("{engine} {}: {:?}", case.0, result.map(|t| t.time.len()));
        }
    }
}

/// Minimal BSIM3 and BSIM4 cards: on pulls the drain down, off leaves it at
/// the rail. Without the `bsim` feature the refusal names it.
#[test]
fn bsim_levels() -> Result<(), String> {
    for (level, version) in [(8, "3.3.0"), (14, "4.8.3")] {
        let text = format!(
            "bsim\nV1 vcc 0 1.8\nVG g 0 1.8\nR1 vcc d 10k\nR2 vcc off 10k\nM1 d g 0 0 NM W=10u L=0.2u\nM2 off 0 0 0 NM W=10u L=0.2u\n.model NM NMOS(LEVEL={level} VERSION={version} VTH0=0.5)\n.end\n"
        );
        let result = Dune::op(&text);
        println!(
            "level {level}: {:?}",
            result.as_ref().map(|v| (v.get("d"), v.get("off")))
        );
        println!(
            "  sindr: {:?}",
            Sindr::op(&text).map(|v| v.get("d").copied())
        );
        if cfg!(feature = "bsim") {
            let v = result?;
            if !(v["d"] < 0.5 && v["off"] > 1.7) {
                return Err(format!("level {level}: {} and {}", v["d"], v["off"]));
            }
        } else {
            let why = result.err().ok_or("loaded without the feature")?;
            if !why.contains("not available in this build") {
                return Err(why);
            }
        }
    }
    Ok(())
}

/// The model file arrives from memory through the include hook.
#[test]
fn dune_loads_an_include_from_memory() -> Result<(), String> {
    let text = "inc\n.include diode.lib\nV1 in 0 5\nR1 in a 1k\nD1 a 0 DXT4148\n.end\n";
    dune::load(text, &[("diode.lib", DIODE.1)]).map(|_| ())
}

/// What sindr skips when told to carry on past what it cannot read.
#[test]
fn sindr_lenient_warnings() {
    for case in [DIODE, BJT, MOSFET, OPAMP, REGULATOR] {
        match sindr_engine::load(&deck(case), false) {
            Ok(parsed) => {
                let op = parsed.solver().op(&parsed.circuit);
                println!(
                    "{}: {} warnings, {:?}",
                    case.0,
                    parsed.warnings.len(),
                    op.map(|o| o.node_voltages)
                );
            }
            Err(e) => println!("{}: {e}", case.0),
        }
    }
}
