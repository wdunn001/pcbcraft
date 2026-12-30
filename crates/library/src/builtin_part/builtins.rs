//! Embedded cited part tables shipped with the app.
//!
//! # Rules
//! - One TOML file per part family under `crates/library/data/parts/`.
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
    /// Stable part id used in the catalog and `load_builtin`.
    pub id: &'static str,
    /// Embedded TOML for the part family.
    pub toml: &'static str,
}

/// Embedded cited part tables loaded at compile time.
pub const BUILT_INS: &[BuiltinPart] = &[
    part!("rp2040", "rp2040.toml"),
    part!("pic12f675", "pic12f675.toml"),
    part!("pic16f628a", "pic16f628a.toml"),
    part!("pic18f2550", "pic18f2550.toml"),
    part!("lm7805", "lm7805.toml"),
    part!("lm1117-33", "lm1117-33.toml"),
    part!("lm317", "lm317.toml"),
    part!("ap2112k-33", "ap2112k-33.toml"),
    part!("attiny25", "attiny25.toml"),
    part!("attiny85", "attiny85.toml"),
    part!("atmega168pa", "atmega168pa.toml"),
    part!("atmega328p", "atmega328p.toml"),
    part!("lm741", "lm741.toml"),
    part!("tl071", "tl071.toml"),
    part!("lm358", "lm358.toml"),
    part!("tl072", "tl072.toml"),
    part!("lm324", "lm324.toml"),
    part!("tl074", "tl074.toml"),
    part!("lm393", "lm393.toml"),
    part!("lm311", "lm311.toml"),
    part!("esp32-c3", "esp32-c3.toml"),
    part!("esp32-s3", "esp32-s3.toml"),
    part!("esp32", "esp32.toml"),
    part!("esp32-s3-wroom-1", "esp32-s3-wroom-1.toml"),
    part!("ws2812b", "ws2812b.toml"),
    part!("ws2812d-f5", "ws2812d-f5.toml"),
    part!("usb4105-gf-a", "usb4105-gf-a.toml"),
    part!("cp2102n", "cp2102n.toml"),
    part!("ft232rl", "ft232rl.toml"),
    part!("ch340g", "ch340g.toml"),
];

/// Ids of embedded cited parts, in catalog order.
pub fn builtin_ids() -> &'static [&'static str] {
    &[
        "rp2040",
        "pic12f675",
        "pic16f628a",
        "pic18f2550",
        "lm7805",
        "lm1117-33",
        "lm317",
        "ap2112k-33",
        "attiny25",
        "attiny85",
        "atmega168pa",
        "atmega328p",
        "lm741",
        "tl071",
        "lm358",
        "tl072",
        "lm324",
        "tl074",
        "lm393",
        "lm311",
        "esp32-c3",
        "esp32-s3",
        "esp32",
        "esp32-s3-wroom-1",
        "ws2812b",
        "ws2812d-f5",
        "usb4105-gf-a",
        "cp2102n",
        "ft232rl",
        "ch340g",
    ]
}

/// Load and validate one embedded part file.
pub fn load_builtin(id: &str) -> Result<PartFile, String> {
    let entry = BUILT_INS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("unknown built-in part {id}"))?;
    parse_part_file(entry.toml)
}
