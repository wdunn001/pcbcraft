//! The parts a chip needs around it, as its datasheet's application circuit states them.
//!
//! Context: issue #1774. A current-sense amplifier measures a voltage; it is useless without the
//! shunt it sits across. A [`Circuit`] lists such support parts, how each is sized and where it
//! connects, so placing the chip can offer them and the rules check can miss them.
//!
//! # Rules
//! - Every support part and layout rule carries the datasheet page it came from.
//! - Values are formulas over named inputs, so the person sees and can change what goes in.
//! - A formula is arithmetic only: names, numbers, five operators and a fixed list of functions.
//!
//! # Dependencies
//! - crates/library/src/part_types.rs (`Part` holds the circuit)
//!
//! # Do not
//! - Guess an input. A missing or impossible one is an error the person reads.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most support parts of one circuit.
pub const MAX_SUPPORT: usize = 64;
/// Field-name prefix under which a placed chip keeps the input values chosen for it.
pub const INPUT_FIELD: &str = "circuit.";
/// Field that holds the power rating of a support part, in watts.
pub const POWER_FIELD: &str = "Power";
/// Most inputs of one circuit, and most layout rules.
const MAX_ROWS: usize = 64;
/// Longest text in a circuit.
const MAX_TEXT: usize = 256;
/// Deepest nesting of a formula.
const MAX_DEPTH: usize = 24;

/// A number the sizing starts from: chosen by the person, or stated by the datasheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CircuitInput {
    /// Name used in formulas, such as `i_max`.
    pub id: String,
    /// Name shown to the person.
    pub label: String,
    /// Unit shown after the number.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    /// The value used until the person types another.
    pub value: f64,
    /// Datasheet page of a stated value; none when the person chooses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
}

/// What a support part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportKind {
    /// Value in ohms.
    Resistor,
    /// Value in farads.
    Capacitor,
    /// Value in henries.
    Inductor,
}

/// How the fitted value is compared with the worked-out one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Within a fifth of the worked-out value.
    #[default]
    About,
    /// That value or more, such as a bypass capacitor.
    AtLeast,
    /// That value or less, such as a series resistor that adds error.
    AtMost,
}

/// One part the chip needs, or is better with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Support {
    /// Name used in formulas and layout rules, such as `shunt`.
    pub id: String,
    /// Name shown to the person.
    pub label: String,
    /// What it is.
    pub kind: SupportKind,
    /// A pin name or number of the chip, or `#name` for a net inside the circuit.
    pub from: String,
    /// The other end, written the same way.
    pub to: String,
    /// Formula for the value in ohms, farads or henries.
    pub value: String,
    /// Formula for the power it turns to heat, in watts, when that matters.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub power: String,
    /// How a fitted value is compared.
    #[serde(default)]
    pub fit: Fit,
    /// True when the datasheet says the chip does not work properly without it.
    pub required: bool,
    /// Datasheet page.
    pub page: u32,
    /// A few words of that page that ask for it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
}

/// A placement or routing rule that belongs to the circuit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case", deny_unknown_fields)]
pub enum LayoutRule {
    /// The support part sits close to a pin.
    Near {
        /// Support part.
        part: String,
        /// Chip pin.
        pin: String,
        /// Largest gap between the pads, in mm.
        max_mm: f64,
        /// Datasheet page.
        page: u32,
    },
    /// Sense pins reach the support part by tracks that carry nothing else.
    Kelvin {
        /// Support part, usually the shunt.
        part: String,
        /// The two sense pins.
        pins: [String; 2],
        /// Datasheet page.
        page: u32,
    },
    /// The two sense tracks are about equally long.
    Matched {
        /// Support part the tracks end at.
        part: String,
        /// The two sense pins.
        pins: [String; 2],
        /// Largest difference in mm.
        max_mm: f64,
        /// Datasheet page.
        page: u32,
    },
    /// No copper and no other part here, such as under an antenna. Millimetres from the
    /// footprint origin, before the part is turned.
    KeepClear {
        /// Smallest corner.
        min: [f64; 2],
        /// Largest corner.
        max: [f64; 2],
        /// Datasheet page.
        page: u32,
    },
}

