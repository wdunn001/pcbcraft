//! Privacy scan and strip for assumption source text in a project.
//!
//! # Rules
//! - Source text may be private; strip it before a shared bundle is published.
//! - Scan uses the same privacy rules as other publication text.
//!
//! # Dependencies
//! - crates/doc/src/assumption.rs
//! - crates/publication/src/privacy.rs
//!
//! # Do not
//! - Drop the assumption value or verify note; only source text is stripped.

use crate::{ScanOutcome, privacy::PrivacyOptions, scan_privacy_text};
use pcbcraft_doc::Project;

/// Scan every assumption source line on the project for privacy violations.
pub fn scan_assumption_sources(project: &Project, options: &PrivacyOptions) -> Vec<ScanOutcome> {
    let mut out = Vec::new();
    for (index, record) in project.assumptions.iter().enumerate() {
        if record.source.is_empty() {
            continue;
        }
        let path = format!("assumptions[{index}].source");
        out.extend(scan_privacy_text(&path, &record.source, options));
    }
    out
}

/// Strip private assumption source text from the project in place.
pub fn strip_assumption_sources(project: &mut Project) -> usize {
    project.strip_assumption_sources()
}
