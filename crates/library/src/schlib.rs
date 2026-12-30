//! Reads `.SchLib` symbol library files into [`SymbolDefinition`]s.
//!
//! # Rules
//! - Pins keep their number, name, electrical type, place and unit exactly as stored.
//! - Pin positions are the connection end; the file stores the body end and a length.
//! - Some files draw one physical pin twice under two names. Those become one pin that
//!   carries both names, and the notes list its number.
//! - Rounded and elliptical shapes become outlines with [`CURVE_STEPS`] segments a turn.
//! - Shapes with no counterpart here are left out and named in the notes.
//!
//! # Dependencies
//! - crates/library/src/compound.rs
//! - crates/library/src/binary_library.rs
//! - crates/library/src/validation.rs (every symbol is validated before it is returned)
//!
//! # Do not
//! - Renumber pins, or join two pins without saying so in the notes.
use crate::binary_library::{Cursor, Fields, WithNotes, bad, inflate, tidy};
use crate::compound::{CompoundFile, u16_at, u32_at};
use crate::{Error, Graphic, SymbolDefinition, SymbolPin, UnitGraphic};
use pcbcraft_geom::Point;
use std::collections::{BTreeMap, BTreeSet};

/// Millimetres in one drawing unit (10 mil).
const UNIT_MM: f64 = 0.254;
/// The `_FRAC` companion of a coordinate counts in this many parts of a unit.
const FRACTIONS: f64 = 100_000.0;
/// Segments a full turn of a curve is cut into when it has no exact counterpart.
const CURVE_STEPS: usize = 48;
/// Most records in one symbol.
const MAX_RECORDS: usize = 200_000;
/// Most vertices in one drawn line.
const MAX_VERTICES: i64 = 10_000;
/// Most bytes one packed pin record may hold; the real ones hold twelve.
const MAX_PIN_EXTRA: usize = 4096;
/// Millimetres of text height per font point.
const POINT_MM: f64 = 0.127;
/// Font size when the file names none.
const DEFAULT_FONT: f64 = 10.0;
/// Width of one letter as a share of its height, used only to place a label.
const LETTER_ASPECT: f64 = 0.6;

const BINARY_RECORD: u8 = 1;
/// Marks one entry in a packed side stream.
const PACKED_ENTRY: u8 = 0xD0;

fn line_width(f: &Fields) -> f64 {
    const HAIRLINE: f64 = 0.1;
    match f.int("LINEWIDTH") {
        1 => 0.254,
        2 => 0.762,
        3 => 1.27,
        _ => HAIRLINE,
    }
}

fn units(f: &Fields, key: &str) -> f64 {
    (f.number(key) + f.number(&format!("{key}_FRAC")) / FRACTIONS) * UNIT_MM
}

/// A point in file units (y up) as a y-down point.
fn down(x: f64, y: f64) -> Point {
    Point::new(tidy(x), tidy(-y))
}

fn at(f: &Fields, x: &str, y: &str) -> Point {
    down(units(f, x), units(f, y))
}

fn fill(f: &Fields) -> String {
    if !f.flag("ISSOLID") || f.flag("TRANSPARENT") {
        "none"
    } else if f.int("AREACOLOR") == f.int("COLOR") {
        "outline"
    } else {
        "background"
    }
    .to_owned()
}

/// `R\S\T\` marks each overlined letter with a backslash; here it reads `~{RST}`.
fn overline(name: &str) -> String {
    if !name.contains('\\') {
        return name.to_owned();
    }
    let mut out = String::new();
    let mut open = false;
    let mut letters = name.chars().peekable();
    while let Some(c) = letters.next() {
        if c == '\\' {
            continue;
        }
        let barred = letters.peek() == Some(&'\\');
        match (open, barred) {
            (false, true) => out.push_str("~{"),
            (true, false) => out.push('}'),
            _ => {}
        }
        open = barred;
        out.push(c);
    }
    if open {
        out.push('}');
    }
    out
}

