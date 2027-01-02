//! The reference circuits of this crate, solved through the `Simulator` trait.

use pcbcraft_sim::{
    CANCEL_CHECK_STEPS, Dune, Element, MAX_STEPS, Netlist, Point, SimError, Simulator, SourceWave,
    Transient, solve_dc,
};

const MS: u64 = 1_000_000_000;
const US: u64 = 1_000_000;

fn near(what: &str, got: f64, want: f64, tolerance: f64) -> Result<(), String> {
    if (got - want).abs() <= tolerance {
        Ok(())
    } else {
        Err(format!("{what}: {got}, wanted {want}"))
    }
}

fn text(error: SimError) -> String {
    error.to_string()
}

fn circuit_refusal<T>(result: Result<T, SimError>, word: &str) -> Result<(), String> {
    match result {
        Err(SimError::Circuit(message)) if message.contains(word) => Ok(()),
        Err(other) => Err(other.to_string()),
        Ok(_) => Err(format!("wanted a refusal naming {word}")),
    }
}

fn r(name: &str, a: usize, b: usize, ohms: f64) -> Element {
    Element::Resistor {
        name: name.to_string(),
        a,
        b,
        ohms,
    }
}
fn c(name: &str, a: usize, b: usize, farads: f64) -> Element {
    Element::Capacitor {
        name: name.to_string(),
        a,
        b,
        farads,
    }
}
fn l(name: &str, a: usize, b: usize, henries: f64) -> Element {
    Element::Inductor {
        name: name.to_string(),
        a,
        b,
        henries,
    }
}
fn v(name: &str, plus: usize, volts: f64) -> Element {
    Element::VoltageSource {
        name: name.to_string(),
        plus,
        minus: 0,
        volts,
    }
}

fn build(nodes: usize, elements: Vec<Element>) -> Result<Netlist, String> {
    let mut net = Netlist::new(nodes)?;
    for element in elements {
        net.add(element)?;
    }
    Ok(net)
}

/// The value of `node` at `t`, linear between time points.
fn at(points: &[Point], node: usize, t: f64) -> Result<f64, String> {
    let k = points.partition_point(|p| p.seconds < t);
    let after = points.get(k).or(points.last()).ok_or("no time points")?;
    let before = points.get(k.saturating_sub(1)).ok_or("no time points")?;
    let (t0, t1) = (before.seconds, after.seconds);
    let (v0, v1) = (before.node_volts[node], after.node_volts[node]);
    Ok(if t1 > t0 {
        v0 + (v1 - v0) * (t - t0) / (t1 - t0)
    } else {
        v1
    })
}

fn run(net: &Netlist, step_ps: u64, end_ps: u64) -> Result<Vec<Point>, String> {
    let mut run = Dune.transient(net, step_ps, end_ps).map_err(text)?;
    run.advance_to(end_ps).map_err(text)?;
    Ok(run.take_points())
}

/// 5 V through 1 kohm into 1 uF, stepped up at time zero.
fn rc() -> Result<Netlist, String> {
    let mut net = build(
        3,
        vec![v("V1", 1, 5.0), r("R1", 1, 2, 1000.0), c("C1", 2, 0, 1e-6)],
    )?;
    net.set_wave("V1", SourceWave::parse("step 0 5 0")?)?;
    Ok(net)
}

#[test]
fn the_operating_point_agrees_with_the_dc_solver() -> Result<(), String> {
    let net = build(
        4,
        vec![
            v("V1", 1, 10.0),
            r("R1", 1, 2, 1000.0),
            l("L1", 2, 3, 1e-3),
            r("R2", 3, 0, 1000.0),
            c("C1", 3, 0, 1e-6),
        ],
    )?;
    let ours = solve_dc(&net)?;
    let theirs = Dune.operating_point(&net).map_err(text)?;
    for (node, (want, got)) in ours.node_volts.iter().zip(&theirs.node_volts).enumerate() {
        near(&format!("node {node}"), *got, *want, 1e-6)?;
    }
    if ours.source_currents.len() != theirs.source_currents.len() {
        return Err(format!("{:?}", theirs.source_currents));
    }
    for (want, got) in ours.source_currents.iter().zip(&theirs.source_currents) {
        if want.name != got.name {
            return Err(format!("{} came back as {}", want.name, got.name));
        }
        near(&want.name, got.amps, want.amps, 1e-9)?;
    }
    Ok(())
}

