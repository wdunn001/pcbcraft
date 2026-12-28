//! Model files written by us in the style part makers publish, read by the engine's netlist
//! reader. Two use dialect forms it refuses; their rewritten forms are what a translator
//! must produce (#1130).
//!
//! # Rules
//! - Expected values come from the reference simulator, release 47, run once with tight
//!   settings. The rewritten files gave the same values there as the originals.
//! - A node voltage may differ by 50 uV plus ten parts in a million: the two programs use
//!   physical constants of different dates. A tolerance is never widened to make a run pass.

use dune_core::{Circuit, Options};
use dune_netlist::deck::IncludeLoader;
use std::path::Path;

const DIODE: &str = include_str!("fixtures/models/diode.lib");
const DIODE_USE: &str = "V1 in 0 5\nR1 in a 1k\nD1 a 0 DXT4148\n";
const BJT: &str = include_str!("fixtures/models/bjt.lib");
const MOSFET: &str = include_str!("fixtures/models/mosfet.lib");
const OPAMP: &str = include_str!("fixtures/models/opamp.lib");
const OPAMP_PLAIN: &str = include_str!("fixtures/models/opamp_plain.lib");
const OPAMP_USE: &str = "VP p 0 12\nVN n 0 -12\nVIN in 0 0.1\nX1 in fb p n out OPXT358\nRF out fb 9k\nRG fb 0 1k\nRL out 0 10k\n";
const REGULATOR: &str = include_str!("fixtures/models/regulator.lib");
const REGULATOR_PLAIN: &str = include_str!("fixtures/models/regulator_plain.lib");
const REGULATOR_USE: &str = "V1 in 0 9\nV2 low 0 6\nX1 in 0 out VRXT7805\nR1 out 0 100\nX2 low 0 sag VRXT7805\nR2 sag 0 100\n";

/// Include files held in memory, as a file provider would hand them over.
struct Memory<'a>(&'a str, &'a str);

impl IncludeLoader for Memory<'_> {
    fn load(&mut self, path: &Path, _limit: u64) -> Result<String, String> {
        if path.file_name().is_some_and(|n| n == self.0) {
            Ok(self.1.to_string())
        } else {
            Err(format!("no file {}", path.display()))
        }
    }
}

fn load(deck: &str, files: &mut Memory) -> Result<Circuit, String> {
    let parsed = dune_netlist::parse_with_loader(Path::new("deck.cir"), deck.to_string(), files);
    if !parsed.is_clean() {
        return Err(format!("{:?}", parsed.diags));
    }
    let (circuit, _) = Circuit::from_netlist(&parsed.netlist).map_err(|e| e.to_string())?;
    Ok(circuit)
}

/// Settings tight enough that the solver's own error is far below the tolerance.
fn tight() -> Options {
    Options {
        reltol: 1e-6,
        vntol: 1e-9,
        abstol: 1e-15,
        chgtol: 1e-17,
        ..Options::default()
    }
}

/// The operating point of `body`, as a lookup of net voltages.
fn solve(body: &str) -> Result<impl Fn(&str) -> Result<f64, String> + use<>, String> {
    let deck = format!("models\n{body}\n.end\n");
    let solved = load(&deck, &mut Memory("", ""))?
        .op(&tight())
        .map_err(|e| e.to_string())?;
    Ok(move |net: &str| {
        solved
            .solution
            .column(&format!("v({net})"))
            .and_then(|c| c.first().copied())
            .ok_or_else(|| format!("no net {net}"))
    })
}

/// A node voltage against its reference value.
fn near(what: &str, got: f64, want: f64) -> Result<(), String> {
    if (got - want).abs() <= 50e-6 + 1e-5 * want.abs() {
        Ok(())
    } else {
        Err(format!("{what} is {got}, wanted {want}"))
    }
}

#[test]
fn diode_model_matches_the_reference() -> Result<(), String> {
    let v = solve(&format!("{DIODE}\n{DIODE_USE}"))?;
    near("anode", v("a")?, 0.683_491_0)
}

#[test]
fn transistor_model_and_subcircuit_bias() -> Result<(), String> {
    let v = solve(&format!(
        "{BJT}\nV1 vcc 0 10\nRB vcc b 1MEG\nRC vcc c 1k\nQ1 c b 0 QXT3904"
    ))?;
    near("base", v("b")?, 0.672_390_3)?;
    near("collector", v("c")?, 8.586_098)?;
    let v = solve(&format!(
        "{MOSFET}\nV1 vcc 0 5\nVG g 0 5\nVOFF goff 0 0\nR1 vcc d 100\nR2 vcc doff 100\nX1 d g 0 MXT7000\nX2 doff goff 0 MXT7000"
    ))?;
    near("on drain", v("d")?, 0.093_196_5)?;
    near("off drain", v("doff")?, 5.0)
}

/// Gain ten of 0.1 V.
#[test]
fn rewritten_op_amp_has_its_gain() -> Result<(), String> {
    let v = solve(&format!("{OPAMP_PLAIN}\n{OPAMP_USE}"))?;
    near("out", v("out")?, 1.000_078_412)
}

#[test]
fn rewritten_regulator_regulates_and_drops_out() -> Result<(), String> {
    let v = solve(&format!("{REGULATOR_PLAIN}\n{REGULATOR_USE}"))?;
    near("out", v("out")?, 4.997_501_249)?;
    near("sag", v("sag")?, 3.998_001)
}

/// When translation lands these two load and this test changes with it. The refusal must
/// come from reading the file: a circuit that loads and then fails to solve has been misread.
#[test]
fn dialect_forms_are_refused_and_never_dropped() -> Result<(), String> {
    for (form, body) in [
        ("POLY", format!("{OPAMP}\n{OPAMP_USE}")),
        ("VALUE=", format!("{REGULATOR}\n{REGULATOR_USE}")),
    ] {
        let deck = format!("models\n{body}\n.end\n");
        if load(&deck, &mut Memory("", "")).is_ok() {
            return Err(format!("{form} loaded; check what was read"));
        }
    }
    Ok(())
}

/// A gate at half the supply. The on transistor has a reference value. The off transistor
/// has none, so it is held to within 1 mV of the rail.
#[test]
fn modern_transistor_levels_match_the_reference() -> Result<(), String> {
    for (level, version, drain) in [(8, "3.3.0", 1.545_438), (14, "4.8.3", 0.036_500_3)] {
        let v = solve(&format!(
            "V1 vcc 0 1.8\nVG g 0 0.9\nR1 vcc d 10k\nR2 vcc off 10k\nM1 d g 0 0 NM W=10u L=0.2u\nM2 off 0 0 0 NM W=10u L=0.2u\n.model NM NMOS(LEVEL={level} VERSION={version} VTH0=0.5)"
        ))?;
        near(&format!("level {level} drain"), v("d")?, drain)?;
        let off = v("off")?;
        if !(1.799..=1.800_001).contains(&off) {
            return Err(format!("level {level} off drain is {off}"));
        }
    }
    Ok(())
}

#[test]
fn an_include_is_read_from_memory() -> Result<(), String> {
    let deck = format!("inc\n.include diode.lib\n{DIODE_USE}.end\n");
    let solved = load(&deck, &mut Memory("diode.lib", DIODE))?
        .op(&tight())
        .map_err(|e| e.to_string())?;
    let anode = solved
        .solution
        .column("v(a)")
        .and_then(|c| c.first().copied());
    near("anode", anode.ok_or("no net a")?, 0.683_491_0)
}