/// Something to know that no part or track can stand for, such as a strapping pin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CircuitNote {
    /// One sentence.
    pub text: String,
    /// Datasheet page.
    pub page: u32,
}

/// The application circuit of one part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Circuit {
    /// What the circuit does.
    pub name: String,
    /// Numbers the sizing starts from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<CircuitInput>,
    /// Support parts, in sizing order: a formula may use the parts above it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Support>,
    /// Placement and routing rules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layout: Vec<LayoutRule>,
    /// Notes for the person.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<CircuitNote>,
}

/// The worked-out size of one support part.
#[derive(Clone, Debug, PartialEq)]
pub struct Sized {
    /// Ohms, farads or henries.
    pub value: f64,
    /// Watts turned to heat, when the circuit has a formula for it.
    pub power: Option<f64>,
}

/// The smallest common power rating at least twice the heat, in watts.
pub fn rating(heat: f64) -> f64 {
    [0.063, 0.1, 0.125, 0.25, 0.5, 0.75, 1.0, 2.0, 3.0, 5.0, 10.0]
        .into_iter()
        .find(|r| *r >= 2.0 * heat)
        .unwrap_or_else(|| (2.0 * heat).ceil())
}

/// Values the person typed in place of a circuit's own, by input id.
pub type Inputs = BTreeMap<String, f64>;