fn dc_cap_is_open_divider() -> Result<Netlist, String> {
    build(
        3,
        vec![
            v("V1", 1, 10.0),
            r("R1", 1, 2, 1000.0),
            r("R2", 2, 0, 1000.0),
            c("C1", 2, 0, 1e-6),
        ],
    )
}

fn dc_cap_alone() -> Result<Netlist, String> {
    build(
        3,
        vec![v("V1", 1, 10.0), r("R1", 1, 0, 1000.0), c("C2", 1, 2, 1e-6)],
    )
}

#[test]
fn a_newcomer_gets_exact_dc_voltages_through_the_adapter() -> Result<(), String> {
    let divider = dc_cap_is_open_divider()?;
    near(
        "divider node 2",
        Dune.operating_point(&divider).map_err(text)?.node_volts[2],
        5.0,
        1e-9,
    )?;
    match Dune.operating_point(&dc_cap_alone()?) {
        Err(SimError::Circuit(message)) if message.contains("C2") && message.contains("node 2") => {
        }
        other => return Err(format!("a floating node was solved: {other:?}")),
    }
    let short = build(
        3,
        vec![v("V1", 1, 10.0), l("L1", 1, 2, 1e-3), r("R1", 2, 0, 1000.0)],
    )?;
    let solution = Dune.operating_point(&short).map_err(text)?;
    near("inductor node 2", solution.node_volts[2], 10.0, 1e-9)?;
    let through = solution
        .source_currents
        .iter()
        .find(|s| s.name == "L1")
        .ok_or("no current for L1")?;
    near("L1 current", through.amps, 0.01, 1e-9)?;
    let loop_of = build(2, vec![v("V1", 1, 1.0), l("L1", 1, 0, 1e-3)])?;
    match Dune.operating_point(&loop_of) {
        Err(SimError::Circuit(message))
            if message.contains("V1") && message.contains("L1") && message.contains("loop") => {}
        other => return Err(format!("the loop was solved: {other:?}")),
    }
    let mut frame = build(2, vec![v("V1", 1, 9.0), r("R1", 1, 0, 1000.0)])?;
    frame.set_wave("V1", SourceWave::parse("step 0 5 0")?)?;
    let mut run = Dune.transient(&frame, US, US).map_err(text)?;
    near(
        "step at time zero",
        run.node_volts(1).ok_or("no node 1")?,
        0.0,
        1e-9,
    )?;
    run.advance_to(1_000).map_err(text)?;
    near(
        "step after the edge",
        run.node_volts(1).ok_or("no node 1")?,
        5.0,
        1e-9,
    )?;
    near(
        "DC value of the source",
        Dune.operating_point(&frame).map_err(text)?.node_volts[1],
        9.0,
        1e-9,
    )
}

#[test]
fn rc_charging_matches_the_closed_form() -> Result<(), String> {
    let points = run(&rc()?, 10 * US, 5 * MS)?;
    near("1 ms", at(&points, 2, 1e-3)?, 3.160_602_794, 2e-3)?;
    near("5 ms", at(&points, 2, 5e-3)?, 4.966_310_265, 2e-3)
}

