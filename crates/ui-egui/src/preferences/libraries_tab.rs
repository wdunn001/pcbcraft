//! Libraries tab body in Edit > Preferences.
//!
//! Context: issue #319. The shared sources table and toolbar live in
//! `library_workspace/sources.rs`; this module only hosts the tab layout for Preferences.
//!
//! # Dependencies
//! - crates/ui-egui/src/library_workspace/sources.rs (`library_sources_ui`, `library_sources_toolbar`)
//! - crates/ui-egui/src/preferences/mod.rs (`note`)
//!
//! # Do not
//! - Change how a switch is saved; `library_source_set` owns that.
use super::note;
use crate::{App, theme};
use pcbcraft_text::t;

impl App {
    /// The Libraries tab: the same sources table as Library > Sources.
    ///
    /// # Rules
    /// - A switch writes at once through `library_source_set`.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/library_workspace/sources.rs (`library_sources_ui`)
    pub(super) fn prefs_libraries(&mut self, ui: &mut egui::Ui) {
        note(ui, t!("prefs.libraries.note"));
        ui.add_space(theme::SPACE[2]);
        self.library_sources_poll(ui.ctx());
        ui.horizontal(|ui| {
            self.library_sources_toolbar(
                ui,
                crate::library_workspace::sources::LibrarySourcesSurface::Preferences,
            );
        });
        ui.add_space(theme::SPACE[2]);
        self.library_sources_ui(
            ui,
            crate::library_workspace::sources::LibrarySourcesSurface::Preferences,
        );
    }
}