fn name_ok(id: &str) -> bool {
    id.len() <= 32
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

impl Circuit {
    /// Check the circuit itself: names, sizes of its lists, and that every formula works out.
    ///
    /// # Rules
    /// - A name is used once, across inputs and parts.
    /// - A layout rule names a part of this circuit.
    pub fn validate(&self) -> Result<(), String> {
        if self.inputs.len() > MAX_ROWS
            || self.parts.len() > MAX_SUPPORT
            || self.layout.len() > MAX_ROWS
            || self.notes.len() > MAX_ROWS
        {
            return Err("the circuit has too many rows".into());
        }
        let long = |s: &String| s.len() > MAX_TEXT || s.chars().any(char::is_control);
        if long(&self.name)
            || self.notes.iter().any(|n| long(&n.text) || n.page == 0)
            || self.inputs.iter().any(|i| long(&i.label) || long(&i.unit))
            || self.parts.iter().any(|p| {
                [&p.label, &p.from, &p.to, &p.value, &p.power, &p.quote]
                    .into_iter()
                    .any(long)
            })
        {
            return Err("a text of the circuit is too long, or a note has no page".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        let ids = self
            .inputs
            .iter()
            .map(|i| &i.id)
            .chain(self.parts.iter().map(|p| &p.id));
        for id in ids {
            if !name_ok(id) {
                return Err(format!("{id:?} is not a name a formula can use"));
            }
            if !seen.insert(id) {
                return Err(format!("the name {id} is used twice"));
            }
        }
        for part in &self.parts {
            if part.page == 0 {
                return Err(format!("{} has no datasheet page", part.label));
            }
            if part.from.is_empty() || part.to.is_empty() || part.from == part.to {
                return Err(format!("{} needs two different ends", part.label));
            }
        }
        for rule in &self.layout {
            let (part, sizes, page): (Option<&String>, Vec<f64>, u32) = match rule {
                LayoutRule::Near {
                    part, max_mm, page, ..
                }
                | LayoutRule::Matched {
                    part, max_mm, page, ..
                } => (Some(part), vec![*max_mm], *page),
                LayoutRule::Kelvin { part, page, .. } => (Some(part), vec![], *page),
                LayoutRule::KeepClear { min, max, page } => {
                    (None, vec![max[0] - min[0], max[1] - min[1]], *page)
                }
            };
            if page == 0 {
                return Err("a layout rule has no datasheet page".into());
            }
            if sizes.iter().any(|s| !s.is_finite() || *s <= 0.0) {
                return Err("a layout rule has no usable size".into());
            }
            if let Some(part) = part
                && !self.parts.iter().any(|p| &p.id == part)
            {
                return Err(format!(
                    "a layout rule names {part}, which is not in the circuit"
                ));
            }
        }
        self.sizes(&Inputs::new()).map(|_| ())
    }

    /// Work out every support part.
    ///
    /// # Rules
    /// - `typed` replaces the circuit's own input values, name by name.
    /// - A result that is zero, negative or not a number is an error that names the part.
    pub fn sizes(&self, typed: &Inputs) -> Result<Vec<Sized>, String> {
        let mut known: Inputs = self
            .inputs
            .iter()
            .map(|i| (i.id.clone(), typed.get(&i.id).copied().unwrap_or(i.value)))
            .collect();
        let mut out = Vec::new();
        for part in &self.parts {
            let work = |formula: &str, known: &Inputs| {
                evaluate(formula, known)
                    .and_then(|v| {
                        if v.is_finite() && v > 0.0 {
                            Ok(v)
                        } else {
                            Err("the inputs give no usable size".to_owned())
                        }
                    })
                    .map_err(|why| format!("{}: {why}", part.label))
            };
            let value = work(&part.value, &known)?;
            known.insert(part.id.clone(), value);
            let power = if part.power.is_empty() {
                None
            } else {
                Some(work(&part.power, &known)?)
            };
            out.push(Sized { value, power });
        }
        Ok(out)
    }
}

impl Fit {
    /// True when a fitted value does for a worked-out one.
    pub fn holds(self, fitted: f64, wanted: f64) -> bool {
        match self {
            Self::About => (fitted - wanted).abs() <= wanted * 0.2,
            Self::AtLeast => fitted >= wanted * 0.99,
            Self::AtMost => fitted <= wanted * 1.01,
        }
    }
}

impl SupportKind {
    /// The kind word a placed component carries, and the first letter of its reference.
    pub fn id(self) -> (&'static str, &'static str) {
        match self {
            Self::Resistor => ("resistor", "R"),
            Self::Capacitor => ("capacitor", "C"),
            Self::Inductor => ("inductor", "L"),
        }
    }

    /// Write a value the way it is written on a schematic: `0.005`, `10k`, `100nF`, `2.2uH`.
    pub fn text(self, value: f64) -> String {
        let steps: &[(f64, &str)] = match self {
            Self::Resistor => &[(1e6, "M"), (1e3, "k"), (0.0, "")],
            Self::Capacitor => &[(1e-6, "uF"), (1e-9, "nF"), (0.0, "pF")],
            Self::Inductor => &[(1e-3, "mH"), (1e-6, "uH"), (0.0, "nH")],
        };
        let unit = |suffix: &str| match suffix {
            "M" => 1e6,
            "k" => 1e3,
            "mH" => 1e-3,
            "uF" | "uH" => 1e-6,
            "nF" | "nH" => 1e-9,
            "pF" => 1e-12,
            _ => 1.0,
        };
        let (_, suffix) = steps
            .iter()
            .find(|(from, _)| value >= from * 0.9999)
            .copied()
            .unwrap_or((0.0, ""));
        let shown = value / unit(suffix);
        // Four significant digits, without trailing zeros.
        let digits = (3 - shown.abs().log10().floor() as i32).clamp(0, 9) as usize;
        let text = format!("{shown:.digits$}");
        let text = if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text
        };
        format!("{text}{suffix}")
    }

    /// The value as a person reads it, with its unit.
    pub fn shown(self, value: f64) -> String {
        let text = self.text(value);
        match self {
            Self::Resistor => format!("{text} ohm"),
            Self::Capacitor | Self::Inductor => text,
        }
    }

    /// A numeric literal for storing on a support part so sizing can read it back.
    pub fn stored_literal(self, value: f64) -> String {
        format!("{value:e}")
    }

    /// Read a schematic value in ohms, farads or henries.
    ///
    /// # Rules
    /// - Upper and lower case M differ for a resistor: `5m` is 0.005 ohm, `5M` is 5 megohm.
    /// - `4k7` and `4R7` are read too.
    pub fn read(self, text: &str) -> Option<f64> {
        let text = text.split_whitespace().collect::<String>();
        let text = text
            .trim_end_matches("ohms")
            .trim_end_matches("ohm")
            .trim_end_matches("Ohm")
            .trim_end_matches(['\u{2126}', '\u{3a9}'])
            .trim_end_matches(match self {
                Self::Resistor => 'R',
                Self::Capacitor => 'F',
                Self::Inductor => 'H',
            });
        let split = text.find(|c: char| !(c.is_ascii_digit() || c == '.'));
        let (whole, rest) = text.split_at(split.unwrap_or(text.len()));
        let mut rest = rest.chars();
        let scale = match rest.next() {
            None | Some('R') => 1.0,
            Some('p') => 1e-12,
            Some('n') => 1e-9,
            Some('u' | '\u{b5}' | '\u{3bc}') => 1e-6,
            Some('m') => 1e-3,
            Some('k' | 'K') => 1e3,
            Some('M') => 1e6,
            Some(_) => return None,
        };
        let after = rest.as_str();
        let number = match (after.is_empty(), after.chars().all(|c| c.is_ascii_digit())) {
            (true, _) => whole.to_owned(),
            (false, true) if !whole.contains('.') => format!("{whole}.{after}"),
            _ => return None,
        };
        let value: f64 = number.parse().ok()?;
        (value.is_finite() && value > 0.0).then_some(value * scale)
    }
}

const E24: [f64; 24] = [
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6,
    6.2, 6.8, 7.5, 8.2, 9.1,
];
/// Steps low-ohm shunts are commonly sold in.
const SHUNT: [f64; 9] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0];

fn stepped(value: f64, steps: &[f64], down: bool) -> f64 {
    if !(value.is_finite() && value > 0.0) {
        return f64::NAN;
    }
    let decade = 10f64.powf(value.log10().floor());
    let choices = [decade / 10.0, decade, decade * 10.0]
        .into_iter()
        .flat_map(|d| steps.iter().map(move |s| s * d));
    let mut best = f64::NAN;
    for choice in choices {
        let better = if down {
            choice <= value * 1.000_001 && (best.is_nan() || choice > best)
        } else {
            best.is_nan() || (choice / value).ln().abs() < (best / value).ln().abs()
        };
        if better {
            best = choice;
        }
    }
    best
}

struct Reader<'a> {
    rest: &'a str,
    known: &'a Inputs,
}