#[test]
fn lc_rings_at_its_period() -> Result<(), String> {
    let mut net = build(
        3,
        vec![v("V1", 1, 1.0), l("L1", 1, 2, 1e-3), c("C1", 2, 0, 1e-6)],
    )?;
    net.set_wave("V1", SourceWave::parse("step 0 1 0")?)?;
    let points = run(&net, US, MS)?;
    let rising: Vec<f64> = points
        .windows(2)
        .filter(|w| w[0].node_volts[2] < 1.0 && w[1].node_volts[2] >= 1.0)
        .map(|w| {
            let f = (1.0 - w[0].node_volts[2]) / (w[1].node_volts[2] - w[0].node_volts[2]);
            w[0].seconds + f * (w[1].seconds - w[0].seconds)
        })
        .collect();
    match rising.as_slice() {
        [a, b, ..] => near("period", b - a, 198.69e-6, 1.9869e-6),
        _ => Err(format!("fewer than two crossings: {rising:?}")),
    }
}

#[test]
fn rlc_envelope_decays() -> Result<(), String> {
    let mut net = build(
        4,
        vec![
            v("V1", 1, 1.0),
            r("R1", 1, 2, 1.0),
            l("L1", 2, 3, 1e-3),
            c("C1", 3, 0, 1e-6),
        ],
    )?;
    net.set_wave("V1", SourceWave::parse("step 0 1 0")?)?;
    let points = run(&net, US, 2_100 * US)?;
    let left = points
        .iter()
        .filter(|p| (1.95e-3..=2.05e-3).contains(&p.seconds))
        .fold(0.0_f64, |m, p| m.max((p.node_volts[3] - 1.0).abs()));
    let want = (-1.0f64).exp();
    near("envelope at 2 ms", left, want, 0.03 * want)
}

#[test]
fn every_waveform_reaches_the_engine() -> Result<(), String> {
    let mut net = build(2, vec![v("V1", 1, 0.0), r("R1", 1, 0, 1000.0)])?;
    net.set_wave("V1", SourceWave::parse("sine 0 1 1k")?)?;
    let sine = run(&net, US, MS)?;
    near("sine quarter", at(&sine, 1, 250e-6)?, 1.0, 1e-4)?;
    net.set_wave("V1", SourceWave::parse("pulse 0 3.3 0 10n 10n 500n 1u")?)?;
    let pulse = run(&net, 1_000, 4 * US)?;
    near("pulse mid rise", at(&pulse, 1, 5e-9)?, 1.65, 1e-3)?;
    near("pulse high", at(&pulse, 1, 100e-9)?, 3.3, 1e-9)?;
    near("second pulse", at(&pulse, 1, 1.005e-6)?, 1.65, 1e-3)?;
    net.set_wave("V1", SourceWave::parse("pwl 0 0 1m 5")?)?;
    let pwl = run(&net, 10 * US, 2 * MS)?;
    near("pwl half", at(&pwl, 1, 0.5e-3)?, 2.5, 1e-6)?;
    near("pwl held", at(&pwl, 1, 1.5e-3)?, 5.0, 1e-9)?;
    net.set_wave("V1", SourceWave::parse("step 1 2 1m")?)?;
    let step = run(&net, 10 * US, 2 * MS)?;
    near("before the step", at(&step, 1, 0.9e-3)?, 1.0, 1e-9)?;
    near("after the step", at(&step, 1, 1.1e-3)?, 2.0, 1e-9)
}

