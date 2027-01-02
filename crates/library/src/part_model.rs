//! Reads JEDEC JEP30 PartModel files (XML): the pin table and drawn symbol of a part, and the
//! recommended land pattern of its packages.
//!
//! # Rules
//! - Only data the file states becomes a symbol or a footprint. What is not stated, or is
//!   stated in a form not read here, is listed in [`PartModel::missing`].
//! - Elements are matched by local name, because the namespace prefix differs between files.
//! - Written from the version 1.0.0 schemas and one version 5.0.0 file. The current schemas
//!   need an account with the standards body and have not been checked.
//!
//! # Dependencies
//! - crates/library/src/lib.rs (the symbol and footprint types)
//!
//! # Do not
//! - Work out a land pattern from package dimensions or a pad number from a numbering rule.
use crate::binary_library::tidy;
use crate::{
    Drill, Error, FootprintBoxBody, FootprintDefinition, FootprintPad, Graphic, SymbolDefinition,
    SymbolPin, UnitGraphic,
};
use pcbcraft_geom::Point;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::{BTreeMap, BTreeSet};

/// Most XML nodes read from one file.
const MAX_NODES: u32 = 2_000_000;
/// Most open element tags nested at once in the raw XML text.
const MAX_ELEMENT_DEPTH: usize = 64;
/// Most packages, pins or pads taken from one file.
const MAX_PACKAGES: usize = 32;
const MAX_PINS: usize = 4096;
/// Repeated-pin notes taken from one pin table. Further repeats get one summary line.
const MAX_REPEAT_PIN_NOTES: usize = 32;
/// Terminal names longer than this are shortened in a repeated-pin note.
const MAX_TERMINAL_NAME_NOTE_CHARS: usize = 128;
const MAX_PADS: usize = 20_000;
/// The schematic grid, in millimetres.
const GRID: f64 = 2.54;

/// What a PartModel file gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartModel {
    /// One symbol for each package pin table.
    pub symbols: Vec<SymbolDefinition>,
    /// One footprint for each package with a complete recommended land pattern.
    pub footprints: Vec<FootprintDefinition>,
    /// Plain sentences about what the file does not state or what could not be read.
    pub missing: Vec<String>,
}

/// Whether a text looks like a PartModel file.
pub fn is_part_model(text: &str) -> bool {
    const HEAD: usize = 4096;
    let mut end = text.len().min(HEAD);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].contains("PartModel")
}

fn bad(text: impl Into<String>) -> Error {
    Error::Invalid(text.into())
}

/// Whether the tag that ends at `gt` closes itself with `/`.
fn tag_is_self_closing(bytes: &[u8], gt: usize) -> bool {
    let mut i = gt;
    while i > 0 && bytes[i - 1].is_ascii_whitespace() {
        i -= 1;
    }
    i > 0 && bytes[i - 1] == b'/'
}

/// Byte index past the `?>` that ends the processing instruction that starts at `<?`.
fn pi_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 2;
    while i + 1 < bytes.len() {
        if bytes[i..].starts_with(b"?>") {
            return i + 2;
        }
        i += 1;
    }
    bytes.len()
}

/// Byte index of the `>` that ends the tag that starts at `<`.
fn tag_end_gt(bytes: &[u8], start: usize) -> usize {
    let mut quote = None;
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
                i += 1;
            }
            None if b == b'"' || b == b'\'' => {
                quote = Some(b);
                i += 1;
            }
            None if b == b'>' => return i,
            None => i += 1,
        }
    }
    bytes.len()
}

/// Refuse XML whose element tags nest deeper than [`MAX_ELEMENT_DEPTH`].
///
/// # Rules
/// - Scans the text without building a tree, so this check does not use the call stack.
/// - Comments, CDATA, processing instructions and declarations do not change the depth.
///
/// # Dependencies
/// - crates/library/src/sexpr.rs (`Error::Limit`)
///
/// # Do not
/// - Treat this as full XML validation; the parser still runs afterward.
fn refuse_excessive_element_depth(xml: &str) -> Result<(), Error> {
    let bytes = xml.as_bytes();
    let mut i = 0;
    let mut depth = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(b"<!--") {
            i += 4;
            while i + 2 < bytes.len() {
                if bytes[i..].starts_with(b"-->") {
                    i += 3;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if bytes[i..].starts_with(b"<![CDATA[") {
            i += 9;
            while i + 2 < bytes.len() {
                if bytes[i..].starts_with(b"]]>") {
                    i += 3;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if bytes[i..].starts_with(b"</") {
            depth = depth.saturating_sub(1);
            i = tag_end_gt(bytes, i) + 1;
            continue;
        }
        if bytes[i..].starts_with(b"<?") {
            i = pi_end(bytes, i);
            continue;
        }
        if bytes[i..].starts_with(b"<!") {
            i = tag_end_gt(bytes, i) + 1;
            continue;
        }
        depth += 1;
        if depth > MAX_ELEMENT_DEPTH {
            return Err(Error::Limit("element nesting depth"));
        }
        let gt = tag_end_gt(bytes, i);
        if !tag_is_self_closing(bytes, gt) {
            i = gt + 1;
            continue;
        }
        depth -= 1;
        i = gt + 1;
    }
    Ok(())
}

/// The first child element with this local name.
fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.tag_name().name() == name)
}
fn children<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| c.tag_name().name() == name)
}
/// Every element with this local name below `n`.
fn all<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.descendants().filter(move |c| c.tag_name().name() == name)
}
/// The trimmed text of a child, empty when there is none.
fn text<'a>(n: Node<'a, '_>, name: &str) -> &'a str {
    child(n, name).and_then(|c| c.text()).unwrap_or("").trim()
}
fn number(n: Node<'_, '_>, name: &str) -> Option<f64> {
    text(n, name).parse().ok().filter(|v: &f64| v.is_finite())
}
/// The nominal value of a dimension.
fn nominal(n: Node<'_, '_>, name: &str) -> Option<f64> {
    number(child(n, name)?, "Nominal")
}
fn point(n: Node<'_, '_>) -> Option<Point> {
    Some(Point::new(number(n, "x")?, number(n, "y")?))
}

