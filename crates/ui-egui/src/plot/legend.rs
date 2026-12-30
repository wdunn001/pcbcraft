//! Legend settings for the simulation plot frame.
//!
//! # Rules
//! - Entries are plain labels only until real traces are wired.
//! - Hidden legends keep their entries so the next frame can reuse them.

/// Legend state for one simulation plot.
#[derive(Clone, Debug, Default)]
pub(crate) struct LegendState {
    /// True when the legend is visible.
    pub(crate) shown: bool,
    /// Trace labels in display order.
    pub(crate) entries: Vec<String>,
}

impl LegendState {
    /// The count shown in the legend caption.
    pub(crate) fn entry_count(&self) -> usize {
        self.entries.len()
    }
}