#[test]
fn a_source_changed_at_a_pause_drives_the_rest_of_the_run() -> Result<(), String> {
    let net = build(
        3,
        vec![v("PIN", 1, 0.0), r("R1", 1, 2, 1000.0), c("C1", 2, 0, 1e-6)],
    )?;
    let mut run = Dune.transient(&net, US, 4 * MS).map_err(text)?;
    let volts = |run: &dyn Transient| run.node_volts(2).ok_or("no node 2");
    run.advance_to(MS).map_err(text)?;
    near("before the change", volts(run.as_ref())?, 0.0, 1e-9)?;
    run.set_source("PIN", 5.0).map_err(text)?;
    run.advance_to(MS + 693_147_181).map_err(text)?;
    near("half the rail at RC ln 2", volts(run.as_ref())?, 2.5, 1e-3)?;
    run.advance_to(2 * MS).map_err(text)?;
    let charged = 5.0 * (1.0 - (-1.0f64).exp());
    near("one tau after", volts(run.as_ref())?, charged, 1e-3)?;
    run.set_source("PIN", 0.0).map_err(text)?;
    run.advance_to(3 * MS).map_err(text)?;
    near(
        "one tau after release",
        volts(run.as_ref())?,
        charged * (-1.0f64).exp(),
        1e-3,
    )?;
    if run.time_ps().abs_diff(3 * MS) > 1_000 {
        return Err(format!("stopped at {} ps", run.time_ps()));
    }
    Ok(())
}

#[test]
fn circuits_the_engine_would_solve_silently_are_refused() -> Result<(), String> {
    let loop_of = build(2, vec![v("V1", 1, 1.0), l("L1", 1, 0, 1e-3)])?;
    let floating = build(
        3,
        vec![v("V1", 1, 1.0), r("R1", 1, 0, 1.0), c("C1", 1, 2, 1e-6)],
    )?;
    for (net, word) in [(loop_of, "loop"), (floating, "no DC path")] {
        for result in [
            Dune.operating_point(&net).map(|_| ()),
            Dune.transient(&net, US, MS).map(|_| ()),
        ] {
            match result {
                Err(SimError::Circuit(message)) if message.contains(word) => {}
                other => return Err(format!("wanted a refusal naming {word}: {other:?}")),
            }
        }
    }
    Ok(())
}

#[test]
fn a_run_that_stores_too_many_points_is_refused() -> Result<(), String> {
    let net = rc()?;
    let end_ps = MAX_STEPS as u64 * US;
    let mut run = Dune.transient(&net, US, end_ps).map_err(text)?;
    wants_too_long(run.advance_to(end_ps))?;
    wants_too_long(run.advance_to(end_ps))
}

#[test]
fn every_bound_is_refused_through_the_adapter() -> Result<(), String> {
    let net = rc()?;
    circuit_refusal(
        Dune.transient(&net, US, (MAX_STEPS as u64 + 1) * US)
            .map(|_| ()),
        "MAX_STEPS",
    )?;
    circuit_refusal(Dune.transient(&net, 0, US).map(|_| ()), "time step")?;
    circuit_refusal(Dune.transient(&net, 2 * US, US).map(|_| ()), "time step")?;
    let mut wide = Netlist::new(30)?;
    for node in 1..30 {
        wide.add(Element::Resistor {
            name: format!("R{node}"),
            a: node,
            b: 0,
            ohms: 1.0,
        })?;
    }
    circuit_refusal(
        Dune.transient(&wide, US, 200_000_000_000).map(|_| ()),
        "MAX_SAMPLES",
    )?;
    let mut big = Netlist::new(200)?;
    for node in 1..200 {
        big.add(Element::Resistor {
            name: format!("R{node}"),
            a: node,
            b: 0,
            ohms: 1.0,
        })?;
    }
    circuit_refusal(
        Dune.transient(&big, US, 15_000_000_000).map(|_| ()),
        "sparse",
    )?;
    let mut pulse = build(2, vec![v("V1", 1, 9.0), r("R1", 1, 0, 1000.0)])?;
    pulse.set_wave("V1", SourceWave::parse("pulse 0 3.3 0 10n 10n 500n 0")?)?;
    circuit_refusal(Dune.transient(&pulse, 2_000, 1_000_000).map(|_| ()), "V1")?;
    let mut crowded = build(2, vec![v("V1", 1, 9.0), r("R1", 1, 0, 1000.0)])?;
    crowded.set_wave("V1", SourceWave::parse("pulse 0 1 0 10n 10n 10n 100n")?)?;
    circuit_refusal(
        Dune.transient(&crowded, US, 3_000_000_000).map(|_| ()),
        "corners",
    )?;
    let mut many_corners = build(2, vec![v("V1", 1, 1.0), r("R1", 1, 0, 1000.0)])?;
    many_corners.set_wave("V1", SourceWave::parse("pulse 0 1 0 0 0 1p 2p")?)?;
    circuit_refusal(Dune.transient(&many_corners, US, MS).map(|_| ()), "corners")?;
    Ok(())
}

