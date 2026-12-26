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
//! - crates/ui-egui/src/lib.rs (`store_recovery`, `App::save`)
//! - apps/pcbcraft-web/src/main.rs (`opening_session`)
//!
//! # Do not
//! - Reuse the desktop recovery window; that needs a folder on disk.
use super::*;
use crate::theme;
use crate::ui_kit::button::{self, Size};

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
