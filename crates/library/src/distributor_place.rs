//! What a distributor search row becomes on a drawing. A distributor sends words
//! and prices, never a symbol or a footprint, so this module reads the words,
//! suggests a symbol shape and a package, and builds both once the person has
//! agreed to them.
//!
//! # Rules
//! - A suggestion comes from the source's own text. Text that does not say
//!   leaves the field empty; nothing is read from a part number.
//! - A pin order is never chosen here. A polarised part or a transistor has
//!   no default order, and [`PartShape::needs_pin_check`] says which shapes
//!   the person must check against the datasheet.
//! - A footprint is generated only for a package whose standard dimensions
//!   are fixed. Any other package is matched by name or left to the person.
//!
//! # Dependencies
//! - crates/library/src/package_text.rs (`read_packages`)
//! - crates/library/src/listing.rs (`category_from`)
//! - crates/library/src/sources.rs (`PartResult`)
use crate::listing::{Category, category_from};
use crate::package_text::{Context, Package, read_packages};
use crate::sources::PartResult;
use crate::{FootprintDefinition, Graphic, SymbolDefinition, SymbolPin, UnitGraphic};
use pcbcraft_geom::Point;

/// Most pins a generated numbered symbol carries.
pub const MAX_PLACE_PINS: u32 = 256;

/// The symbol a distributor part is placed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartShape {
    /// A two pin resistor.
    Resistor,
    /// A two pin capacitor with no polarity.
    Capacitor,
    /// A two pin capacitor with a positive side.
    PolarCapacitor,
    /// A coil or ferrite bead.
    Inductor,
    /// A diode other than a light emitting one.
    Diode,
    /// A light emitting diode.
    Led,
    /// An NPN transistor.
    Npn,
    /// A PNP transistor.
    Pnp,
    /// An N-channel field effect transistor.
    NChannel,
    /// A P-channel field effect transistor.
    PChannel,
    /// A pin header.
    Header,
    /// A box with numbered pins, for an integrated circuit or anything else.
    Numbered,
}

impl PartShape {
    /// Every shape, in the order a list offers them.
    pub const ALL: [PartShape; 12] = [
        Self::Resistor,
        Self::Capacitor,
        Self::PolarCapacitor,
        Self::Inductor,
        Self::Diode,
        Self::Led,
        Self::Npn,
        Self::Pnp,
        Self::NChannel,
        Self::PChannel,
        Self::Header,
        Self::Numbered,
    ];

    /// The pin count the shape fixes, if it fixes one.
    pub fn fixed_pins(self) -> Option<u32> {
        match self {
            Self::Resistor
            | Self::Capacitor
            | Self::PolarCapacitor
            | Self::Inductor
            | Self::Diode
            | Self::Led => Some(2),
            Self::Npn | Self::Pnp | Self::NChannel | Self::PChannel => Some(3),
            Self::Header | Self::Numbered => None,
        }
    }

    /// True when the person must compare the pins with the datasheet, because
    /// which pad does what differs between makers.
    pub fn needs_pin_check(self) -> bool {
        !matches!(self, Self::Resistor | Self::Capacitor | Self::Inductor)
    }

    /// The possible pin names of pads 1, 2 and so on. Empty when the shape has
    /// no named pins. The caller must have the person pick one.
    pub fn pin_orders(self) -> &'static [&'static [&'static str]] {
        match self {
            Self::Diode | Self::Led => &[&["K", "A"], &["A", "K"]],
            Self::PolarCapacitor => &[&["+", "-"], &["-", "+"]],
            Self::Npn | Self::Pnp => &[
                &["B", "E", "C"],
                &["B", "C", "E"],
                &["E", "B", "C"],
                &["E", "C", "B"],
                &["C", "B", "E"],
                &["C", "E", "B"],
            ],
            Self::NChannel | Self::PChannel => &[
                &["G", "S", "D"],
                &["G", "D", "S"],
                &["S", "G", "D"],
                &["S", "D", "G"],
                &["D", "G", "S"],
                &["D", "S", "G"],
            ],
            _ => &[],
        }
    }

