//! Generic pin header and socket generators from pitch, rows and positions (issue #976).
//!
//! # Rules
//! - Rows are 1 or 2; positions per row are 1 to 40; pitch is 1.27, 2.0 or 2.54 mm.
//! - Pinout schemes are offered by name; pad numbers follow the chosen scheme unless the map is edited.
//! - Parts have no manufacturer part number; description says they are generic generated parts.
//! - Optional voltage and current ratings are stored only when the person enters them.
//!
//! # Dependencies
//! - crates/library/src/footprint_generate.rs (`generate_footprint`)
//! - crates/library/src/online_import.rs (`generic_symbol_for`)
//! - crates/library/src/pin_pad_map.rs (`auto_fill`, `footprint_pad_labels`)
//!
//! # Do not
//! - Guess ratings or assume a pinout without an explicit choice.

#[cfg(test)]
use crate::Graphic;
use crate::footprint_generate::{
    LandPatternDensity, LandPatternParams, align_pin1_silk_mark, generate_footprint,
};
use crate::online_import::generic_symbol_for;
use crate::pin_pad_map::{
    PinPadMap, auto_fill, footprint_pad_labels, validate_pin_pad_map_for_labels,
};
use crate::{FootprintDefinition, SymbolDefinition};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Through-hole strip the board holds (pins) or mates with a header (socket).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderConnectorKind {
    /// Pins soldered through the board; mates with a socket.
    PinHeader,
    /// Receptacle that accepts a pin header.
    Socket,
}

/// Named pin numbering for a generated header or socket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeaderPinout {
    /// One row: pin 1 is the leftmost pad, increasing to the right.
    #[default]
    Linear,
    /// One row: pin 1 is the rightmost pad, increasing to the left.
    LinearReverse,
    /// Two rows: odd pins on the first row, even on the second, same column spacing (IDC style).
    DualInterleaved,
    /// Two rows: pins 1..N on the first row, then N+1..2N on the second.
    DualRowMajor,
}

impl HeaderPinout {
    /// Every scheme allowed for this row count.
    pub fn for_rows(rows: u32) -> &'static [HeaderPinout] {
        match rows {
            1 => &[HeaderPinout::Linear, HeaderPinout::LinearReverse],
            2 => &[HeaderPinout::DualInterleaved, HeaderPinout::DualRowMajor],
            _ => &[],
        }
    }

    /// Stable id saved in keywords and shown in the library form.
    pub fn id(self) -> &'static str {
        match self {
            HeaderPinout::Linear => "linear",
            HeaderPinout::LinearReverse => "linear_reverse",
            HeaderPinout::DualInterleaved => "dual_interleaved",
            HeaderPinout::DualRowMajor => "dual_row_major",
        }
    }

    /// Catalog key for the short label in the library form.
    pub fn label_key(self) -> &'static str {
        match self {
            HeaderPinout::Linear => "library.dock.header.pinout.linear",
            HeaderPinout::LinearReverse => "library.dock.header.pinout.linear_reverse",
            HeaderPinout::DualInterleaved => "library.dock.header.pinout.dual_interleaved",
            HeaderPinout::DualRowMajor => "library.dock.header.pinout.dual_row_major",
        }
    }

    /// Catalog key for the sentence describing where pin 1 sits and how numbering runs.
    pub fn numbering_key(self) -> &'static str {
        match self {
            HeaderPinout::Linear => "library.dock.header.pinout.numbering.linear",
            HeaderPinout::LinearReverse => "library.dock.header.pinout.numbering.linear_reverse",
            HeaderPinout::DualInterleaved => {
                "library.dock.header.pinout.numbering.dual_interleaved"
            }
            HeaderPinout::DualRowMajor => "library.dock.header.pinout.numbering.dual_row_major",
        }
    }
}

/// Smallest positions per row the generator accepts.
pub const POSITIONS_PER_ROW_MIN: u32 = 1;
/// Largest positions per row the generator accepts.
pub const POSITIONS_PER_ROW_MAX: u32 = 40;

/// Pitches in millimetres offered in the library form.
pub const PITCHES_MM: [f64; 3] = [1.27, 2.0, 2.54];

/// Name and keyword token when the person supplied a pin to pad map.
pub const HEADER_CUSTOM_MAP_PINOUT_ID: &str = "custom";

/// True when the input carries an edited pin to pad map instead of the preset fill alone.
pub fn header_input_uses_custom_map(input: &HeaderGeneratorInput) -> bool {
    input.pin_pad_map.is_some()
}

/// A generated generic header or socket with matching symbol and footprint.
#[derive(Clone, Debug)]
pub struct GeneratedHeader {
    /// Project-library symbol name; not a manufacturer part number.
    pub name: String,
    /// Land pattern pads numbered for the chosen pinout.
    pub footprint: FootprintDefinition,
    /// Schematic symbol with one pin per connector position.
    pub symbol: SymbolDefinition,
    /// Pin numbering scheme used for pads and symbol pins.
    pub pinout: HeaderPinout,
    /// Pin header or socket strip.
    pub kind: HeaderConnectorKind,
    /// Centre-to-centre pad pitch in millimetres.
    pub pitch_mm: f64,
    /// Number of pad rows (1 or 2).
    pub rows: u32,
    /// Pads along one row before the next row starts.
    pub positions_per_row: u32,
    /// Optional voltage rating text from the form.
    pub voltage_rating: Option<String>,
    /// Optional current rating text from the form.
    pub current_rating: Option<String>,
    /// Symbol pin numbers tied to footprint pad labels.
    pub pin_pad_map: PinPadMap,
}

/// Inputs to build one header or socket.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderGeneratorInput {
    /// Pin header or socket strip.
    pub kind: HeaderConnectorKind,
    /// Centre-to-centre pad pitch in millimetres.
    pub pitch_mm: f64,
    /// Number of pad rows (1 or 2).
    pub rows: u32,
    /// Pads along one row before the next row starts.
    pub positions_per_row: u32,
    /// Pin numbering scheme for pads and symbol pins.
    pub pinout: HeaderPinout,
    /// Optional voltage rating text; blank means unknown.
    pub voltage_rating: Option<String>,
    /// Optional current rating text; blank means unknown.
    pub current_rating: Option<String>,
    /// When set, pad numbers follow this map instead of the default pinout fill.
    pub pin_pad_map: Option<PinPadMap>,
}

