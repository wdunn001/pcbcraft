//! Optional geometry for canvas overlays on a few signal-integrity findings.
//!
//! Context: issue #408 reads these from check results instead of parsing messages.
//!
//! # Rules
//! - Only set markers the UI can draw; leave the rest default.
//! - Millimetre board coordinates in `[x, y]` pairs.
//!
//! # Do not
//! - Move check logic here; rules code sets markers when it builds the finding.

use serde::{Deserialize, Serialize};

/// Overlay points carried on a [`super::Finding`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FindingMarkers {
    /// Return-path gap along a track, as millimetre board coordinates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_mm: Option<[f64; 2]>,
    /// Suggested stitch via beside a layer change, in millimetres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stitch_mm: Option<[f64; 2]>,
    /// Highlighted parallel-run segment on one track, as two millimetre points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parallel_mm: Option<[[f64; 2]; 2]>,
    /// Board point a finding names when it has no object id, in millimetres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_mm: Option<[f64; 2]>,
}

impl FindingMarkers {
    pub(crate) fn is_empty(&self) -> bool {
        self.gap_mm.is_none()
            && self.stitch_mm.is_none()
            && self.parallel_mm.is_none()
            && self.place_mm.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_markers_are_empty() -> Result<(), String> {
        assert!(FindingMarkers::default().is_empty());
        Ok(())
    }

    #[test]
    fn gap_marker_alone_is_not_empty() -> Result<(), String> {
        let m = FindingMarkers {
            gap_mm: Some([1.0, 2.0]),
            ..FindingMarkers::default()
        };
        assert!(!m.is_empty());
        Ok(())
    }
}
