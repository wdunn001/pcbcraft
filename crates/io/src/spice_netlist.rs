//! Writes a solver netlist, with capacitors, inductors and source waveforms, as SPICE text.
//!
//! # Rules
//! - Values are parsed numbers in plain exponent form (`1e-06`); stored text is never copied.
//! - One comment per node maps its number to the net name.
//! - A waveform is written as `PWL`, `PULSE` or `SIN`; a step at `at` is a
//!   four-point `PWL` whose second time is strictly after the first in text.
//! - A zero rise, fall or width in a `PULSE` is written as [`PULSE_ZERO_EDGE_S`]. A zero
//!   period is written as the next `f64` above the transient stop so the pulse does not
//!   repeat, and is refused without a transient card.
//! - The transient card is `.tran step stop`, before `.END`. Lines end with LF.
//! - The golden file is crates/io/tests/fixtures/sim/rc_step.cir.
//!
//! # Dependencies
//! - docs/adr-0001-simulation.md section 3
//! - crates/sim/src/net.rs
//! - crates/sim/src/source.rs
//!
//! # Do not
//! - Do not run an external program.
use pcbcraft_sim::{Element, Netlist, PULSE_ZERO_EDGE_S, Pulse, Sine, SourceWave};

/// Seconds after a step time where the next level starts in written `PWL`.
const STEP_EDGE_S: f64 = 1e-12;

/// A pulse time many engines treat as "use the default" when it is zero on the card.
fn pulse_edge_seconds(time: f64) -> f64 {
    if time == 0.0 { PULSE_ZERO_EDGE_S } else { time }
}

/// Rounds to fifteen significant digits so parsed component values keep a stable SPICE form.
fn spice_round(value: f64) -> f64 {
    const SIG: i32 = 15;
    if !value.is_finite() {
        return value;
    }
    if value == 0.0 {
        return 0.0;
    }
    let exp = value.abs().log10().floor() as i32;
    let power = SIG - 1 - exp;
    if !(-308..=308).contains(&power) {
        return value;
    }
    let factor = 10_f64.powi(power);
    if !factor.is_finite() || factor == 0.0 {
        return value;
    }
    (value * factor).round() / factor
}

/// The period written for a single pulse so the run length does not start a second cycle.
fn pulse_period_seconds(period: f64, tran_stop: Option<f64>) -> Result<f64, String> {
    if period != 0.0 {
        return Ok(period);
    }
    let stop =
        tran_stop.ok_or("a pulse with zero period needs a .tran stop time in the same netlist")?;
    let mut p = stop.next_up();
    while spice_round(p) <= stop {
        p = p.next_up();
    }
    Ok(p)
}

/// Pulse timings as written on a `PULSE(...)` card.
fn pulse_for_spice(p: &Pulse, tran_stop: Option<f64>) -> Result<Pulse, String> {
    Ok(Pulse {
        v1: p.v1,
        v2: p.v2,
        delay: p.delay,
        rise: pulse_edge_seconds(p.rise),
        fall: pulse_edge_seconds(p.fall),
        width: pulse_edge_seconds(p.width),
        period: pulse_period_seconds(p.period, tran_stop)?,
    })
}

/// Second time in a step `PWL`, always strictly later than `at` once formatted.
///
/// # Rules
/// - Prefer `at + STEP_EDGE_S` when that adds time and formats to a different string.
/// - Otherwise advance by the next representable `f64` until the formatted time changes.
fn step_pwl_second_time(at: f64) -> f64 {
    let preferred = at + STEP_EDGE_S;
    if preferred > at && spice_number(preferred) != spice_number(at) {
        return preferred;
    }
    let mut t = if preferred > at {
        preferred
    } else {
        at.next_up()
    };
    while spice_number(t) == spice_number(at) {
        t = t.next_up();
    }
    t
}

/// The transient analysis card of a netlist, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TranCard {
    /// Print step.
    pub step: f64,
    /// Run length.
    pub stop: f64,
}

