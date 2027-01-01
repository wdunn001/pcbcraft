//! Which symbol and footprint names in a library belong to a part: by its
//! part number, and by the package its text states.
//!
//! # Rules
//! - A candidate that contradicts a stated package fact is left out.
//! - A candidate is confident only when nothing the text leaves open separates
//!   it from another plain one. Everything else is ranked for the person.
//! - A module's name never matches the bare chip it carries.
//!
//! # Dependencies
//! - crates/library/src/package_text.rs
//! - crates/library/src/builtin_part/mod.rs
//! - crates/library/src/common.rs
use crate::distributor_place::PartShape;
use crate::package_text::{Context, Family, Package, read_package, words};
use crate::{
    FootprintDefinition, SymbolDefinition, builtin_ids, generate_builtin_part, load_builtin,
};

/// Most candidates one ranking returns.
pub const MAX_CANDIDATES: usize = 12;
/// A part number score at or above this is a match to preselect.
pub const CONFIDENT: u32 = 800;

/// What is looked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    /// The maker's part number.
    pub mpn: String,
    /// The package the part's text states.
    pub package: Option<Package>,
    /// The kind of symbol the words name.
    pub shape: Option<PartShape>,
}

/// One ranked name.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ranked {
    /// Library the name is in.
    pub library: String,
    /// Symbol or footprint name.
    pub name: String,
    /// Higher is better.
    pub score: u32,
}

/// The ranking, best first, and whether the first one may be preselected.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ranking {
    /// Best first, at most [`MAX_CANDIDATES`].
    pub candidates: Vec<Ranked>,
    /// The first candidate agrees with every fact and has no rival.
    pub confident: bool,
}

/// Words that make a name a different product from the chip it starts with.
const MODULE_WORDS: [&str; 6] = ["WROOM", "WROVER", "MINI", "PICO", "DEVKIT", "SOLO"];

fn squash(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// How well `name` names the part `mpn`; 0 when it does not.
///
/// Equal names score highest, then a name with `x` wildcards, then a name the
/// part number extends by an ordering code such as `-N4` or `DR`.
pub fn mpn_score(name: &str, mpn: &str) -> u32 {
    let n = squash(name);
    let m = squash(mpn);
    let len = n.len().min(64) as u32;
    if n.len() < 4 || m.len() < 4 || !n.bytes().any(|b| b.is_ascii_digit()) {
        return 0;
    }
    if n == m {
        return 1000;
    }
    // A lower case `x` in a library name stands for any one character.
    let wild: Vec<bool> = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c == 'x')
        .collect();
    if wild.contains(&true) {
        let fits = n.len() <= m.len()
            && n.bytes()
                .zip(m.bytes())
                .zip(&wild)
                .all(|((a, b), w)| *w || a == b);
        let fixed = wild.iter().filter(|w| !**w).count();
        return if fits && fixed >= 6 {
            CONFIDENT + len
        } else {
            0
        };
    }
    let Some(rest) = m.strip_prefix(n.as_str()) else {
        return 0;
    };
    let digit_runs_on =
        n.ends_with(|c: char| c.is_ascii_digit()) && rest.starts_with(|c: char| c.is_ascii_digit());
    if rest.len() > 10 || digit_runs_on || MODULE_WORDS.iter().any(|w| rest.contains(w)) {
        return 0;
    }
    // Where the part number itself breaks, the rest is an ordering code. A
    // `U` after a module number is another antenna, so it is not one.
    let breaks = {
        let mut seen = 0;
        let mut after = mpn
            .chars()
            .skip_while(|c| {
                seen += usize::from(c.is_ascii_alphanumeric());
                seen <= n.len() && !(seen == n.len())
            })
            .skip(1);
        after.next().is_some_and(|c| !c.is_ascii_alphanumeric())
    };
    let antenna = rest.starts_with('U') && MODULE_WORDS.iter().any(|w| n.contains(w));
    if (breaks || rest.len() <= 3) && !antenna {
        CONFIDENT + len
    } else {
        500 + len
    }
}