/// One pin as the file stores it, before the side streams are applied.
struct RawPin {
    pin: SymbolPin,
    /// Body end and length in drawing units.
    x: f64,
    y: f64,
    length: f64,
    turn: u8,
    odd_mark: bool,
    name_hidden: bool,
}

impl RawPin {
    fn read(body: &[u8], parts: i64) -> Result<Self, Error> {
        const HIDDEN: u8 = 0x04;
        const SHOWS_NAME: u8 = 0x08;
        const DOT: u8 = 1;
        const CLOCK: u8 = 3;
        const LOW_IN: u8 = 4;
        const LOW_OUT: u8 = 17;
        let mut c = Cursor::new(body);
        let word = |c: &mut Cursor<'_>| -> Result<i16, Error> {
            Ok(u16_at(c.take(2)?, 0).unwrap_or(0) as i16)
        };
        if u32_at(c.take(4)?, 0) != Some(2) {
            return Err(bad("a packed record is not a pin"));
        }
        c.byte()?;
        let part = word(&mut c)?;
        let mode = c.byte()?;
        let marks = c.take(4)?;
        c.short_text()?;
        c.byte()?;
        let electrical = c.byte()?;
        let bits = c.byte()?;
        let length = f64::from(word(&mut c)?);
        let x = f64::from(word(&mut c)?);
        let y = f64::from(word(&mut c)?);
        c.take(4)?;
        let name = c.short_text()?;
        let number = c.short_text()?;
        let has = |m: u8| marks.contains(&m);
        let style = match (has(DOT), has(CLOCK)) {
            (true, true) => "inverted_clock",
            (true, false) => "inverted",
            (false, true) => "clock",
            _ if has(LOW_IN) => "input_low",
            _ if has(LOW_OUT) => "output_low",
            _ => "line",
        };
        Ok(Self {
            pin: SymbolPin {
                number,
                name: overline(&name),
                position: Point::default(),
                angle: 0.0,
                length: 0.0,
                electrical_type: match electrical {
                    0 => "input",
                    1 => "bidirectional",
                    2 => "output",
                    3 => "open_collector",
                    5 => "tri_state",
                    6 => "open_emitter",
                    7 => "power_in",
                    _ => "passive",
                }
                .into(),
                unit: unit_of(i64::from(part), parts),
                body_style: u32::from(mode) + 1,
                graphical_style: style.into(),
                visible: bits & HIDDEN == 0,
            },
            x,
            y,
            length,
            turn: bits & 3,
            odd_mark: marks
                .iter()
                .any(|m| ![0, DOT, CLOCK, LOW_IN, LOW_OUT].contains(m)),
            name_hidden: bits & SHOWS_NAME == 0,
        })
    }

    fn finish(self) -> SymbolPin {
        let (dx, dy) = match self.turn {
            0 => (1.0, 0.0),
            1 => (0.0, 1.0),
            2 => (-1.0, 0.0),
            _ => (0.0, -1.0),
        };
        let length = self.length.abs();
        SymbolPin {
            position: down(
                (self.x + dx * length) * UNIT_MM,
                (self.y + dy * length) * UNIT_MM,
            ),
            // The stem runs from the connection back to the body.
            angle: f64::from((self.turn + 2) % 4) * 90.0,
            length: tidy(length * UNIT_MM),
            ..self.pin
        }
    }
}

/// Joins pins that share a number within one unit; also returns the numbers joined.
fn one_per_number(pins: impl Iterator<Item = SymbolPin>) -> (Vec<SymbolPin>, Vec<String>) {
    let mut out: Vec<SymbolPin> = Vec::new();
    let mut place = BTreeMap::new();
    let mut joined = Vec::new();
    for pin in pins {
        let key = (pin.unit, pin.body_style, pin.number.clone());
        let kept = place.get(&key).and_then(|i: &usize| out.get_mut(*i));
        if let Some(kept) = kept {
            if !pin.name.is_empty() && kept.name != pin.name {
                kept.name = format!("{}/{}", kept.name, pin.name);
            }
            if !joined.contains(&pin.number) {
                joined.push(pin.number);
            }
        } else {
            place.insert(key, out.len());
            out.push(pin);
        }
    }
    (out, joined)
}

