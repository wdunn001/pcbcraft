//! The package a part's text names: `8-SOIC (0.154", 3.90mm Width)`,
//! `SOT-23-5`, `0603 (1608 Metric)`, `QFN-32 5x5mm 0.5mm pitch`. The same
//! reader takes apart footprint names, so both sides compare as one form.
//!
//! # Rules
//! - A fact the text does not state stays empty. The only defaults are the
//!   standard pitch and body of SOIC, TSSOP and MSOP, applied by the
//!   constructors of this module.
//! - A land pattern is made only when the standard fixes every dimension.
//!
//! # Dependencies
//! - crates/library/src/footprint_generate.rs (`generate_footprint`)
use crate::{FootprintDefinition, LandPatternDensity, LandPatternParams, generate_footprint};

/// Most pins a package read from text may have.
pub const MAX_PACKAGE_PINS: u32 = 256;

/// Longest text that is read.
const MAX_TEXT: usize = 1024;

/// Imperial chip code, metric code, body length and width in millimetres.
pub(crate) const CHIPS: [(&str, &str, f64, f64); 9] = [
    ("0201", "0603", 0.6, 0.3),
    ("0402", "1005", 1.0, 0.5),
    ("0603", "1608", 1.6, 0.8),
    ("0805", "2012", 2.0, 1.25),
    ("1206", "3216", 3.2, 1.6),
    ("1210", "3225", 3.2, 2.5),
    ("1812", "4532", 4.5, 3.2),
    ("2010", "5025", 5.0, 2.5),
    ("2512", "6332", 6.35, 3.2),
];

/// Package families the reader knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Two terminal chip.
    Chip,
    /// SOT-23 and TSOT-23.
    Sot23,
    /// SOT-223.
    Sot223,
    /// SOT-89.
    Sot89,
    /// SC-70, SOT-323 and SOT-363.
    Sc70,
    /// SOD diode bodies.
    Sod,
    /// SMA, SMB and SMC diode bodies.
    Smx,
    /// Small outline, 1.27 mm pitch.
    Soic,
    /// SSOP and QSOP.
    Ssop,
    /// TSSOP.
    Tssop,
    /// MSOP.
    Msop,
    /// Through hole dual row.
    Dip,
    /// Quad flat, no leads.
    Qfn,
    /// Dual flat, no leads.
    Dfn,
    /// Quad flat, leaded.
    Qfp,
    /// Ball grid.
    Bga,
    /// TO transistor bodies.
    To,
    /// A pin header.
    Header,
    /// A USB Type-C receptacle.
    UsbC,
    /// A crystal or oscillator body.
    Crystal,
}

/// One package as text states it.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    /// The family.
    pub family: Family,
    /// Chip code, SOD suffix, SMA/SMB/SMC, TO number or crystal size; else empty.
    pub code: String,
    /// Signal pins, not counting an exposed pad.
    pub pins: Option<u32>,
    /// Pin pitch in millimetres.
    pub pitch: Option<f64>,
    /// Body length and width in millimetres, longest first.
    pub body: Option<(f64, f64)>,
    /// Body width in millimetres when only the width is stated.
    pub width: Option<f64>,
    /// The text names an exposed pad.
    pub exposed: bool,
    /// Rows of a header.
    pub rows: Option<u32>,
    /// True when [`Self::width`] was filled from the family standard, not from text.
    pub standard_body: bool,
    /// True when the family has no one standard body width, such as `SOP`.
    pub(crate) no_standard_width: bool,
}

impl Package {
    pub(crate) fn new(family: Family) -> Self {
        Self {
            family,
            code: String::new(),
            pins: None,
            pitch: None,
            body: None,
            width: None,
            exposed: false,
            rows: None,
            standard_body: false,
            no_standard_width: false,
        }
    }