/// Symbol names that carry the part number, best first.
pub fn rank_symbols<'a>(
    wanted: &Wanted,
    names: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Ranking {
    let mut found: Vec<Ranked> = names
        .into_iter()
        .filter_map(|(library, name)| {
            let score = mpn_score(name, &wanted.mpn);
            (score > 0).then(|| Ranked {
                library: library.to_owned(),
                name: name.to_owned(),
                score,
            })
        })
        .collect();
    order(&mut found);
    let confident = found.first().is_some_and(|f| f.score >= CONFIDENT)
        && found
            .get(1)
            .is_none_or(|s| s.score < found[0].score || s.name == found[0].name);
    found.truncate(MAX_CANDIDATES);
    Ranking {
        candidates: found,
        confident,
    }
}

fn order(found: &mut [Ranked]) {
    found.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.name.len().cmp(&b.name.len()))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.library.cmp(&b.library))
    });
}

/// The footprint name's own package, and the words beyond it.
struct Named {
    package: Package,
    /// Words such as `HandSolder` or a maker's name that make it a variant.
    extras: u32,
}

/// The first word that says a chip footprint is for one kind of part.
const CHIP_PREFIXES: [&str; 8] = ["R", "C", "CP", "L", "D", "LED", "FUSE", "FB"];

fn chip_prefix(shape: Option<PartShape>) -> Option<&'static str> {
    Some(match shape? {
        PartShape::Resistor => "R",
        PartShape::Capacitor => "C",
        PartShape::PolarCapacitor => "CP",
        PartShape::Inductor => "L",
        PartShape::Diode => "D",
        PartShape::Led => "LED",
        _ => return None,
    })
}

fn context_of(package: &Package) -> Context {
    Context {
        chip: package.family == Family::Chip,
        diode: true,
        header: package.family == Family::Header,
        crystal: package.family == Family::Crystal,
    }
}

fn name_of(name: &str, wanted: &Package) -> Option<Named> {
    let kind_of_name = match wanted.family {
        Family::Header => name.starts_with("PinHeader") || name.starts_with("HDR"),
        Family::Crystal => name.starts_with("Crystal"),
        Family::UsbC => name.starts_with("USB") && !name.contains("Plug"),
        _ => true,
    };
    if !kind_of_name {
        return None;
    }
    let mut package = read_package(name, context_of(wanted))?;
    // Words that only restate the package or how it stands.
    let header = wanted.family == Family::Header;
    let extras = words(name)
        .iter()
        .filter(|w| {
            let w = w.as_str();
            !(w.ends_with("MM")
                || w.ends_with("METRIC")
                // Digits, and a header grid such as `1X06`.
                || w.bytes().all(|b| b.is_ascii_digit() || b == b'X')
                || CHIP_PREFIXES.contains(&w)
                || w.starts_with("SOT")
                || w.starts_with("TSOT")
                || w.starts_with("SOD")
                || w.starts_with("QFN")
                || w.starts_with("DFN")
                || w.starts_with("SOIC")
                || w.starts_with("TSSOP")
                || w.starts_with("MSOP")
                || w.starts_with("SSOP")
                || w.starts_with("LQFP")
                || w.starts_with("TQFP")
                // A surface mount header is another part; elsewhere SMD is the norm.
                || (w == "SMD" && !header)
                || matches!(w, "PINHEADER" | "VERTICAL" | "CRYSTAL" | "USB" | "C")
                || matches!(w, "RECEPTACLE" | "SM" | "SMA" | "SMB" | "SMC"))
        })
        .count();
    if wanted.family == Family::Header {
        package.rows = package.rows.or(Some(1));
    }
    Some(Named {
        package,
        extras: extras.min(20) as u32,
    })
}

fn differs(a: Option<f64>, b: Option<f64>, by: f64) -> bool {
    matches!((a, b), (Some(a), Some(b)) if (a - b).abs() > by)
}

/// The width a footprint name gives its body.
fn name_width(p: &Package) -> Option<f64> {
    p.width.or(p.body.map(|(a, b)| a.min(b)))
}

