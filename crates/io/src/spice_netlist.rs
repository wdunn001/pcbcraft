//! Writes a solver netlist, with capacitors, inductors and source waveforms, as SPICE text.
//!
//! # Rules
//! - Values are parsed numbers in plain exponent form (`1e-06`); stored text is never copied.
//! - One comment per node maps its number to the net name.
//! - A waveform is written as `PWL`, `PULSE` or `SIN`; a step at `at` is a
//!   four-point `PWL` whose second time is strictly after the first in text.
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
use pcbcraft_sim::{Element, Netlist, Pulse, Sine, SourceWave};

/// Seconds after a step time where the next level starts in written `PWL`.
const STEP_EDGE_S: f64 = 1e-12;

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
fn write_wave(wave: &SourceWave) -> String {
    match wave {
        SourceWave::Dc(level) => spice_number(*level),
        SourceWave::Step { before, after, at } => format!(
            "PWL({} {} {} {})",
            spice_number(*at),
            spice_number(*before),
            spice_number(step_pwl_second_time(*at)),
            spice_number(*after),
        ),
        SourceWave::Pulse(Pulse {
            v1,
            v2,
            delay,
            rise,
            fall,
            width,
            period,
        }) => format!(
            "PULSE({} {} {} {} {} {} {})",
            spice_number(*v1),
            spice_number(*v2),
            spice_number(*delay),
            spice_number(*rise),
            spice_number(*fall),
            spice_number(*width),
            spice_number(*period),
        ),
        SourceWave::Sine(Sine {
            offset,
            amplitude,
            hertz,
            delay,
        }) => format!(
            "SIN({} {} {} {})",
            spice_number(*offset),
            spice_number(*amplitude),
            spice_number(*hertz),
            spice_number(*delay),
        ),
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
            out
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
                let tail = net
                    .wave(name)
                    .map(write_wave)
                    .unwrap_or_else(|| spice_number(*volts));
                format!("{spice_name} {plus} {minus} {tail}\n")
            }
            Element::CurrentSource {
                name,
                from,
                to,
                amps,
            } => {
                let spice_name = spice_element_name(name);
                let tail = net
                    .wave(name)
                    .map(write_wave)
                    .unwrap_or_else(|| spice_number(*amps));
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
