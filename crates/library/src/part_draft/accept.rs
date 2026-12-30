//! The only way from a draft to a part: no open issue, and every section ticked by a person.
//!
//! # Rules
//! - A tick belongs to the exact values that were on the screen; any later change drops it.
//!
//! # Dependencies
//! - crates/library/src/part_types.rs
//! - crates/library/src/datasheet.rs
use super::draft::{DraftFamily, PackageField as F, PartDraft, Section};
use super::{Issue, IssueLevel, SheetText, check, draft_footprint, draft_symbol};
use crate::part_types::{DatasheetRef, FootprintSource, MpnSource, Part, PinSpec, Verification};
use crate::{FootprintDefinition, PackageFamily, PackageKey, SymbolDefinition, content_sha256};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Which sections a person has compared with the datasheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    ticks: BTreeMap<Section, String>,
}

fn print(draft: &PartDraft, section: Section) -> String {
    let parts = match section {
        Section::Pins => serde_json::to_vec(&(&draft.manufacturer, &draft.mpn, &draft.pins)),
        Section::Package => serde_json::to_vec(&draft.package),
        // Pads can be worked out from the package, so a change there reopens this one too.
        Section::Land => serde_json::to_vec(&(&draft.package, &draft.land)),
    };
    let sheet = draft.sheet.sha256.as_bytes();
    content_sha256(&[parts.unwrap_or_default().as_slice(), sheet].concat())
}

impl Review {
    /// Tick or untick one section as the draft stands now.
    pub fn set(&mut self, draft: &PartDraft, section: Section, ticked: bool) {
        if ticked {
            self.ticks.insert(section, print(draft, section));
        } else {
            self.ticks.remove(&section);
        }
    }

    /// Whether the section was ticked and has not changed since.
    pub fn is_ticked(&self, draft: &PartDraft, section: Section) -> bool {
        self.ticks.get(&section) == Some(&print(draft, section))
    }
}

/// Why a draft was not accepted.
#[derive(Debug, thiserror::Error)]
pub enum AcceptError {
    /// Something is wrong with the values.
    #[error("{} Open issues: {}", .0.first().map_or("", |i| i.message.as_str()), .0.len())]
    Issues(Vec<Issue>),
    /// Nobody has compared these sections with the datasheet.
    #[error("not yet compared with the datasheet: {0:?}")]
    NotReviewed(Vec<Section>),
    /// The symbol or footprint could not be drawn.
    #[error("{0}")]
    Build(String),
}

/// A finished part, ready for the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftedPart {
    /// Schematic symbol.
    pub symbol: SymbolDefinition,
    /// Footprint.
    pub footprint: FootprintDefinition,
    /// Part record; its id is 0 until a project gives it one.
    pub part: Part,
}

fn package_key(draft: &PartDraft) -> PackageKey {
    use DraftFamily as D;
    let size = |f: F| draft.size(f).unwrap_or(0.0);
    let family = draft.package.family.found().copied();
    PackageKey {
        family: match family {
            Some(D::Sot) => PackageFamily::Sot,
            Some(D::DualLead | D::QuadLead) => PackageFamily::GullWing,
            Some(D::DualFlat | D::QuadFlat) => PackageFamily::Qfn,
            Some(D::Dip) => PackageFamily::Dip,
            Some(D::Module) | None => PackageFamily::Unknown,
        },
        pin_count: draft.package.pin_count.found().copied().unwrap_or(0),
        pitch_mm: size(F::Pitch),
        body_length_mm: size(F::BodyY),
        body_width_mm: size(F::BodyX),
        lead_span_mm: draft.size(F::LeadSpanX).unwrap_or_else(|| size(F::BodyX)),
        exposed_pad_mm: size(F::ExposedX).max(size(F::ExposedY)),
        height_mm: size(F::Height),
        courtyard_half_x: None,
        courtyard_half_y: None,
    }
}

fn build(draft: &PartDraft) -> Result<DraftedPart, String> {
    let footprint = draft_footprint(draft)?;
    let symbol = draft_symbol(draft, &footprint.name)?;
    let origin = if draft.reader.is_empty() {
        format!("Entered by hand from {}", draft.sheet.name)
    } else {
        format!(
            "Read from {} by {}, reviewed by a person",
            draft.sheet.name, draft.reader
        )
    };
    let part = Part {
        id: 0,
        manufacturer: draft.manufacturer.clone(),
        mpn: draft.mpn.clone(),
        base_mpn: String::new(),
        orderables: Vec::new(),
        family: None,
        category: String::new(),
        lifecycle: String::new(),
        msl: None,
        datasheet: Some(DatasheetRef {
            url: draft.sheet.url.clone(),
            sha256: draft.sheet.sha256.clone(),
            retrieved_at: String::new(),
            checked_at: String::new(),
            local_path: None,
        }),
        symbol: symbol.name.clone(),
        footprint: footprint.name.clone(),
        package_key: package_key(draft),
        footprint_source: FootprintSource::Generated,
        model3d: None,
        pins: draft
            .pins
            .iter()
            .map(|pin| PinSpec {
                number: pin.number.clone(),
                name: pin.name.clone(),
                pads: vec![pin.number.clone()],
                kind: pin.kind,
                library_type: String::new(),
                unit: (pin.unit > 1).then(|| pin.unit.to_string()),
            })
            .collect(),
        limits: Default::default(),
        requirements: Vec::new(),
        layout_notes: Vec::new(),
        verification: Verification::default(),
        mpn_source: MpnSource::Distributor,
        attribution: vec![origin],
        import_warnings: Vec::new(),
    };
    Ok(DraftedPart {
        symbol,
        footprint,
        part,
    })
}

/// The symbol and footprint a draft would give now, to look at; nothing here may be saved.
pub fn preview(draft: &PartDraft) -> (Option<SymbolDefinition>, Option<FootprintDefinition>) {
    (draft_symbol(draft, "").ok(), draft_footprint(draft).ok())
}

/// Turn a reviewed draft into a part.
pub fn accept(
    draft: &PartDraft,
    text: &SheetText,
    review: &Review,
) -> Result<DraftedPart, AcceptError> {
    let open: Vec<Issue> = check(draft, text)
        .into_iter()
        .filter(|i| i.level == IssueLevel::Block)
        .collect();
    if !open.is_empty() {
        return Err(AcceptError::Issues(open));
    }
    let unseen: Vec<Section> = Section::ALL
        .into_iter()
        .filter(|s| !review.is_ticked(draft, *s))
        .collect();
    if !unseen.is_empty() {
        return Err(AcceptError::NotReviewed(unseen));
    }
    build(draft).map_err(AcceptError::Build)
}
