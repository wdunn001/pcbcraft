//! Datasheet drawing provenance stored on a footprint definition.
//!
//! # Rules
//! - A confirmed view is top or bottom with a page number at least 1.
//! - An empty record is not saved in the project file.
//!
//! # Dependencies
//! - crates/library/src/lib.rs `FootprintDefinition`
//! - crates/library/src/footprint_check.rs for `lib_view_not_confirmed`
//!
//! # Do not
//! - Suggest a view from datasheet text in this module; that is out of scope.

use serde::{Deserialize, Serialize};

use crate::FootprintDefinition;
use crate::footprint_check::{FindingSeverity, FootprintFinding, push};

/// Which face of the package the land pattern drawing shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FootprintDrawingView {
    /// The person has not chosen top or bottom yet.
    #[default]
    NotConfirmed,
    /// Drawing shows the component from above the board.
    Top,
    /// Drawing shows the component from below the board.
    Bottom,
}

/// Where the pads were measured on the datasheet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintDrawingSource {
    /// Free text such as a datasheet title, file name, or manufacturer part number.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub document: String,
    /// One-based page number of the land pattern or package drawing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// Whether the drawing is a top view, a bottom view, or not confirmed yet.
    #[serde(default)]
    pub view: FootprintDrawingView,
}

impl FootprintDrawingSource {
    /// True when nothing was entered and the view is still not confirmed.
    pub fn is_empty(&self) -> bool {
        self.document.is_empty()
            && self.page.is_none()
            && self.view == FootprintDrawingView::NotConfirmed
    }

    /// True when the view is top or bottom and a page number is set.
    pub fn is_confirmed(&self) -> bool {
        matches!(
            self.view,
            FootprintDrawingView::Top | FootprintDrawingView::Bottom
        ) && self.page.is_some_and(|p| p >= 1)
    }
}

/// Warn when a footprint with pads has no confirmed datasheet drawing view.
///
/// # Rules
/// - Footprints with no pads are skipped.
/// - This check is separate from [`crate::check_footprint`] so publication scans
///   and generator tests keep their existing meaning.
///
/// # Dependencies
/// - crates/library/src/lib.rs `FootprintDefinition`
pub fn check_footprint_drawing_view(def: &FootprintDefinition) -> Vec<FootprintFinding> {
    if def.pads.is_empty() {
        return Vec::new();
    }
    if def
        .source
        .as_ref()
        .is_some_and(FootprintDrawingSource::is_confirmed)
    {
        return Vec::new();
    }
    let mut findings = Vec::new();
    push(
        &mut findings,
        "lib_view_not_confirmed",
        FindingSeverity::Warning,
        "The datasheet drawing view is not confirmed",
        "Set the source page and choose top or bottom view in the footprint editor",
    );
    findings
}