    /// True when [`Self::footprint`] may be preselected with no library name to confirm it.
    pub fn generated_confident(&self) -> bool {
        if self.footprint().is_none() {
            return false;
        }
        match self.family {
            Family::Soic => match self.pins {
                Some(n) if n < 16 => true,
                Some(16) => !self.standard_body,
                _ => false,
            },
            Family::Sot223 | Family::Sot89 | Family::To | Family::UsbC | Family::Crystal => false,
            Family::Qfn | Family::Dfn | Family::Qfp | Family::Bga | Family::Ssop => false,
            _ => true,
        }
    }

    /// The name shown to the person.
    pub fn label(&self) -> String {
        let pins = self.pins.map(|n| format!("-{n}")).unwrap_or_default();
        match self.family {
            Family::Chip => self.code.clone(),
            Family::Sot23 => format!("SOT-23{pins}"),
            Family::Sot223 => "SOT-223".into(),
            Family::Sot89 => "SOT-89".into(),
            Family::Sc70 => format!("SC-70{pins}"),
            Family::Sod => format!("SOD-{}", self.code),
            Family::Smx => self.code.clone(),
            Family::Soic if self.wide() => format!("SOIC{pins} wide"),
            Family::Soic => format!("SOIC{pins}"),
            Family::Ssop => format!("SSOP{pins}"),
            Family::Tssop => format!("TSSOP{pins}"),
            Family::Msop => format!("MSOP{pins}"),
            Family::Dip => format!("DIP{pins}"),
            Family::Qfn => format!("QFN{pins}"),
            Family::Dfn => format!("DFN{pins}"),
            Family::Qfp => format!("QFP{pins}"),
            Family::Bga => format!("BGA{pins}"),
            Family::To => format!("TO-{}", self.code),
            Family::Header => {
                let rows = self.rows.unwrap_or(1);
                let per = self.pins.unwrap_or(0) / rows.max(1);
                match self.pitch {
                    Some(p) => format!("Header {rows}x{per} {p} mm"),
                    None => format!("Header {rows}x{per}"),
                }
            }
            Family::UsbC => format!("USB-C{pins}"),
            Family::Crystal if self.code.is_empty() => "Crystal".into(),
            Family::Crystal => format!("Crystal {}", self.code),
        }
    }

    /// True for a small outline body wider than the narrow one.
    fn wide(&self) -> bool {
        self.width.is_some_and(|w| w > 4.5)
    }

    fn params(&self, name: String, pins: u32, length: f64, width: f64) -> LandPatternParams {
        LandPatternParams {
            name,
            pin_count: pins,
            pitch: self.pitch.unwrap_or(0.0),
            body_length: length,
            body_width: width,
            ..LandPatternParams::default()
        }
    }

    /// The land pattern from the package's standard dimensions, or `None` when
    /// the text and the standard do not fix all of them.
    pub fn footprint(&self) -> Option<FootprintDefinition> {
        let (family, mut params) = match self.family {
            Family::Chip => {
                let (.., length, width) = CHIPS.iter().find(|c| c.0 == self.code)?;
                (
                    "chip_2terminal",
                    self.params(format!("CHIP-{}", self.code), 2, *length, *width),
                )
            }
            Family::Sot23 => {
                let pins = self.pins?;
                let width = if pins == 3 { 1.3 } else { 1.6 };
                let mut p = self.params(self.label(), pins, 2.9, width);
                p.pitch = 0.95;
                ("sot", p)
            }
            Family::Sod => {
                let (length, width) = match self.code.as_str() {
                    "123" => (2.7, 1.6),
                    "323" => (1.7, 1.25),
                    _ => return None,
                };
                ("sod", self.params(self.label(), 2, length, width))
            }
            Family::Soic => {
                let pins = self.pins?;
                if self.wide() {
                    return None;
                }
                let length = f64::from(pins / 2) * 1.27;
                ("soic", self.params(self.label(), pins, length, self.width?))
            }
            Family::Tssop => {
                let pins = self.pins?;
                let length = f64::from(pins / 2) * self.pitch? + 0.4;
                (
                    "tssop",
                    self.params(self.label(), pins, length, self.width?),
                )
            }
            Family::Msop => ("msop", self.params(self.label(), self.pins?, 3.0, 3.0)),
            Family::Dip => {
                let pins = self.pins?;
                let length = f64::from(pins / 2) * 2.54;
                ("dip", self.params(self.label(), pins, length, 6.35))
            }
            Family::Header => {
                let (pins, rows, pitch) = (self.pins?, self.rows?, self.pitch?);
                let per = pins / rows.max(1);
                let family = if rows == 1 {
                    "header_single"
                } else {
                    "header_double"
                };
                let name = format!("HDR-{rows}x{per:02}-{pitch}mm");
                let length = f64::from(per) * pitch;
                let width = f64::from(rows) * pitch;
                (family, self.params(name, pins, length, width))
            }
            _ => return None,
        };
        if matches!(self.family, Family::Tssop | Family::Msop) {
            params.pitch = self.pitch?;
        }
        if self.family == Family::Soic {
            params.pitch = 1.27;
        }
        if self.family == Family::Dip {
            params.pitch = 2.54;
        }
        generate_footprint(family, LandPatternDensity::Nominal, &params).ok()
    }