/// Which unit a record belongs to: 0 is shared by all units of a multi-unit part.
fn unit_of(owner: i64, parts: i64) -> u32 {
    if parts <= 1 {
        1
    } else {
        u32::try_from(owner).unwrap_or(0)
    }
}

/// Points along an ellipse, y down, from `start` to `end` degrees counter-clockwise.
fn curve(center: (f64, f64), rx: f64, ry: f64, start: f64, end: f64) -> Vec<Point> {
    let mut sweep = (end - start).rem_euclid(360.0);
    if sweep < 1e-6 {
        sweep = 360.0;
    }
    let steps = ((sweep / 360.0 * CURVE_STEPS as f64).ceil() as usize).max(2);
    (0..=steps)
        .map(|i| {
            let a = (start + sweep * i as f64 / steps as f64).to_radians();
            down(center.0 + rx * a.cos(), center.1 + ry * a.sin())
        })
        .collect()
}

fn arc(f: &Fields, rx: f64, ry: f64) -> Graphic {
    let center = (units(f, "LOCATION.X"), units(f, "LOCATION.Y"));
    let (start, end) = (f.number("STARTANGLE"), f.number("ENDANGLE"));
    let width = line_width(f);
    let layer = String::new();
    let sweep = (end - start).rem_euclid(360.0);
    let full = !(1e-6..=360.0 - 1e-6).contains(&sweep);
    if (rx - ry).abs() > 1e-9 {
        return Graphic::Polyline {
            points: curve(center, rx, ry, start, end),
            width,
            fill: "none".into(),
            layer,
        };
    }
    if full {
        return Graphic::Circle {
            center: down(center.0, center.1),
            radius: tidy(rx),
            width,
            fill: "none".into(),
            layer,
        };
    }
    let point = |a: f64| {
        let a = a.to_radians();
        down(center.0 + rx * a.cos(), center.1 + rx * a.sin())
    };
    Graphic::Arc {
        start: point(start),
        mid: point(start + sweep / 2.0),
        end: point(start + sweep),
        width,
        layer,
    }
}

fn vertices(f: &Fields) -> Result<Vec<Point>, Error> {
    let count = f.int("LOCATIONCOUNT");
    if !(0..=MAX_VERTICES).contains(&count) {
        return Err(Error::Limit("symbol line vertex count"));
    }
    Ok((1..=count)
        .map(|i| at(f, &format!("X{i}"), &format!("Y{i}")))
        .collect())
}

fn bezier(points: &[Point]) -> Vec<Point> {
    const STEPS: usize = 16;
    let mut out: Vec<Point> = points.first().copied().into_iter().collect();
    // Each curve shares its first point with the end of the one before.
    for i in (0..points.len().saturating_sub(3)).step_by(3) {
        let Some([a, b, c, d]) = points.get(i..i + 4) else {
            break;
        };
        out.extend((1..=STEPS).map(|s| {
            let t = s as f64 / STEPS as f64;
            let u = 1.0 - t;
            let mix = |a: f64, b: f64, c: f64, d: f64| {
                tidy(u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d)
            };
            Point::new(mix(a.x, b.x, c.x, d.x), mix(a.y, b.y, c.y, d.y))
        }));
    }
    out
}