    /// The reference letter of a placed part.
    pub fn reference(self) -> &'static str {
        match self {
            Self::Resistor => "R",
            Self::Capacitor | Self::PolarCapacitor => "C",
            Self::Inductor => "L",
            Self::Diode | Self::Led => "D",
            Self::Npn | Self::Pnp | Self::NChannel | Self::PChannel => "Q",
            Self::Header => "J",
            Self::Numbered => "U",
        }
    }

    fn keywords(self) -> &'static str {
        match self {
            Self::Resistor => "resistor",
            Self::Capacitor => "capacitor",
            Self::PolarCapacitor => "capacitor polarised",
            Self::Inductor => "inductor",
            Self::Diode => "diode",
            Self::Led => "led",
            Self::Npn => "transistor npn",
            Self::Pnp => "transistor pnp",
            Self::NChannel => "mosfet n-channel",
            Self::PChannel => "mosfet p-channel",
            Self::Header => "connector header",
            Self::Numbered => "",
        }
    }
}

/// What the source's text says about one part. Every field may be unknown.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// The symbol shape the words name.
    pub shape: Option<PartShape>,
    /// The package the words name.
    pub package: Option<Package>,
    /// Pin count from the package or the connector's position count.
    pub pins: Option<u32>,
    /// A value such as `10k` or `100nF`, when the text states one.
    pub value: Option<String>,
}

/// Read the source's description and category text into a suggestion.
pub fn suggest(part: &PartResult) -> Suggestion {
    let text = format!("{} {}", part.kind, part.description).to_uppercase();
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '/' | '(' | ')' | ':'))
        .filter(|w| !w.is_empty())
        .collect();
    let shape = shape_of(&words, part);
    let context = Context {
        chip: matches!(
            shape,
            Some(
                PartShape::Resistor
                    | PartShape::Capacitor
                    | PartShape::PolarCapacitor
                    | PartShape::Inductor
                    | PartShape::Diode
                    | PartShape::Led
            )
        ),
        diode: matches!(shape, Some(PartShape::Diode | PartShape::Led)),
        header: shape == Some(PartShape::Header),
        crystal: words
            .iter()
            .any(|w| w.starts_with("CRYSTAL") || w.starts_with("OSCILLATOR")),
    };
    let package = read_packages(&part.package, &text, context);
    let pins = package
        .as_ref()
        .and_then(|p| p.pins)
        .or_else(|| shape.and_then(PartShape::fixed_pins));
    Suggestion {
        shape,
        package,
        pins,
        value: value_of(&words, shape),
    }
}

fn shape_of(words: &[&str], part: &PartResult) -> Option<PartShape> {
    let any = |wanted: &[&str]| words.iter().any(|w| wanted.contains(w));
    let starts = |wanted: &[&str]| {
        words
            .iter()
            .any(|w| wanted.iter().any(|p| w.starts_with(p)))
    };
    if any(&["IC", "ICS", "MCU", "LDO", "OPAMP", "ARRAY", "NETWORK"])
        || starts(&[
            "DRIVER",
            "REGULATOR",
            "MICROCONTROLLER",
            "AMPLIFIER",
            "CONVERTER",
        ])
    {
        return Some(PartShape::Numbered);
    }
    if starts(&["CONN", "HEADER", "HDR"]) {
        return Some(if starts(&["HEADER", "HDR"]) {
            PartShape::Header
        } else {
            PartShape::Numbered
        });
    }
    if starts(&["MOSFET"]) || any(&["FET"]) {
        if any(&["P-CH", "P-CHANNEL", "PCH", "P-CHAN"]) {
            return Some(PartShape::PChannel);
        }
        if any(&["N-CH", "N-CHANNEL", "NCH", "N-CHAN"]) {
            return Some(PartShape::NChannel);
        }
        return None;
    }
    if any(&["NPN"]) {
        return Some(PartShape::Npn);
    }
    if any(&["PNP"]) {
        return Some(PartShape::Pnp);
    }
    if any(&["LED", "LEDS"]) {
        return Some(PartShape::Led);
    }
    if any(&["TVS"]) || starts(&["DIODE", "SCHOTTKY", "ZENER", "RECTIFIER"]) {
        return Some(PartShape::Diode);
    }
    if any(&["RES"]) || starts(&["RESISTOR"]) {
        return Some(PartShape::Resistor);
    }
    if any(&["CAP"]) || starts(&["CAPACITOR"]) {
        if starts(&["ALUM", "ELEC", "TANT", "POLYMER"]) {
            return Some(PartShape::PolarCapacitor);
        }
        // With no word for the dielectric, polarity is unknown.
        let unpolarised = any(&[
            "CER", "MLCC", "X5R", "X6S", "X7R", "X7S", "C0G", "NP0", "FILM",
        ]) || starts(&["CERAMIC"]);
        return unpolarised.then_some(PartShape::Capacitor);
    }
    if any(&["IND"]) || starts(&["INDUCTOR", "FERRITE", "CHOKE"]) {
        return Some(PartShape::Inductor);
    }
    match category_from("", &format!("{} {}", part.kind, part.description)) {
        Category::Resistor => Some(PartShape::Resistor),
        Category::Inductor => Some(PartShape::Inductor),
        Category::Diode => Some(PartShape::Diode),
        Category::Led => Some(PartShape::Led),
        Category::IcRegulator
        | Category::IcMcu
        | Category::IcLogic
        | Category::IcAnalog
        | Category::Module => Some(PartShape::Numbered),
        _ => None,
    }
}