    /// Fill in the standard pitch and width of the families that have one.
    fn with_standard(mut self) -> Self {
        match self.family {
            Family::Soic => {
                self.pitch.get_or_insert(1.27);
                // MS-012 is the narrow body and stops at 16 pins.
                if !self.no_standard_width && self.width.is_none() && self.body.is_none() {
                    self.width = match self.pins {
                        Some(n) if n <= 16 => Some(3.9),
                        Some(_) => Some(7.5),
                        None => None,
                    };
                    if self.width.is_some() {
                        self.standard_body = true;
                    }
                }
            }
            Family::Tssop => {
                self.pitch.get_or_insert(0.65);
                if self.width.is_none() && self.body.is_none() {
                    self.width = Some(4.4);
                }
            }
            Family::Msop => {
                let pins = self.pins;
                self.pitch
                    .get_or_insert(if pins == Some(10) { 0.5 } else { 0.65 });
            }
            _ => {}
        }
        self
    }
}

/// Upper case words of `text`. Separators that sit inside package names stay.
pub(crate) fn words(text: &str) -> Vec<String> {
    let mut end = text.len().min(MAX_TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end]
        .to_uppercase()
        .replace('\u{d7}', "X")
        .split(|c: char| {
            c.is_whitespace() || matches!(c, ',' | ';' | '/' | '(' | ')' | ':' | '[' | ']' | '_')
        })
        .flat_map(|w| match w.rsplit_once('-') {
            Some((head, tail)) if tail.ends_with("MIL") && !head.is_empty() => vec![head, tail],
            _ => vec![w],
        })
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn pin_number(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse()
        .ok()
        .filter(|n| (2..=MAX_PACKAGE_PINS).contains(n))
}

/// Family names, longest first so `TSSOP` is not read as `SOP`.
const COUNTED: &[(&str, Family)] = &[
    ("UFQFPN", Family::Qfn),
    ("VFQFPN", Family::Qfn),
    ("HVQFN", Family::Qfn),
    ("HTQFP", Family::Qfp),
    ("HTSSOP", Family::Tssop),
    ("TSSOP", Family::Tssop),
    ("MSOP", Family::Msop),
    ("SSOP", Family::Ssop),
    ("QSOP", Family::Ssop),
    ("SOIC", Family::Soic),
    ("VQFN", Family::Qfn),
    ("WQFN", Family::Qfn),
    ("UQFN", Family::Qfn),
    ("TQFN", Family::Qfn),
    ("LQFP", Family::Qfp),
    ("TQFP", Family::Qfp),
    ("PQFP", Family::Qfp),
    ("VQFP", Family::Qfp),
    ("WSON", Family::Dfn),
    ("VSON", Family::Dfn),
    ("USON", Family::Dfn),
    ("UDFN", Family::Dfn),
    ("WDFN", Family::Dfn),
    ("TDFN", Family::Dfn),
    ("PDIP", Family::Dip),
    ("QFN", Family::Qfn),
    ("QFP", Family::Qfp),
    ("DFN", Family::Dfn),
    ("BGA", Family::Bga),
    ("SOP", Family::Soic),
    ("DIP", Family::Dip),
    ("SO", Family::Soic),
];

/// `SOIC-8`, `SOIC8`, `8-SOIC`, `SOIC-8N`, `SOIC-16W`, `QFN-32-EP` or the
/// bare family name in `words[at]`.
fn counted(words: &[String], at: usize) -> Option<Package> {
    let mut bare: String = words[at].replace('-', "");
    // `-1EP` names one exposed pad.
    let exposed = bare.ends_with("EP") && bare.len() > 2;
    if exposed {
        bare.truncate(bare.len() - 2);
        if words[at].contains("-1EP") || words[at].contains("-2EP") {
            bare.pop();
        }
    }
    let wide_suffix = |rest: &str| match rest {
        "" | "N" | "NARROW" | "L" => Some(false),
        "W" | "WIDE" => Some(true),
        _ => None,
    };
    for (name, family) in COUNTED {
        let found = if let Some(rest) = bare.strip_prefix(name) {
            let (rest, mut wide) = match rest
                .strip_prefix("WIDE")
                .map(|r| (r, true))
                .or_else(|| rest.strip_prefix("NARROW").map(|r| (r, false)))
                .or_else(|| rest.strip_prefix('W').map(|r| (r, true)))
                .or_else(|| rest.strip_prefix('N').map(|r| (r, false)))
            {
                Some(found) => found,
                None => (rest, false),
            };
            let digits = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            let Some(suffix) = wide_suffix(&rest[digits..]) else {
                continue;
            };
            wide |= suffix;
            let pins = pin_number(&rest[..digits]);
            if pins.is_none() && !rest[..digits].is_empty() {
                continue;
            }
            Some((pins, wide))
        } else {
            bare.strip_suffix(name)
                .and_then(pin_number)
                .map(|n| (Some(n), false))
        };
        let Some((mut pins, wide)) = found else {
            continue;
        };
        // `SO` alone is an English word.
        if *name == "SO" && pins.is_none() {
            continue;
        }
        if pins.is_none() {
            // `SOIC 8`, `SOIC 8 PIN`.
            pins = words.get(at + 1).and_then(|w| pin_number(w));
        }
        let mut package = Package::new(*family);
        package.pins = pins;
        package.exposed = exposed || *name == "HTSSOP";
        if wide {
            package.width = Some(7.5);
        }
        // A `SOP` body may be 3.9 or 5.3 mm, so it takes no standard width.
        if *name == "SOP" {
            package.pitch = Some(1.27);
            package.no_standard_width = true;
        }
        return Some(package);
    }
    None
}

/// The SOT, SOD, TO, SC-70 and SMx names, which carry no count in front.
fn discrete(word: &str, diode: bool) -> Option<Package> {
    let bare = word.replace('-', "");
    let with = |family: Family, pins: Option<u32>, code: &str| {
        let mut p = Package::new(family);
        p.pins = pins;
        p.code = code.to_owned();
        Some(p)
    };
    let sot23 = |rest: &str| {
        let rest = rest.strip_suffix('L').unwrap_or(rest);
        match rest {
            "" => with(Family::Sot23, None, ""),
            "3" => with(Family::Sot23, Some(3), ""),
            "5" => with(Family::Sot23, Some(5), ""),
            "6" => with(Family::Sot23, Some(6), ""),
            "8" => with(Family::Sot23, Some(8), ""),
            _ => None,
        }
    };
    if let Some(rest) = bare
        .strip_prefix("SOT23")
        .or_else(|| bare.strip_prefix("TSOT23"))
        .or_else(|| bare.strip_prefix("TSOT"))
    {
        return sot23(rest);
    }
    match bare.as_str() {
        "SOT25" => return with(Family::Sot23, Some(5), ""),
        "SOT26" => return with(Family::Sot23, Some(6), ""),
        "SOT223" | "SOT2233" | "SOT2233L" => return with(Family::Sot223, Some(3), ""),
        "SOT2234" => return with(Family::Sot223, Some(4), ""),
        "SOT89" | "SOT893" => return with(Family::Sot89, Some(3), ""),
        "SOT323" => return with(Family::Sc70, Some(3), ""),
        "SOT353" | "SC705" => return with(Family::Sc70, Some(5), ""),
        "SOT363" | "SC706" => return with(Family::Sc70, Some(6), ""),
        "SC70" => return with(Family::Sc70, None, ""),
        "DPAK" | "TO252" | "TO2523" => return with(Family::To, None, "252"),
        "D2PAK" | "TO263" => return with(Family::To, None, "263"),
        "TO92" | "TO923" => return with(Family::To, Some(3), "92"),
        "TO220" | "TO2203" => return with(Family::To, None, "220"),
        "DO214AC" => return with(Family::Smx, Some(2), "SMA"),
        "DO214AA" => return with(Family::Smx, Some(2), "SMB"),
        "DO214AB" => return with(Family::Smx, Some(2), "SMC"),
        // `SMA` is also a radio connector.
        "SMA" | "SMB" | "SMC" if diode => return with(Family::Smx, Some(2), &bare),
        _ => {}
    }
    let sod = bare.strip_prefix("SOD")?;
    match sod {
        "123" | "123F" | "123FL" | "123W" | "323" | "323F" | "523" | "923" | "80" | "128" => {
            with(Family::Sod, Some(2), sod)
        }
        _ => None,
    }
}

/// `3.9MM`, `0.154"` and `150MIL` in millimetres.
fn length(word: &str) -> Option<f64> {
    let value = |text: &str| {
        text.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0 && *v < 1000.0)
    };
    if let Some(v) = word.strip_suffix("MM") {
        return value(v);
    }
    if let Some(v) = word.strip_suffix("MIL") {
        return value(v).map(|v| v * 0.0254);
    }
    word.strip_suffix('"').and_then(value).map(|v| v * 25.4)
}

