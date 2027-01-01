//! A shared part library in a git repository: finished parts found by part number, and
//! footprints found by the package text a distributor writes. Files are read over https.
//!
//! # Rules
//! - The file format belongs to the repository (its FORMAT.md and STRUCTURE.md): a folder per
//!   part with `part.json`, one symbol file and one footprint file, and a derived `index.json`.
//! - Known keys are read strictly enough to be right, everything else is ignored, so a record
//!   written for a newer app still opens.
//! - A part is shown only when its symbol and footprint pass the checks of [`SharedPart::read`].
//! - Content that is already inside the part is never listed as something to add.
//! - The app writes the state `generated`; a person changes it in the repository.
//! - A saved index answers for one day, and at any age when the repository cannot be reached.
//!
//! # Dependencies
//! - crates/library/src/open_library.rs
//! - crates/library/src/cad_cache.rs
//! - crates/library/src/part_draft/accept.rs
//!
//! # Do not
//! - Send anything to the repository; a person adds the files with a pull request.
use crate::cad_cache::{CadCache, content_hash};
use crate::footprint_check::check_footprint;
use crate::open_library::{FetchError, Fetcher, LISTING_TTL_SECS};
use crate::package_key::{PackageFamily, PackageKey};
use crate::part_draft::DraftedPart;
use crate::{
    DatasheetRef, FootprintDefinition, FootprintSource, MpnSource, Part, PinSpec, Requirement,
    SymbolDefinition, Verification, pin_kind_from_library_string, read_footprint, read_symbols,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

mod companions;
mod repository;
mod write;
pub use repository::Repository;
pub use write::{SharedFiles, share};

/// Name of the index at the top of the repository.
pub const INDEX_FILE: &str = "index.json";
/// Name of the record in a part's folder.
pub const RECORD_FILE: &str = "part.json";
/// Largest file of a part.
pub const MAX_PART_FILE_BYTES: usize = 2 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;
const MAX_LIST: usize = 64;
const MAX_TEXT: usize = 400;
/// Findings of the footprint check the person has to see. Pads that share copper are right in
/// some connectors, where one pad has two numbers, so they are shown and not refused.
const SHOWN: &[&str] = &["lib_pad_overlap", "lib_drill_outside_pad"];
const CACHE_ID: &str = "shared-parts";

/// How far a part has been checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    /// Made by a tool; compare it with the datasheet before ordering a board.
    #[default]
    Generated,
    /// A person compared it with the datasheet and the repository accepted that.
    Checked,
}

/// One row of the index.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IndexRow {
    /// Maker of the part.
    pub manufacturer: String,
    /// Part number.
    pub part_number: String,
    /// Orderable part numbers that share the symbol and footprint.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Package texts, the maker's name for it first.
    #[serde(default)]
    pub packages: Vec<String>,
    /// See [`ReviewState`].
    #[serde(default)]
    pub state: ReviewState,
    /// Folder of the part below the repository root.
    pub path: String,
    /// Symbol file in that folder.
    pub symbol: String,
    /// Footprint file in that folder.
    pub footprint: String,
    /// Digest over the three files, which names their saved copies.
    pub sha256: String,
}

/// The index file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SharedIndex {
    /// Version of the index; this app reads 1.
    pub version: u32,
    /// One row per part.
    pub parts: Vec<IndexRow>,
}

/// One slot of a part's circuit that another part has to fill.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    /// What it is for, such as `current shunt`.
    pub role: String,
    /// How many are needed.
    pub quantity: u64,
    /// True when the part does not work properly without it.
    pub required: bool,
    /// The two ends, or more, as pin names; `#name` is a net that is not a pin.
    pub pins: Vec<String>,
    /// Value and rating, in words.
    pub value: String,
    /// Why it is needed.
    pub why: String,
    /// Datasheet page, 0 when it is not given.
    pub page: u64,
}

