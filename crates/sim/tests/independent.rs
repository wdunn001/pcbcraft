//! Compares the simulation engine with numbers from an independent reference
//! simulator. Goldens live under `fixtures/independent/`; they are produced
//! outside CI by `tools/reference/generate.sh`.
//!
//! # Rules
//! - Decks refuse `.control`, shell lines and includes outside `fixtures/models/`.
//! - `deck_sha256` and `numbers_sha256` in each golden must match the files on disk.
//! - Engine compares use the reference simulator profile (`compat=spice3`);
//!   transients on R, L and C also run through the `Simulator` adapter at default
//!   options.

use dune_core::{Circuit, Options};
use dune_netlist::deck::IncludeLoader;
use pcbcraft_sim::{Dune, Element, Netlist, Simulator, SourceWave};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/independent");
const MODELS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/models");
const CASES: &[&str] = &[
    "diode",
    "bjt",
    "common_emitter",
    "mos3",
    "mos8",
    "mos14",
    "opamp",
    "regulator",
    "rc",
    "rlc",
    "lc",
    "rectifier",
];

const PROVENANCE_KEYS: &[&str] = &[
    "simulator_name",
    "simulator_release",
    "command",
    "deck_sha256",
    "numbers_sha256",
];

/// Parsed golden file for one circuit.
#[derive(Clone, Debug)]
struct Golden {
    case: String,
    provenance: HashMap<String, String>,
    fields: HashMap<String, String>,
    kind: String,
    deck_hash: String,
}

/// Include files under `fixtures/models/` only.
struct ModelsDir;

impl IncludeLoader for ModelsDir {
    fn load(&mut self, path: &Path, _limit: u64) -> Result<String, String> {
        if path.components().count() > 1 {
            return Err(format!("include outside models: {}", path.display()));
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("bad include {}", path.display()))?;
        std::fs::read_to_string(Path::new(MODELS).join(name)).map_err(|e| e.to_string())
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Options aligned with release 47 of the reference batch simulator
/// (`compat=spice3`, trapezoidal transient, effective ITL4 100).
fn reference_options_tight() -> Options {
    Options {
        reltol: 1e-6,
        vntol: 1e-9,
        abstol: 1e-15,
        chgtol: 1e-17,
        itl4: 100,
        ..Options::spice3()
    }
}

fn reference_options_default() -> Options {
    Options {
        itl4: 100,
        ..Options::spice3()
    }
}

fn scale_time(word: &str) -> Result<f64, String> {
    let word = word.trim();
    if word.is_empty() {
        return Err("empty time".into());
    }
    let (num, unit) = match word.chars().last().filter(|c| c.is_ascii_alphabetic()) {
        Some(c) => (&word[..word.len() - 1], c),
        None => (word, ' '),
    };
    let value: f64 = num.trim().parse().map_err(|_| format!("bad time {word}"))?;
    let scale = match unit {
        ' ' | 's' => 1.0,
        'n' => 1e-9,
        'u' => 1e-6,
        'm' => 1e-3,
        other => return Err(format!("unknown time unit {other} in {word}")),
    };
    Ok(value * scale)
}

fn near(got: f64, want: f64, abs: f64, rel: f64) -> Result<(), String> {
    let tol = abs + rel * want.abs();
    if (got - want).abs() <= tol {
        Ok(())
    } else {
        Err(format!("got {got}, wanted {want} within {tol}"))
    }
}

fn tol_junction_tight(got: f64, want: f64) -> Result<(), String> {
    near(got, want, 50e-6, 1e-5)
}

fn tol_junction_default(got: f64, want: f64) -> Result<(), String> {
    near(got, want, 2e-6, 2e-3)
}

fn tol_linear_tran_tight(got: f64, want: f64, swing: f64) -> Result<(), String> {
    near(got, want, 1e-4 * swing, 0.0)
}

fn tol_linear_tran_default(got: f64, want: f64, swing: f64) -> Result<(), String> {
    near(got, want, 1e-3 * swing, 0.0)
}

fn tol_nonlinear_tran_tight(got: f64, want: f64, swing: f64) -> Result<(), String> {
    near(got, want, 1e-3 * swing, 0.0)
}

fn tol_nonlinear_tran_default(got: f64, want: f64, swing: f64) -> Result<(), String> {
    near(got, want, 5e-3 * swing, 0.0)
}

fn tolerance_covers_spread(
    spread: f64,
    abs_tol: f64,
    rel_tol: f64,
    value: f64,
) -> Result<(), String> {
    let need = 2.0 * spread;
    let have = abs_tol + rel_tol * value.abs();
    if have + 1e-18 >= need {
        Ok(())
    } else {
        Err(format!("tolerance {have} smaller than twice spread {need}"))
    }
}

fn read_deck(case: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(fixture(case, "deck.cir")).map_err(|e| e.to_string())?;
    if text.to_ascii_lowercase().contains(".control") {
        return Err(format!("{case}: .control is refused"));
    }
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('*') {
            continue;
        }
        let words: Vec<_> = line.split_whitespace().collect();
        if words.first().is_some_and(|w| *w == ".include") {
            let path = words.get(1).ok_or_else(|| format!("{case}: bad include"))?;
            let path = path.trim_matches('"');
            if path.contains('/') || path.contains('\\') {
                return Err(format!("{case}: include {path} is outside models"));
            }
        }
    }
    Ok(text)
}

fn fixture(case: &str, file: &str) -> PathBuf {
    Path::new(FIXTURES).join(case).join(file)
}

fn load_golden(case: &str) -> Result<Golden, String> {
    let path = fixture(case, "golden.txt");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut provenance = HashMap::new();
    let mut fields = HashMap::new();
    let mut body = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("{case}: bad line {line}"));
        };
        if PROVENANCE_KEYS.contains(&key) {
            provenance.insert(key.to_string(), value.to_string());
        } else {
            body.push(line.to_string());
            fields.insert(key.to_string(), value.to_string());
        }
    }
    for key in PROVENANCE_KEYS {
        provenance
            .get(*key)
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| format!("{case}: missing {key}"))?;
    }
    let body_joined = if body.is_empty() {
        String::new()
    } else {
        format!("{}\n", body.join("\n"))
    };
    if !body_joined.is_empty() {
        let hash = sha256_hex(body_joined.as_bytes());
        if hash != provenance["numbers_sha256"] {
            return Err(format!("{case}: numbers_sha256 mismatch"));
        }
    }
    let kind = fields
        .get("kind")
        .ok_or_else(|| format!("{case}: missing kind"))?
        .clone();
    Ok(Golden {
        case: case.to_string(),
        deck_hash: provenance["deck_sha256"].clone(),
        provenance,
        fields,
        kind,
    })
}