/// `5X5`, `5X5MM` or `3.2X2.5X0.8MM`.
fn size(word: &str) -> Option<(f64, f64)> {
    let word = word.strip_suffix("MM").unwrap_or(word);
    let mut parts = word.split('X').map(|p| p.strip_suffix("MM").unwrap_or(p));
    let a: f64 = parts.next()?.parse().ok()?;
    let b: f64 = parts.next()?.parse().ok()?;
    let ok = |v: f64| (0.3..=60.0).contains(&v);
    (ok(a) && ok(b)).then(|| (a.max(b), a.min(b)))
}

/// Pitch, body and width, wherever they sit in the text.
fn dimensions(words: &[String], package: &mut Package) {
    let is = |i: usize, wanted: &[&str]| words.get(i).is_some_and(|w| wanted.contains(&w.as_str()));
    for (i, word) in words.iter().enumerate() {
        // `P0.5MM` in footprint names; `EP3.45X3.45MM` is the pad, not the body.
        if let Some(v) = word.strip_prefix('P').and_then(length) {
            package.pitch = Some(v);
            continue;
        }
        if word.starts_with("EP") && word.len() > 2 {
            package.exposed = true;
            continue;
        }
        if word == "EP" || word == "EXPOSED" || word == "EPAD" {
            package.exposed = true;
            continue;
        }
        if package.body.is_none()
            && let Some(found) = size(word)
        {
            package.body = Some(found);
            continue;
        }
        // `3.90MM WIDTH`, `0.5MM PITCH`, `3.90 MM WIDTH`.
        let (value, next) = match length(word) {
            Some(v) => (v, i + 1),
            None => match word.parse::<f64>() {
                Ok(v) if is(i + 1, &["MM"]) => (v, i + 2),
                _ => continue,
            },
        };
        if is(next, &["WIDTH", "WIDE", "BODY"]) {
            package.width = Some(value);
        } else if is(next, &["PITCH"]) || i.checked_sub(1).is_some_and(|b| is(b, &["PITCH"])) {
            package.pitch = Some(value);
        } else if word.ends_with("MIL") && matches!(word.as_str(), "150MIL" | "208MIL" | "300MIL") {
            package.width = Some(value);
        } else if (value - 0.4).abs() < 0.001
            || (value - 0.5).abs() < 0.001
            || (value - 0.65).abs() < 0.001
            || (value - 0.8).abs() < 0.001
        {
            // Nothing but a pitch is written as these lengths on a package.
            package.pitch.get_or_insert(value);
        }
    }
}