/// A part from the shared library that passed its checks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SharedPart {
    /// See [`ReviewState`].
    pub state: ReviewState,
    /// Address of the datasheet it was made from.
    pub datasheet_url: String,
    /// Parts the designer has to add.
    pub positions: Vec<Position>,
    /// What the part already contains, in words.
    pub inside: Vec<String>,
    /// What the maker of the record was unsure about.
    pub notes: Vec<String>,
    /// Symbol, footprint, part record and 3D sizes.
    pub made: DraftedPart,
}

/// Letters and digits of `text` in lower case.
fn plain(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn part_number(text: &str) -> String {
    text.trim().to_ascii_uppercase()
}

/// The text of a JSON string or number, shortened, without control characters.
fn words(value: &Value) -> String {
    let text = match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return String::new(),
    };
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    match text.char_indices().nth(MAX_TEXT) {
        Some((end, _)) => text[..end].trim().to_owned(),
        None => text.trim().to_owned(),
    }
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten().take(MAX_LIST)
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite() && *n > 0.0)
}

fn on_page(text: String, page: u64) -> String {
    if page == 0 {
        text
    } else {
        format!("{text} (datasheet page {page})")
    }
}

impl Position {
    /// Read a structure position, or a row of the older `design.required_parts`.
    fn read(row: &Value, symbol: &SymbolDefinition) -> Option<Self> {
        let role = words(&row["role"]);
        if role.is_empty() {
            return None;
        }
        let mut value = [&row["value"], &row["rating"]]
            .into_iter()
            .map(words)
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if value.is_empty() {
            value = words(&row["requirement"]["class"]);
        }
        Some(Self {
            role,
            quantity: row["quantity"].as_u64().unwrap_or(1).max(1),
            required: row["required"].as_bool().unwrap_or(true),
            pins: list(&row["pins"])
                .map(words)
                .map(|end| {
                    // Older records name pins by number.
                    match symbol.pins.iter().find(|p| p.number == end) {
                        Some(p) if !p.name.is_empty() => p.name.clone(),
                        _ => end,
                    }
                })
                .filter(|end| !end.is_empty())
                .collect(),
            value,
            why: words(&row["why"]),
            page: row["page"].as_u64().unwrap_or(0),
        })
    }

    /// The position as one line for the part record.
    pub fn line(&self) -> String {
        let mut text = String::new();
        if self.quantity > 1 {
            text.push_str(&format!("{} x ", self.quantity));
        }
        text.push_str(if self.value.is_empty() {
            &self.role
        } else {
            &self.value
        });
        if !self.pins.is_empty() {
            text.push_str(&format!(" at {}", self.pins.join(" and ")));
        }
        if !self.why.is_empty() {
            text.push_str(&format!(": {}", self.why));
        }
        on_page(text, self.page)
    }
}

/// The `body` field of a placed part from the record's `model_3d`, empty when its shape is not
/// one the 3D view can draw from sizes.
fn body_text(record: &Value) -> String {
    let model = &record["model_3d"];
    let size = |long: &str, short: &str| {
        number(&model[short])
            .or_else(|| number(&model[long]))
            .or_else(|| number(&record["package"]["body"][short]))
    };
    // Some records call every other shape a module; only a real one is drawn as a board.
    let module = record["class"]
        .as_str()
        .is_some_and(|c| c.starts_with("module"));
    let family = match model["type"].as_str() {
        Some("module") if !module => return String::new(),
        Some(word @ ("sot" | "soic" | "qfp" | "qfn" | "dip" | "module")) => word,
        _ => return String::new(),
    };
    match (
        size("body_width", "width"),
        size("body_length", "length"),
        size("body_height", "height"),
    ) {
        // Length runs along the pin rows, which stand upright in a footprint.
        (Some(x), Some(y), Some(height)) => serde_json::json!({
            "family": family, "height_mm": height, "size_mm": [x, y],
        })
        .to_string(),
        _ => String::new(),
    }
}

