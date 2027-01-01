//! A part drafted from its datasheet: what was read, where it was read, and what it becomes.
//!
//! Context: issue #1774. When no library holds a part, its symbol and footprint are drafted from
//! the datasheet. The numbers come from a reader that can be wrong (a model, or a person typing),
//! so nothing here trusts them: every value carries its page, the pieces are checked against each
//! other, and only [`accept`] turns a draft into definitions.
//!
//! # Rules
//! - A value without a page counts as not found.
//! - [`accept`] refuses a draft with an open issue or a section the person has not ticked.
//! - No input or output here; the caller brings the page text and saves the result.
//!
//! # Dependencies
//! - crates/library/src/footprint_generate.rs
//! - crates/library/src/part_types.rs
//! - crates/library/src/part_draft/record_height.rs
mod accept;
mod check;
mod draft;
mod land;
mod read;
mod record_height;
mod sheet;
mod symbol;
#[cfg(test)]
pub(crate) mod tests;

pub use accept::{AcceptError, DraftedPart, Review, accept, preview};
pub use check::{Issue, IssueLevel, check};
pub use draft::{
    Cited, DraftFamily, DraftLand, DraftPackage, DraftPin, MAX_DRAFT_PINS, PackageField, PartDraft,
    Section, SheetRef, Span,
};
pub use land::{GridSlot, draft_footprint, pad_slots, uses_maker_land};
pub use read::{Question, ReplyError, Topic, pick_pages, question, take_reply};
pub use record_height::{height_from_body_field, reconcile_part_record_height};
pub use sheet::SheetText;
pub use symbol::draft_symbol;
