//! Eye diagram settings stored on the project.
//!
//! Context: issue #3492. The chosen differential pair and bit rate stay with the design.
//!
//! # Rules
//! - An empty settings block is omitted on save.
//! - A stored pair id must name a differential pair on the board.
//! - A stored bit rate is 10 to 10 000 megabits per second.
//!
//! # Do not
//! - Store the folded plot or estimate output here.

use serde::{Deserialize, Serialize};

use crate::Id;

/// Minimum eye diagram bit rate in hertz (10 Mb/s).
pub const EYE_DIAGRAM_MIN_BIT_RATE_HZ: f64 = 10.0e6;
/// Maximum eye diagram bit rate in hertz (10 000 Mb/s).
pub const EYE_DIAGRAM_MAX_BIT_RATE_HZ: f64 = 10.0e9;

/// Eye diagram inputs the designer chose for this design.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EyeDiagramSettings {
    /// Declared differential pair the eye page uses for channel dimensions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_pair_id: Option<Id>,
    /// Data rate for the estimate, in hertz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_rate_hz: Option<f64>,
}

impl EyeDiagramSettings {
    /// True when nothing is stored and the block can be omitted on save.
    pub fn is_empty(&self) -> bool {
        self.diff_pair_id.is_none() && self.bit_rate_hz.is_none()
    }

    /// Rejects unknown pair ids and out-of-range bit rates.
    pub fn validate(&self, diff_pair_ids: &[Id]) -> Result<(), String> {
        if let Some(id) = self.diff_pair_id
            && !diff_pair_ids.contains(&id)
        {
            return Err("eye diagram diff_pair_id is unknown".into());
        }
        if let Some(hz) = self.bit_rate_hz
            && (!hz.is_finite()
                || hz < EYE_DIAGRAM_MIN_BIT_RATE_HZ
                || hz > EYE_DIAGRAM_MAX_BIT_RATE_HZ)
        {
            return Err("eye diagram bit rate must be 10 to 10 000 Mb/s".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_settings_omit_on_save() -> Result<(), String> {
        assert!(EyeDiagramSettings::default().is_empty());
        Ok(())
    }

    #[test]
    fn settings_round_trip_through_project_json() -> Result<(), String> {
        let mut p = crate::Project::default();
        p.eye_diagram.diff_pair_id = Some(3);
        p.eye_diagram.bit_rate_hz = Some(480.0e6);
        let raw = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        let back: crate::Project = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        assert_eq!(back.eye_diagram, p.eye_diagram);
        Ok(())
    }

    #[test]
    fn validation_rejects_unknown_pair_and_bad_rate() -> Result<(), String> {
        let unknown_pair = EyeDiagramSettings {
            diff_pair_id: Some(9),
            bit_rate_hz: Some(480.0e6),
        };
        assert!(
            unknown_pair.validate(&[1, 2]).is_err(),
            "an unknown pair id should be refused"
        );
        let low_rate = EyeDiagramSettings {
            diff_pair_id: Some(1),
            bit_rate_hz: Some(1.0),
        };
        assert!(
            low_rate.validate(&[1]).is_err(),
            "1 Hz should be below the minimum"
        );
        Ok(())
    }

    #[test]
    fn max_bit_rate_constant_is_ten_gigahertz() -> Result<(), String> {
        assert_eq!(
            EYE_DIAGRAM_MAX_BIT_RATE_HZ, 10.0e9,
            "the cap should match 10 000 Mb/s"
        );
        Ok(())
    }

    #[test]
    fn ten_thousand_mbps_is_accepted_by_settings_validation() -> Result<(), String> {
        let settings = EyeDiagramSettings {
            diff_pair_id: None,
            bit_rate_hz: Some(10_000.0 * 1.0e6),
        };
        settings.validate(&[])?;
        Ok(())
    }

    #[test]
    fn above_ten_thousand_mbps_is_rejected_by_settings_validation() -> Result<(), String> {
        let settings = EyeDiagramSettings {
            diff_pair_id: None,
            bit_rate_hz: Some(10_001.0 * 1.0e6),
        };
        assert!(
            settings.validate(&[]).is_err(),
            "10 001 Mb/s should be above the maximum"
        );
        Ok(())
    }
}
