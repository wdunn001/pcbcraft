//! Embedded cited part tables (PIC microcontrollers).
//!
//! # Rules
//! - One TOML file per part family under `crates/library/data/parts/`.
//!
//! # Dependencies
//! - crates/library/data/parts/
use crate::builtin_part::parse::{PartFile, parse_part_file};

macro_rules! part {
    ($id:literal, $file:literal) => {
        BuiltinPart {
            id: $id,
            toml: include_str!(concat!("../../data/parts/", $file)),
        }
    };
}

/// One embedded part file.
#[derive(Clone, Copy)]
pub struct BuiltinPart {
    /// Stable id returned by `builtin_ids`.
    pub id: &'static str,
    /// Embedded TOML for this part.
    pub toml: &'static str,
}

/// Every cited part file compiled into the catalog.
pub const BUILT_INS: &[BuiltinPart] = &[
    part!("pic12f675", "pic12f675.toml"),
    part!("pic16f628a", "pic16f628a.toml"),
    part!("pic18f2550", "pic18f2550.toml"),
];

/// Ids of embedded cited parts, in catalog order.
pub fn builtin_ids() -> &'static [&'static str] {
    &["pic12f675", "pic16f628a", "pic18f2550"]
}

/// Load and validate one embedded part file.
pub fn load_builtin(id: &str) -> Result<PartFile, String> {
    let entry = BUILT_INS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("unknown built-in part {id}"))?;
    parse_part_file(entry.toml)
}