/// Positions of a connector: `8POS`, `8 PIN`, `6P`, `1X8`.
fn positions(words: &[String]) -> (Option<u32>, Option<u32>) {
    for w in words {
        if let Some((rows, per)) = w.split_once('X')
            && let (Ok(rows @ 1..=2), Some(per)) = (rows.parse::<u32>(), per.parse::<u32>().ok())
        {
            let total = rows.checked_mul(per).filter(|n| *n <= MAX_PACKAGE_PINS);
            if total.is_some_and(|n| n > 0) {
                return (total, Some(rows));
            }
        }
    }
    let total = words.iter().enumerate().find_map(|(i, w)| {
        for suffix in ["POSITIONS", "POSITION", "POS", "PINS", "PIN", "CKT", "P"] {
            let Some(n) = w.strip_suffix(suffix) else {
                continue;
            };
            let n = n.trim_end_matches('-');
            if n.is_empty() {
                return (suffix != "P")
                    .then(|| i.checked_sub(1).and_then(|b| words[b].parse().ok()))
                    .flatten();
            }
            return n.parse().ok();
        }
        None
    });
    let rows = if words
        .iter()
        .any(|w| matches!(w.as_str(), "DUAL" | "DOUBLE"))
    {
        Some(2)
    } else {
        words
            .iter()
            .any(|w| matches!(w.as_str(), "SINGLE" | "1ROW"))
            .then_some(1)
    };
    (total.filter(|n| (1..=MAX_PACKAGE_PINS).contains(n)), rows)
}

