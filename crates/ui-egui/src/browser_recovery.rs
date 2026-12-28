//! Banner when the browser build reopens a design from page storage.
//!
//! Context: issue #86. Page storage holds a `recovery` copy on every save. After a
//! reload the web entry point installs that copy before the first frame. This banner
//! tells the person what happened and offers Discard to start fresh.
//!
//! # Rules
//! - Shown only when `App::browser` is true and the open project came from a successful
//!   read of the `recovery` entry at start, not merely because the key was non-empty.
//! - Discard runs `new_design`, hides the banner, and removes `recovery` on the next save.
//!
//! # Dependencies
//! - crates/ui-egui/src/lib.rs (`App::save`)
//! - apps/pcbcraft-web/src/main.rs (`opening_session`)
//!
//! # Do not
//! - Reuse the desktop recovery window; that needs a folder on disk.
//! - Skip a failed or oversized recovery write without telling the person on screen.
use super::*;
use crate::theme;
use crate::ui_kit::button::{self, Size};

/// What happened when the browser build tried to refresh the `recovery` copy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RecoveryStoreOutcome {
    Stored,
    TooLarge,
    NotStored,
}

/// Write the open project into page storage when it fits and the store accepts it.
pub(crate) fn store_recovery(
    storage: &mut dyn eframe::Storage,
    project: &pcbcraft_doc::Project,
) -> RecoveryStoreOutcome {
    let Ok(text) = serde_json::to_string(project) else {
        return RecoveryStoreOutcome::NotStored;
    };
    if text.len() > crate::pcbcraft_io_limit() {
        return RecoveryStoreOutcome::TooLarge;
    }
    storage.set_string("recovery", text.clone());
    match storage.get_string("recovery") {
        Some(read) if read == text => RecoveryStoreOutcome::Stored,
        _ => RecoveryStoreOutcome::NotStored,
    }
}

/// Put a plain status-line message when recovery storage is off for this design.
pub(crate) fn note_recovery_store_outcome(app: &mut App, outcome: RecoveryStoreOutcome) {
    if !app.browser {
        return;
    }
    app.message = match outcome {
        RecoveryStoreOutcome::Stored => return,
        RecoveryStoreOutcome::TooLarge => t!("web.recovery.off.too_large"),
        RecoveryStoreOutcome::NotStored => t!("web.recovery.off.failed"),
    };
}

/// Read and validate the `recovery` blob when it is present and within the size limit.
pub fn recovery_project_from_storage(
    storage: &dyn eframe::Storage,
) -> Option<pcbcraft_doc::Project> {
    let text = storage.get_string("recovery")?;
    if text.is_empty() || text.len() > crate::pcbcraft_io_limit() {
        return None;
    }
    pcbcraft_io::read_project(&text).ok()
}

/// True when the open project matches a successful recovery read from storage.
pub(crate) fn browser_recovery_banner_at_start(
    storage: Option<&dyn eframe::Storage>,
    project: &pcbcraft_doc::Project,
) -> bool {
    storage
        .and_then(recovery_project_from_storage)
        .is_some_and(|recovered| recovered == *project)
}

/// Sets `browser_recovery_banner` from page storage and the open project.
pub(crate) fn apply_browser_recovery_banner(app: &mut App, storage: Option<&dyn eframe::Storage>) {
    if app.browser {
        app.browser_recovery_banner = browser_recovery_banner_at_start(storage, &app.project);
    }
}

impl App {
    /// Top strip: last session came back from this browser; Discard starts fresh.
    pub(crate) fn browser_recovery_banner(&mut self, ui: &mut egui::Ui) {
        if !self.browser_recovery_banner {
            return;
        }
        let tokens = theme::Tokens::for_dark(self.preferences.dark);
        let band = theme::composite(tokens.gold_tint, tokens.ground);
        egui::Panel::top("browser-recovery")
            .frame(
                egui::Frame::NONE
                    .fill(band)
                    .inner_margin(egui::Margin::symmetric(
                        theme::SPACE[2] as i8,
                        theme::SPACE[1] as i8,
                    )),
            )
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(t!("web.recovery.banner")).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if button::secondary_button(
                            ui,
                            None,
                            &t!("web.recovery.discard"),
                            &t!("web.recovery.discard.tip"),
                            Size::Normal,
                            true,
                        )
                        .clicked()
                        {
                            self.discard_browser_recovery();
                        }
                    });
                });
            });
    }

    /// Blank design, hide the banner, and drop the stored copy on the next save.
    fn discard_browser_recovery(&mut self) {
        self.tool_call("new_design", json!({}));
        self.select(None);
        self.path = files_home::DEFAULT_PROJECT_PATH.into();
        self.saved_revision = None;
        self.browser_recovery_banner = false;
        self.browser_recovery_forget = true;
        self.message = t!("web.recovery.discarded");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::Storage as _;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct MemoryStorage(BTreeMap<String, String>);

    impl eframe::Storage for MemoryStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn store_recovery_reports_when_project_json_exceeds_the_limit() -> Result<(), String> {
        let mut project = pcbcraft_doc::Project::default();
        project.files.push(pcbcraft_doc::EmbeddedFile {
            name: "pad".into(),
            data: "x".repeat(crate::pcbcraft_io_limit() + 1),
            encoding: String::new(),
        });
        let mut storage = MemoryStorage::default();
        assert_eq!(
            store_recovery(&mut storage, &project),
            RecoveryStoreOutcome::TooLarge,
            "a design over the IO limit must not be written to recovery storage"
        );
        assert!(
            storage.get_string("recovery").is_none(),
            "recovery storage stays empty for an oversized design"
        );
        Ok(())
    }
}