#[test]
fn a_newcomer_is_told_a_source_has_too_many_corners() -> Result<(), String> {
    let mut net = build(2, vec![v("V1", 1, 9.0), r("R1", 1, 0, 1000.0)])?;
    net.set_wave("V1", SourceWave::parse("pulse 0 1 0 10n 10n 10n 100n")?)?;
    circuit_refusal(
        Dune.transient(&net, US, 3_000_000_000).map(|_| ()),
        "corners",
    )
}

/// Planning limits step count; the engine can still accept more time rows than `MAX_STEPS` when a
/// pulse repeats often enough inside a longest allowed run.
#[test]
fn a_newcomer_is_told_a_run_stored_too_many_points() -> Result<(), String> {
    let mut net = build(2, vec![v("V1", 1, 9.0), r("R1", 1, 0, 1000.0)])?;
    net.set_wave("V1", SourceWave::parse("pulse 0 1 0 1u 1u 500n 2.5u")?)?;
    let end_ps = 20_000_000_000;
    let step_ps = 100_000;
    let mut run = Dune.transient(&net, step_ps, end_ps).map_err(text)?;
    match run.advance_to(end_ps) {
        Err(SimError::TooLong) => Ok(()),
        other => Err(format!(
            "wanted SimError::TooLong while advancing: {other:?}"
        )),
    }
}

#[test]
fn bounds_and_misuse_are_refused_by_name() -> Result<(), String> {
    let net = rc()?;
    let mut run = Dune.transient(&net, 10 * US, 5 * MS).map_err(text)?;
    run.advance_to(MS).map_err(text)?;
    for (got, want) in [
        (run.advance_to(MS / 2), "cannot advance"),
        (run.advance_to(6 * MS), "cannot advance"),
        (run.set_source("R1", 1.0), "not a source"),
        (run.set_source("V9", 1.0), "not a source"),
        (run.set_source("V1", f64::NAN), "finite"),
    ] {
        match got {
            Err(error) if error.to_string().contains(want) => {}
            other => return Err(format!("wanted {want}: {other:?}")),
        }
    }
    Ok(())
}

const CANCEL_STEP: u64 = 10 * US;

/// The most a run moves between two questions whether to stop, in picoseconds.
const CANCEL_SLICE: u64 = CANCEL_CHECK_STEPS as u64 * CANCEL_STEP;

fn wants_cancelled(result: Result<(), SimError>) -> Result<(), String> {
    match result {
        Err(SimError::Cancelled) => Ok(()),
        other => Err(format!("wanted SimError::Cancelled, got {other:?}")),
    }
}

fn wants_too_long(result: Result<(), SimError>) -> Result<(), String> {
    match result {
        Err(SimError::TooLong) => Ok(()),
        other => Err(format!("wanted SimError::TooLong, got {other:?}")),
    }
}

/// Starts an advance to `end` and cancels it the `nth` time it asks.
fn cancel_at_question(run: &mut dyn Transient, end: u64, nth: u32) -> Result<(), String> {
    let mut asked = 0;
    wants_cancelled(run.advance_to_unless(end, &mut || {
        asked += 1;
        asked >= nth
    }))?;
    if asked != nth {
        return Err(format!("asked {asked} times, wanted {nth}"));
    }
    Ok(())
}