/// Map each physical pad slot to a pin number for the chosen pinout.
fn pin_for_slot(pinout: HeaderPinout, positions: u32, slot: usize) -> u32 {
    let per = positions as usize;
    match pinout {
        HeaderPinout::Linear => slot as u32 + 1,
        HeaderPinout::LinearReverse => positions - slot as u32,
        HeaderPinout::DualInterleaved => {
            if slot < per {
                (2 * slot + 1) as u32
            } else {
                (2 * (slot - per) + 2) as u32
            }
        }
        HeaderPinout::DualRowMajor => {
            if slot < per {
                slot as u32 + 1
            } else {
                positions + (slot - per) as u32 + 1
            }
        }
    }
}

fn apply_pinout_numbers(footprint: &mut FootprintDefinition, pinout: HeaderPinout, positions: u32) {
    for (slot, pad) in footprint.pads.iter_mut().enumerate() {
        pad.number = pin_for_slot(pinout, positions, slot).to_string();
    }
}

fn align_footprint_to_map(
    footprint: &mut FootprintDefinition,
    map: &PinPadMap,
    physical_labels: &[String],
) -> Result<(), String> {
    let mut pin_for_label = std::collections::BTreeMap::new();
    for row in &map.rows {
        for pad in &row.pads {
            if pin_for_label.insert(pad.clone(), row.pin.clone()).is_some() {
                return Err("each pad can connect to only one pin".into());
            }
        }
    }
    for (i, pad) in footprint.pads.iter_mut().enumerate() {
        let label = physical_labels
            .get(i)
            .ok_or_else(|| format!("footprint pad {i} has no physical label"))?;
        if let Some(pin) = pin_for_label.get(label) {
            pad.number = pin.clone();
        }
    }
    Ok(())
}

/// Stable pad labels per physical slot before any pin-to-pad remap renumbers pads.
pub fn header_physical_pad_labels(
    pinout: HeaderPinout,
    positions_per_row: u32,
    rows: u32,
) -> Vec<String> {
    let count = (positions_per_row * rows) as usize;
    (0..count)
        .map(|slot| pin_for_slot(pinout, positions_per_row, slot).to_string())
        .collect()
}

/// Assign `pad` to `pin` on a one-pad-per-pin strip, swapping with whichever pin already had `pad`.
pub fn swap_pin_pad_on_strip(map: &mut PinPadMap, pin: &str, pad: &str) {
    let prior = map
        .rows
        .iter()
        .find(|r| r.pin == pin)
        .and_then(|r| r.pads.first().cloned());
    if prior.as_deref() == Some(pad) {
        return;
    }
    let other = map
        .rows
        .iter()
        .find(|r| r.pin != pin && r.pads.iter().any(|p| p == pad))
        .map(|r| r.pin.clone());
    if let Some(other) = other {
        for row in &mut map.rows {
            if row.pin == other {
                row.pads = prior.clone().map(|p| vec![p]).unwrap_or_default();
            } else if row.pin == pin {
                row.pads = vec![pad.to_owned()];
            }
        }
    } else {
        map.set_pin_pad(pin, pad);
    }
}

fn validate_pitch(pitch: f64) -> Result<(), String> {
    if !PITCHES_MM.iter().any(|p| (*p - pitch).abs() < 0.001) {
        return Err("pitch must be 1.27, 2.0 or 2.54 mm".into());
    }
    Ok(())
}

fn validate_counts(rows: u32, positions: u32) -> Result<(), String> {
    if rows != 1 && rows != 2 {
        return Err("rows must be 1 or 2".into());
    }
    if !(POSITIONS_PER_ROW_MIN..=POSITIONS_PER_ROW_MAX).contains(&positions) {
        return Err(format!(
            "positions per row must be {} to {}",
            POSITIONS_PER_ROW_MIN, POSITIONS_PER_ROW_MAX
        ));
    }
    Ok(())
}

fn validate_pinout(rows: u32, pinout: HeaderPinout) -> Result<(), String> {
    if !HeaderPinout::for_rows(rows).contains(&pinout) {
        return Err("this pinout does not match the row count".into());
    }
    Ok(())
}

fn trim_rating(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_owned())
    }
}

/// Side length of the square pins the offered strip pitches usually mate with (millimetres).
#[cfg(test)]
fn header_square_pin_width_mm(pitch_mm: f64) -> f64 {
    if (pitch_mm - 1.27).abs() < 0.001 {
        0.40
    } else if (pitch_mm - 2.0).abs() < 0.001 {
        0.50
    } else {
        0.64
    }
}

/// Through-hole pad diameter and drill for a header pitch.
fn header_land_pad_and_drill(pitch_mm: f64) -> (f64, f64) {
    if (pitch_mm - 1.27).abs() < 0.001 {
        (1.0, 0.65)
    } else if (pitch_mm - 2.0).abs() < 0.001 {
        (1.35, 0.80)
    } else {
        (1.7, 1.0)
    }
}

fn rating_name_token(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.trim().chars().collect();
    for (i, ch) in chars.iter().copied().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' {
            out.push(ch);
        } else if ch == ','
            && out.chars().last().is_some_and(|c| c.is_ascii_digit())
            && chars.get(i + 1).is_some_and(|next| next.is_ascii_digit())
        {
            out.push('p');
        } else if (ch.is_ascii_whitespace() || ch == '/') && !out.ends_with('-') && !out.is_empty()
        {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn map_name_suffix(default: &PinPadMap, actual: &PinPadMap) -> Option<String> {
    if default == actual {
        return None;
    }
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    actual.rows.len().hash(&mut hasher);
    for row in &actual.rows {
        row.pin.hash(&mut hasher);
        row.pads.hash(&mut hasher);
    }
    let tag = hasher.finish();
    Some(format!("-m{tag:016x}"))
}

fn physical_pad_number_suffix(footprint: &FootprintDefinition) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    for pad in &footprint.pads {
        pad.number.trim().hash(&mut hasher);
    }
    let tag = hasher.finish();
    format!("-m{tag:016x}")
}