/// One row of a pin table.
struct Terminal {
    name: String,
    numbers: Vec<String>,
    kind: Option<&'static str>,
}

/// Read a PartModel file.
///
/// # Rules
/// - Element nesting depth and node count are capped before parsing.
/// - An unreadable file is an error; a readable one without pin or land data gives empty lists
///   and says why in `missing`.
///
/// # Dependencies
/// - crates/library/src/validation.rs (every definition is validated before it is returned)
///
/// # Do not
/// - Fetch the schema a file names; nothing here reads the network.
pub fn read_part_model(xml: &str) -> Result<PartModel, Error> {
    refuse_excessive_element_depth(xml)?;
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
    };
    let doc = Document::parse_with_options(xml, options)
        .map_err(|e| bad(format!("the file is not valid XML: {e}")))?;
    let root = doc.root_element();
    if root.tag_name().name() != "PartModel" {
        return Err(bad("this is not a PartModel file"));
    }
    let mut out = PartModel::default();
    let mut missing = BTreeSet::new();
    let packages: Vec<Node> = all(root, "Package-Array")
        .flat_map(|a| children(a, "Package"))
        .filter(|p| child(*p, "TerminalGroups").is_some() || !package_code(*p).is_empty())
        .collect();
    if packages.len() > MAX_PACKAGES {
        return Err(Error::Limit("package count"));
    }
    let part = part_name(root)
        .or_else(|| packages.first().map(|p| package_code(*p).to_owned()))
        .filter(|n| !n.is_empty())
        .ok_or_else(|| bad("the file names neither a part number nor a package"))?;
    if part_name(root).is_none() {
        missing.insert("The file gives no part number.".to_owned());
    }
    let description = all(root, "OrderablePartNumber")
        .map(|o| text(o, "PartDescription"))
        .find(|t| !t.is_empty())
        .unwrap_or("")
        .to_owned();

    let mut footprint_of: BTreeMap<&str, String> = BTreeMap::new();
    let mut footprint_names = BTreeSet::new();
    let mut symbol_names = BTreeSet::new();
    if packages.is_empty() {
        missing.insert("The file describes no package.".into());
    }
    for package in &packages {
        let code = match package_code(*package) {
            "" => part.as_str(),
            code => code,
        };
        match land_pattern(*package, code) {
            Ok((mut footprint, body_note)) => {
                footprint.name = unused_name(&footprint.name, &mut footprint_names);
                // A package without an id cannot be told apart by a pin table.
                let id = text(*package, "ID");
                if !id.is_empty() || packages.len() == 1 {
                    footprint_of.insert(id, footprint.name.clone());
                }
                if let Some(note) = body_note {
                    missing.insert(note);
                }
                out.footprints.push(footprint);
            }
            Err(why) => {
                missing.insert(format!("No footprint for package {code}: {why}"));
            }
        }
    }

    let kinds = PinKinds::read(root);
    let tables: Vec<(&str, Vec<Terminal>)> = pin_tables(root, &kinds, &mut missing)?;
    if tables.is_empty() {
        missing.insert("No symbol: the file has no table of pin names and numbers.".into());
    }
    let several = tables.len() > 1;
    for (package, table) in &tables {
        let code = packages
            .iter()
            .find(|p| !package.is_empty() && text(**p, "ID") == *package)
            .map_or("", |p| package_code(*p));
        let name = if several && !code.is_empty() {
            format!("{part} {code}")
        } else {
            part.clone()
        };
        let name = unused_name(&name, &mut symbol_names);
        if table.iter().any(|t| t.kind.is_none()) {
            missing.insert(
                "Some pins have no clear direction, or are power pins. Their type is unspecified."
                    .into(),
            );
        }
        let mut symbol = drawn_symbol(root, table, &mut missing);
        symbol.name = name.clone();
        symbol.value = name;
        symbol.description = description.clone();
        symbol.footprint = footprint_of
            .get(package)
            .or_else(|| footprint_of.values().next().filter(|_| packages.len() == 1))
            .cloned()
            .unwrap_or_default();
        symbol
            .validate()
            .map_err(|e| bad(format!("the pin table is not usable: {e}")))?;
        out.symbols.push(symbol);
    }
    out.missing = missing.into_iter().collect();
    Ok(out)
}

/// `base`, or `base` with the first free number behind it when the file used that name before.
/// The project library replaces by name, so a repeated name would lose a definition.
fn unused_name(base: &str, taken: &mut BTreeSet<String>) -> String {
    let mut name = base.to_owned();
    let mut next = 2;
    while !taken.insert(name.clone()) {
        name = format!("{base} {next}");
        next += 1;
    }
    name
}

fn part_name(root: Node<'_, '_>) -> Option<String> {
    all(root, "OrderablePartNumber")
        .flat_map(|o| [text(o, "BasePartNumber"), text(o, "PartNumber")])
        .find(|t| !t.is_empty())
        .map(str::to_owned)
}

fn package_code<'a>(p: Node<'a, '_>) -> &'a str {
    match text(p, "ManufacturerPackageCode") {
        "" => text(p, "DescriptiveDesignation"),
        code => code,
    }
}

/// The pin types a file states.
struct PinKinds<'a, 'i> {
    /// Property blocks by their id.
    properties: BTreeMap<&'a str, Node<'a, 'i>>,
    /// Type by the id of a terminal map; `None` when its links disagree or power and I/O both apply.
    linked: BTreeMap<&'a str, Option<&'static str>>,
}