fn agrees(wanted: &Package, shape: Option<PartShape>, name: &str, got: &Package) -> bool {
    if wanted.family != got.family {
        return false;
    }
    let prefix = name.split('_').next().unwrap_or_default().to_uppercase();
    let for_another_kind =
        CHIP_PREFIXES.contains(&prefix.as_str()) && chip_prefix(shape) != Some(&prefix);
    let diode_body = matches!(wanted.family, Family::Sod | Family::Smx);
    if for_another_kind && !diode_body {
        return false;
    }
    match wanted.family {
        Family::Chip => wanted.code == got.code,
        Family::Sod | Family::Smx | Family::To => wanted.code == got.code,
        Family::Crystal => {
            wanted.code == got.code
                && !matches!((wanted.pins, got.pins), (Some(a), Some(b)) if a != b)
        }
        _ => {
            let body = matches!(
                (wanted.body, got.body),
                (Some((a, b)), Some((c, d))) if (a - c).abs() > 0.25 || (b - d).abs() > 0.25
            );
            let small = matches!(wanted.family, Family::Soic | Family::Ssop | Family::Tssop);
            // Sixteen pins come in a narrow and a wide body, so a default width
            // rules neither out. Every other count has one standard width.
            let open_width = wanted.standard_body && wanted.pins == Some(16);
            !(matches!((wanted.pins, got.pins), (Some(a), Some(b)) if a != b)
                || differs(wanted.pitch, got.pitch, 0.03)
                || body
                || matches!((wanted.rows, got.rows), (Some(a), Some(b)) if a != b)
                || (small && !open_width && differs(wanted.width, name_width(got), 0.25))
                || wanted.exposed && !got.exposed)
        }
    }
}

/// What separates two footprints of one family, to a tenth of a millimetre.
fn signature(p: &Package, name: &str) -> String {
    let tenth = |v: f64| (v * 100.0).round() as i64;
    let exposed = words(name)
        .into_iter()
        .find(|w| w.starts_with("EP") && w.len() > 2)
        .unwrap_or_default();
    format!(
        "{:?} {:?} {:?} {:?} {exposed} {}",
        p.pins,
        p.pitch.map(tenth),
        p.body.map(|(a, b)| (tenth(a), tenth(b))),
        p.rows,
        p.exposed,
    )
}

/// Footprint names that fit the part, best first.
pub fn rank_footprints<'a>(
    wanted: &Wanted,
    names: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Ranking {
    // (ranked, plain, signature)
    let mut found: Vec<(Ranked, bool, String)> = Vec::new();
    for (library, name) in names {
        // A module or connector footprint is named after the part. A maker's
        // number inside a longer name only counts for connectors and crystals:
        // elsewhere it names a board that carries the chip.
        let inner = wanted
            .package
            .as_ref()
            .is_some_and(|p| matches!(p.family, Family::UsbC | Family::Crystal));
        let by_mpn = name
            .split('_')
            .filter(|w| inner && w.len() >= 6)
            .map(|w| mpn_score(w, &wanted.mpn))
            .chain([mpn_score(name, &wanted.mpn)])
            .max()
            .unwrap_or(0);
        let named = wanted
            .package
            .as_ref()
            .and_then(|p| name_of(name, p).map(|n| (p, n)))
            .filter(|(p, n)| agrees(p, wanted.shape, name, &n.package));
        let (score, plain, sig) = match named {
            None if by_mpn > 0 => (by_mpn, false, String::new()),
            None => continue,
            Some((package, named)) => {
                let prefix = name.split('_').next().unwrap_or_default().to_uppercase();
                let kind = package.family == Family::Chip
                    && chip_prefix(wanted.shape) == Some(prefix.as_str());
                let counted = package.pins.is_some() && package.pins == named.package.pins;
                let score = 100 + by_mpn + u32::from(kind) * 40 + u32::from(counted) * 30
                    - named.extras * 2;
                // An exposed pad nobody asked for is another pattern, except
                // on the leadless families, which have one as a rule.
                let pad_variant = !matches!(package.family, Family::Qfn | Family::Dfn)
                    && named.package.exposed != package.exposed;
                let plain = named.extras == 0
                    && !pad_variant
                    && (package.family != Family::Chip || kind || by_mpn > 0);
                (score, plain, signature(&named.package, name))
            }
        };
        found.push((
            Ranked {
                library: library.to_owned(),
                name: name.to_owned(),
                score,
            },
            plain,
            sig,
        ));
    }
    found.sort_by(|a, b| {
        b.0.score
            .cmp(&a.0.score)
            .then(b.1.cmp(&a.1))
            .then_with(|| a.0.name.len().cmp(&b.0.name.len()))
            .then_with(|| a.0.name.cmp(&b.0.name))
    });
    let confident = match found.first() {
        None => false,
        Some((first, ..)) if first.score >= CONFIDENT => found
            .get(1)
            .is_none_or(|s| s.0.score < first.score || s.0.name == first.name),
        Some((_, plain, sig)) => {
            // Every plain candidate must be the same pattern, and enough of
            // the package must be stated to know which one that is.
            *plain
                && wanted.package.as_ref().is_some_and(fully_counted)
                && found.iter().filter(|f| f.1).all(|f| &f.2 == sig)
        }
    };
    found.truncate(MAX_CANDIDATES);
    Ranking {
        candidates: found.into_iter().map(|f| f.0).collect(),
        confident,
    }
}