fn rounded_rectangle(f: &Fields) -> Vec<Point> {
    let (x1, x2) = (units(f, "LOCATION.X"), units(f, "CORNER.X"));
    let (y1, y2) = (units(f, "LOCATION.Y"), units(f, "CORNER.Y"));
    let (left, right) = (x1.min(x2), x1.max(x2));
    let (low, high) = (y1.min(y2), y1.max(y2));
    let rx = units(f, "CORNERXRADIUS").clamp(0.0, (right - left) / 2.0);
    let ry = units(f, "CORNERYRADIUS").clamp(0.0, (high - low) / 2.0);
    let mut out = Vec::new();
    for (x, y, start) in [
        (right - rx, high - ry, 0.0),
        (left + rx, high - ry, 90.0),
        (left + rx, low + ry, 180.0),
        (right - rx, low + ry, 270.0),
    ] {
        out.extend(curve((x, y), rx, ry, start, start + 90.0));
    }
    out.extend(out.first().copied());
    out
}

fn label(f: &Fields, fonts: &Fields) -> Option<Graphic> {
    let text = f.text("TEXT");
    if text.is_empty() {
        return None;
    }
    let font = fonts.number(&format!("SIZE{}", f.int("FONTID")));
    let height = if font > 0.0 { font } else { DEFAULT_FONT } * POINT_MM;
    let width = height * LETTER_ASPECT * text.chars().count() as f64;
    // Labels here are placed by their centre; the file names one of nine anchors.
    let just = f.int("JUSTIFICATION").clamp(0, 8);
    let along = [0.5, 0.0, -0.5][(just % 3) as usize] * width;
    let up = [0.5, 0.0, -0.5][(just / 3) as usize] * height;
    let turn = f.int("ORIENTATION").rem_euclid(4) as f64 * 90.0;
    let (sin, cos) = turn.to_radians().sin_cos();
    Some(Graphic::Text {
        position: down(
            units(f, "LOCATION.X") + along * cos - up * sin,
            units(f, "LOCATION.Y") + along * sin + up * cos,
        ),
        angle: turn,
        text: text.to_owned(),
        size: Point::new(height, height),
        layer: String::new(),
    })
}

/// What one record draws, or the plain name of what could not be drawn.
fn shape(record: i64, f: &Fields, fonts: &Fields) -> Result<Vec<Graphic>, Error> {
    let layer = String::new;
    let width = line_width(f);
    let line = |points: Vec<Point>, fill: String| {
        if points.len() < 2 {
            Vec::new()
        } else {
            vec![Graphic::Polyline {
                points,
                width,
                fill,
                layer: layer(),
            }]
        }
    };
    let close = |mut points: Vec<Point>| {
        points.extend(points.first().copied());
        points
    };
    Ok(match record {
        4 => label(f, fonts).into_iter().collect(),
        5 => line(bezier(&vertices(f)?), "none".into()),
        6 => line(vertices(f)?, "none".into()),
        7 => line(close(vertices(f)?), fill(f)),
        8 => {
            let (rx, ry) = (units(f, "RADIUS"), units(f, "SECONDARYRADIUS"));
            let center = (units(f, "LOCATION.X"), units(f, "LOCATION.Y"));
            if rx <= 0.0 || ry <= 0.0 {
                Vec::new()
            } else if (rx - ry).abs() < 1e-9 {
                vec![Graphic::Circle {
                    center: down(center.0, center.1),
                    radius: tidy(rx),
                    width,
                    fill: fill(f),
                    layer: layer(),
                }]
            } else {
                line(curve(center, rx, ry, 0.0, 360.0), fill(f))
            }
        }
        9 => {
            let r = units(f, "RADIUS");
            let center = (units(f, "LOCATION.X"), units(f, "LOCATION.Y"));
            let mut points = vec![down(center.0, center.1)];
            points.extend(curve(
                center,
                r,
                r,
                f.number("STARTANGLE"),
                f.number("ENDANGLE"),
            ));
            line(close(points), fill(f))
        }
        10 => line(rounded_rectangle(f), fill(f)),
        11 | 12 => {
            let rx = units(f, "RADIUS");
            let ry = if record == 11 {
                units(f, "SECONDARYRADIUS")
            } else {
                rx
            };
            if rx > 0.0 && ry > 0.0 {
                vec![arc(f, rx, ry)]
            } else {
                Vec::new()
            }
        }
        13 => vec![Graphic::Line {
            start: at(f, "LOCATION.X", "LOCATION.Y"),
            end: at(f, "CORNER.X", "CORNER.Y"),
            width,
            layer: layer(),
        }],
        14 => vec![Graphic::Rectangle {
            start: at(f, "LOCATION.X", "LOCATION.Y"),
            end: at(f, "CORNER.X", "CORNER.Y"),
            width,
            fill: fill(f),
            layer: layer(),
        }],
        _ => Vec::new(),
    })
}