/// The package's sizes from its pads, or from the record when the pads have no regular pitch,
/// as on a resistor with four terminals.
fn package_key(record: &Value, footprint: &FootprintDefinition) -> PackageKey {
    PackageKey::from_footprint(footprint).unwrap_or_else(|_| {
        let package = &record["package"];
        let size = |name: &str| number(&package["body"][name]).unwrap_or_default();
        PackageKey {
            family: PackageFamily::Unknown,
            pin_count: footprint.pads.len().try_into().unwrap_or(u32::MAX),
            pitch_mm: number(&package["pitch"]).unwrap_or_default(),
            body_length_mm: size("length"),
            body_width_mm: size("width"),
            lead_span_mm: size("width"),
            exposed_pad_mm: 0.0,
            height_mm: size("height"),
            courtyard_half_x: None,
            courtyard_half_y: None,
        }
    })
}

/// Pads and pins that do not agree, or definitions that are not valid.
fn check(symbol: &SymbolDefinition, footprint: &FootprintDefinition) -> Result<(), String> {
    symbol.validate().map_err(|e| e.to_string())?;
    footprint.validate().map_err(|e| e.to_string())?;
    let pins: BTreeSet<&str> = symbol.pins.iter().map(|p| p.number.as_str()).collect();
    let pads: BTreeSet<&str> = footprint
        .pads
        .iter()
        .map(|p| p.number.as_str())
        .filter(|n| !n.is_empty())
        .collect();
    if pins.is_empty() || pins != pads {
        return Err("its symbol pins and footprint pads differ".into());
    }
    Ok(())
}

impl SharedPart {
    /// Read one part from the text of its three files.
    pub fn read(record: &str, symbol: &str, footprint: &str) -> Result<Self, String> {
        let record: Value =
            serde_json::from_str(record).map_err(|e| format!("its record cannot be read: {e}"))?;
        let symbols = read_symbols(symbol).map_err(|e| e.to_string())?;
        let [symbol] = symbols.as_slice() else {
            return Err("its symbol file must hold one symbol".into());
        };
        let footprint = read_footprint(footprint).map_err(|e| e.to_string())?;
        check(symbol, &footprint)?;
        let (manufacturer, mpn) = (
            words(&record["manufacturer"]),
            words(&record["part_number"]),
        );
        if manufacturer.is_empty() || mpn.is_empty() {
            return Err("its record names no maker or part number".into());
        }
        let source = &record["source"];
        let datasheet_url = Some(words(&source["datasheet_url"]))
            .filter(|url| url.starts_with("https://"))
            .unwrap_or_default();
        let state = ReviewState::deserialize(&record["state"]).unwrap_or_default();
        let structure = &record["structure"];
        let positions: Vec<Position> = list(&structure["positions"])
            .chain(list(&record["design"]["required_parts"]))
            .filter_map(|row| Position::read(row, symbol))
            .collect();
        let inside = list(&structure["integral"])
            .map(|row| {
                let what = [&row["role"], &row["class"]]
                    .into_iter()
                    .map(words)
                    .find(|t| !t.is_empty())
                    .unwrap_or_default();
                match row["quantity"].as_u64() {
                    Some(n) if n > 1 && !what.is_empty() => format!("{n} x {what}"),
                    _ => what,
                }
            })
            .filter(|t| !t.is_empty())
            .collect();
        let layout_notes = list(&record["design"]["rules"])
            .map(|rule| match rule {
                Value::Object(_) => on_page(
                    words(&rule["text"]),
                    rule["page"].as_u64().unwrap_or_default(),
                ),
                other => words(other),
            })
            .filter(|t| !t.is_empty())
            .collect();
        let generator = words(&source["generator"]);
        let part = Part {
            id: 0,
            manufacturer,
            mpn,
            base_mpn: String::new(),
            orderables: Vec::new(),
            family: None,
            category: words(&record["category"]),
            lifecycle: String::new(),
            msl: None,
            datasheet: (!datasheet_url.is_empty()).then(|| DatasheetRef {
                url: datasheet_url.clone(),
                sha256: String::new(),
                retrieved_at: String::new(),
                checked_at: String::new(),
                local_path: None,
            }),
            symbol: symbol.name.clone(),
            footprint: footprint.name.clone(),
            package_key: package_key(&record, &footprint),
            footprint_source: FootprintSource::Generated,
            model3d: None,
            pins: symbol
                .pins
                .iter()
                .map(|pin| PinSpec {
                    number: pin.number.clone(),
                    name: pin.name.clone(),
                    pads: vec![pin.number.clone()],
                    kind: pin_kind_from_library_string(&pin.electrical_type).0,
                    library_type: pin.electrical_type.clone(),
                    unit: (pin.unit > 1).then(|| pin.unit.to_string()),
                })
                .collect(),
            limits: Default::default(),
            requirements: positions
                .iter()
                .map(|p| Requirement {
                    kind: p.role.clone(),
                    detail: p.line(),
                    source: String::new(),
                })
                .collect(),
            layout_notes,
            circuit: companions::circuit(&record, symbol),
            verification: Verification::default(),
            mpn_source: MpnSource::Library,
            attribution: vec![if generator.is_empty() {
                "Shared part library".to_owned()
            } else {
                format!("Shared part library, made by: {generator}")
            }],
            import_warnings: Vec::new(),
        };
        // The project numbers it when it is placed; the check wants a number now.
        let numbered = Part {
            id: 1,
            ..part.clone()
        };
        numbered.validate().map_err(|e| e.to_string())?;
        let notes = match &record["notes"] {
            Value::Array(_) => list(&record["notes"]).map(words).collect(),
            other => vec![words(other)],
        };
        let faults = check_footprint(&footprint)
            .into_iter()
            .filter(|f| SHOWN.contains(&f.code.as_str()))
            .map(|f| format!("{}.", f.message));
        let mut made = DraftedPart {
            symbol: symbol.clone(),
            footprint,
            part,
            body: body_text(&record),
        };
        made.reconcile_record_height();
        Ok(Self {
            state,
            datasheet_url,
            positions,
            inside,
            notes: faults.chain(notes).filter(|n| !n.is_empty()).collect(),
            made,
        })
    }
}