/// True when the text says how many pads the package has.
fn fully_counted(p: &Package) -> bool {
    match p.family {
        Family::Chip | Family::Sod | Family::Smx => true,
        // Which pad the tab joins differs, and USB shells differ by maker.
        Family::Sot223 | Family::Sot89 | Family::To | Family::UsbC => false,
        Family::Header => p.pins.is_some() && p.rows.is_some() && p.pitch.is_some(),
        _ => p.pins.is_some(),
    }
}

/// Distinct pad numbers.
fn pad_count(footprint: &FootprintDefinition) -> usize {
    crate::distributor_place::pad_numbers(footprint).len()
}

/// True when the loaded pattern has the pads the package states.
pub fn pads_agree(wanted: &Wanted, footprint: &FootprintDefinition) -> bool {
    let Some(package) = &wanted.package else {
        return true;
    };
    let count = pad_count(footprint);
    let counted = match (package.family, package.pins) {
        (Family::UsbC | Family::Header | Family::Crystal, _) | (_, None) => true,
        // An exposed pad or a tab is one more number.
        (Family::Qfn | Family::Dfn | Family::Tssop | Family::Qfp, Some(n))
        | (Family::Sot223 | Family::Sot89, Some(n)) => {
            count == n as usize || count == n as usize + 1
        }
        (_, Some(n)) => count == n as usize,
    };
    let pitched = package.pitch.is_none_or(|pitch| {
        if package.family == Family::Chip || count < 3 {
            return true;
        }
        let pads = &footprint.pads;
        let nearest = pads
            .iter()
            .enumerate()
            .flat_map(|(i, a)| pads.iter().skip(i + 1).map(move |b| (a, b)))
            .filter(|(a, b)| a.number != b.number)
            .map(|(a, b)| (a.position.x - b.position.x).hypot(a.position.y - b.position.y))
            .fold(f64::INFINITY, f64::min);
        (nearest - pitch).abs() <= 0.06
    });
    counted && pitched
}

/// Definitions one place holds that fit the part.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Found {
    /// Best first.
    pub symbols: Vec<SymbolDefinition>,
    /// Best first.
    pub footprints: Vec<FootprintDefinition>,
    /// The first symbol carries this part number.
    pub symbol_confident: bool,
    /// The first footprint belongs to this part number and package.
    pub footprint_confident: bool,
}

/// The common pack's symbol for the kind of part the words describe.
fn kind_symbol(wanted: &Wanted, text: &str) -> Option<(&'static str, &'static str)> {
    let words = words(text);
    let starts = |p: &str| words.iter().any(|w| w.starts_with(p));
    Some(match wanted.shape {
        Some(PartShape::Diode) if starts("SCHOTTKY") => ("Device", "D_Schottky"),
        Some(PartShape::Diode) if starts("ZENER") => ("Device", "D_Zener"),
        None if starts("CRYSTAL") => ("Device", "Crystal"),
        _ => return None,
    })
}