/// A number with an SI prefix, such as `10K`, `4.7` or `0.1`.
fn number(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.')
        && text.parse::<f64>().is_ok()
}

fn value_of(words: &[&str], shape: Option<PartShape>) -> Option<String> {
    let shape = shape?;
    for (i, word) in words.iter().enumerate() {
        match shape {
            PartShape::Resistor => {
                let head = word
                    .strip_suffix("OHMS")
                    .or_else(|| word.strip_suffix("OHM"));
                let Some(head) = head else { continue };
                let head = if head.is_empty() {
                    i.checked_sub(1).map(|b| words[b])?
                } else {
                    head
                };
                let joined;
                let head = if matches!(head, "K" | "M") {
                    joined = format!("{}{head}", i.checked_sub(1).map(|b| words[b])?);
                    &joined
                } else {
                    head
                };
                let (digits, prefix) = match head.strip_suffix(['K', 'M']) {
                    Some(d) => (d, if head.ends_with('K') { "k" } else { "M" }),
                    None => (head, ""),
                };
                if number(digits) {
                    return Some(format!("{digits}{prefix}"));
                }
            }
            PartShape::Capacitor | PartShape::PolarCapacitor => {
                for (suffix, unit) in [("PF", "pF"), ("NF", "nF"), ("UF", "uF"), ("MF", "mF")] {
                    if word.strip_suffix(suffix).is_some_and(number) {
                        return Some(format!("{}{unit}", word.strip_suffix(suffix)?));
                    }
                }
            }
            PartShape::Inductor => {
                for (suffix, unit) in [("NH", "nH"), ("UH", "uH"), ("MH", "mH")] {
                    if word.strip_suffix(suffix).is_some_and(number) {
                        return Some(format!("{}{unit}", word.strip_suffix(suffix)?));
                    }
                }
            }
            _ => return None,
        }
    }
    None
}

/// A library name made from a part number: letters, digits and `-_.+` only.
pub fn place_name(mpn: &str) -> String {
    let name: String = mpn
        .trim()
        .chars()
        .take(96)
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.+".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        "part".to_owned()
    } else {
        name
    }
}

/// The pad numbers a symbol must carry to sit on `footprint`.
pub fn pad_numbers(footprint: &FootprintDefinition) -> Vec<String> {
    let mut numbers: Vec<String> = Vec::new();
    for pad in &footprint.pads {
        let n = pad.number.trim();
        if !n.is_empty() && !numbers.iter().any(|x| x == n) {
            numbers.push(n.to_owned());
        }
    }
    numbers
}

fn line(a: (f64, f64), b: (f64, f64)) -> Graphic {
    Graphic::Line {
        start: Point::new(a.0, a.1),
        end: Point::new(b.0, b.1),
        width: 0.254,
        layer: String::new(),
    }
}