fn part_name(
    input: &HeaderGeneratorInput,
    voltage: &Option<String>,
    current: &Option<String>,
    map_suffix: Option<String>,
    custom_map: bool,
) -> String {
    let (kind, pitch, pinout) = (input.kind, input.pitch_mm, input.pinout);
    let (rows, positions) = (input.rows, input.positions_per_row);
    let prefix = match kind {
        HeaderConnectorKind::PinHeader => "GEN-HDR",
        HeaderConnectorKind::Socket => "GEN-SKT",
    };
    let pitch_key = (pitch * 100.0).round() as u32;
    let pinout_id = if custom_map {
        HEADER_CUSTOM_MAP_PINOUT_ID
    } else {
        pinout.id()
    };
    let mut name = format!("{prefix}-{pitch_key}-{rows}x{positions}-{pinout_id}");
    if let Some(v) = voltage {
        let token = rating_name_token(v);
        if !token.is_empty() {
            name.push_str("-V");
            name.push_str(&token);
        }
    }
    if let Some(a) = current {
        let token = rating_name_token(a);
        if !token.is_empty() {
            name.push_str("-A");
            name.push_str(&token);
        }
    }
    if let Some(suffix) = map_suffix {
        name.push_str(&suffix);
    }
    name
}

#[cfg(test)]
fn silk_pin1_circle(fp: &FootprintDefinition) -> Option<(pcbcraft_geom::Point, f64)> {
    fp.graphics.iter().find_map(|graphic| {
        let Graphic::Circle {
            center,
            radius,
            layer,
            ..
        } = graphic
        else {
            return None;
        };
        (layer == "F.SilkS" && *radius > 0.05 && *radius < 2.0).then_some((*center, *radius))
    })
}

#[cfg(test)]
fn pad_half_reach(pad: &crate::FootprintPad) -> f64 {
    pad.size.x.max(pad.size.y) * 0.5
}

#[cfg(test)]
fn center_distance(a: pcbcraft_geom::Point, b: pcbcraft_geom::Point) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
fn pin1_silk_placement_ok(fp: &FootprintDefinition) -> bool {
    let Some(pad1) = fp.pads.iter().find(|p| p.number.trim() == "1") else {
        return false;
    };
    let Some((center, radius)) = silk_pin1_circle(fp) else {
        return false;
    };
    let d1 = center_distance(center, pad1.position);
    const PAD_MARGIN: f64 = 0.05;
    for pad in &fp.pads {
        let need = pad_half_reach(pad) + radius + PAD_MARGIN;
        if center_distance(center, pad.position) < need {
            return false;
        }
        if pad.number.trim() != "1" && center_distance(center, pad.position) <= d1 + 1e-6 {
            return false;
        }
    }
    true
}

const HEADER_PINOUT_EN_JSON: &str = include_str!("../../text/strings/en.json");

fn header_pinout_english_strings() -> Result<&'static HashMap<String, String>, String> {
    static CACHE: OnceLock<Result<HashMap<String, String>, String>> = OnceLock::new();
    match CACHE.get_or_init(|| {
        let doc: serde_json::Value =
            serde_json::from_str(HEADER_PINOUT_EN_JSON).map_err(|e| e.to_string())?;
        let entries = doc
            .as_object()
            .ok_or_else(|| "en.json root must be an object".to_string())?;
        Ok(entries
            .iter()
            .filter_map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_string())))
            .collect())
    }) {
        Ok(map) => Ok(map),
        Err(message) => Err(message.clone()),
    }
}

fn fill_pinout_numbering(template: &str, rows: u32, positions: u32) -> String {
    let pin_total = positions * rows;
    template
        .replace("{n}", &pin_total.to_string())
        .replace("{positions}", &positions.to_string())
}

fn build_description(
    kind: HeaderConnectorKind,
    pinout: HeaderPinout,
    rows: u32,
    positions: u32,
    voltage: &Option<String>,
    current: &Option<String>,
    custom_map: bool,
) -> Result<String, String> {
    let kind_word = match kind {
        HeaderConnectorKind::PinHeader => "Pin header strip",
        HeaderConnectorKind::Socket => "Socket strip",
    };
    let mut out = format!("{kind_word}, generic generated part, no manufacturer part number.");
    if custom_map {
        out.push_str(" Pad numbers follow the edited pin to pad map.");
    } else {
        let strings = header_pinout_english_strings()?;
        let label_key = pinout.label_key();
        let label = strings
            .get(label_key)
            .ok_or_else(|| format!("en.json is missing key {label_key}"))?;
        let numbering_key = pinout.numbering_key();
        let numbering_template = strings
            .get(numbering_key)
            .ok_or_else(|| format!("en.json is missing key {numbering_key}"))?;
        out.push_str(&format!(
            " Pinout: {label}. {}",
            fill_pinout_numbering(numbering_template, rows, positions)
        ));
    }
    if let Some(v) = voltage {
        out.push_str(" Voltage rating: ");
        out.push_str(v);
        out.push('.');
    }
    if let Some(a) = current {
        out.push_str(" Current rating: ");
        out.push_str(a);
        out.push('.');
    }
    Ok(out)
}