/// Replaces control characters in text written inside SPICE comment lines.
///
/// # Rules
/// - Each control character becomes a space so it cannot start a new netlist line.
pub(crate) fn spice_comment_fragment(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Maps a component reference to a SPICE element name that stays on one netlist line.
///
/// # Rules
/// - Each control character becomes `_u` plus four lowercase hex digits plus `_`.
pub(crate) fn spice_element_name(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push_str(&format!("_u{:04x}_", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// Refuses a netlist when two references would share a name after control-character mapping.
pub(crate) fn check_spice_element_names(net: &Netlist) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for element in net.elements() {
        let safe = spice_element_name(element.name());
        if !seen.insert(safe.clone()) {
            return Err(format!(
                "two elements would share the SPICE name {safe:?} after replacing control characters in references"
            ));
        }
    }
    Ok(())
}

/// Writes a number with no scale letters and a signed exponent of at least two digits.
///
/// # Rules
/// - SPICE reads scale letters in any case, so `1F` would be a femtofarad; none are written.
pub fn spice_number(value: f64) -> String {
    let value = spice_round(value);
    let plain = format!("{value:e}");
    match plain.split_once('e') {
        Some((mantissa, exponent)) => {
            let (sign, digits) = match exponent.strip_prefix('-') {
                Some(digits) => ('-', digits),
                None => ('+', exponent),
            };
            format!("{mantissa}e{sign}{digits:0>2}")
        }
        None => plain,
    }
}

/// Writes a source waveform as a trailing SPICE value or function.
fn write_wave(wave: &SourceWave, tran_stop: Option<f64>) -> Result<String, String> {
    match wave {
        SourceWave::Dc(level) => Ok(spice_number(*level)),
        SourceWave::Step { before, after, at } => Ok(format!(
            "PWL({} {} {} {})",
            spice_number(*at),
            spice_number(*before),
            spice_number(step_pwl_second_time(*at)),
            spice_number(*after),
        )),
        SourceWave::Pulse(p) => {
            let Pulse {
                v1,
                v2,
                delay,
                rise,
                fall,
                width,
                period,
            } = pulse_for_spice(p, tran_stop)?;
            Ok(format!(
                "PULSE({} {} {} {} {} {} {})",
                spice_number(v1),
                spice_number(v2),
                spice_number(delay),
                spice_number(rise),
                spice_number(fall),
                spice_number(width),
                spice_number(period),
            ))
        }
        SourceWave::Sine(Sine {
            offset,
            amplitude,
            hertz,
            delay,
        }) => Ok(format!(
            "SIN({} {} {} {})",
            spice_number(*offset),
            spice_number(*amplitude),
            spice_number(*hertz),
            spice_number(*delay),
        )),
        SourceWave::Pwl(pwl) => {
            let mut out = String::from("PWL(");
            for (i, (t, v)) in pwl.points().iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(&spice_number(*t));
                out.push(' ');
                out.push_str(&spice_number(*v));
            }
            out.push(')');
            Ok(out)
        }
    }
}

/// Writes the whole netlist file.
///
/// # Rules
/// - `node_names[k]` is the net name of node `k`; its length is the node count.
/// - The title and net names in comments have control characters replaced before write.
/// - Element names use [`spice_element_name`] so a reference cannot start a new line.
/// - Header, comments, elements in netlist order, the card when given, then `.END`.
pub fn write_spice_netlist(
    title: &str,
    net: &Netlist,
    node_names: &[String],
    tran: Option<TranCard>,
) -> Result<String, String> {
    let nodes = net.nodes();
    if node_names.len() != nodes {
        return Err(format!(
            "a netlist has {nodes} nodes; {} names were given",
            node_names.len()
        ));
    }
    let tran_stop = tran.map(|card| card.stop);
    let title = spice_comment_fragment(title);
    let mut out = format!(
        "* SPICE netlist for {title}\n\
         * Generated by PCBCraft; values are parsed, not copied from fields.\n"
    );
    for (index, name) in node_names.iter().enumerate() {
        let name = spice_comment_fragment(name);
        out.push_str(&format!("* net {name} is SPICE node {index}\n"));
    }
    check_spice_element_names(net)?;
    for element in net.elements() {
        let line = match element {
            Element::Resistor { name, a, b, ohms } => {
                let name = spice_element_name(name);
                format!("{name} {a} {b} {}\n", spice_number(*ohms))
            }
            Element::VoltageSource {
                name,
                plus,
                minus,
                volts,
            } => {
                let spice_name = spice_element_name(name);
                let tail = match net.wave(name) {
                    Some(wave) => write_wave(wave, tran_stop)?,
                    None => spice_number(*volts),
                };
                format!("{spice_name} {plus} {minus} {tail}\n")
            }
            Element::CurrentSource {
                name,
                from,
                to,
                amps,
            } => {
                let spice_name = spice_element_name(name);
                let tail = match net.wave(name) {
                    Some(wave) => write_wave(wave, tran_stop)?,
                    None => spice_number(*amps),
                };
                format!("{spice_name} {from} {to} {tail}\n")
            }
            Element::Capacitor { name, a, b, farads } => {
                let name = spice_element_name(name);
                format!("{name} {a} {b} {}\n", spice_number(*farads))
            }
            Element::Inductor {
                name,
                a,
                b,
                henries,
            } => {
                let name = spice_element_name(name);
                format!("{name} {a} {b} {}\n", spice_number(*henries))
            }
        };
        out.push_str(&line);
    }
    if let Some(card) = tran {
        out.push_str(&format!(
            ".tran {} {}\n",
            spice_number(card.step),
            spice_number(card.stop),
        ));
    }
    out.push_str(".END\n");
    Ok(out)
}
