//! The component kit of the approved app design. Pages use these helpers for buttons, tabs, rows and fields.
//! # Rules
//! - Each helper takes a label and a tooltip, returns a `Response` and sets `widget_info`.
//! - Colour, size and radius come from `theme`.
//! # Dependencies
//! - crates/ui-egui/src/theme.rs (tokens)
//! - crates/ui-egui/src/ui_kit/gallery.rs (visual proof in both themes)
//! - crates/ui-egui/src/ui_kit (kit modules)
//! # Do not
//! - Touch `crates/ui-egui/src/lib.rs` from here; pages call into the kit, not the reverse.

pub mod button;
pub mod card;
pub mod checkbox;
pub mod chip;
pub mod dialog;
pub mod empty_state;
pub mod focus;
pub mod form_row;
pub mod gallery;
#[cfg(test)]
pub(crate) mod gates;
pub mod icons;
pub mod menu;
pub mod menu_icons;
pub mod number_field;
pub mod panel_header;
pub mod rows;
pub mod section;
pub mod segmented;
pub mod select;
pub mod stat_card;
pub mod status_item;
pub mod swatch;
pub mod tab_bar;
pub mod table;
#[cfg(test)]
pub(crate) mod testing;