/// Fractions of a unit for pins that sit off the grid: pin index to (x, y, length).
fn pin_fractions(stream: &[u8]) -> Result<BTreeMap<usize, [f64; 3]>, Error> {
    let mut c = Cursor::new(stream);
    let mut out = BTreeMap::new();
    if c.done() {
        return Ok(out);
    }
    c.block()?;
    while !c.done() {
        let (_, body) = c.block()?;
        let mut entry = Cursor::new(body);
        if entry.byte()? != PACKED_ENTRY {
            return Err(bad("the pin fraction list is damaged"));
        }
        let index = entry.short_text()?;
        let (_, packed) = entry.block()?;
        let raw = inflate(packed, MAX_PIN_EXTRA)?;
        let part = |i: usize| f64::from(u32_at(&raw, i * 4).unwrap_or(0) as i32) / FRACTIONS;
        if let Ok(i) = index.trim().parse() {
            out.insert(i, [part(0), part(1), part(2)]);
        }
    }
    Ok(out)
}

fn read_symbol(
    data: &[u8],
    fractions: &BTreeMap<usize, [f64; 3]>,
    fonts: &Fields,
) -> Result<WithNotes<SymbolDefinition>, Error> {
    let mut c = Cursor::new(data);
    let mut head: Option<Fields> = None;
    let mut parts = 1;
    let mut pins: Vec<RawPin> = Vec::new();
    let mut graphics = Vec::new();
    let mut lost: BTreeSet<&str> = BTreeSet::new();
    let (mut reference, mut value, mut footprint) = (String::new(), String::new(), String::new());
    let mut parameters = 0usize;
    let mut records = 0;
    while !c.done() {
        records += 1;
        if records > MAX_RECORDS {
            return Err(Error::Limit("symbol record count"));
        }
        let (flag, body) = c.block()?;
        if body.is_empty() {
            continue;
        }
        if flag == BINARY_RECORD {
            pins.push(RawPin::read(body, parts)?);
            continue;
        }
        let f = Fields::parse(body)?;
        let record = f.int("RECORD");
        match record {
            1 => {
                // The count includes a hidden unit that holds what all units share.
                parts = f.int("PARTCOUNT") - 1;
                head = Some(f);
            }
            2 => return Err(bad("a pin is stored in a form that cannot be read")),
            3 => {
                lost.insert("logic symbols");
            }
            28 => {
                lost.insert("text frames");
            }
            30 => {
                lost.insert("pictures");
            }
            34 => reference = f.text("TEXT").trim_end_matches('?').to_owned(),
            41 if f.text("NAME").eq_ignore_ascii_case("Comment") => {
                value = f.text("TEXT").to_owned();
            }
            41 => parameters += 1,
            45 if f.text("MODELTYPE").eq_ignore_ascii_case("PCBLIB")
                && (footprint.is_empty() || f.flag("ISCURRENT")) =>
            {
                footprint = f.text("MODELNAME").to_owned();
            }
            _ => {
                let unit = unit_of(f.int("OWNERPARTID"), parts);
                let body_style = u32::try_from(f.int("OWNERPARTDISPLAYMODE")).unwrap_or(0) + 1;
                graphics.extend(shape(record, &f, fonts)?.into_iter().map(|primitive| {
                    UnitGraphic {
                        unit,
                        body_style,
                        primitive,
                    }
                }));
            }
        }
    }
    let head = head.ok_or_else(|| bad("the symbol has no header record"))?;
    let name = head.text("LIBREFERENCE").trim().to_owned();
    let mut notes = Vec::new();
    if !lost.is_empty() {
        let list: Vec<&str> = lost.into_iter().collect();
        notes.push(format!("Not drawn: {}.", list.join(", ")));
    }
    if parameters > 0 {
        notes.push(format!(
            "Text parameters of the symbol left out: {parameters}."
        ));
    }
    if pins.iter().any(|p| p.odd_mark) {
        notes.push("Some pin marks have no counterpart and are drawn as plain pins.".into());
    }
    let hidden = pins
        .iter()
        .filter(|p| p.pin.visible && p.name_hidden && !p.pin.name.is_empty())
        .count();
    if hidden > 0 {
        notes.push(format!("Pin names the file hides, shown here: {hidden}."));
    }
    for (i, [x, y, length]) in fractions {
        if let Some(p) = pins.get_mut(*i) {
            p.x += x;
            p.y += y;
            p.length += length;
        }
    }
    let (pins, joined) = one_per_number(pins.into_iter().map(RawPin::finish));
    if !joined.is_empty() {
        notes.push(format!(
            "Drawn twice in the file, kept as one pin with both names: {}.",
            joined.join(", ")
        ));
    }
    if value.is_empty() || value == "*" || value.starts_with('=') {
        value = name.clone();
    }
    if reference.is_empty() {
        reference = "U".into();
    }
    let definition = SymbolDefinition {
        description: head.text("COMPONENTDESCRIPTION").to_owned(),
        name: name.clone(),
        reference,
        value,
        keywords: String::new(),
        footprint,
        set: String::new(),
        pins,
        graphics,
        extends: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    definition
        .validate()
        .map_err(|e| bad(format!("symbol {name}: {e}")))?;
    Ok(WithNotes { definition, notes })
}

/// Read every symbol of a `.SchLib` file.
///
/// # Rules
/// - Symbols come back in file order, each one validated.
/// - A symbol whose footprint model is named in the file carries that name in `footprint`.
/// - One unreadable symbol fails the whole file, so nothing goes missing unnoticed.
///
/// # Dependencies
/// - crates/library/src/compound.rs
///
/// # Do not
/// - Read a footprint file with this; use [`crate::pcblib::read_pcblib`].
pub fn read_schlib(bytes: &[u8]) -> Result<Vec<WithNotes<SymbolDefinition>>, Error> {
    let file = CompoundFile::open(bytes)?;
    let header = file
        .stream(&["FileHeader"])?
        .ok_or_else(|| bad("this is not a symbol library file"))?;
    let fonts = Fields::parse(Cursor::new(&header).block()?.1)?;
    if !fonts.text("HEADER").contains("Schematic Library") {
        return Err(bad("this is not a symbol library file"));
    }
    let mut out = Vec::new();
    for storage in file.storages() {
        let Some(data) = file.stream(&[storage, "Data"])? else {
            continue;
        };
        let fractions = match file.stream(&[storage, "PinFrac"])? {
            Some(s) => pin_fractions(&s)?,
            None => BTreeMap::new(),
        };
        out.push(read_symbol(&data, &fractions, &fonts)?);
    }
    if out.is_empty() {
        return Err(bad("the library file defines no symbols"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlined_letters_are_grouped() {
        assert_eq!(overline("R\\E\\S\\E\\T\\"), "~{RESET}");
        assert_eq!(overline("C\\S\\/A0"), "~{CS}/A0");
        assert_eq!(overline("VDD"), "VDD");
    }
}
