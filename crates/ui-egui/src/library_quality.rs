//! Library footprint quality: a badge beside each project footprint and
//! findings that `finding_set.rs` turns into Findings sheet rows.
//!
//! # Rules
//! - Checks run in the library crate; this file stores the last result per revision.
//! - A footprint that fails `validate` is skipped and stays unlisted.
//!
//! # Dependencies
//! - crates/library/src/footprint_check.rs
//! - crates/ui-egui/src/finding_set.rs
//! - crates/text/strings/en.json
use super::*;

/// One finding about one library footprint, as the library check reported it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct QualityFinding {
    pub(super) footprint: String,
    pub(super) code: String,
    pub(super) error: bool,
    pub(super) message: String,
    pub(super) hint: String,
}

/// Cached results for the whole project library, valid for one revision.
#[derive(Default)]
pub(super) struct Quality {
    revision: Option<u64>,
    pub(super) findings: Vec<QualityFinding>,
}

impl Quality {
    /// Findings whose `footprint` equals `name`. Tests only.
    #[cfg(test)]
    pub(super) fn findings_for(&self, name: &str) -> Vec<&QualityFinding> {
        self.findings
            .iter()
            .filter(|f| f.footprint == name)
            .collect()
    }
}

impl App {
    /// Re-check every project footprint when the design revision has changed.
    ///
    /// # Rules
    /// - A matching cached revision returns at once.
    /// - The check reads the library crate and does not touch session history.
    ///
    /// # Dependencies
    /// - crates/library/src/footprint_check.rs
    pub(super) fn refresh_footprint_quality(&mut self) {
        if self.library.quality.revision == Some(self.revision) {
            return;
        }
        // Read straight from the library crate: the check never touches the
        // session, so asking for it every frame cannot disturb history or
        // the revision other commands are checked against.
        let mut findings = Vec::new();
        for def in &self.project.library.footprints {
            if def.validate().is_err() {
                continue;
            }
            let mut rows = pcbcraft_library::check_footprint(def);
            rows.extend(pcbcraft_library::check_footprint_drawing_view(def));
            for f in rows {
                findings.push(QualityFinding {
                    footprint: def.name.clone(),
                    code: f.code,
                    error: f.severity == pcbcraft_library::FindingSeverity::Error,
                    message: f.message,
                    hint: f.hint,
                });
            }
        }
        self.library.quality = Quality {
            revision: Some(self.revision),
            findings,
        };
    }

    /// The small verdict shown beside a footprint in the project library.
    ///
    /// # Rules
    /// - Errors win over warnings; no findings shows the clean label.
    /// - Label and tooltip text come from the catalog.
    ///
    /// # Dependencies
    /// - crates/text/strings/en.json
    pub(super) fn quality_badge(&self, ui: &mut egui::Ui, name: &str) {
        let (errors, warnings) = self
            .library
            .quality
            .findings
            .iter()
            .filter(|f| f.footprint == name)
            .fold(
                (0, 0),
                |(e, w), f| {
                    if f.error { (e + 1, w) } else { (e, w + 1) }
                },
            );
        let (text, colour, tip) = if errors > 0 {
            (
                t!("library.quality_badge.errors_to_fix", errors = errors),
                Color32::LIGHT_RED,
                t!("library.quality_badge.this_footprint_has_mistakes_that"),
            )
        } else if warnings > 0 {
            (
                t!(
                    "library.quality_badge.warnings_to_review",
                    warnings = warnings
                ),
                Color32::from_rgb(230, 180, 60),
                t!("library.quality_badge.this_footprint_is_usable_but"),
            )
        } else {
            (
                t!("library.quality_badge.clean"),
                self.accent(),
                t!("library.quality_badge.the_library_checks_found_nothing"),
            )
        };
        ui.label(crate::fonts::caption(text).color(colour))
            .on_hover_text(tip);
    }
}