/// Look in the parts that ship with the app: the common symbols and the cited
/// built-in parts.
pub fn bundled(wanted: &Wanted, text: &str) -> Found {
    let mut out = Found::default();
    for id in builtin_ids() {
        let Ok(file) = load_builtin(id) else {
            continue;
        };
        if mpn_score(&file.part.mpn, &wanted.mpn) == 0 {
            continue;
        }
        let pins = wanted.package.as_ref().and_then(|p| p.pins);
        let family = wanted.package.as_ref().map(|p| squash(&p.label()));
        let mut fitting: Vec<_> = file
            .package
            .iter()
            .filter(|v| pins.is_none_or(|n| v.pin_count == n))
            .collect();
        // The variant whose label names the family comes first.
        fitting.sort_by_key(|v| {
            !family
                .as_ref()
                .is_some_and(|f| squash(&v.label).contains(f.as_str()))
        });
        let only = fitting.len() == 1;
        for variant in fitting {
            let Ok(part) = generate_builtin_part(&file, &variant.id) else {
                continue;
            };
            let named = family
                .as_ref()
                .is_some_and(|f| squash(&variant.label).contains(f.as_str()));
            if out.footprints.is_empty() {
                out.footprint_confident = named && (only || pins.is_some());
                out.symbol_confident = only || named;
            }
            out.symbols.push(part.symbol);
            out.footprints.push(part.footprint);
        }
    }
    let pack = crate::common::common_symbols_source();
    let ranked = rank_symbols(wanted, crate::common::COMMON_SYMBOL_SET.iter().copied());
    let confident = ranked.confident;
    let mut picks: Vec<(String, String)> = ranked
        .candidates
        .into_iter()
        .map(|r| (r.library, r.name))
        .collect();
    if let Some((library, name)) = kind_symbol(wanted, text) {
        picks.push((library.to_owned(), name.to_owned()));
    }
    let had_builtin = !out.symbols.is_empty();
    for (library, name) in picks {
        if let Ok((symbol, _)) = pack.load_symbol(&library, &name) {
            out.symbols.push(symbol);
        }
    }
    if !had_builtin {
        out.symbol_confident = confident;
    }
    out
}

/// True when `name` is a footprint the part's stated package allows.
pub fn fits(wanted: &Wanted, library: &str, name: &str) -> bool {
    wanted.package.is_none()
        || !rank_footprints(wanted, [(library, name)])
            .candidates
            .is_empty()
}

/// The footprint a matched symbol names, as library and footprint, when the
/// part's text allows it.
pub fn symbol_footprint<'a>(
    wanted: &Wanted,
    symbol: &'a SymbolDefinition,
) -> Option<(&'a str, &'a str)> {
    let (library, name) = symbol.footprint.split_once(':')?;
    fits(wanted, library, name).then_some((library, name))
}

/// The matching definitions among ones already in memory, such as the
/// project's own library.
pub fn found_in(
    wanted: &Wanted,
    symbols: &[SymbolDefinition],
    footprints: &[FootprintDefinition],
) -> Found {
    let named = rank_symbols(wanted, symbols.iter().map(|s| ("", s.name.as_str())));
    let patterns = rank_footprints(wanted, footprints.iter().map(|f| ("", f.name.as_str())));
    let footprints: Vec<FootprintDefinition> = patterns
        .candidates
        .iter()
        .filter_map(|c| footprints.iter().find(|f| f.name == c.name))
        .filter(|f| pads_agree(wanted, f))
        .cloned()
        .collect();
    Found {
        symbol_confident: named.confident,
        footprint_confident: patterns.confident
            && footprints.first().map(|f| &f.name) == patterns.candidates.first().map(|c| &c.name),
        symbols: named
            .candidates
            .iter()
            .filter_map(|c| symbols.iter().find(|s| s.name == c.name))
            .cloned()
            .collect(),
        footprints,
    }
}

/// True when a footprint from [`Package::footprint`] may be preselected.
pub fn generated_footprint_confident<'a>(
    wanted: &Wanted,
    names: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> bool {
    let Some(package) = wanted.package.as_ref() else {
        return false;
    };
    if package.footprint().is_none() {
        return false;
    }
    let ranking = rank_footprints(wanted, names);
    if ranking.candidates.is_empty() {
        package.generated_confident()
    } else {
        ranking.confident
    }
}

