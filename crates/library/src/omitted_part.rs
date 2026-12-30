//! Why a build leaves a part off the board and what to try instead.
//!
//! # Rules
//! - Every field is optional; an empty record is omitted from saved projects.
//! - Strings are bounded so assembly exports stay readable.
//!
//! # Do not
//! - Store component ids here; variants map ids to these records.

use serde::{Deserialize, Serialize};

/// Reason, first value to try and risk for one part a build leaves unpopulated.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OmittedPartRecord {
    /// What the part is for on a fully populated board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The first alternate value or part number to try.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_value: Option<String>,
    /// What might go wrong if the wrong choice is fitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
}

impl OmittedPartRecord {
    /// True when every field is unset.
    pub fn is_empty(&self) -> bool {
        self.reason.is_none() && self.first_value.is_none() && self.risk.is_none()
    }

    /// True when every set field is non-empty and within its limit.
    pub fn valid(&self) -> bool {
        text_ok(self.reason.as_deref(), 256)
            && text_ok(self.first_value.as_deref(), 128)
            && text_ok(self.risk.as_deref(), 256)
    }
}

fn text_ok(value: Option<&str>, max: usize) -> bool {
    match value {
        None => true,
        Some(s) => {
            let t = s.trim();
            !t.is_empty() && t.len() <= max
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OmittedPartRecord;

    #[test]
    fn omitted_part_record_accepts_bounded_fields() -> Result<(), String> {
        let record = OmittedPartRecord {
            reason: Some("blue LED option".into()),
            first_value: Some("red LED".into()),
            risk: Some("wrong colour on the panel".into()),
        };
        if !record.valid() {
            return Err("bounded fields should be accepted".into());
        }
        Ok(())
    }

    #[test]
    fn omitted_part_record_rejects_blank_reason() -> Result<(), String> {
        let record = OmittedPartRecord {
            reason: Some("   ".into()),
            first_value: None,
            risk: None,
        };
        if record.valid() {
            return Err("blank reason should be rejected".into());
        }
        Ok(())
    }
}