impl<'a, 'i> PinKinds<'a, 'i> {
    fn read(root: Node<'a, 'i>) -> Self {
        let mut out = Self {
            properties: all(root, "Properties")
                .filter(|p| child(*p, "ID").is_some())
                .map(|p| (text(p, "ID"), p))
                .collect(),
            linked: BTreeMap::new(),
        };
        let mut power = BTreeSet::new();
        for link in all(root, "ElectricalMap") {
            let named = out.named_properties(link);
            let carries_power = named.iter().any(|p| child(*p, "Power").is_some());
            let ids: Vec<&str> = children(link, "Terminal")
                .flat_map(|t| children(t, "TerminalMapID"))
                .filter_map(|i| Some(i.text()?.trim()))
                .collect();
            if carries_power {
                power.extend(ids.iter().copied());
            }
            let Some(kind) = pin_kind(&named) else {
                continue;
            };
            for id in ids {
                out.linked
                    .entry(id)
                    .and_modify(|k| *k = k.filter(|k| *k == kind))
                    .or_insert(Some(kind));
            }
        }
        for id in power {
            if matches!(
                out.linked.get(id).copied().flatten(),
                Some("input" | "output")
            ) {
                out.linked.insert(id, None);
            }
        }
        out
    }

    /// The properties an element names by id.
    fn named_properties(&self, n: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
        children(n, "PropertyID")
            .filter_map(|i| self.properties.get(i.text()?.trim()).copied())
            .collect()
    }

    /// The type given by the properties an element names.
    fn stated(&self, n: Node<'a, 'i>) -> Option<&'static str> {
        pin_kind(&self.named_properties(n))
    }

    /// The type of a terminal map: older files name the properties on the map itself.
    fn of(&self, map: Node<'a, 'i>) -> Option<&'static str> {
        self.stated(map)
            .or_else(|| self.linked.get(text(map, "ID")).copied().flatten())
    }
}

/// The pin type a set of properties states.
///
/// # Rules
/// - A power property gives no type. Its load or source mark has no definition in the schema,
///   and a published file marks the supply inputs of a chip as source.
///
/// # Dependencies
/// - crates/doc/src/lib.rs (`PIN_ELECTRICAL_TYPES`)
///
/// # Do not
/// - Guess a type from the pin name.
fn pin_kind(stated: &[Node<'_, '_>]) -> Option<&'static str> {
    let has = |name: &str| stated.iter().any(|p| child(*p, name).is_some());
    let under = |outer: &str, inner: &str| {
        stated
            .iter()
            .filter_map(|p| child(*p, outer))
            .any(|o| child(o, inner).is_some())
    };
    if has("NoDieConnection") {
        Some("no_connect")
    } else if has("Ground") {
        Some("power_in")
    } else if under("Direction", "Bidirectional") || under("Direction", "Programmable") {
        Some("bidirectional")
    } else if has("TriState") {
        Some("tri_state")
    } else if under("Direction", "Input") {
        Some("input")
    } else if under("Direction", "Output") {
        Some("output")
    } else {
        None
    }
}

/// Terminal name as it appears in a repeated-pin note.
fn terminal_in_repeat_pin_note(name: &str) -> String {
    let mut chars = name.chars();
    let mut short: String = chars.by_ref().take(MAX_TERMINAL_NAME_NOTE_CHARS).collect();
    if chars.next().is_some() {
        short.push_str("...");
    }
    short
}

/// One note for an ignored reuse of a pin number in the same table.
fn repeat_pin_note(package_id: &str, pin: &str, terminal: &str) -> String {
    let terminal = terminal_in_repeat_pin_note(terminal);
    if package_id.is_empty() {
        format!(
            "The pin table repeats pin number {} at terminal {}; that use is ignored.",
            pin, terminal
        )
    } else {
        format!(
            "The pin table for package {} repeats pin number {} at terminal {}; that use is ignored.",
            package_id, pin, terminal
        )
    }
}

