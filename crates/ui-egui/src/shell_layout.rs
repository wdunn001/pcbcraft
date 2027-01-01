//! Shell layout when the active language reads right to left.
//!
//! Context: dock sides, menu and tab order, inspector rows, and the Layout and
//! Schematic tool strips mirror for RTL languages; the board and schematic
//! canvases do not (issue #230).
//!
//! # Dependencies
//! - crates/text/src/lib.rs (`Catalog::direction`, `activate`)
//!
//! # Do not
//! - Mirror canvas coordinates or layer stack drawing here.

use egui::Align;

/// Which side of the window a side dock is anchored on in left-to-right layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AsideSide {
    /// The library or layers aside in LTR.
    Start,
    /// The properties aside in LTR.
    End,
}

/// `Panel::left` or `Panel::right`, swapping when `rtl` is true.
pub(crate) fn side_panel(rtl: bool, id: impl Into<egui::Id>, side: AsideSide) -> egui::Panel {
    let side = if rtl {
        match side {
            AsideSide::Start => AsideSide::End,
            AsideSide::End => AsideSide::Start,
        }
    } else {
        side
    };
    match side {
        AsideSide::Start => egui::Panel::left(id),
        AsideSide::End => egui::Panel::right(id),
    }
}

/// Layout that pins a row to the window end in the current shell direction.
///
/// Why: `Layout::right_to_left` lines items up on the right in LTR; under RTL
/// the window end is on the left, so use left-to-right there instead.
pub(crate) fn end_aligned_layout(rtl: bool) -> egui::Layout {
    if rtl {
        egui::Layout::left_to_right(Align::Center)
    } else {
        egui::Layout::right_to_left(Align::Center)
    }
}

/// Layout that pins a row to the window start in the current shell direction.
///
/// Why: the Layout and Schematic tool strips reverse their items under RTL and
/// must grow from the start edge, not from the left as in LTR.
pub(crate) fn start_aligned_layout(rtl: bool) -> egui::Layout {
    if rtl {
        egui::Layout::right_to_left(Align::Center)
    } else {
        egui::Layout::left_to_right(Align::Center)
    }
}

/// True when the active catalog reads right to left.
pub(crate) fn shell_reads_rtl(catalog: &pcbcraft_text::Catalog) -> bool {
    catalog.direction() == pcbcraft_text::Direction::Rtl
}

/// Map a tab index between logical order and a bar that reversed its items for RTL.
pub(crate) fn mirror_tab_index(rtl: bool, len: usize, index: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let index = index.min(len - 1);
    if rtl { len - 1 - index } else { index }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_text::{Catalog, FIXTURE_RTL_TAG};

    #[test]
    fn the_pseudo_rtl_fixture_turns_shell_rtl_on() -> Result<(), String> {
        let catalog = Catalog::for_language(FIXTURE_RTL_TAG);
        assert!(
            shell_reads_rtl(&catalog),
            "the pseudo RTL fixture should mirror the shell"
        );
        Ok(())
    }

    #[test]
    fn english_keeps_side_panels_unswapped() -> Result<(), String> {
        assert!(!shell_reads_rtl(&Catalog::english()));
        Ok(())
    }

    #[test]
    fn mirroring_clamps_a_saved_tab_index_when_only_one_tab_is_shown() -> Result<(), String> {
        assert_eq!(mirror_tab_index(true, 1, 1), 0);
        Ok(())
    }
}