fn header_pitch(words: &[String]) -> Option<f64> {
    words.iter().find_map(|w| match w.as_str() {
        ".100\"" | "0.1\"" | "0.100\"" | "100MIL" => Some(2.54),
        w => length(w.strip_prefix('P').unwrap_or(w)).filter(|v| {
            [1.0, 1.27, 2.0, 2.5, 2.54]
                .iter()
                .any(|p| (p - v).abs() < 0.001)
        }),
    })
}

/// What kind of part the words are about, as far as packages care.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context {
    /// Two terminal passive, LED or diode, which may be a chip code.
    pub chip: bool,
    /// A diode, where `SMA` is a body and not a connector.
    pub diode: bool,
    /// A pin header.
    pub header: bool,
    /// A crystal or oscillator.
    pub crystal: bool,
}

/// The chip code among `words`, imperial or `1608 METRIC`.
fn chip(words: &[String], context: Context) -> Option<&'static str> {
    let metric_at = |i: usize| {
        words.get(i).is_some_and(|w| w.ends_with("METRIC"))
            || words.get(i + 1).is_some_and(|w| w == "METRIC")
    };
    let imperial = words.iter().enumerate().find_map(|(i, w)| {
        let w = w.as_str();
        if metric_at(i) || !context.chip {
            return None;
        }
        CHIPS.iter().find(|c| c.0 == w).map(|c| c.0)
    });
    imperial.or_else(|| {
        words.iter().enumerate().find_map(|(i, w)| {
            let code = w.strip_suffix("METRIC").unwrap_or(w);
            metric_at(i)
                .then(|| CHIPS.iter().find(|c| c.1 == code).map(|c| c.0))
                .flatten()
        })
    })
}