fn pin(number: &str, name: &str, x: f64, y: f64, angle: f64) -> SymbolPin {
    SymbolPin {
        number: number.into(),
        name: name.into(),
        position: Point::new(x, y),
        angle,
        length: 2.54,
        electrical_type: "passive".into(),
        unit: 1,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    }
}

/// Build the symbol of `shape` for the pad `numbers`, named `name`.
///
/// # Rules
/// - A shape with pin orders needs `order`, an index into
///   [`PartShape::pin_orders`]; there is no default.
/// - A numbered or header symbol names each pin by its number only.
pub fn place_symbol(
    name: &str,
    shape: PartShape,
    order: Option<usize>,
    numbers: &[String],
) -> Result<SymbolDefinition, String> {
    if let Some(pins) = shape.fixed_pins()
        && numbers.len() != pins as usize
    {
        return Err(format!(
            "this symbol has {pins} pins and the footprint has {} pads",
            numbers.len()
        ));
    }
    if numbers.is_empty() || numbers.len() > MAX_PLACE_PINS as usize {
        return Err("say how many pins the part has, from 1 to 256".into());
    }
    let names: Vec<String> = if shape.pin_orders().is_empty() {
        numbers.to_vec()
    } else {
        let order = order
            .and_then(|i| shape.pin_orders().get(i))
            .ok_or("choose the pin order from the datasheet")?;
        order.iter().map(|n| (*n).to_owned()).collect()
    };
    let (pins, graphics) = match shape.fixed_pins() {
        Some(2) => two_terminal(shape, numbers, &names),
        Some(3) => three_terminal(shape, numbers, &names),
        _ => boxed(numbers),
    };
    let symbol = SymbolDefinition {
        name: name.to_owned(),
        reference: shape.reference().into(),
        value: name.to_owned(),
        description: String::new(),
        keywords: shape.keywords().into(),
        footprint: String::new(),
        set: String::new(),
        pins,
        graphics: graphics
            .into_iter()
            .map(|primitive| UnitGraphic {
                unit: 1,
                body_style: 1,
                primitive,
            })
            .collect(),
        extends: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    symbol
        .validate()
        .map_err(|e| format!("the symbol is not usable: {e}"))?;
    Ok(symbol)
}

fn rect(a: (f64, f64), b: (f64, f64)) -> Graphic {
    Graphic::Rectangle {
        start: Point::new(a.0, a.1),
        end: Point::new(b.0, b.1),
        width: 0.254,
        fill: "none".into(),
        layer: String::new(),
    }
}

fn two_terminal(
    shape: PartShape,
    numbers: &[String],
    names: &[String],
) -> (Vec<SymbolPin>, Vec<Graphic>) {
    let pins = vec![
        pin(&numbers[0], &names[0], -5.08, 0.0, 0.0),
        pin(&numbers[1], &names[1], 5.08, 0.0, 180.0),
    ];
    let mut body = vec![];
    match shape {
        PartShape::Resistor => body.push(rect((-2.54, -1.016), (2.54, 1.016))),
        PartShape::Inductor => {
            body.push(rect((-2.54, -0.762), (2.54, 0.762)));
            body.push(line((-2.54, -1.524), (2.54, -1.524)));
        }
        PartShape::Capacitor | PartShape::PolarCapacitor => {
            body.push(line((-2.54, 0.0), (-0.635, 0.0)));
            body.push(line((0.635, 0.0), (2.54, 0.0)));
            body.push(line((-0.635, -1.778), (-0.635, 1.778)));
            body.push(line((0.635, -1.778), (0.635, 1.778)));
            if shape == PartShape::PolarCapacitor {
                let x = if names[0] == "+" { -1.778 } else { 1.778 };
                body.push(line((x - 0.508, -1.524), (x + 0.508, -1.524)));
                body.push(line((x, -2.032), (x, -1.016)));
            }
        }
        _ => {
            // The bar is on the cathode's side.
            let s = if names[0] == "K" { -1.0 } else { 1.0 };
            body.push(line((-2.54, 0.0), (2.54, 0.0)));
            body.push(line((-1.27 * s, -1.27), (-1.27 * s, 1.27)));
            body.push(line((-1.27 * s, -1.27), (1.27 * s, 0.0)));
            body.push(line((1.27 * s, 0.0), (-1.27 * s, 1.27)));
            body.push(line((1.27 * s, -1.27), (1.27 * s, 1.27)));
            if shape == PartShape::Led {
                body.push(line((0.0, -1.524), (1.27, -2.794)));
                body.push(line((1.016, -1.524), (2.286, -2.794)));
            }
        }
    }
    (pins, body)
}

fn three_terminal(
    shape: PartShape,
    numbers: &[String],
    names: &[String],
) -> (Vec<SymbolPin>, Vec<Graphic>) {
    let pins = numbers
        .iter()
        .zip(names)
        .map(|(number, name)| match name.as_str() {
            "B" | "G" => pin(number, name, -5.08, 0.0, 0.0),
            "C" | "D" => pin(number, name, 2.54, -5.08, 270.0),
            _ => pin(number, name, 2.54, 5.08, 90.0),
        })
        .collect();
    let mut body = vec![
        line((-2.54, 0.0), (0.0, 0.0)),
        line((0.0, -2.54), (0.0, 2.54)),
        line((0.0, -1.27), (2.54, -2.54)),
        line((0.0, 1.27), (2.54, 2.54)),
    ];
    // The arrow tip points out for NPN and N-channel, in for the others.
    let (tip, tail) = if matches!(shape, PartShape::Npn | PartShape::NChannel) {
        ((2.032, 2.286), 0.762)
    } else {
        ((0.508, 1.524), 1.778)
    };
    body.push(line(tip, (tail, tip.1 - 0.254)));
    body.push(line(tip, (tail + 0.254, tip.1 + 0.508)));
    if matches!(shape, PartShape::NChannel | PartShape::PChannel) {
        body.push(line((-0.762, -2.032), (-0.762, 2.032)));
    }
    (pins, body)
}

fn boxed(numbers: &[String]) -> (Vec<SymbolPin>, Vec<Graphic>) {
    const GRID: f64 = 2.54;
    const HALF_WIDTH: f64 = 6.35;
    let left = numbers.len().div_ceil(2);
    let pins = numbers
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if i < left {
                pin(n, n, -(HALF_WIDTH + GRID), i as f64 * GRID, 0.0)
            } else {
                pin(n, n, HALF_WIDTH + GRID, (i - left) as f64 * GRID, 180.0)
            }
        })
        .collect();
    let body = vec![rect((-HALF_WIDTH, -GRID), (HALF_WIDTH, left as f64 * GRID))];
    (pins, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package_text::read_package;

    fn part(description: &str) -> PartResult {
        PartResult {
            source: "Mouser".into(),
            mpn: "X".into(),
            manufacturer: "Y".into(),
            description: description.into(),
            kind: String::new(),
            distributor: "Mouser".into(),
            sku: "1-X".into(),
            stock: 0,
            price_breaks: vec![],
            lifecycle: String::new(),
            datasheet_url: String::new(),
            product_url: String::new(),
            retrieved_at: 0,
            package: String::new(),
        }
    }

    #[test]
    fn a_resistor_line_gives_shape_package_and_value() {
        let s = suggest(&part("RES SMD 10K OHM 1% 1/10W 0603"));
        assert_eq!(s.shape, Some(PartShape::Resistor));
        assert_eq!(s.package.map(|p| p.label()).as_deref(), Some("0603"));
        assert_eq!(s.pins, Some(2));
        assert_eq!(s.value.as_deref(), Some("10k"));
    }

    #[test]
    fn common_lines_are_read_as_their_kind() {
        for (text, shape, package, value) in [
            (
                "Multilayer Ceramic Capacitors 0.1UF 50V X7R 0402",
                PartShape::Capacitor,
                "0402",
                Some("0.1uF"),
            ),
            (
                "CAP ALUM 100UF 20% 25V SMD",
                PartShape::PolarCapacitor,
                "",
                Some("100uF"),
            ),
            (
                "FIXED IND 4.7UH 1A 0805",
                PartShape::Inductor,
                "0805",
                Some("4.7uH"),
            ),
            (
                "DIODE SCHOTTKY 40V 1A SOD123",
                PartShape::Diode,
                "SOD-123",
                None,
            ),
            ("LED RED CLEAR 0603 SMD", PartShape::Led, "0603", None),
            (
                "TRANS NPN 40V 0.2A SOT23-3",
                PartShape::Npn,
                "SOT-23-3",
                None,
            ),
            (
                "MOSFET N-CH 30V 5.8A SOT-23",
                PartShape::NChannel,
                "SOT-23-3",
                None,
            ),
            (
                "IC REGULATOR LINEAR 3.3V 8-SOIC",
                PartShape::Numbered,
                "SOIC-8",
                None,
            ),
            (
                "CONN HEADER VERT 8POS 2.54MM SINGLE",
                PartShape::Header,
                "Header 1x8 2.54 mm",
                None,
            ),
        ] {
            let s = suggest(&part(text));
            assert_eq!(s.shape, Some(shape), "{text}");
            assert_eq!(
                s.package.map(|p| p.label()).unwrap_or_default(),
                package,
                "{text}"
            );
            assert_eq!(s.value.as_deref(), value, "{text}");
        }
    }

    #[test]
    fn text_that_does_not_say_stays_unknown() {
        assert_eq!(suggest(&part("Widget")).shape, None);
        assert_eq!(suggest(&part("CAP 10UF 25V")).shape, None);
        assert_eq!(suggest(&part("MOSFET 30V SOT23")).shape, None);
        let header = suggest(&part("CONN HEADER 8POS"));
        assert!(
            header.package.and_then(|p| p.footprint()).is_none(),
            "no pitch, so no footprint"
        );
        assert_eq!(header.pins, Some(8));
        let qfn = suggest(&part("IC MCU QFN-32"));
        assert!(qfn.package.and_then(|p| p.footprint()).is_none());
    }

    #[test]
    fn every_standard_package_makes_a_footprint_with_its_pin_count() -> Result<(), String> {
        let context = |chip: bool, header: bool| Context {
            chip,
            header,
            ..Context::default()
        };
        let chips = crate::package_text::CHIPS
            .iter()
            .map(|c| (c.0, context(true, false)));
        let named = [
            "SOT-23-3", "SOT-23-5", "SOT-23-6", "SOD-123", "SOD-323", "SOIC-8", "SOIC-16",
            "TSSOP-14", "MSOP-8", "MSOP-10", "DIP-8",
        ]
        .into_iter()
        .map(|t| (t, context(false, false)));
        let headers = ["HEADER 1X8 2.54MM", "HEADER 2X5 2MM"]
            .into_iter()
            .map(|t| (t, context(false, true)));
        for (text, context) in chips.chain(named).chain(headers) {
            let package = read_package(text, context).ok_or(text)?;
            let fp = package
                .footprint()
                .ok_or_else(|| format!("no footprint for {text}"))?;
            assert_eq!(Some(pad_numbers(&fp).len() as u32), package.pins, "{text}");
        }
        Ok(())
    }

    #[test]
    fn a_polarised_part_has_no_default_pin_order() -> Result<(), String> {
        let numbers = vec!["1".to_owned(), "2".to_owned()];
        assert!(place_symbol("d", PartShape::Diode, None, &numbers).is_err());
        let d = place_symbol("d", PartShape::Diode, Some(0), &numbers)?;
        assert_eq!(d.pins[0].name, "K");
        let d = place_symbol("d", PartShape::Diode, Some(1), &numbers)?;
        assert_eq!(d.pins[0].name, "A");
        Ok(())
    }

    #[test]
    fn every_shape_builds_a_valid_symbol() -> Result<(), String> {
        for shape in PartShape::ALL {
            let pins = shape.fixed_pins().unwrap_or(8);
            let numbers: Vec<String> = (1..=pins).map(|n| n.to_string()).collect();
            let order = (!shape.pin_orders().is_empty()).then_some(0);
            let symbol = place_symbol("p", shape, order, &numbers)?;
            assert_eq!(symbol.pins.len(), pins as usize);
        }
        Ok(())
    }
}