/// Reads one shared library through the app's own transport and file store.
pub struct SharedLibrary<'a> {
    /// Which repository.
    pub repository: &'a Repository,
    /// The transport, shared with the open library.
    pub fetcher: &'a dyn Fetcher,
    /// The file store, shared with the open library.
    pub cache: &'a CadCache,
    /// Seconds since the Unix epoch.
    pub now: u64,
}

impl SharedLibrary<'_> {
    /// The index: the saved one when it is fresh, else the repository's.
    pub fn index(&self) -> Result<SharedIndex, FetchError> {
        let key = format!("{}/{INDEX_FILE}", self.repository.cache_key());
        let saved = self.cache.get_listing(CACHE_ID, &key).ok().flatten();
        let read = |text: &str| -> Result<SharedIndex, String> {
            let index: SharedIndex =
                serde_json::from_str(text).map_err(|e| format!("its index cannot be read: {e}"))?;
            if index.version != 1 {
                return Err("its index is newer than this app".into());
            }
            if index.parts.len() > MAX_ROWS {
                return Err("its index is too long".into());
            }
            Ok(index)
        };
        if let Some(saved) = &saved
            && self.now.saturating_sub(saved.stored_at) < LISTING_TTL_SECS
            && let Ok(index) = read(&saved.body)
        {
            return Ok(index);
        }
        let fresh = self
            .fetcher
            .get(&self.repository.file_url(INDEX_FILE))
            .and_then(|bytes| {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let index = read(&text).map_err(FetchError::Failed)?;
                // Not being able to keep it only means it is asked for again.
                let _ = self.cache.put_listing(CACHE_ID, &key, &text, self.now);
                Ok(index)
            });
        match (fresh, saved) {
            (Err(FetchError::Pending), _) => Err(FetchError::Pending),
            (Err(why), Some(saved)) => read(&saved.body).map_err(|_| why),
            (answer, _) => answer,
        }
    }

    /// The part of one row.
    pub fn part(&self, row: &IndexRow) -> Result<SharedPart, FetchError> {
        let failed = |why: &str| FetchError::Failed(format!("{}: {why}", row.part_number));
        let safe = |text: &str| {
            !text.split('/').any(|w| w.is_empty() || w.starts_with('.'))
                && text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        };
        let names = [RECORD_FILE, &row.symbol, &row.footprint];
        if !row.path.starts_with("parts/") || !safe(&row.path) || !names.iter().all(|n| safe(n)) {
            return Err(failed("the index names a file outside parts/"));
        }
        // Ask for all three before waiting, so a browser fetches them side by side.
        let texts = names.map(|name| self.file(&format!("{}/{name}", row.path), &row.sha256));
        if texts.iter().any(|t| matches!(t, Err(FetchError::Pending))) {
            return Err(FetchError::Pending);
        }
        let [record, symbol, footprint] = texts;
        let part = SharedPart::read(&record?, &symbol?, &footprint?).map_err(|why| failed(&why))?;
        // The index decides which part number leads here, so the record has to agree.
        if !part.made.part.mpn.eq_ignore_ascii_case(&row.part_number) {
            return Err(failed("its record is for another part number"));
        }
        Ok(part)
    }

    /// One file, from the store when this version of the part was read before.
    fn file(&self, path: &str, version: &str) -> Result<String, FetchError> {
        let key = format!("{}/{path}", self.repository.cache_key());
        // The name of the saved copy also depends on the path, so any version text is safe.
        let revision = content_hash(version.as_bytes());
        let bytes = match self.cache.get(CACHE_ID, &key, Some(&revision)) {
            Ok(Some(bytes)) => bytes,
            _ => {
                let bytes = self.fetcher.get(&self.repository.file_url(path))?;
                if bytes.len() > MAX_PART_FILE_BYTES {
                    return Err(FetchError::Failed(format!("{path} is too large")));
                }
                let _ = self.cache.put(CACHE_ID, &key, Some(&revision), &bytes);
                bytes
            }
        };
        String::from_utf8(bytes).map_err(|_| FetchError::Failed(format!("{path} is not text")))
    }

    /// The part for a maker and part number.
    pub fn find(&self, manufacturer: &str, mpn: &str) -> Result<Option<SharedPart>, FetchError> {
        let index = self.index()?;
        row_for(&index, manufacturer, mpn)
            .map(|row| self.part(row))
            .transpose()
    }

    /// A part whose footprint fits the package text; one a person checked comes first.
    pub fn find_package(&self, package: &str) -> Result<Option<SharedPart>, FetchError> {
        let index = self.index()?;
        let wanted = plain(package);
        let rows: Vec<&IndexRow> = index
            .parts
            .iter()
            .filter(|r| !wanted.is_empty() && r.packages.iter().any(|p| plain(p) == wanted))
            .collect();
        rows.iter()
            .find(|r| r.state == ReviewState::Checked)
            .or_else(|| rows.first())
            .map(|row| self.part(row))
            .transpose()
    }
}

/// The row for a part number. Distributors shorten maker names, so a number that only one row
/// uses is enough; when several do, the maker has to match.
fn row_for<'a>(index: &'a SharedIndex, manufacturer: &str, mpn: &str) -> Option<&'a IndexRow> {
    let wanted = part_number(mpn);
    let rows: Vec<&IndexRow> = index
        .parts
        .iter()
        .filter(|r| {
            !wanted.is_empty()
                && r.aliases
                    .iter()
                    .chain([&r.part_number])
                    .any(|n| part_number(n) == wanted)
        })
        .collect();
    match rows.as_slice() {
        [only] => Some(only),
        many => many
            .iter()
            .find(|r| plain(&r.manufacturer) == plain(manufacturer))
            .copied(),
    }
}

#[cfg(test)]
mod tests;
