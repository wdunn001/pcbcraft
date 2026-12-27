//! Writes a solver netlist, with capacitors, inductors and source waveforms, as SPICE text.
//!
//! # Rules
//! - Values are parsed numbers in plain exponent form (`1e-06`); stored text is never copied.
//! - One comment per node maps its number to the net name.
//! - A waveform is written as `PWL`, `PULSE` or `SIN`; a step at `at` is
//!   `PWL(at before at+1e-12 after)`.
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
use pcbcraft_sim::Netlist;

/// The transient analysis card of a netlist, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TranCard {
    /// Print step.
    pub step: f64,
    /// Run length.
    pub stop: f64,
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

/// Writes the whole netlist file.
///
/// # Rules
/// - `node_names[k]` is the net name of node `k`; its length is the node count.
/// - Header, comments, elements in netlist order, the card when given, then `.END`.
pub fn write_spice_netlist(
    title: &str,
    net: &Netlist,
    node_names: &[String],
    tran: Option<TranCard>,
) -> Result<String, String> {
    let _ = (title, net, node_names, tran);
    Err("not built yet: SIM-0-14 (#484)".to_string())
}