fn field_f64(g: &Golden, key: &str) -> Result<f64, String> {
    g.fields
        .get(key)
        .ok_or_else(|| format!("{}: missing {key}", g.case))
        .and_then(|v| v.parse().map_err(|_| format!("{}: bad {key}", g.case)))
}

fn tran_stimulus_line(case: &str, line: &str) -> String {
    let trimmed = line.trim();
    match case {
        "diode" if trimmed.eq_ignore_ascii_case("V1 in 0 5") => {
            "V1 in 0 PULSE(0 5 0 1n 1n 1 2)".to_string()
        }
        "bjt" if trimmed.eq_ignore_ascii_case("V1 vcc 0 10") => {
            "V1 vcc 0 PULSE(0 10 0 1n 1n 1 2)".to_string()
        }
        "mos3" if trimmed.eq_ignore_ascii_case("V1 vcc 0 5") => {
            "V1 vcc 0 PULSE(0 5 0 1n 1n 1 2)".to_string()
        }
        "mos8" | "mos14" if trimmed.eq_ignore_ascii_case("V1 vcc 0 1.8") => {
            "V1 vcc 0 PULSE(0 1.8 0 1n 1n 1 2)".to_string()
        }
        "opamp" if trimmed.eq_ignore_ascii_case("VIN in 0 0.1") => {
            "VIN in 0 PULSE(0 0.1 0 1n 1n 1 2)".to_string()
        }
        "regulator" if trimmed.eq_ignore_ascii_case("V1 in 0 9") => {
            "V1 in 0 PULSE(0 9 0 1n 1n 1 2)".to_string()
        }
        _ => line.to_string(),
    }
}

/// Cases whose deck holds a DC supply that the transient run turns into a step.
fn tran_needs_step(case: &str) -> bool {
    matches!(
        case,
        "diode" | "bjt" | "mos3" | "mos8" | "mos14" | "opamp" | "regulator"
    )
}

