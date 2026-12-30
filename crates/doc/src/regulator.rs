//! Linear regulator (`ldo` kind) thermal inputs stored on the part as `reg.*` fields.
//!
//! # Rules
//! - Each numeric value has a sibling `reg.<name>.source` field.
//! - A blank or unreadable value is missing; it is never treated as zero.
//! - `reg.iload` is the load current; `reg.iout_max` is the rated output limit.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`Component`)
//!
//! # Do not
//! - Default `reg.iq` or `reg.tj_max`; the person must supply both.

use crate::Component;

/// Input voltage field (`reg.vin`).
pub const FIELD_VIN: &str = "reg.vin";
/// Source note for input voltage.
pub const FIELD_VIN_SOURCE: &str = "reg.vin.source";
/// Output voltage field (`reg.vout`).
pub const FIELD_VOUT: &str = "reg.vout";
/// Source note for output voltage.
pub const FIELD_VOUT_SOURCE: &str = "reg.vout.source";
/// Load current field (`reg.iload`).
pub const FIELD_ILOAD: &str = "reg.iload";
/// Source note for load current.
pub const FIELD_ILOAD_SOURCE: &str = "reg.iload.source";
/// Quiescent current field (`reg.iq`).
pub const FIELD_IQ: &str = "reg.iq";
/// Source note for quiescent current.
pub const FIELD_IQ_SOURCE: &str = "reg.iq.source";
/// Ambient temperature field (`reg.ambient`).
pub const FIELD_AMBIENT: &str = "reg.ambient";
/// Source note for ambient temperature.
pub const FIELD_AMBIENT_SOURCE: &str = "reg.ambient.source";
/// Junction-to-ambient thermal resistance field (`reg.theta_ja`).
pub const FIELD_THETA_JA: &str = "reg.theta_ja";
/// Source note for thermal resistance.
pub const FIELD_THETA_JA_SOURCE: &str = "reg.theta_ja.source";
/// Maximum junction temperature field (`reg.tj_max`).
pub const FIELD_TJ_MAX: &str = "reg.tj_max";
/// Source note for maximum junction temperature.
pub const FIELD_TJ_MAX_SOURCE: &str = "reg.tj_max.source";
/// Rated output current field (`reg.iout_max`).
pub const FIELD_IOUT_MAX: &str = "reg.iout_max";
/// Source note for rated output current.
pub const FIELD_IOUT_MAX_SOURCE: &str = "reg.iout_max.source";

/// Closed list of source slugs stored in `reg.*.source`.
pub const REGULATOR_SOURCE_SLUGS: &[&str] = &["user", "datasheet", "calculated", "estimate"];

/// One parsed numeric input or why it is missing.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldRead {
    /// A finite number read from the part.
    Ok(f64),
    /// The property is absent or blank.
    Missing,
    /// The property text is not a number.
    Unreadable,
}

/// Parsed regulator inputs ready for `ldo_thermal`.
#[derive(Clone, Debug)]
pub struct RegulatorInputs {
    /// Parsed input voltage (`reg.vin`).
    pub vin: FieldRead,
    /// Parsed output voltage (`reg.vout`).
    pub vout: FieldRead,
    /// Parsed load current (`reg.iload`).
    pub iload: FieldRead,
    /// Parsed quiescent current (`reg.iq`).
    pub iq: FieldRead,
    /// Parsed ambient temperature (`reg.ambient`).
    pub ambient: FieldRead,
    /// Parsed junction-to-ambient thermal resistance (`reg.theta_ja`).
    pub theta_ja: FieldRead,
    /// Parsed maximum junction temperature (`reg.tj_max`).
    pub tj_max: FieldRead,
    /// Parsed rated output current limit (`reg.iout_max`).
    pub iout_max: FieldRead,
}

fn read_number(c: &Component, key: &str) -> FieldRead {
    let Some(raw) = c.field(key) else {
        return FieldRead::Missing;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return FieldRead::Missing;
    }
    match trimmed.parse::<f64>() {
        Ok(v) if v.is_finite() => FieldRead::Ok(v),
        _ => FieldRead::Unreadable,
    }
}

impl RegulatorInputs {
    /// Read every `reg.*` field on the part.
    pub fn from_component(c: &Component) -> Self {
        RegulatorInputs {
            vin: read_number(c, FIELD_VIN),
            vout: read_number(c, FIELD_VOUT),
            iload: read_number(c, FIELD_ILOAD),
            iq: read_number(c, FIELD_IQ),
            ambient: read_number(c, FIELD_AMBIENT),
            theta_ja: read_number(c, FIELD_THETA_JA),
            tj_max: read_number(c, FIELD_TJ_MAX),
            iout_max: read_number(c, FIELD_IOUT_MAX),
        }
    }

    /// Plain label for a stored field key, for findings and tests.
    pub fn label(key: &str) -> &'static str {
        match key {
            FIELD_VIN => "input voltage",
            FIELD_VOUT => "output voltage",
            FIELD_ILOAD => "load current",
            FIELD_IQ => "quiescent current",
            FIELD_AMBIENT => "ambient temperature",
            FIELD_THETA_JA => "thermal resistance",
            FIELD_TJ_MAX => "maximum junction temperature",
            FIELD_IOUT_MAX => "rated output current",
            _ => "regulator value",
        }
    }
}