/// The pin tables, each with the id of its package (empty when the file has one for all).
///
/// # Rules
/// - A pin number that already appeared in the same table is not used again; each ignored use is
///   named in `missing` with its terminal and package id when the file gives one, up to
///   [`MAX_REPEAT_PIN_NOTES`] distinct notes per table.
fn pin_tables<'a, 'i>(
    root: Node<'a, 'i>,
    kinds: &PinKinds<'a, 'i>,
    missing: &mut BTreeSet<String>,
) -> Result<Vec<(&'a str, Vec<Terminal>)>, Error> {
    let mut out: Vec<(&str, Vec<Terminal>)> = Vec::new();
    for holder in all(root, "PackageTerminalMap").chain(all(root, "TerminalMap-Array")) {
        let package_id = text(holder, "PackageID");
        let mut table: Vec<Terminal> = Vec::new();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut repeat_pin_notes_listed = 0usize;
        let mut repeat_pin_notes_omitted = 0usize;
        for map in children(holder, "TerminalMap") {
            let kind = kinds.of(map);
            // Older files wrap each pair in a Map element.
            let nested: Vec<Node> = children(map, "Map").collect();
            let rows = if nested.is_empty() { vec![map] } else { nested };
            for row in rows {
                let terminal = text(row, "TerminalName").to_owned();
                let mut numbers: Vec<String> = Vec::new();
                for n in children(row, "TerminalNumber") {
                    let Some(raw) = n.text() else {
                        continue;
                    };
                    let pin = raw.trim();
                    if pin.is_empty() {
                        continue;
                    }
                    if seen.insert(pin) {
                        numbers.push(pin.to_owned());
                    } else {
                        let note = repeat_pin_note(package_id, pin, &terminal);
                        if missing.contains(&note) {
                            continue;
                        }
                        if repeat_pin_notes_listed < MAX_REPEAT_PIN_NOTES {
                            missing.insert(note);
                            repeat_pin_notes_listed += 1;
                        } else {
                            repeat_pin_notes_omitted += 1;
                        }
                    }
                }
                if !numbers.is_empty() {
                    table.push(Terminal {
                        name: terminal,
                        numbers,
                        kind,
                    });
                }
            }
        }
        if repeat_pin_notes_omitted > 0 {
            let note = if package_id.is_empty() {
                "The pin table has further repeated pin numbers that are not listed.".into()
            } else {
                format!(
                    "The pin table for package {} has further repeated pin numbers that are not listed.",
                    package_id
                )
            };
            missing.insert(note);
        }
        if seen.len() > MAX_PINS {
            return Err(Error::Limit("pin count"));
        }
        if !table.is_empty() {
            out.push((text(holder, "PackageID"), table));
        }
    }
    if out.len() > MAX_PACKAGES {
        return Err(Error::Limit("pin table count"));
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Where the file's own drawing puts a terminal.
struct Spot<'a> {
    name: &'a str,
    side: Side,
    order: i64,
    unit: u32,
}

fn drawing<'a>(root: Node<'a, '_>, missing: &mut BTreeSet<String>) -> Vec<Spot<'a>> {
    let mut symbols = all(root, "Symbol-Array").flat_map(|a| children(a, "Symbol"));
    let Some(symbol) = symbols.next() else {
        missing
            .insert("The file has no drawn symbol. Pins stand in the order of the table.".into());
        return Vec::new();
    };
    if symbols.next().is_some() {
        missing.insert("The file has several drawn symbols. The first one is used.".into());
    }
    let mut parts: Vec<&str> = Vec::new();
    let mut spots = Vec::new();
    for t in all(symbol, "SymbolTerminal") {
        let side = match text(t, "SymbolSide") {
            "Left" => Side::Left,
            "Right" => Side::Right,
            "Top" => Side::Top,
            "Bottom" => Side::Bottom,
            _ => continue,
        };
        let piece = text(t, "Fracture");
        let unit = parts.iter().position(|p| *p == piece).unwrap_or_else(|| {
            parts.push(piece);
            parts.len() - 1
        });
        spots.push(Spot {
            name: text(t, "TerminalName"),
            side,
            order: text(t, "SymbolTerminalOrder").parse().unwrap_or(i64::MAX),
            unit: u32::try_from(unit + 1).unwrap_or(u32::MAX),
        });
    }
    spots
}

/// The symbol of a pin table: sides and order from the file's drawing when it has one.
fn drawn_symbol(
    root: Node<'_, '_>,
    table: &[Terminal],
    missing: &mut BTreeSet<String>,
) -> SymbolDefinition {
    let spots = drawing(root, missing);
    // Unit, side, order, table row, number within the row.
    let mut rows: Vec<(u32, Side, i64, usize, usize)> = Vec::new();
    let mut undrawn: Vec<&str> = Vec::new();
    let total: usize = table.iter().map(|t| t.numbers.len()).sum();
    let mut placed = 0;
    for (row, terminal) in table.iter().enumerate() {
        let spot = spots.iter().find(|s| s.name == terminal.name);
        if spot.is_none() && !spots.is_empty() {
            undrawn.push(&terminal.name);
        }
        for n in 0..terminal.numbers.len() {
            rows.push(match spot {
                Some(s) => (s.unit, s.side, s.order, row, n),
                None if !spots.is_empty() => (1, Side::Left, i64::MAX, row, n),
                None if placed < total.div_ceil(2) => (1, Side::Left, 0, row, n),
                None => (1, Side::Right, 0, row, n),
            });
            placed += 1;
        }
    }
    if !undrawn.is_empty() {
        missing.insert(format!(
            "The drawn symbol leaves out these pins, added on the left: {}.",
            undrawn.join(", ")
        ));
    }
    rows.sort_unstable();
    let mut symbol = SymbolDefinition {
        name: String::new(),
        reference: "U".into(),
        value: String::new(),
        description: String::new(),
        keywords: String::new(),
        footprint: String::new(),
        set: String::new(),
        pins: Vec::with_capacity(rows.len()),
        graphics: Vec::new(),
        extends: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    let units: BTreeSet<u32> = rows.iter().map(|r| r.0).collect();
    for unit in units {
        draw_unit(&mut symbol, table, unit, &rows);
    }
    symbol
}

/// Lay out one unit: a box with its pins on the sides the rows name.
fn draw_unit(
    symbol: &mut SymbolDefinition,
    table: &[Terminal],
    unit: u32,
    rows: &[(u32, Side, i64, usize, usize)],
) {
    const LETTER: f64 = 1.1;
    let on = |side: Side| {
        rows.iter()
            .filter(move |r| r.0 == unit && r.1 == side)
            .filter_map(|r| table.get(r.3).map(|t| (t, r.4)))
            .collect::<Vec<_>>()
    };
    let sides = [Side::Left, Side::Right, Side::Top, Side::Bottom].map(|s| (s, on(s)));
    let longest = |a: usize, b: usize| {
        [a, b]
            .iter()
            .filter_map(|i| sides.get(*i))
            .flat_map(|(_, pins)| pins.iter().map(|(t, _)| t.name.chars().count()))
            .max()
            .unwrap_or(0) as f64
            * LETTER
    };
    let most = |a: usize, b: usize| {
        [a, b]
            .iter()
            .filter_map(|i| sides.get(*i))
            .map(|(_, pins)| pins.len())
            .max()
            .unwrap_or(0) as f64
    };
    let snap = |v: f64| (v / GRID).ceil().max(2.0) * GRID;
    // Names on the upright sides need room above and below the names on the level sides.
    let half_width = snap(longest(0, 1) + GRID).max(snap((most(2, 3) + 1.0) / 2.0 * GRID));
    let half_height = snap((most(0, 1) + 1.0) / 2.0 * GRID + longest(2, 3));
    for (side, pins) in &sides {
        let first = -((pins.len().saturating_sub(1)) as f64 / 2.0).floor() * GRID;
        for (i, (terminal, n)) in pins.iter().enumerate() {
            let along = first + i as f64 * GRID;
            let (position, angle) = match side {
                Side::Left => (Point::new(-half_width - GRID, along), 0.0),
                Side::Right => (Point::new(half_width + GRID, along), 180.0),
                Side::Top => (Point::new(along, -half_height - GRID), 270.0),
                Side::Bottom => (Point::new(along, half_height + GRID), 90.0),
            };
            let Some(number) = terminal.numbers.get(*n) else {
                continue;
            };
            symbol.pins.push(SymbolPin {
                number: number.clone(),
                name: terminal.name.clone(),
                position,
                angle,
                length: GRID,
                electrical_type: terminal.kind.unwrap_or("unspecified").into(),
                unit,
                body_style: 1,
                graphical_style: "line".into(),
                visible: true,
            });
        }
    }
    symbol.graphics.push(UnitGraphic {
        unit,
        body_style: 1,
        primitive: Graphic::Rectangle {
            start: Point::new(-half_width, -half_height),
            end: Point::new(half_width, half_height),
            width: 0.254,
            fill: "background".into(),
            layer: String::new(),
        },
    });
}

/// Millimetres in one unit of a package's dimensions.
fn unit_scale(package: Node<'_, '_>) -> Result<f64, String> {
    match text(package, "DimensionUOM") {
        "nm" => Ok(1e-6),
        "um" => Ok(1e-3),
        "mm" => Ok(1.0),
        "m" => Ok(1e3),
        "in" => Ok(25.4),
        "mil" => Ok(0.0254),
        "" => Err("it states no unit for its dimensions.".into()),
        other => Err(format!("its unit {other} is not known.")),
    }
}

/// The footprint of a package from its recommended pads. An error says what is missing.
/// When pads are complete but no box body is taken, the second value is a note for [`PartModel::missing`].
fn land_pattern(
    package: Node<'_, '_>,
    code: &str,
) -> Result<(FootprintDefinition, Option<String>), String> {
    let groups: Vec<Node> = child(package, "TerminalGroups")
        .into_iter()
        .flat_map(|g| all(g, "TerminalGroup"))
        .collect();
    let lands: Vec<Node> = groups
        .iter()
        .filter_map(|g| child(*g, "RecommendedPadOrHoleShape"))
        .collect();
    if lands.is_empty() {
        return Err("the file states no recommended land pattern.".into());
    }
    if lands.len() != groups.len() {
        return Err("only some of its terminal groups have recommended pads.".into());
    }
    let mm = unit_scale(package)?;
    let mut pads: Vec<FootprintPad> = Vec::new();
    for land in lands {
        let pad = pad_shape(land, mm)?;
        for at in pad_places(land)? {
            pads.push(FootprintPad {
                // The standard counts y towards the back of the part, a board counts it down.
                position: Point::new(tidy(at.x * mm), tidy(-at.y * mm)),
                ..pad.clone()
            });
            if pads.len() > MAX_PADS {
                return Err("it has too many pads.".into());
            }
        }
    }
    number_pads(package, &mut pads, mm)?;
    let mut footprint = FootprintDefinition {
        name: code.to_owned(),
        description: text(package, "DescriptiveDesignation").to_owned(),
        keywords: String::new(),
        pads,
        graphics: Vec::new(),
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    let body_note = match footprint_box_body_or_omission(package, mm) {
        Ok(body) => {
            let corner = Point::new(body.width / 2.0, body.depth / 2.0);
            footprint.graphics.push(Graphic::Rectangle {
                start: Point::new(-corner.x, -corner.y),
                end: corner,
                width: 0.1,
                fill: "none".into(),
                layer: "F.Fab".into(),
            });
            footprint.box_body = Some(body);
            None
        }
        Err(reason) => Some(box_body_left_out_note(code, reason)),
    };
    footprint.validate().map_err(|e| format!("{e}."))?;
    Ok((footprint, body_note))
}

/// Largest usable size from a package dimension child.
fn largest_dimension(n: Node<'_, '_>, name: &str) -> Option<f64> {
    let d = child(n, name)?;
    number(d, "Maximum")
        .or_else(|| number(d, "Nominal"))
        .filter(|v| *v > 0.0)
}

/// Why a footprint from this package has no box body.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BoxBodyOmission {
    MissingPackageShape,
    NonRectangularOutline,
    UnusableOutlineSize,
    MissingHeight,
    UnusableHeight,
    TurnedOutline,
    OffCentreOutline,
}

/// Plain sentence on the footprint when no box body is taken from the file.
///
/// Unusable outline dimensions share one line: the file gives no usable outline size.
fn box_body_left_out_note(code: &str, reason: BoxBodyOmission) -> String {
    let detail = match reason {
        BoxBodyOmission::MissingPackageShape => "the package shape is missing",
        BoxBodyOmission::NonRectangularOutline => "the package outline is not a rectangle",
        BoxBodyOmission::UnusableOutlineSize => "the file gives no usable outline size",
        BoxBodyOmission::MissingHeight => "the package height is missing",
        BoxBodyOmission::UnusableHeight => "the file gives no usable height",
        BoxBodyOmission::TurnedOutline => "the package outline is turned",
        BoxBodyOmission::OffCentreOutline => "the package outline is not centred on the origin",
    };
    format!("Package {code}: the 3D body was left out because {detail}.")
}

/// Reads box body size from the package or the reason it is omitted.
fn footprint_box_body_or_omission(
    package: Node<'_, '_>,
    mm: f64,
) -> Result<FootprintBoxBody, BoxBodyOmission> {
    let Some(shape) = child(package, "PackageShape") else {
        return Err(BoxBodyOmission::MissingPackageShape);
    };
    let Some(outline) = child(shape, "Rectangle") else {
        return Err(BoxBodyOmission::NonRectangularOutline);
    };
    if number(outline, "Angle").unwrap_or(0.0) != 0.0 {
        return Err(BoxBodyOmission::TurnedOutline);
    }
    if let Some(center) = child(shape, "ShapeCenter")
        && point(center).is_some_and(|c| c != Point::new(0.0, 0.0))
    {
        return Err(BoxBodyOmission::OffCentreOutline);
    }
    let (Some(dim1), Some(dim2)) = (
        largest_dimension(outline, "Dimension1"),
        largest_dimension(outline, "Dimension2"),
    ) else {
        return Err(BoxBodyOmission::UnusableOutlineSize);
    };
    let Some(height_um) = largest_dimension(package, "PartHeight") else {
        return Err(if child(package, "PartHeight").is_some() {
            BoxBodyOmission::UnusableHeight
        } else {
            BoxBodyOmission::MissingHeight
        });
    };
    Ok(FootprintBoxBody {
        width: tidy(dim1 * mm),
        depth: tidy(dim2 * mm),
        height: tidy(height_um * mm),
    })
}

/// Says why no box body is produced, when the land pattern is still complete.
fn box_body_omission(package: Node<'_, '_>, mm: f64) -> Option<BoxBodyOmission> {
    footprint_box_body_or_omission(package, mm).err()
}

/// The largest body the file allows, when it is a rectangle about the origin and has a height.
fn box_body(package: Node<'_, '_>, mm: f64) -> Option<FootprintBoxBody> {
    footprint_box_body_or_omission(package, mm).ok()
}

/// Shape name, size, turn and corner share of one pad or hole outline.
fn outline(n: Node<'_, '_>, mm: f64) -> Result<(&'static str, Point, f64, Option<f64>), String> {
    let unread = || "a pad dimension is missing.".to_owned();
    if let Some(c) = child(n, "Circle") {
        let d = nominal(c, "Diameter").ok_or_else(unread)? * mm;
        return Ok(("circle", Point::new(tidy(d), tidy(d)), 0.0, None));
    }
    for (name, shape) in [("Rectangle", "rect"), ("RoundedRectangle", "roundrect")] {
        let Some(r) = child(n, name) else {
            continue;
        };
        let size = Point::new(
            tidy(nominal(r, "Dimension1").ok_or_else(unread)? * mm),
            tidy(nominal(r, "Dimension2").ok_or_else(unread)? * mm),
        );
        let turn = number(r, "Angle").unwrap_or(0.0);
        if shape == "rect" {
            return Ok((shape, size, turn, None));
        }
        let radius = nominal(r, "Radius").ok_or_else(unread)? * mm;
        let short = size.x.min(size.y);
        if short <= 0.0 || radius < 0.0 {
            return Err("a pad has no size.".into());
        }
        return Ok((shape, size, turn, Some((radius / short).min(0.5))));
    }
    let named = n
        .children()
        .find(Node::is_element)
        .map_or("none", |c| c.tag_name().name());
    Err(format!("the pad shape {named} is not read yet."))
}

/// A pad without its place and number.
fn pad_shape(land: Node<'_, '_>, mm: f64) -> Result<FootprintPad, String> {
    let layers = |names: &[&str]| names.iter().map(|l| (*l).to_owned()).collect();
    if let Some(surface) = child(land, "SurfaceMount") {
        if child(surface, "PadVoid-Array").is_some() {
            return Err("pads with openings are not read yet.".into());
        }
        let (shape, size, rotation, roundrect_ratio) = outline(surface, mm)?;
        return Ok(FootprintPad {
            pad_type: "smd".into(),
            shape: shape.into(),
            size,
            rotation,
            roundrect_ratio,
            layers: layers(&["F.Cu", "F.Mask", "F.Paste"]),
            ..FootprintPad::default()
        });
    }
    let through =
        child(land, "ThroughHole").ok_or("a terminal group has neither a pad nor a hole.")?;
    let part = |name: &str| child(through, name).ok_or(format!("a hole has no {name}."));
    let front = outline(part("MountSidePad")?, mm)?;
    if outline(part("OppositeSidePad")?, mm)? != front {
        return Err("pads that differ between front and back are not read yet.".into());
    }
    let (hole_shape, hole, hole_turn, hole_corner) = outline(part("HoleShape")?, mm)?;
    let round = hole_shape == "circle" || hole_corner == Some(0.5);
    if !round || (hole_turn - front.2).rem_euclid(180.0) != 0.0 {
        return Err(
            "holes that are not round, or turned against their pad, are not read yet.".into(),
        );
    }
    Ok(FootprintPad {
        pad_type: "thru_hole".into(),
        shape: front.0.into(),
        size: front.1,
        rotation: front.2,
        roundrect_ratio: front.3,
        drill: Some(Drill {
            size: hole,
            offset: Point::new(0.0, 0.0),
        }),
        layers: layers(&["*.Cu", "*.Mask"]),
        ..FootprintPad::default()
    })
}

/// Where the pads of a group are, in the file's own unit and direction.
fn pad_places(land: Node<'_, '_>) -> Result<Vec<Point>, String> {
    let place = child(land, "Location").ok_or("the places of its pads are missing.")?;
    let unread = || "the places of its pads are incomplete.".to_owned();
    if let Some(list) = child(place, "RandomArray") {
        return children(list, "Pad-or-HoleLocation")
            .map(|p| point(p).ok_or_else(unread))
            .collect();
    }
    let Some(array) = child(place, "StandardArray") else {
        return Err("pads on a circle are not read yet.".into());
    };
    if number(array, "Angle").unwrap_or(0.0) != 0.0 {
        return Err("turned rows of pads are not read yet.".into());
    }
    let count = |name: &str| text(array, name).parse::<usize>().map_err(|_| unread());
    let (nx, ny) = (count("nx")?, count("ny")?);
    if nx.checked_mul(ny).is_none_or(|n| n == 0 || n > MAX_PADS) {
        return Err(unread());
    }
    // The step of a single row or column may be empty.
    let step = |name: &str, n: usize| number(array, name).or((n == 1).then_some(0.0));
    let (dx, dy) = (
        step("dx", nx).ok_or_else(unread)?,
        step("dy", ny).ok_or_else(unread)?,
    );
    let first = child(array, "LandGroupLowerLeftPad-or-HoleCenter")
        .and_then(point)
        .ok_or_else(unread)?;
    let mut out: Vec<Point> = (0..ny)
        .flat_map(|j| {
            (0..nx).map(move |i| Point::new(first.x + i as f64 * dx, first.y + j as f64 * dy))
        })
        .collect();
    let mut centres: Vec<(Point, bool)> = Vec::new();
    for status in children(place, "Pad-or-HoleStatus") {
        let absent = pad_marked_absent(status)?;
        let Some(centre) = child(status, "Center").and_then(point) else {
            if absent {
                return Err("left out pads are named by index, which is not read yet.".into());
            }
            continue;
        };
        if let Some((_, kept)) = centres.iter().find(|(p, _)| p.distance(centre) <= 1e-6) {
            if *kept != absent {
                return Err("a pad has conflicting status.".into());
            }
        } else {
            centres.push((centre, absent));
        }
    }
    for (gone, _absent) in centres.into_iter().filter(|(_, absent)| *absent) {
        out.retain(|p| p.distance(gone) > 1e-6);
    }
    Ok(out)
}

/// Whether a `Pad-or-HoleStatus` row marks its pad as left out of the land pattern.
fn pad_marked_absent(status: Node<'_, '_>) -> Result<bool, String> {
    const ABSENT: &[&str] = &["Missing", "Deleted"];
    const PRESENT: &[&str] = &["Excluded", "Associated"];
    const LOCATION: &[&str] = &[
        "Center",
        "Index",
        "RowTerminalIndex",
        "ColumnTerminalIndex",
        "PolarTerminalIndex",
    ];
    let mut absent = None;
    for row in status.children().filter(Node::is_element) {
        let name = row.tag_name().name();
        if LOCATION.contains(&name) {
            continue;
        }
        if ABSENT.contains(&name) {
            if absent == Some(false) {
                return Err("a pad has conflicting status.".into());
            }
            absent = Some(true);
        } else if PRESENT.contains(&name) {
            if absent == Some(true) {
                return Err("a pad has conflicting status.".into());
            }
            absent = Some(false);
        } else {
            return Err(format!("the pad status {name} is not read yet."));
        }
    }
    Ok(absent.unwrap_or(false))
}

/// Give each pad the number of the terminal that stands on it.
fn number_pads(package: Node<'_, '_>, pads: &mut [FootprintPad], mm: f64) -> Result<(), String> {
    for t in all(package, "TerminalDetail") {
        if child(t, "TerminalStatus").is_some() || child(t, "IgnoreForLandPattern").is_some() {
            continue;
        }
        let name = text(t, "TerminalNumber");
        let Some(center) = child(t, "TerminalCenter").and_then(point) else {
            return Err("its pad numbers are given by index, which is not read yet.".into());
        };
        let at = Point::new(center.x * mm, -center.y * mm);
        let mut on = pads.iter_mut().filter(|p| {
            let turn = p.rotation.to_radians();
            let (dx, dy) = (at.x - p.position.x, at.y - p.position.y);
            let along = dx * turn.cos() - dy * turn.sin();
            let across = dx * turn.sin() + dy * turn.cos();
            along.abs() <= p.size.x / 2.0 && across.abs() <= p.size.y / 2.0
        });
        let (Some(pad), None) = (on.next(), on.next()) else {
            return Err(format!(
                "terminal {name} does not stand on one recommended pad."
            ));
        };
        if name.is_empty() || !pad.number.is_empty() {
            return Err(format!("terminal {name} has no pad of its own."));
        }
        pad.number = name.to_owned();
    }
    if pads.iter().any(|p| p.number.is_empty()) {
        return Err(
            if child(package, "TerminalGroups")
                .is_some_and(|g| all(g, "TerminalNumberPattern").next().is_some())
            {
                "its pad numbers are given as a numbering rule, which is not read yet.".into()
            } else {
                "not every recommended pad has a number.".into()
            },
        );
    }
    Ok(())
}

#[cfg(test)]
mod box_body_or_omission_tests {
    use super::*;
    use roxmltree::Document;

    const GOOD_SHAPE: &str = r#"
        <PackageShape>
          <Rectangle>
            <Dimension1><Maximum>3100</Maximum></Dimension1>
            <Dimension2><Maximum>1700</Maximum></Dimension2>
            <Angle>0</Angle>
          </Rectangle>
          <ShapeCenter><x>0</x><y>0</y></ShapeCenter>
        </PackageShape>
        <PartHeight><Maximum>1450</Maximum></PartHeight>"#;

    fn package_node(inner: &str) -> Result<Node<'_, '_>, String> {
        let doc =
            Document::parse(&format!("<Package>{inner}</Package>")).map_err(|e| e.to_string())?;
        Ok(doc.root_element())
    }

    fn omission(package: Node<'_, '_>, mm: f64) -> Option<BoxBodyOmission> {
        footprint_box_body_or_omission(package, mm).err()
    }

    #[test]
    fn box_body_or_omission_returns_body_when_checks_pass() -> Result<(), String> {
        let package = package_node(GOOD_SHAPE)?;
        let body = footprint_box_body_or_omission(package, 0.001).map_err(|e| format!("{e:?}"))?;
        assert!((body.width - 3.1).abs() < 1e-9);
        assert!((body.depth - 1.7).abs() < 1e-9);
        assert!((body.height - 1.45).abs() < 1e-9);
        assert!(box_body(package, 0.001).is_some());
        assert!(omission(package, 0.001).is_none());
        Ok(())
    }

    #[test]
    fn box_body_or_omission_returns_omission_when_checks_fail() -> Result<(), String> {
        let package = package_node("<PartHeight><Maximum>1450</Maximum></PartHeight>")?;
        assert!(footprint_box_body_or_omission(package, 0.001).is_err());
        assert!(box_body(package, 0.001).is_none());
        assert_eq!(
            omission(package, 0.001),
            Some(BoxBodyOmission::MissingPackageShape)
        );
        Ok(())
    }

    #[test]
    fn omission_matches_prior_reason_for_each_failure_kind() -> Result<(), String> {
        let missing_height =
            GOOD_SHAPE.replacen("<PartHeight><Maximum>1450</Maximum></PartHeight>", "", 1);
        let unusable_height = GOOD_SHAPE.replacen(
            "<PartHeight><Maximum>1450</Maximum></PartHeight>",
            "<PartHeight><Minimum>1450</Minimum></PartHeight>",
            1,
        );
        let cases: Vec<(&str, BoxBodyOmission)> = vec![
            ("", BoxBodyOmission::MissingPackageShape),
            (
                r#"<PackageShape><Circle><Diameter><Maximum>3000</Maximum></Diameter></Circle></PackageShape><PartHeight><Maximum>1</Maximum></PartHeight>"#,
                BoxBodyOmission::NonRectangularOutline,
            ),
            (
                r#"<PackageShape><Rectangle><Dimension1><Maximum>1</Maximum></Dimension1><Dimension2><Maximum>1</Maximum></Dimension2><Angle>90</Angle></Rectangle></PackageShape><PartHeight><Maximum>1</Maximum></PartHeight>"#,
                BoxBodyOmission::TurnedOutline,
            ),
            (
                r#"<PackageShape><Rectangle><Dimension1><Maximum>1</Maximum></Dimension1><Dimension2><Maximum>1</Maximum></Dimension2><Angle>0</Angle></Rectangle><ShapeCenter><x>1</x><y>0</y></ShapeCenter></PackageShape><PartHeight><Maximum>1</Maximum></PartHeight>"#,
                BoxBodyOmission::OffCentreOutline,
            ),
            (
                r#"<PackageShape><Rectangle><Dimension1><Maximum>0</Maximum></Dimension1><Dimension2><Maximum>1</Maximum></Dimension2><Angle>0</Angle></Rectangle></PackageShape><PartHeight><Maximum>1</Maximum></PartHeight>"#,
                BoxBodyOmission::UnusableOutlineSize,
            ),
            (missing_height.as_str(), BoxBodyOmission::MissingHeight),
            (unusable_height.as_str(), BoxBodyOmission::UnusableHeight),
        ];
        for (inner, want) in cases {
            let package = package_node(inner)?;
            assert_eq!(omission(package, 0.001), Some(want), "inner: {inner}");
            assert_eq!(
                box_body_omission(package, 0.001),
                Some(want),
                "inner: {inner}"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod pad_places_tests {
    use super::*;
    use roxmltree::Document;

    fn pad_places_from_land(xml: &str) -> Result<Vec<Point>, String> {
        let doc = Document::parse(xml).map_err(|e| e.to_string())?;
        pad_places(doc.root_element())
    }

    fn standard_land(status: &str) -> String {
        format!(
            "<RecommendedPadOrHoleShape><Location><StandardArray>\
             <nx>3</nx><ny>1</ny><dx>950</dx><dy></dy><Angle>0</Angle>\
             <LandGroupLowerLeftPad-or-HoleCenter><x>-950</x><y>-1300</y></LandGroupLowerLeftPad-or-HoleCenter>\
             </StandardArray>{status}</Location></RecommendedPadOrHoleShape>"
        )
    }

    #[test]
    fn absent_pad_status_omits_centre_pad_from_pad_places() -> Result<(), String> {
        let status = "<Pad-or-HoleStatus><Center><x>0</x><y>-1300</y></Center><Deleted/></Pad-or-HoleStatus>";
        let places = pad_places_from_land(&standard_land(status))?;
        assert_eq!(places.len(), 2);
        assert!(places.iter().all(|p| p.x.abs() > 1e-6));
        Ok(())
    }

    #[test]
    fn non_absent_pad_status_keeps_centre_pad_in_pad_places() -> Result<(), String> {
        let status = "<Pad-or-HoleStatus><Center><x>0</x><y>-1300</y></Center><Excluded/></Pad-or-HoleStatus>";
        let places = pad_places_from_land(&standard_land(status))?;
        assert_eq!(places.len(), 3);
        assert!(
            places
                .iter()
                .any(|p| p.x.abs() < 1e-6 && (p.y + 1300.0).abs() < 1e-6)
        );
        Ok(())
    }

    #[test]
    fn pad_or_hole_status_with_only_a_center_keeps_that_pad() -> Result<(), String> {
        let status = "<Pad-or-HoleStatus><Center><x>0</x><y>-1300</y></Center></Pad-or-HoleStatus>";
        let places = pad_places_from_land(&standard_land(status))?;
        assert_eq!(places.len(), 3);
        Ok(())
    }

    fn centre_status_rows(first: &str, second: &str) -> String {
        format!(
            "<Pad-or-HoleStatus><Center><x>0</x><y>-1300</y></Center>{first}</Pad-or-HoleStatus>\
             <Pad-or-HoleStatus><Center><x>0</x><y>-1300</y></Center>{second}</Pad-or-HoleStatus>"
        )
    }

    #[test]
    fn two_rows_same_centre_one_deleted_one_excluded_reports_conflict() -> Result<(), String> {
        let status = centre_status_rows("<Deleted/>", "<Excluded/>");
        match pad_places_from_land(&standard_land(&status)) {
            Err(err) if err == "a pad has conflicting status." => {}
            other => {
                return Err(format!("expected conflicting status error, got {other:?}"));
            }
        }
        Ok(())
    }

    #[test]
    fn conflicting_status_is_same_when_row_order_is_reversed() -> Result<(), String> {
        let status = centre_status_rows("<Excluded/>", "<Deleted/>");
        match pad_places_from_land(&standard_land(&status)) {
            Err(err) if err == "a pad has conflicting status." => {}
            other => {
                return Err(format!("expected conflicting status error, got {other:?}"));
            }
        }
        Ok(())
    }

    #[test]
    fn two_rows_same_centre_both_deleted_still_accepted() -> Result<(), String> {
        let status = centre_status_rows("<Deleted/>", "<Deleted/>");
        let places = pad_places_from_land(&standard_land(&status))?;
        assert_eq!(places.len(), 2);
        assert!(places.iter().all(|p| p.x.abs() > 1e-6));
        Ok(())
    }

    #[test]
    fn two_rows_same_centre_both_excluded_still_accepted() -> Result<(), String> {
        let status = centre_status_rows("<Excluded/>", "<Excluded/>");
        let places = pad_places_from_land(&standard_land(&status))?;
        assert_eq!(places.len(), 3);
        assert!(
            places
                .iter()
                .any(|p| p.x.abs() < 1e-6 && (p.y + 1300.0).abs() < 1e-6)
        );
        Ok(())
    }
}