/// The open-library folders worth listing for a part, symbols then footprints.
pub fn libraries_for(wanted: &Wanted) -> (Vec<&'static str>, Vec<&'static str>) {
    let m = squash(&wanted.mpn);
    let starts = |p: &[&str]| p.iter().any(|p| m.starts_with(p));
    let symbols: Vec<&'static str> = if starts(&["ESP32", "ESP8266", "ESP8285", "ESPWROOM"]) {
        vec!["RF_Module", "MCU_Espressif"]
    } else if starts(&["STM32"]) {
        vec![]
    } else if starts(&["ATMEGA"]) {
        vec!["MCU_Microchip_ATmega"]
    } else if starts(&["ATTINY"]) {
        vec!["MCU_Microchip_ATtiny"]
    } else if starts(&["RP2040", "RP2350"]) {
        vec!["MCU_RaspberryPi"]
    } else if starts(&["NRF"]) {
        vec!["MCU_Nordic", "RF_Module"]
    } else if starts(&["PIC12"]) {
        vec!["MCU_Microchip_PIC12"]
    } else if starts(&["PIC16"]) {
        vec!["MCU_Microchip_PIC16"]
    } else if starts(&["PIC18"]) {
        vec!["MCU_Microchip_PIC18"]
    } else if starts(&["CH340", "CH343", "CP210", "FT23"]) {
        vec!["Interface_USB"]
    } else if starts(&["NE555", "LM555", "TLC555"]) {
        vec!["Timer"]
    } else if starts(&[
        "AMS1", "AP2", "AP7", "LD11", "LM78", "LM1117", "LM317", "MCP17", "XC62",
    ]) {
        vec!["Regulator_Linear"]
    } else if starts(&["USBLC", "ESD", "TPD"]) {
        vec!["Power_Protection"]
    } else if starts(&["LM", "TL0", "MCP60", "OPA", "NE55"]) {
        vec!["Amplifier_Operational", "Comparator", "Regulator_Linear"]
    } else if starts(&["1N", "BAT", "BAV", "SS1", "SS3"]) {
        vec!["Diode"]
    } else if starts(&["MMBT", "BC8", "BC5", "2N39", "S80", "S90"]) {
        vec!["Transistor_BJT"]
    } else if starts(&["AO3", "BSS", "2N700", "SI23", "IRLML"]) {
        vec!["Transistor_FET"]
    } else if starts(&["74", "SN74"]) {
        vec!["74xx"]
    } else {
        vec![]
    };
    let footprints: Vec<&'static str> = match wanted.package.as_ref().map(|p| p.family) {
        Some(Family::Chip) => match chip_prefix(wanted.shape) {
            Some("R") => vec!["Resistor_SMD"],
            Some("C" | "CP") => vec!["Capacitor_SMD"],
            Some("L") => vec!["Inductor_SMD"],
            Some("D") => vec!["Diode_SMD"],
            Some("LED") => vec!["LED_SMD"],
            _ => vec![],
        },
        Some(Family::Soic | Family::Ssop | Family::Tssop | Family::Msop) => vec!["Package_SO"],
        Some(Family::Sot23 | Family::Sot223 | Family::Sot89 | Family::Sc70 | Family::To) => {
            vec!["Package_TO_SOT_SMD"]
        }
        Some(Family::Sod | Family::Smx) => vec!["Diode_SMD"],
        Some(Family::Qfn | Family::Dfn) => vec!["Package_DFN_QFN"],
        Some(Family::Qfp) => vec!["Package_QFP"],
        Some(Family::Dip) => vec!["Package_DIP"],
        Some(Family::Bga) => vec!["Package_BGA"],
        Some(Family::UsbC) => vec!["Connector_USB"],
        Some(Family::Crystal) => vec!["Crystal"],
        Some(Family::Header) => match wanted.package.as_ref().and_then(|p| p.pitch) {
            Some(p) if (p - 2.0).abs() < 0.01 => vec!["Connector_PinHeader_2.00mm"],
            Some(p) if (p - 1.27).abs() < 0.01 => vec!["Connector_PinHeader_1.27mm"],
            _ => vec!["Connector_PinHeader_2.54mm"],
        },
        None => vec![],
    };
    (symbols, footprints)
}