fn read_deck_tran(case: &str) -> Result<String, String> {
    let base = read_deck(case)?;
    let mut steps = 0;
    let mut out = Vec::new();
    for line in base.lines() {
        let rewritten = tran_stimulus_line(case, line);
        if rewritten != line {
            steps += 1;
        }
        out.push(rewritten);
    }
    let wanted = usize::from(tran_needs_step(case));
    if steps != wanted {
        return Err(format!(
            "{case}: {steps} deck lines became a step, expected {wanted}"
        ));
    }
    Ok(out.join("\n"))
}

fn load_circuit_from_deck(case: &str, deck: &str) -> Result<Circuit, String> {
    let wrapped = format!(
        "fixtures\n{}\n.end\n",
        deck.lines()
            .filter(|l| !l.trim().eq_ignore_ascii_case(".end"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let parsed = dune_netlist::parse_with_loader(Path::new("deck.cir"), wrapped, &mut ModelsDir);
    if !parsed.is_clean() {
        return Err(format!("{case}: {:?}", parsed.diags));
    }
    let (circuit, _) = Circuit::from_netlist(&parsed.netlist).map_err(|e| e.to_string())?;
    Ok(circuit)
}

fn load_circuit(case: &str) -> Result<Circuit, String> {
    load_circuit_from_deck(case, &read_deck(case)?)
}

fn load_circuit_tran(case: &str) -> Result<Circuit, String> {
    load_circuit_from_deck(case, &read_deck_tran(case)?)
}

fn op_volt(circuit: &Circuit, opts: &Options, net: &str) -> Result<f64, String> {
    let solved = circuit.op(opts).map_err(|e| e.to_string())?;
    solved
        .solution
        .column(&format!("v({net})"))
        .and_then(|c| c.first().copied())
        .ok_or_else(|| format!("no v({net})"))
}

fn tran_volt(
    circuit: &Circuit,
    opts: &Options,
    net: &str,
    step: f64,
    end: f64,
    at: f64,
) -> Result<f64, String> {
    let run = circuit
        .tran(opts, step, end, 0.0, Some(step), false)
        .map_err(|e| e.to_string())?;
    let times = run.solution.column("time").ok_or("no time column")?;
    let volts = run
        .solution
        .column(&format!("v({net})"))
        .ok_or_else(|| format!("no v({net})"))?;
    let k = times.partition_point(|t| *t < at);
    let (t1, v1) = (times[k], volts[k]);
    if k == 0 {
        return Ok(v1);
    }
    let (t0, v0) = (times[k - 1], volts[k - 1]);
    Ok(if t1 > t0 {
        v0 + (v1 - v0) * (at - t0) / (t1 - t0)
    } else {
        v1
    })
}

fn adapter_rc() -> Result<Netlist, String> {
    let mut net = Netlist::new(3)?;
    net.add(Element::VoltageSource {
        name: "V1".into(),
        plus: 1,
        minus: 0,
        volts: 5.0,
    })?;
    net.add(Element::Resistor {
        name: "R1".into(),
        a: 1,
        b: 2,
        ohms: 1000.0,
    })?;
    net.add(Element::Capacitor {
        name: "C1".into(),
        a: 2,
        b: 0,
        farads: 1e-6,
    })?;
    net.set_wave("V1", SourceWave::parse("step 0 5 0")?)?;
    Ok(net)
}

fn adapter_rlc() -> Result<Netlist, String> {
    let mut net = Netlist::new(4)?;
    net.add(Element::VoltageSource {
        name: "V1".into(),
        plus: 1,
        minus: 0,
        volts: 1.0,
    })?;
    net.add(Element::Resistor {
        name: "R1".into(),
        a: 1,
        b: 2,
        ohms: 1.0,
    })?;
    net.add(Element::Inductor {
        name: "L1".into(),
        a: 2,
        b: 3,
        henries: 1e-3,
    })?;
    net.add(Element::Capacitor {
        name: "C1".into(),
        a: 3,
        b: 0,
        farads: 1e-6,
    })?;
    net.set_wave("V1", SourceWave::parse("step 0 1 0")?)?;
    Ok(net)
}

fn adapter_lc() -> Result<Netlist, String> {
    let mut net = Netlist::new(3)?;
    net.add(Element::VoltageSource {
        name: "V1".into(),
        plus: 1,
        minus: 0,
        volts: 1.0,
    })?;
    net.add(Element::Inductor {
        name: "L1".into(),
        a: 1,
        b: 2,
        henries: 1e-3,
    })?;
    net.add(Element::Capacitor {
        name: "C1".into(),
        a: 2,
        b: 0,
        farads: 1e-6,
    })?;
    net.set_wave("V1", SourceWave::parse("step 0 1 0")?)?;
    Ok(net)
}

fn adapter_tran_at(
    net: &Netlist,
    node: usize,
    step_ps: u64,
    end_ps: u64,
    at_ps: u64,
) -> Result<f64, String> {
    let mut run = Dune
        .transient(net, step_ps, end_ps)
        .map_err(|e| e.to_string())?;
    run.advance_to(at_ps).map_err(|e| e.to_string())?;
    run.node_volts(node)
        .ok_or_else(|| format!("no node {node}"))
}

#[test]
fn golden_files_are_complete() -> Result<(), String> {
    for case in CASES {
        for file in ["deck.cir", "golden.txt"] {
            if !fixture(case, file).is_file() {
                return Err(format!("{case}: missing {file}"));
            }
        }
        let _ = load_golden(case)?;
    }
    Ok(())
}

#[test]
fn golden_decks_match() -> Result<(), String> {
    for case in CASES {
        let g = load_golden(case)?;
        let deck = std::fs::read(fixture(case, "deck.cir")).map_err(|e| e.to_string())?;
        let hash = sha256_hex(&deck);
        if hash != g.deck_hash {
            return Err(format!(
                "{case}: deck hash {hash}, golden has {}",
                g.deck_hash
            ));
        }
    }
    Ok(())
}

#[test]
fn tolerance_covers_reference_spread() -> Result<(), String> {
    for case in CASES {
        let g = load_golden(case)?;
        if g.kind == "op" || g.kind == "both" {
            for key in g.fields.keys() {
                let Some(node) = key.strip_prefix("node.") else {
                    continue;
                };
                let want = field_f64(&g, key)?;
                let spread = field_f64(&g, &format!("spread.{node}"))?;
                tolerance_covers_spread(spread, 50e-6, 1e-5, want)?;
                tolerance_covers_spread(spread, 2e-6, 2e-3, want)?;
            }
        }
        if g.kind == "tran" || g.kind == "both" {
            let swing = field_f64(&g, "tran.swing")?;
            let value = field_f64(&g, "value")?;
            let spread = field_f64(&g, "spread")?;
            let curve = g
                .fields
                .get("tran.curve")
                .map(String::as_str)
                .unwrap_or("linear");
            let (tight_abs, def_abs) = if curve == "linear" {
                (1e-4 * swing, 1e-3 * swing)
            } else {
                (1e-3 * swing, 5e-3 * swing)
            };
            tolerance_covers_spread(spread, tight_abs, 0.0, value)?;
            tolerance_covers_spread(spread, def_abs, 0.0, value)?;
        }
    }
    Ok(())
}

#[test]
fn every_fixture_states_how_it_was_made() -> Result<(), String> {
    for case in CASES {
        let g = load_golden(case)?;
        for key in ["simulator_name", "simulator_release", "command"] {
            let value = g.provenance.get(key).map(String::as_str).unwrap_or("");
            if value.trim().is_empty() {
                return Err(format!("{case}: empty {key}"));
            }
        }
    }
    Ok(())
}

macro_rules! op_case {
    ($name:ident, $case:literal, $( $node:literal ),+) => {
        #[test]
        fn $name() -> Result<(), String> {
            let g = load_golden($case)?;
            let circuit = load_circuit($case)?;
            let tight = reference_options_tight();
            let loose = reference_options_default();
            $(
                let want = field_f64(&g, &format!("node.{}", $node))?;
                tol_junction_tight(op_volt(&circuit, &tight, $node)?, want)?;
                tol_junction_default(op_volt(&circuit, &loose, $node)?, want)?;
            )+
            Ok(())
        }
    };
}

op_case!(diode_matches_independent_numbers, "diode", "a");
op_case!(bjt_matches_independent_numbers, "bjt", "b", "c");
op_case!(
    mos_level_three_matches_independent_numbers,
    "mos3",
    "d",
    "doff"
);
op_case!(
    mos_level_eight_matches_independent_numbers,
    "mos8",
    "d",
    "off"
);
op_case!(
    mos_level_fourteen_matches_independent_numbers,
    "mos14",
    "d",
    "off"
);
op_case!(op_amp_matches_independent_numbers, "opamp", "out");
op_case!(
    regulator_matches_independent_numbers,
    "regulator",
    "out",
    "sag"
);
op_case!(rc_op_matches_independent_numbers, "rc", "2");
op_case!(rlc_op_matches_independent_numbers, "rlc", "3");
op_case!(lc_op_matches_independent_numbers, "lc", "2");
op_case!(rectifier_op_matches_independent_numbers, "rectifier", "out");
op_case!(
    common_emitter_op_matches_independent_numbers,
    "common_emitter",
    "c"
);

fn tran_case(case: &str, adapter: Option<fn() -> Result<Netlist, String>>) -> Result<(), String> {
    let g = load_golden(case)?;
    if g.kind != "tran" && g.kind != "both" {
        return Err(format!("{case}: not a tran golden"));
    }
    let node = g
        .fields
        .get("tran.node")
        .ok_or_else(|| format!("{case}: missing tran.node"))?;
    let at = scale_time(g.fields.get("tran.time_at").ok_or("tran.time_at")?)?;
    let step = scale_time(g.fields.get("tran.step").ok_or("tran.step")?)?;
    let end = scale_time(g.fields.get("tran.end").ok_or("tran.end")?)?;
    let swing = field_f64(&g, "tran.swing")?;
    let want = field_f64(&g, "value")?;
    let curve = g
        .fields
        .get("tran.curve")
        .map(String::as_str)
        .unwrap_or("linear");
    let circuit = load_circuit_tran(case)?;
    let got_tight = tran_volt(&circuit, &reference_options_tight(), node, step, end, at)?;
    if curve == "linear" {
        tol_linear_tran_tight(got_tight, want, swing)?;
    } else {
        tol_nonlinear_tran_tight(got_tight, want, swing)?;
    }
    if let Some(build) = adapter {
        let net = build()?;
        let ps = 1_000_000_000_000.0_f64;
        let step_ps = (step * ps).round() as u64;
        let end_ps = (end * ps).round() as u64;
        let at_ps = (at * ps).round() as u64;
        let node_index: usize = node
            .parse()
            .map_err(|_| format!("adapter needs numeric node, got {node}"))?;
        let got_default = adapter_tran_at(&net, node_index, step_ps, end_ps, at_ps)?;
        if curve == "linear" {
            tol_linear_tran_default(got_default, want, swing)?;
        } else {
            tol_nonlinear_tran_default(got_default, want, swing)?;
        }
    }
    Ok(())
}

#[test]
fn rc_matches_independent_numbers() -> Result<(), String> {
    tran_case("rc", Some(adapter_rc))
}

#[test]
fn rlc_matches_independent_numbers() -> Result<(), String> {
    tran_case("rlc", Some(adapter_rlc))
}

#[test]
fn lc_matches_independent_numbers() -> Result<(), String> {
    tran_case("lc", Some(adapter_lc))
}

#[test]
fn rectifier_matches_independent_numbers() -> Result<(), String> {
    tran_case("rectifier", None)
}

#[test]
fn common_emitter_matches_independent_numbers() -> Result<(), String> {
    tran_case("common_emitter", None)
}

#[test]
fn diode_tran_matches_independent_numbers() -> Result<(), String> {
    tran_case("diode", None)
}

#[test]
fn bjt_tran_matches_independent_numbers() -> Result<(), String> {
    tran_case("bjt", None)
}

#[test]
fn mos_level_three_tran_matches_independent_numbers() -> Result<(), String> {
    tran_case("mos3", None)
}

#[test]
fn mos_level_eight_tran_matches_independent_numbers() -> Result<(), String> {
    tran_case("mos8", None)
}

#[test]
fn mos_level_fourteen_tran_matches_independent_numbers() -> Result<(), String> {
    tran_case("mos14", None)
}

#[test]
fn op_amp_tran_matches_independent_numbers() -> Result<(), String> {
    tran_case("opamp", None)
}

#[test]
fn regulator_tran_matches_independent_numbers() -> Result<(), String> {
    tran_case("regulator", None)
}