/// Read the package `text` names, `None` when it names none.
pub fn read_package(text: &str, context: Context) -> Option<Package> {
    let words = words(text);
    let has = |w: &str| words.iter().any(|x| x == w);
    let usb_c = words.iter().any(|w| w.starts_with("USB"))
        && (words
            .iter()
            .any(|w| matches!(w.as_str(), "TYPE-C" | "USB-C" | "TYPEC"))
            || words.windows(2).any(|w| w[0] == "TYPE" && w[1] == "C")
            || words.windows(2).any(|w| w[0] == "USB" && w[1] == "C"));
    let mut package = if usb_c {
        let mut p = Package::new(Family::UsbC);
        p.pins = positions(&words).0;
        p
    } else if context.header {
        let (total, rows) = positions(&words);
        let mut p = Package::new(Family::Header);
        p.pins = total;
        p.rows = rows;
        p.pitch = header_pitch(&words);
        total?;
        return Some(p);
    } else if context.crystal {
        let mut p = Package::new(Family::Crystal);
        dimensions(&words, &mut p);
        let code = words.iter().find(|w| {
            matches!(
                w.as_str(),
                "1612" | "2016" | "2520" | "3215" | "3225" | "5032" | "7050"
            )
        });
        let from_size = p.body.map(|(a, b)| {
            format!(
                "{:02}{:02}",
                (a * 10.0).round() as u32,
                (b * 10.0).round() as u32
            )
        });
        p.code = code.cloned().or(from_size).unwrap_or_default();
        if p.code.is_empty() && !words.iter().any(|w| w.starts_with("HC")) {
            return None;
        }
        p.pins = words.iter().find_map(|w| match w.as_str() {
            "2PIN" | "2-PIN" | "2PAD" | "2-PAD" | "2-SMD" => Some(2),
            "4PIN" | "4-PIN" | "4PAD" | "4-PAD" | "4-SMD" => Some(4),
            _ => None,
        });
        return Some(p);
    } else if let Some(found) = (0..words.len())
        .find_map(|i| discrete(&words[i], context.diode).or_else(|| counted(&words, i)))
    {
        found
    } else {
        let code = chip(&words, context)?;
        let mut p = Package::new(Family::Chip);
        p.code = code.to_owned();
        p.pins = Some(2);
        return Some(p);
    };
    dimensions(&words, &mut package);
    if has("WIDE") || has("SOIC-WIDE") {
        package.width.get_or_insert(7.5);
    }
    // `SOT-23` with a count elsewhere, such as `SOT-23 5-Lead`.
    if package.family == Family::Sot23 && package.pins.is_none() {
        package.pins = words
            .iter()
            .find_map(|w| {
                ["-LEAD", "LEAD", "-PIN", "PIN"]
                    .iter()
                    .find_map(|s| w.strip_suffix(s))
                    .and_then(pin_number)
            })
            .or(Some(3));
    }
    Some(package.with_standard())
}

/// Pick the body width when merging an attribute read and a description read.
fn merge_width(
    a_width: Option<f64>,
    a_standard: bool,
    b_width: Option<f64>,
    b_standard: bool,
) -> (Option<f64>, bool) {
    let stated = |width: Option<f64>, standard: bool| width.is_some() && !standard;
    if stated(a_width, a_standard) && stated(b_width, b_standard) {
        return (a_width.or(b_width), false);
    }
    if stated(b_width, b_standard) {
        return (b_width, false);
    }
    if stated(a_width, a_standard) {
        return (a_width, false);
    }
    let width = a_width.or(b_width);
    // Neither side stated a width; any value left is a family default.
    let standard = width.is_some();
    (width, standard)
}

/// Read two texts, the package attribute first, and let the second fill what
/// the first leaves out.
pub fn read_packages(attribute: &str, description: &str, context: Context) -> Option<Package> {
    let first = read_package(attribute, context);
    let second = read_package(description, context);
    match (first, second) {
        (Some(mut a), Some(b)) if a.family == b.family => {
            a.pins = a.pins.or(b.pins);
            a.pitch = a.pitch.or(b.pitch);
            a.body = a.body.or(b.body);
            let (width, standard_body) =
                merge_width(a.width, a.standard_body, b.width, b.standard_body);
            a.width = width;
            a.standard_body = standard_body;
            a.no_standard_width |= b.no_standard_width;
            if a.no_standard_width && a.standard_body {
                a.width = None;
                a.standard_body = false;
            }
            a.exposed |= b.exposed;
            a.rows = a.rows.or(b.rows);
            Some(a)
        }
        (a, b) => a.or(b),
    }
}