/// Build footprint, symbol and pin map for a valid configuration.
pub fn generate_header(input: &HeaderGeneratorInput) -> Result<GeneratedHeader, String> {
    validate_pitch(input.pitch_mm)?;
    validate_counts(input.rows, input.positions_per_row)?;
    validate_pinout(input.rows, input.pinout)?;
    let custom_map = header_input_uses_custom_map(input);
    let voltage_rating = input.voltage_rating.as_ref().and_then(|s| trim_rating(s));
    let current_rating = input.current_rating.as_ref().and_then(|s| trim_rating(s));
    let pin_count = input.positions_per_row * input.rows;
    let (lead_width, lead_diameter) = header_land_pad_and_drill(input.pitch_mm);
    let provisional_name = part_name(input, &voltage_rating, &current_rating, None, custom_map);
    let family = if input.rows <= 1 {
        "header_single"
    } else {
        "header_double"
    };
    let row_spacing = if input.rows > 1 { input.pitch_mm } else { 0.0 };
    let params = LandPatternParams {
        name: provisional_name.clone(),
        description: String::new(),
        keywords: format!(
            "generic header socket connector {} {}",
            input.kind.kind_keyword(),
            if custom_map {
                HEADER_CUSTOM_MAP_PINOUT_ID
            } else {
                input.pinout.id()
            }
        ),
        pitch: input.pitch_mm,
        pin_count,
        body_length: 0.0,
        body_width: 0.0,
        row_spacing,
        lead_width,
        lead_diameter,
        ..LandPatternParams::default()
    };
    let mut footprint = generate_footprint(family, LandPatternDensity::Nominal, &params)?;
    apply_pinout_numbers(&mut footprint, input.pinout, input.positions_per_row);
    footprint.validate().map_err(|e| e.to_string())?;
    let mut symbol = generic_symbol_for(&footprint).map_err(|e| e.to_string())?;
    let physical_labels =
        header_physical_pad_labels(input.pinout, input.positions_per_row, input.rows);
    let default_map = auto_fill(&symbol, &footprint);
    let user_map = input
        .pin_pad_map
        .clone()
        .unwrap_or_else(|| default_map.clone());
    if custom_map {
        align_footprint_to_map(&mut footprint, &user_map, &physical_labels)?;
        footprint.validate().map_err(|e| e.to_string())?;
        symbol = generic_symbol_for(&footprint).map_err(|e| e.to_string())?;
    }
    align_pin1_silk_mark(&mut footprint);
    let name_suffix = if custom_map {
        Some(physical_pad_number_suffix(&footprint))
    } else {
        map_name_suffix(&default_map, &user_map)
    };
    let pin_pad_map = if custom_map {
        let mut stored = user_map;
        stored.pad_roles = default_map.pad_roles;
        stored
    } else {
        auto_fill(&symbol, &footprint)
    };
    let validate_labels = if custom_map {
        physical_labels
    } else {
        footprint_pad_labels(&footprint)
    };
    let findings =
        validate_pin_pad_map_for_labels(&symbol, &footprint, &pin_pad_map, &validate_labels);
    if !findings.is_empty() {
        return Err(findings
            .first()
            .map(|f| f.message.clone())
            .unwrap_or_else(|| "pin to pad map is not valid".into()));
    }
    let name = part_name(
        input,
        &voltage_rating,
        &current_rating,
        name_suffix,
        custom_map,
    );
    footprint.description = build_description(
        input.kind,
        input.pinout,
        input.rows,
        input.positions_per_row,
        &voltage_rating,
        &current_rating,
        custom_map,
    )?;
    footprint.name.clone_from(&name);
    symbol.name.clone_from(&name);
    symbol.value.clone_from(&name);
    symbol.footprint.clone_from(&name);
    symbol.description.clone_from(&footprint.description);
    Ok(GeneratedHeader {
        name,
        footprint,
        symbol,
        pinout: input.pinout,
        kind: input.kind,
        pitch_mm: input.pitch_mm,
        rows: input.rows,
        positions_per_row: input.positions_per_row,
        voltage_rating,
        current_rating,
        pin_pad_map,
    })
}

impl HeaderConnectorKind {
    fn kind_keyword(self) -> &'static str {
        match self {
            HeaderConnectorKind::PinHeader => "pin_header",
            HeaderConnectorKind::Socket => "socket",
        }
    }
}

/// Sort key for pin preview rows: all-digit labels by numeric value, then others by text.
fn pin_number_sort_key(s: &str) -> (u8, u32, &str) {
    if !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n) = s.parse::<u32>()
    {
        return (0, n, "");
    }
    (1, 0, s)
}

fn cmp_pin_number(a: &str, b: &str) -> std::cmp::Ordering {
    pin_number_sort_key(a).cmp(&pin_number_sort_key(b))
}