#[test]
fn a_cancelled_run_stops_and_says_so() -> Result<(), String> {
    let end = 5 * MS;
    let mut run = Dune.transient(&rc()?, CANCEL_STEP, end).map_err(text)?;
    cancel_at_question(run.as_mut(), end, 3)?;
    let at = run.time_ps();
    if at == 0 || at >= end {
        return Err(format!("stopped at {at} ps, wanted between 0 and {end}"));
    }
    Ok(())
}

#[test]
fn a_cancelled_run_is_readable_to_where_it_stopped() -> Result<(), String> {
    let net = rc()?;
    let end = 3 * MS;
    let mut run = Dune.transient(&net, CANCEL_STEP, end).map_err(text)?;
    cancel_at_question(run.as_mut(), end, 5)?;
    let stopped = run.time_ps();
    let mut whole = Dune.transient(&net, CANCEL_STEP, end).map_err(text)?;
    whole.advance_to(stopped).map_err(text)?;
    near(
        "node 2 volts",
        run.node_volts(2).ok_or("no node 2")?,
        whole.node_volts(2).ok_or("no node 2")?,
        1e-6,
    )?;
    let points = run.take_points();
    let last = points.last().ok_or("a cancelled run kept no points")?;
    near("last point", last.seconds, stopped as f64 * 1e-12, 1e-9)?;
    near(
        "a point before the stop",
        at(&points, 2, 0.2e-3)?,
        at(&whole.take_points(), 2, 0.2e-3)?,
        1e-6,
    )
}

#[test]
fn cancel_before_first_step() -> Result<(), String> {
    let net = rc()?;
    let mut between = Dune.transient(&net, CANCEL_STEP, MS).map_err(text)?;
    between.cancel();
    wants_cancelled(between.advance_to(MS))?;
    let mut during = Dune.transient(&net, CANCEL_STEP, MS).map_err(text)?;
    cancel_at_question(during.as_mut(), MS, 1)?;
    for run in [between, during] {
        if run.time_ps() != 0 {
            return Err(format!("time is {} ps, wanted 0", run.time_ps()));
        }
    }
    Ok(())
}

#[test]
fn cancel_latency_is_bounded_in_steps() -> Result<(), String> {
    let net = rc()?;
    let end = 5 * MS;
    for slices in [1, 2, 7] {
        let mut run = Dune.transient(&net, CANCEL_STEP, end).map_err(text)?;
        run.advance_to(MS).map_err(text)?;
        let from = run.time_ps();
        cancel_at_question(run.as_mut(), end, slices + 1)?;
        let moved = run.time_ps() - from;
        let slices = u64::from(slices);
        if moved > slices * CANCEL_SLICE || moved <= (slices - 1) * CANCEL_SLICE {
            return Err(format!(
                "moved {moved} ps in {slices} slices of at most {CANCEL_SLICE} ps"
            ));
        }
    }
    Ok(())
}

#[test]
fn advancing_after_a_cancel_is_refused_as_cancelled() -> Result<(), String> {
    let mut run = Dune.transient(&rc()?, CANCEL_STEP, MS).map_err(text)?;
    cancel_at_question(run.as_mut(), MS, 2)?;
    let stopped = run.time_ps();
    wants_cancelled(run.advance_to(MS))?;
    wants_cancelled(run.set_source("V1", 1.0))?;
    if run.time_ps() != stopped {
        return Err(format!("moved from {stopped} to {} ps", run.time_ps()));
    }
    Ok(())
}

/// Asking whether to stop must not use up the step allowance of a long run: 5000 steps stay
/// close to 5000 points, where one split step in each slice would add over 300.
#[test]
fn asking_whether_to_stop_adds_no_steps() -> Result<(), String> {
    let net = build(
        3,
        vec![v("V1", 1, 5.0), r("R1", 1, 2, 1000.0), c("C1", 2, 0, 1e-6)],
    )?;
    let points = run(&net, US, 5 * MS)?.len();
    if !(5_000..=5_100).contains(&points) {
        return Err(format!("{points} points for 5000 steps"));
    }
    Ok(())
}
