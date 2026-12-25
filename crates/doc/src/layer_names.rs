//! Stackup-aware copper layer names in the project file.
//!
//! Memory stores a copper layer as an index. Files store `F.Cu` for index 0, `B.Cu` for the last
//! copper layer, and `In<i>.Cu` for inner layers. Files without `layer_naming` read `B.Cu` as index 1.
//!
//! # Rules
//! - Names change only inside `Project` serde impls via a thread-local context read by [`Layer`].
//! - Standalone `Layer` serialization uses index-derived names.
//! - Written names are positional. They read back regardless of stackup row names.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (Layer and Project)

use serde::{Deserialize, Serialize, Serializer};
use std::cell::Cell;

/// Marker value written to the `layer_naming` key of a project file.
const STACKUP_NAMING: &str = "stackup";

thread_local! {
    /// Copper layer count of the project being read or written, when its file
    /// uses stackup names.
    static COPPER_COUNT: Cell<Option<u8>> = const { Cell::new(None) };
}

/// Restores the previous context when a project read or write ends, also on
/// an early return or a panic.
pub(crate) struct Scope(Option<u8>);

impl Scope {
    /// Start a context where layer names follow a stackup of `count` copper layers.
    pub(crate) fn enter(count: u8) -> Scope {
        Scope(COPPER_COUNT.with(|c| c.replace(Some(count))))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        COPPER_COUNT.with(|c| c.set(self.0));
    }
}

/// Copper layer count of the stackup in force, if any.
pub(crate) fn current_count() -> Option<u8> {
    COPPER_COUNT.with(Cell::get)
}

/// File name of copper layer `index` on a board of `count` copper layers, or
/// none when the index lies outside the stackup.
pub(crate) fn stackup_name(index: u8, count: u8) -> Option<String> {
    if index >= count {
        None
    } else if index == 0 {
        Some("F.Cu".into())
    } else if index + 1 == count {
        Some("B.Cu".into())
    } else {
        Some(format!("In{index}.Cu"))
    }
}

/// Copper layer index for a file name on a board of `count` copper layers,
/// or none when the name is not one of the stackup names.
pub(crate) fn stackup_index(name: &str, count: u8) -> Option<u8> {
    match name {
        "F.Cu" => Some(0),
        "B.Cu" => count.checked_sub(1),
        _ => {
            let rest = name.strip_prefix("In")?.strip_suffix(".Cu")?;
            let n = rest.parse::<u8>().ok()?;
            if n == 0 || n >= count.saturating_sub(1) {
                None
            } else {
                Some(n)
            }
        }
    }
}

/// Number of copper rows in a project's `board.layer_records`, read from the
/// parsed file; two when the table has none, as in `Project::copper_layer_count`.
pub(crate) fn copper_count_of(file: &serde_json::Value) -> u8 {
    let rows = file
        .pointer("/board/layer_records")
        .and_then(serde_json::Value::as_array);
    let n = rows.map_or(0, |rows| {
        rows.iter()
            .filter(|r| r.get("kind").and_then(serde_json::Value::as_str) == Some("copper"))
            .count()
    });
    match n {
        0 => 2,
        n => n.min(usize::from(crate::MAX_COPPER_LAYERS)) as u8,
    }
}

/// True when the parsed file says its layers are named by stackup.
pub(crate) fn file_uses_stackup_names(file: &serde_json::Value) -> bool {
    file.get("layer_naming").and_then(serde_json::Value::as_str) == Some(STACKUP_NAMING)
}

/// Marker field of [`crate::Project`]: always written as `"stackup"`, never
/// read back as data (the loader checks the key before it parses layers).
///
/// # Rules
/// - Carries no state; every save writes it, every load ignores it.
///
/// # Dependencies
/// - crates/doc/src/lib.rs#Project
///
/// # Do not
/// - Remove it from saved files: without it a reader takes `B.Cu` as index 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerNaming;

impl Serialize for LayerNaming {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(STACKUP_NAMING)
    }
}

impl<'de> Deserialize<'de> for LayerNaming {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        serde::de::IgnoredAny::deserialize(deserializer).map(|_| LayerNaming)
    }
}