/// Rows for the pin to pad preview: symbol pin number and footprint pad label.
///
/// Rows are sorted by pin number (numeric value for all-digit labels, then text)
/// so custom maps do not reorder the table.
pub fn pin_pad_preview_rows(symbol: &SymbolDefinition, map: &PinPadMap) -> Vec<(String, String)> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for pin in &symbol.pins {
        if !seen.insert(pin.number.clone()) {
            continue;
        }
        let pad = map
            .pads_for_pin(&pin.number)
            .and_then(|pads| pads.first().cloned())
            .unwrap_or_else(|| "-".into());
        out.push((pin.number.clone(), pad));
    }
    out.sort_by(|(a, _), (b, _)| cmp_pin_number(a, b));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::footprint_check::check_footprint;
    use crate::validate_pin_pad_map;
    use crate::{SymbolPin, pin_pad_map::PinPadMap};
    use pcbcraft_geom::Point;

    fn symbol_with_pin_numbers(numbers: &[&str]) -> SymbolDefinition {
        let pins = numbers
            .iter()
            .map(|number| SymbolPin {
                number: (*number).into(),
                name: String::new(),
                position: Point::new(0.0, 0.0),
                angle: 0.0,
                length: 2.54,
                electrical_type: "passive".into(),
                unit: 1,
                body_style: 1,
                graphical_style: "line".into(),
                visible: true,
            })
            .collect();
        SymbolDefinition {
            name: "TEST".into(),
            reference: "J".into(),
            value: String::new(),
            description: String::new(),
            keywords: String::new(),
            footprint: String::new(),
            set: String::new(),
            pins,
            graphics: vec![],
            extends: None,
            raw_source: String::new(),
            unsupported: Vec::new(),
            retained: vec![],
        }
    }

    fn base_input(
        kind: HeaderConnectorKind,
        rows: u32,
        pinout: HeaderPinout,
    ) -> HeaderGeneratorInput {
        HeaderGeneratorInput {
            kind,
            pitch_mm: 2.54,
            rows,
            positions_per_row: 5,
            pinout,
            voltage_rating: None,
            current_rating: None,
            pin_pad_map: None,
        }
    }

    fn expected_pad_numbers_for_positions(
        pinout: HeaderPinout,
        rows: u32,
    ) -> &'static [&'static str] {
        match (pinout, rows) {
            (HeaderPinout::Linear, 1) => &["1", "2", "3", "4", "5"],
            (HeaderPinout::LinearReverse, 1) => &["5", "4", "3", "2", "1"],
            (HeaderPinout::DualInterleaved, 2) => {
                &["1", "3", "5", "7", "9", "2", "4", "6", "8", "10"]
            }
            (HeaderPinout::DualRowMajor, 2) => &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"],
            _ => &[],
        }
    }

    fn assert_pinout_pad_numbers(part: &GeneratedHeader, pinout: HeaderPinout) {
        let expected = expected_pad_numbers_for_positions(pinout, part.rows);
        assert_eq!(
            part.footprint.pads.len(),
            expected.len(),
            "pad count for {pinout:?}"
        );
        for (slot, pad) in part.footprint.pads.iter().enumerate() {
            assert_eq!(
                pad.number, expected[slot],
                "slot {slot} at {pinout:?} should be pad {}, got {}",
                expected[slot], pad.number
            );
        }
    }

    #[test]
    fn every_pinout_for_pin_headers_aligns_pins_and_pads() -> Result<(), String> {
        for &pinout in HeaderPinout::for_rows(1) {
            let part = generate_header(&base_input(HeaderConnectorKind::PinHeader, 1, pinout))?;
            assert_pinout_pad_numbers(&part, pinout);
            assert!(
                validate_pin_pad_map(&part.symbol, &part.footprint, &part.pin_pad_map).is_empty()
            );
        }
        for &pinout in HeaderPinout::for_rows(2) {
            let part = generate_header(&base_input(HeaderConnectorKind::PinHeader, 2, pinout))?;
            assert_pinout_pad_numbers(&part, pinout);
            assert!(
                validate_pin_pad_map(&part.symbol, &part.footprint, &part.pin_pad_map).is_empty()
            );
        }
        Ok(())
    }

    #[test]
    fn every_pinout_for_sockets_aligns_pins_and_pads() -> Result<(), String> {
        for &pinout in HeaderPinout::for_rows(1) {
            let part = generate_header(&base_input(HeaderConnectorKind::Socket, 1, pinout))?;
            assert_pinout_pad_numbers(&part, pinout);
            assert!(
                validate_pin_pad_map(&part.symbol, &part.footprint, &part.pin_pad_map).is_empty()
            );
        }
        for &pinout in HeaderPinout::for_rows(2) {
            let part = generate_header(&base_input(HeaderConnectorKind::Socket, 2, pinout))?;
            assert_pinout_pad_numbers(&part, pinout);
            assert!(
                validate_pin_pad_map(&part.symbol, &part.footprint, &part.pin_pad_map).is_empty()
            );
        }
        Ok(())
    }

    #[test]
    fn a_bad_pitch_rows_or_pinout_is_refused() {
        let mut input = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        input.pitch_mm = 3.0;
        assert!(generate_header(&input).is_err());
        input.pitch_mm = 2.54;
        input.positions_per_row = 0;
        assert!(generate_header(&input).is_err());
        input.positions_per_row = 5;
        input.pinout = HeaderPinout::DualInterleaved;
        assert!(generate_header(&input).is_err());
    }

    #[test]
    fn one_pin_pad_pick_swaps_without_claiming_the_same_pad_twice() -> Result<(), String> {
        let input = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        let base = generate_header(&input)?;
        let physical =
            header_physical_pad_labels(input.pinout, input.positions_per_row, input.rows);
        let mut map = base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", physical.get(4).ok_or("pad 5")?);
        let claimed: std::collections::BTreeMap<String, String> = map
            .rows
            .iter()
            .flat_map(|row| row.pads.iter().map(|pad| (pad.clone(), row.pin.clone())))
            .collect();
        assert_eq!(
            claimed.len(),
            5,
            "each pad should belong to one pin after one pick"
        );
        let mut edited = input;
        edited.pin_pad_map = Some(map);
        generate_header(&edited)?;
        Ok(())
    }

    #[test]
    fn changing_the_pin_pad_map_changes_the_saved_footprint() -> Result<(), String> {
        let input = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        let base = generate_header(&input)?;
        let physical =
            header_physical_pad_labels(input.pinout, input.positions_per_row, input.rows);
        let mut map = base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", &physical[4]);
        swap_pin_pad_on_strip(&mut map, "5", &physical[0]);
        let mut edited = input;
        edited.pin_pad_map = Some(map);
        let other = generate_header(&edited)?;
        assert_ne!(
            base.footprint.pads[0].number, other.footprint.pads[0].number,
            "the edited map should renumber pads"
        );
        let physical_labels =
            header_physical_pad_labels(other.pinout, other.positions_per_row, other.rows);
        assert!(
            validate_pin_pad_map_for_labels(
                &other.symbol,
                &other.footprint,
                &other.pin_pad_map,
                &physical_labels,
            )
            .is_empty()
        );
        let preview = pin_pad_preview_rows(&other.symbol, &other.pin_pad_map);
        let pin_labels: Vec<_> = preview.iter().map(|(pin, _)| pin.as_str()).collect();
        assert_eq!(
            pin_labels,
            &["1", "2", "3", "4", "5"],
            "preview rows should stay sorted by pin number"
        );
        let pin1 = preview
            .iter()
            .find(|(pin, _)| pin == "1")
            .map(|(_, pad)| pad.as_str());
        let pin5 = preview
            .iter()
            .find(|(pin, _)| pin == "5")
            .map(|(_, pad)| pad.as_str());
        assert_eq!(pin1, Some("5"), "pin 1 should still map to physical pad 5");
        assert_eq!(pin5, Some("1"), "pin 5 should still map to physical pad 1");
        Ok(())
    }

    #[test]
    fn numeric_pin_numbers_sort_by_value_not_lexicographic() {
        let mut pins = ["10", "2", "1"].map(String::from);
        pins.sort_by(|a, b| cmp_pin_number(a, b));
        assert_eq!(pins, ["1", "2", "10"]);
    }

    #[test]
    fn mixed_pin_numbers_use_a_total_order() {
        const EXPECTED: &[&str] = &["2", "10", "1a"];
        for order in [["1a", "10", "2"], ["10", "2", "1a"], ["2", "1a", "10"]] {
            let mut pins: Vec<_> = order.iter().map(|s| (*s).to_string()).collect();
            pins.sort_by(|a, b| cmp_pin_number(a, b));
            assert_eq!(
                pins.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                EXPECTED,
                "order {:?} should sort to 2, 10, 1a",
                order
            );
        }
    }

    #[test]
    fn pin_pad_preview_rows_same_order_for_2_10_1a_regardless_of_input_order() {
        const EXPECTED: &[&str] = &["2", "10", "1a"];
        let permutations = [
            ["2", "10", "1a"],
            ["2", "1a", "10"],
            ["10", "2", "1a"],
            ["10", "1a", "2"],
            ["1a", "2", "10"],
            ["1a", "10", "2"],
        ];
        let map = PinPadMap::default();
        for order in permutations {
            let symbol = symbol_with_pin_numbers(&order);
            let preview = pin_pad_preview_rows(&symbol, &map);
            let labels: Vec<_> = preview.iter().map(|(pin, _)| pin.as_str()).collect();
            assert_eq!(
                labels, EXPECTED,
                "symbol pin order {:?} should not change preview sort",
                order
            );
        }
    }

    #[test]
    fn pin_pad_preview_stays_in_pin_number_order_after_a_two_row_map_edit() -> Result<(), String> {
        let input = base_input(
            HeaderConnectorKind::PinHeader,
            2,
            HeaderPinout::DualRowMajor,
        );
        let base = generate_header(&input)?;
        let physical =
            header_physical_pad_labels(input.pinout, input.positions_per_row, input.rows);
        let mut map = base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", &physical[9]);
        swap_pin_pad_on_strip(&mut map, "10", &physical[0]);
        let mut edited = input;
        edited.pin_pad_map = Some(map);
        let part = generate_header(&edited)?;
        let preview = pin_pad_preview_rows(&part.symbol, &part.pin_pad_map);
        let pin_labels: Vec<_> = preview.iter().map(|(pin, _)| pin.as_str()).collect();
        assert_eq!(
            pin_labels,
            &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"],
            "two row headers should list pins 1 through 10 in order"
        );
        Ok(())
    }

    #[test]
    fn comma_decimal_ratings_get_distinct_part_names() -> Result<(), String> {
        let mut european = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        european.current_rating = Some("1,5 A".into());
        let mut whole = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        whole.current_rating = Some("15 A".into());
        let a = generate_header(&european)?;
        let b = generate_header(&whole)?;
        assert_ne!(a.name, b.name);
        Ok(())
    }

    #[test]
    fn ratings_are_stored_only_when_entered() -> Result<(), String> {
        let mut input = base_input(HeaderConnectorKind::Socket, 2, HeaderPinout::DualRowMajor);
        input.voltage_rating = Some(" 30 V ".into());
        input.current_rating = Some("".into());
        let part = generate_header(&input)?;
        assert_eq!(part.voltage_rating.as_deref(), Some("30 V"));
        assert!(part.current_rating.is_none());
        assert!(part.footprint.description.contains("30 V"));
        assert_eq!(part.symbol.description, part.footprint.description);
        assert!(part.symbol.description.contains("generic generated part"));
        Ok(())
    }

    #[test]
    fn the_same_pin_swap_on_two_presets_gets_two_part_names() -> Result<(), String> {
        let mut linear = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        linear.positions_per_row = 5;
        let mut reverse = base_input(
            HeaderConnectorKind::PinHeader,
            1,
            HeaderPinout::LinearReverse,
        );
        reverse.positions_per_row = 5;
        let linear_base = generate_header(&linear)?;
        let reverse_base = generate_header(&reverse)?;
        let phys_linear =
            header_physical_pad_labels(linear.pinout, linear.positions_per_row, linear.rows);
        let phys_reverse =
            header_physical_pad_labels(reverse.pinout, reverse.positions_per_row, reverse.rows);
        let mut map_linear = linear_base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map_linear, "1", phys_linear.get(4).ok_or("pad 5")?);
        let mut map_reverse = reverse_base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map_reverse, "1", phys_reverse.first().ok_or("pad 5")?);
        let mut edited_linear = linear;
        edited_linear.pin_pad_map = Some(map_linear);
        let mut edited_reverse = reverse;
        edited_reverse.pin_pad_map = Some(map_reverse);
        let from_linear = generate_header(&edited_linear)?;
        let from_reverse = generate_header(&edited_reverse)?;
        assert_ne!(
            from_linear.name, from_reverse.name,
            "physical pad numbering differs so the custom names must differ"
        );
        assert!(
            from_linear.name.contains("-custom-m"),
            "custom linear map should carry a physical suffix: {}",
            from_linear.name
        );
        assert!(
            from_reverse.name.contains("-custom-m"),
            "custom reverse map should carry a physical suffix: {}",
            from_reverse.name
        );
        Ok(())
    }

    #[test]
    fn header_pads_never_overlap_at_any_offered_pitch_and_row_count() -> Result<(), String> {
        for pitch_mm in PITCHES_MM {
            for rows in [1u32, 2] {
                for &pinout in HeaderPinout::for_rows(rows) {
                    for positions in [2u32, 10, 40] {
                        let input = HeaderGeneratorInput {
                            kind: HeaderConnectorKind::PinHeader,
                            pitch_mm,
                            rows,
                            positions_per_row: positions,
                            pinout,
                            voltage_rating: None,
                            current_rating: None,
                            pin_pad_map: None,
                        };
                        let part = generate_header(&input)?;
                        assert!(
                            !check_footprint(&part.footprint)
                                .iter()
                                .any(|f| f.code == "lib_pad_overlap"),
                            "overlap at {pitch_mm} mm {rows}x{positions} {pinout:?}"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn pin1_silk_marks_the_pad_numbered_one_for_linear_reverse() -> Result<(), String> {
        let part = generate_header(&base_input(
            HeaderConnectorKind::PinHeader,
            1,
            HeaderPinout::LinearReverse,
        ))?;
        let pad1 = part
            .footprint
            .pads
            .iter()
            .find(|p| p.number == "1")
            .ok_or("pad 1")?;
        assert!(
            pad1.position.x > 0.0,
            "pin 1 should be the right pad for linear reverse"
        );
        assert!(
            pin1_silk_placement_ok(&part.footprint),
            "silk should sit beside pad 1, not only at the top-left corner"
        );
        Ok(())
    }

    #[test]
    fn pin1_silk_follows_an_edited_pin_to_pad_map() -> Result<(), String> {
        let input = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        let base = generate_header(&input)?;
        let physical =
            header_physical_pad_labels(input.pinout, input.positions_per_row, input.rows);
        let mut map = base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", &physical[4]);
        swap_pin_pad_on_strip(&mut map, "5", &physical[0]);
        let mut edited = input;
        edited.pin_pad_map = Some(map);
        let part = generate_header(&edited)?;
        let pad1 = part
            .footprint
            .pads
            .iter()
            .find(|p| p.number == "1")
            .ok_or("pad 1")?;
        assert!(
            (pad1.position.x - base.footprint.pads[4].position.x).abs() < 1e-6,
            "pad numbered 1 should sit where the map points"
        );
        assert!(
            pin1_silk_placement_ok(&part.footprint),
            "the pin 1 mark should follow the pad numbered 1"
        );
        Ok(())
    }

    #[test]
    fn pin1_silk_sits_across_the_row_when_the_map_puts_pin_one_on_a_middle_pad()
    -> Result<(), String> {
        let input = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        let base = generate_header(&input)?;
        let physical =
            header_physical_pad_labels(input.pinout, input.positions_per_row, input.rows);
        let middle = physical.get(2).ok_or("expected a middle pad label")?;
        let mut map = base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", middle);
        swap_pin_pad_on_strip(&mut map, "3", &physical[0]);
        let mut edited = input;
        edited.pin_pad_map = Some(map);
        let part = generate_header(&edited)?;
        let pad1 = part
            .footprint
            .pads
            .iter()
            .find(|p| p.number == "1")
            .ok_or("pad 1")?;
        let middle_slot = &base.footprint.pads[2];
        assert!(
            (pad1.position.x - middle_slot.position.x).abs() < 1e-6,
            "pad numbered 1 should sit on the middle column"
        );
        let left_x = base.footprint.pads[0].position.x;
        let right_x = base.footprint.pads[4].position.x;
        assert!(
            pad1.position.x > left_x + 1e-6 && pad1.position.x < right_x - 1e-6,
            "pin 1 should not be in an end column"
        );
        assert!(
            pin1_silk_placement_ok(&part.footprint),
            "the pin 1 mark should sit across the row from the middle pad"
        );
        Ok(())
    }

    #[test]
    fn header_drill_clears_square_pin_diagonal_at_every_offered_pitch() -> Result<(), String> {
        for pitch_mm in PITCHES_MM {
            let input = HeaderGeneratorInput {
                kind: HeaderConnectorKind::PinHeader,
                pitch_mm,
                rows: 1,
                positions_per_row: 5,
                pinout: HeaderPinout::Linear,
                voltage_rating: None,
                current_rating: None,
                pin_pad_map: None,
            };
            let part = generate_header(&input)?;
            let pin_width = header_square_pin_width_mm(pitch_mm);
            let need = pin_width * std::f64::consts::SQRT_2;
            for pad in &part.footprint.pads {
                let Some(drill) = pad.drill.as_ref() else {
                    return Err("through-hole pad missing drill".into());
                };
                let hole = drill.size.x.max(drill.size.y);
                assert!(
                    hole + 1e-6 >= need,
                    "drill {hole} mm at {pitch_mm} mm pitch should clear {need:.3} mm pin diagonal"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn pin1_silk_is_nearest_to_pad_one_and_clear_for_every_pitch_and_pinout() -> Result<(), String>
    {
        for pitch_mm in PITCHES_MM {
            for rows in [1u32, 2] {
                for &pinout in HeaderPinout::for_rows(rows) {
                    for positions in [2u32, 10, 40] {
                        let input = HeaderGeneratorInput {
                            kind: HeaderConnectorKind::PinHeader,
                            pitch_mm,
                            rows,
                            positions_per_row: positions,
                            pinout,
                            voltage_rating: None,
                            current_rating: None,
                            pin_pad_map: None,
                        };
                        let part = generate_header(&input)?;
                        assert!(
                            pin1_silk_placement_ok(&part.footprint),
                            "pin 1 silk at {pitch_mm} mm {rows}x{positions} {pinout:?}"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn form_pinout_catalog_keys_are_defined_in_english() -> Result<(), String> {
        let english = include_str!("../../text/strings/en.json");
        let doc: serde_json::Value = serde_json::from_str(english).map_err(|e| e.to_string())?;
        let keys = doc
            .as_object()
            .ok_or_else(|| "en.json root must be an object".to_string())?;
        for rows in [1u32, 2] {
            for &pinout in HeaderPinout::for_rows(rows) {
                let label_key = pinout.label_key();
                if !keys.contains_key(label_key) {
                    return Err(format!("en.json is missing key {label_key}"));
                }
                let numbering_key = pinout.numbering_key();
                if !keys.contains_key(numbering_key) {
                    return Err(format!("en.json is missing key {numbering_key}"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn each_header_choice_gets_its_own_part_name() -> Result<(), String> {
        let linear = generate_header(&base_input(
            HeaderConnectorKind::PinHeader,
            1,
            HeaderPinout::Linear,
        ))?;
        let reverse = generate_header(&base_input(
            HeaderConnectorKind::PinHeader,
            1,
            HeaderPinout::LinearReverse,
        ))?;
        assert_ne!(linear.name, reverse.name);
        assert!(linear.name.contains("-linear"));
        assert!(reverse.name.contains("-linear_reverse"));

        let mut rated = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        rated.voltage_rating = Some("30 V".into());
        let with_rating = generate_header(&rated)?;
        assert_ne!(linear.name, with_rating.name);
        assert!(with_rating.name.contains("-V30-V"));

        let physical =
            header_physical_pad_labels(linear.pinout, linear.positions_per_row, linear.rows);
        let mut map = linear.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", &physical[1]);
        swap_pin_pad_on_strip(&mut map, "2", &physical[0]);
        let mut swapped = rated;
        swapped.pin_pad_map = Some(map);
        let custom = generate_header(&swapped)?;
        assert_ne!(with_rating.name, custom.name);
        assert!(
            custom.name.contains("-custom"),
            "a custom map should name the part custom, not a preset pinout"
        );
        assert!(
            custom.name.contains("-m"),
            "a custom map should add a distinct suffix"
        );
        Ok(())
    }

    #[test]
    fn a_custom_pin_pad_map_does_not_store_preset_pinout_wording() -> Result<(), String> {
        let input = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        let base = generate_header(&input)?;
        let physical =
            header_physical_pad_labels(input.pinout, input.positions_per_row, input.rows);
        let mut map = base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", &physical[4]);
        let mut edited = input;
        edited.pin_pad_map = Some(map);
        let part = generate_header(&edited)?;
        assert!(
            part.name.contains("-custom"),
            "name should not carry a preset pinout id: {}",
            part.name
        );
        assert!(
            !part.name.contains("-linear"),
            "name should not carry a preset pinout id: {}",
            part.name
        );
        let desc = &part.footprint.description;
        assert_eq!(part.symbol.description, *desc);
        assert!(
            !desc.contains("Linear 1 to N"),
            "description should not name a preset pinout: {desc}"
        );
        assert!(
            !desc.contains("Pin 1 is"),
            "description should not state a preset pin 1 position: {desc}"
        );
        assert!(
            !part.footprint.keywords.contains("linear"),
            "keywords should not name a preset pinout: {}",
            part.footprint.keywords
        );
        assert!(
            part.footprint
                .keywords
                .contains(HEADER_CUSTOM_MAP_PINOUT_ID),
            "keywords should mark a custom map: {}",
            part.footprint.keywords
        );
        Ok(())
    }

    fn pin_pad_map_for_permutation(
        template: &PinPadMap,
        physical: &[String],
        perm: &[usize],
    ) -> Result<PinPadMap, String> {
        if perm.len() != physical.len() {
            return Err("permutation length must match pad count".into());
        }
        let mut map = template.clone();
        for row in &mut map.rows {
            let pin_n: u32 = row
                .pin
                .parse()
                .map_err(|_| format!("pin {} is not a number", row.pin))?;
            let slot = pin_n
                .checked_sub(1)
                .and_then(|s| usize::try_from(s).ok())
                .ok_or_else(|| format!("pin {pin_n} is out of range for this strip"))?;
            let pad_idx = *perm
                .get(slot)
                .ok_or_else(|| format!("permutation missing slot {slot}"))?;
            let label = physical
                .get(pad_idx)
                .ok_or_else(|| format!("permutation index {pad_idx} is out of range"))?
                .clone();
            row.pads = vec![label];
        }
        Ok(map)
    }

    fn next_permutation(perm: &mut [usize]) -> bool {
        if perm.len() < 2 {
            return false;
        }
        let Some(pivot) = (0..perm.len() - 1).rposition(|i| perm[i] < perm[i + 1]) else {
            return false;
        };
        let Some(j) = (pivot + 1..perm.len())
            .rev()
            .find(|&j| perm[j] > perm[pivot])
        else {
            return false;
        };
        perm.swap(pivot, j);
        perm[pivot + 1..].reverse();
        true
    }

    fn legacy_truncated_map_tag(map: &PinPadMap) -> u16 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        for row in &map.rows {
            row.pin.hash(&mut hasher);
            for pad in &row.pads {
                pad.hash(&mut hasher);
            }
        }
        (hasher.finish() & 0xffff) as u16
    }

    #[test]
    fn different_custom_pin_pad_maps_never_share_one_part_name() -> Result<(), String> {
        let mut input = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        input.positions_per_row = 7;
        let base = generate_header(&input)?;
        let physical =
            header_physical_pad_labels(input.pinout, input.positions_per_row, input.rows);
        let default_map = base.pin_pad_map.clone();
        let n = physical.len();
        let mut perm: Vec<usize> = (0..n).collect();
        let mut by_legacy_tag: std::collections::BTreeMap<u16, Vec<PinPadMap>> =
            std::collections::BTreeMap::new();
        loop {
            let map = pin_pad_map_for_permutation(&default_map, &physical, &perm)?;
            if map != default_map {
                by_legacy_tag
                    .entry(legacy_truncated_map_tag(&map))
                    .or_default()
                    .push(map);
            }
            if !next_permutation(&mut perm) {
                break;
            }
        }
        let collision_pair = by_legacy_tag
            .values()
            .find(|maps| maps.len() >= 2)
            .and_then(|maps| {
                let first = maps.first()?;
                let second = maps.get(1)?;
                Some((first.clone(), second.clone()))
            })
            .ok_or(
                "expected two different maps to share the old 16 bit tag within 7! permutations",
            )?;
        let (map_a, map_b) = collision_pair;
        let mut gen_a = input.clone();
        gen_a.pin_pad_map = Some(map_a);
        let mut gen_b = input.clone();
        gen_b.pin_pad_map = Some(map_b);
        let part_a = generate_header(&gen_a)?;
        let part_b = generate_header(&gen_b)?;
        assert_ne!(
            part_a.name, part_b.name,
            "maps that only differed by the old 16 bit suffix must still get distinct names"
        );
        Ok(())
    }

    #[test]
    fn different_multi_pad_row_maps_do_not_share_one_part_name() -> Result<(), String> {
        use crate::pin_pad_map::PinPadRow;
        let mut input = base_input(HeaderConnectorKind::PinHeader, 1, HeaderPinout::Linear);
        input.positions_per_row = 3;
        let map_a = PinPadMap {
            rows: vec![
                PinPadRow {
                    pin: "1".into(),
                    pads: vec!["1".into()],
                },
                PinPadRow {
                    pin: "2".into(),
                    pads: vec!["2".into(), "3".into()],
                },
            ],
            ..Default::default()
        };
        let map_b = PinPadMap {
            rows: vec![
                PinPadRow {
                    pin: "1".into(),
                    pads: vec!["1".into(), "2".into()],
                },
                PinPadRow {
                    pin: "2".into(),
                    pads: vec!["3".into()],
                },
            ],
            ..Default::default()
        };
        let mut gen_a = input.clone();
        gen_a.pin_pad_map = Some(map_a);
        let mut gen_b = input.clone();
        gen_b.pin_pad_map = Some(map_b);
        let part_a = generate_header(&gen_a)?;
        let part_b = generate_header(&gen_b)?;
        assert_ne!(
            part_a.name, part_b.name,
            "different row groupings must not collapse to the same map name suffix"
        );
        Ok(())
    }
}