/// Work out a formula.
///
/// # Rules
/// - Knows `+ - * / ^`, brackets, `min max sqrt`, `e24` and `e24_down` (preferred values) and
///   `shunt_down` (the next lower common shunt value). Anything else is an error.
pub fn evaluate(formula: &str, known: &Inputs) -> Result<f64, String> {
    let mut reader = Reader {
        rest: formula,
        known,
    };
    let value = reader.sum(0)?;
    reader.skip();
    if reader.rest.is_empty() {
        Ok(value)
    } else {
        Err(format!("cannot read {:?} in the formula", reader.rest))
    }
}

impl Reader<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn eat(&mut self, c: char) -> bool {
        self.skip();
        match self.rest.strip_prefix(c) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn take(&mut self, keep: impl Fn(char) -> bool) -> String {
        let end = self.rest.find(|c| !keep(c)).unwrap_or(self.rest.len());
        let (taken, rest) = self.rest.split_at(end);
        self.rest = rest;
        taken.to_owned()
    }

    fn sum(&mut self, depth: usize) -> Result<f64, String> {
        if depth > MAX_DEPTH {
            return Err("the formula is nested too deeply".into());
        }
        let mut value = self.product(depth)?;
        loop {
            if self.eat('+') {
                value += self.product(depth)?;
            } else if self.eat('-') {
                value -= self.product(depth)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn product(&mut self, depth: usize) -> Result<f64, String> {
        let mut value = self.power(depth)?;
        loop {
            if self.eat('*') {
                value *= self.power(depth)?;
            } else if self.eat('/') {
                value /= self.power(depth)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn power(&mut self, depth: usize) -> Result<f64, String> {
        let base = self.atom(depth)?;
        if self.eat('^') {
            Ok(base.powf(self.atom(depth)?))
        } else {
            Ok(base)
        }
    }

    fn atom(&mut self, depth: usize) -> Result<f64, String> {
        self.skip();
        if self.eat('(') {
            let value = self.sum(depth + 1)?;
            return if self.eat(')') {
                Ok(value)
            } else {
                Err("a bracket is not closed".into())
            };
        }
        if self.rest.starts_with(|c: char| c.is_ascii_digit()) {
            let mut text = self.take(|c| c.is_ascii_digit() || c == '.');
            // `100e-9`, but not the start of a name.
            let exponent = self.rest.strip_prefix(['e', 'E']).and_then(|rest| {
                let digits = rest.strip_prefix(['-', '+']).unwrap_or(rest);
                let count = digits.chars().take_while(char::is_ascii_digit).count();
                let sign = rest.len() - digits.len();
                (count > 0).then(|| 1 + sign + count)
            });
            if let Some(length) = exponent {
                let (taken, rest) = self.rest.split_at(length);
                text.push_str(taken);
                self.rest = rest;
            }
            return text
                .parse()
                .map_err(|_| format!("{text:?} is not a number"));
        }
        let name = self.take(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if name.is_empty() {
            return Err("the formula is not complete".into());
        }
        if !self.eat('(') {
            return self
                .known
                .get(&name)
                .copied()
                .ok_or_else(|| format!("the formula uses {name}, which is not known"));
        }
        let mut values = vec![self.sum(depth + 1)?];
        while self.eat(',') {
            values.push(self.sum(depth + 1)?);
        }
        if !self.eat(')') {
            return Err("a bracket is not closed".into());
        }
        match (name.as_str(), values.as_slice()) {
            ("min", v) => Ok(v.iter().copied().fold(f64::INFINITY, f64::min)),
            ("max", v) => Ok(v.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
            ("sqrt", [v]) => Ok(v.sqrt()),
            ("e24", [v]) => Ok(stepped(*v, &E24, false)),
            ("e24_down", [v]) => Ok(stepped(*v, &E24, true)),
            ("shunt_down", [v]) => Ok(stepped(*v, &SHUNT, true)),
            _ => Err(format!("the formula uses {name}(), which is not known")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(formula: &str) -> Result<f64, String> {
        evaluate(formula, &Inputs::from([("x".to_owned(), 8.0)]))
    }

    #[test]
    fn formulas_follow_the_usual_order() -> Result<(), String> {
        assert_eq!(work("1 + 2 * x ^ 2 / 4")?, 33.0);
        assert_eq!(work("(1 + 2) * min(x, 3)")?, 9.0);
        assert!((work("100e-9 * 10")? - 1e-6).abs() < 1e-15);
        assert_eq!(work("e24(4.6)")?, 4.7);
        assert_eq!(work("shunt_down(0.0005625)")?, 0.0005);
        Ok(())
    }

    #[test]
    fn a_formula_is_arithmetic_only() {
        for bad in ["", "1 +", "(1", "y", "open(1)", "1; 2", "x x", "1..2"] {
            assert!(work(bad).is_err(), "{bad}");
        }
        assert!(work(&"(".repeat(5000)).is_err());
    }

    #[test]
    fn values_read_back_as_written() {
        use SupportKind::{Capacitor, Inductor, Resistor};
        for (kind, value, text) in [
            (Resistor, 0.0005, "0.0005"),
            (Resistor, 4700.0, "4.7k"),
            (Resistor, 1e6, "1M"),
            (Capacitor, 100e-9, "100nF"),
            (Capacitor, 22e-6, "22uF"),
            (Inductor, 2.2e-6, "2.2uH"),
        ] {
            assert_eq!(kind.text(value), text);
            let read = kind.read(text).unwrap_or_default();
            assert!((read / value - 1.0).abs() < 1e-9, "{text} {read}");
        }
        assert_eq!(Resistor.read("5m"), Some(0.005));
        assert_eq!(Resistor.read("4k7"), Some(4700.0));
        assert_eq!(Resistor.read("10 ohm"), Some(10.0));
        assert!(
            Capacitor
                .read("0.1uF")
                .is_some_and(|f| (f / 100e-9 - 1.0).abs() < 1e-9)
        );
        assert_eq!(Resistor.read("INA180"), None);
    }
}

#[cfg(test)]
mod datasheet_tests {
    use super::*;

    const INA180: &str = include_str!("../fixtures/part_draft/ina180a1-circuit.json");
    const WROOM: &str = include_str!("../fixtures/part_draft/esp32-wroom-32e-circuit.json");

    fn read(json: &str) -> Result<Circuit, String> {
        let circuit: Circuit = serde_json::from_str(json).map_err(|e| e.to_string())?;
        circuit.validate()?;
        Ok(circuit)
    }

    /// The datasheet's own worked example: 40 A and at most 900 mW give 0.5 milliohm.
    #[test]
    fn the_shunt_matches_the_datasheet_example() -> Result<(), String> {
        let circuit = read(INA180)?;
        let typed = Inputs::from([
            ("i_max".to_owned(), 40.0),
            ("p_max".to_owned(), 0.9),
            ("supply".to_owned(), 5.0),
            ("gain".to_owned(), 200.0),
        ]);
        let sizes = circuit.sizes(&typed)?;
        let shunt = sizes.first().ok_or("no shunt")?;
        assert!((shunt.value - 0.0005).abs() < 1e-9, "{shunt:?}");
        assert!(shunt.power.is_some_and(|p| (p - 0.8).abs() < 1e-9));
        assert_eq!(rating(0.8), 2.0);
        Ok(())
    }

    #[test]
    fn a_small_supply_limits_the_shunt_through_the_gain() -> Result<(), String> {
        let typed = Inputs::from([("i_max".to_owned(), 1.0), ("p_max".to_owned(), 1.0)]);
        let sizes = read(INA180)?.sizes(&typed)?;
        // 3.27 V over a gain of 20 at 1 A allows 163 milliohm; the next step down is 150.
        assert!(sizes.first().is_some_and(|s| (s.value - 0.15).abs() < 1e-9));
        let zero = Inputs::from([("i_max".to_owned(), 0.0)]);
        assert!(read(INA180)?.sizes(&zero).is_err());
        Ok(())
    }

    #[test]
    fn a_circuit_with_a_broken_row_is_refused() -> Result<(), String> {
        let good = read(WROOM)?;
        let mut twice = good.clone();
        twice.parts.extend(good.parts.first().cloned());
        assert!(twice.validate().is_err());
        let mut pageless = good.clone();
        if let Some(part) = pageless.parts.first_mut() {
            part.page = 0;
        }
        assert!(pageless.validate().is_err());
        let mut lost = good;
        lost.layout.push(LayoutRule::Near {
            part: "nothing".into(),
            pin: "EN".into(),
            max_mm: 3.0,
            page: 1,
        });
        assert!(lost.validate().is_err());
        Ok(())
    }
}
