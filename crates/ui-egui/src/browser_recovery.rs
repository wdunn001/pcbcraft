//! Banner when the browser build reopens a design from page storage.
//!
//! Context: issue #86. Page storage holds a `recovery` copy on every save. After a
//! reload the web entry point installs that copy before the first frame. This banner
//! tells the person what happened and offers Discard to start fresh.
//!
//! # Rules
//! - Shown only when `App::browser` is true and the open project came from a successful
//!   read of the `recovery` entry at start, not merely because the key was non-empty.
//! - Discard runs `new_design`, hides the banner, removes `recovery` on the next save, and
//!   skips writing recovery again until the person edits.
//! - Open, `new_design`, and `sample_design` hide the banner when they replace the design.
//! - When recovery storage is off, a top warning stays until a save succeeds; the status line
//!   speaks once per outcome kind.
//!
//! # Dependencies
//! - crates/ui-egui/src/lib.rs (`App::save`)
//! - crates/engine/src/lib.rs (`Session::sample`)
//! - apps/pcbcraft-web/src/main.rs (calls `opening_session` at start)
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

/// Outcome of a recovery write and whether datasheet rows were removed for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RecoveryStoreResult {
    pub outcome: RecoveryStoreOutcome,
    pub datasheet_cache_cleared: bool,
}

/// Write the open project into page storage when it fits and the store accepts it.
///
/// When page storage is tight, cached datasheet PDFs are yielded first. If recovery still
/// does not stick after clearing the cache and retrying, the prior cache snapshot is put back.
pub(crate) fn store_recovery(
    storage: &mut dyn eframe::Storage,
    project: &pcbcraft_doc::Project,
) -> RecoveryStoreResult {
    let Ok(text) = serde_json::to_string(project) else {
        return RecoveryStoreResult {
            outcome: RecoveryStoreOutcome::NotStored,
            datasheet_cache_cleared: false,
        };
    };
    if text.len() > crate::pcbcraft_io_limit() {
        return RecoveryStoreResult {
            outcome: RecoveryStoreOutcome::TooLarge,
            datasheet_cache_cleared: false,
        };
    }
    let cache_snap = crate::browser::snapshot_datasheet_cache().ok();
    let cache_before = cache_snap.as_ref().map(|snap| snap.len()).unwrap_or(0);
    let _ = crate::browser::yield_storage_for_recovery(text.len());
    storage.set_string("recovery", text.clone());
    if storage.get_string("recovery").as_deref() != Some(text.as_str()) {
        let _ = crate::browser::clear_datasheet_cache();
        let _ = crate::browser::yield_storage_for_recovery(text.len());
        storage.set_string("recovery", text.clone());
    }
    let outcome = match storage.get_string("recovery") {
        Some(read) if read == text => RecoveryStoreOutcome::Stored,
        _ => {
            if let Some(snap) = cache_snap {
                let _ = crate::browser::restore_datasheet_cache(&snap);
            }
            RecoveryStoreOutcome::NotStored
        }
    };
    let cache_after = if outcome == RecoveryStoreOutcome::Stored {
        crate::browser::snapshot_datasheet_cache()
            .ok()
            .map(|snap| snap.len())
            .unwrap_or(0)
    } else {
        cache_before
    };
    RecoveryStoreResult {
        outcome,
        datasheet_cache_cleared: outcome == RecoveryStoreOutcome::Stored
            && cache_before > 0
            && cache_after < cache_before,
    }
}

/// Tell the library datasheet reader when recovery save removed cached PDF rows.
pub(crate) fn notify_datasheet_cache_cleared_for_recovery(app: &mut App, cleared: bool) {
    if cleared {
        app.datasheet.note_saved_copies_removed_for_recovery();
    }
}

fn recovery_store_warning_message(outcome: RecoveryStoreOutcome) -> String {
    match outcome {
        RecoveryStoreOutcome::Stored => String::new(),
        RecoveryStoreOutcome::TooLarge => t!("web.recovery.off.too_large"),
        RecoveryStoreOutcome::NotStored => t!("web.recovery.off.failed"),
    }
}

/// Remember recovery storage trouble for the top warning and speak once per outcome kind.
pub(crate) fn note_recovery_store_outcome(app: &mut App, outcome: RecoveryStoreOutcome) {
    if !app.browser {
        return;
    }
    match outcome {
        RecoveryStoreOutcome::Stored => {
            if let Some(prior) = app.browser_recovery_store_warning
                && app.message == recovery_store_warning_message(prior)
            {
                app.message.clear();
            }
            app.browser_recovery_store_warning = None;
        }
        _ => {
            if app.browser_recovery_store_warning == Some(outcome) {
                return;
            }
            app.browser_recovery_store_warning = Some(outcome);
            app.message = recovery_store_warning_message(outcome);
        }
    }
}

/// Session installed before the first frame: recovery snapshot or the demo board.
///
/// When Discard cleared storage and the person has not edited again, this returns the
/// demo board with parts, not an empty session.
///
/// # Rules
/// - Never panic; fall back to the sample board, then to an empty session.
///
/// # Dependencies
/// - crates/ui-egui/src/browser_recovery.rs (`recovery_project_from_storage`)
/// - crates/ui-egui/src/browser_recovery.rs (`demo_session`)
///
/// # Do not
/// - Read files from disk; the browser has none.
pub fn opening_session(storage: Option<&dyn eframe::Storage>) -> pcbcraft_engine::Session {
    if let Some(storage) = storage
        && let Some(project) = recovery_project_from_storage(storage)
    {
        let mut session = pcbcraft_engine::Session::default();
        if session.replace(project).is_ok() {
            return session;
        }
    }
    demo_session()
}

/// The session the demo opens with when nothing is stored yet.
pub fn demo_session() -> pcbcraft_engine::Session {
    pcbcraft_engine::Session::sample().unwrap_or_default()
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

/// Hide the recovery banner after the person opens or starts a different design.
pub(crate) fn clear_browser_recovery_banner_on_design_change(app: &mut App) {
    if app.browser {
        app.browser_recovery_banner = false;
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

    /// Top strip: recovery storage is off until the design fits or the store accepts a write.
    pub(crate) fn browser_recovery_store_warning_banner(&mut self, ui: &mut egui::Ui) {
        let Some(outcome) = self.browser_recovery_store_warning else {
            return;
        };
        let tokens = theme::Tokens::for_dark(self.preferences.dark);
        let band = theme::composite(tokens.gold_tint, tokens.ground);
        let text = recovery_store_warning_message(outcome);
        egui::Panel::top("browser-recovery-warning")
            .frame(
                egui::Frame::NONE
                    .fill(band)
                    .inner_margin(egui::Margin::symmetric(
                        theme::SPACE[2] as i8,
                        theme::SPACE[1] as i8,
                    )),
            )
            .show(ui, |ui| {
                ui.label(egui::RichText::new(text).strong());
            });
    }

    /// Blank design, hide the banner, and drop the stored copy on the next save.
    pub(crate) fn discard_browser_recovery(&mut self) {
        self.tool_call("new_design", json!({}));
        self.select(None);
        self.path = files_home::DEFAULT_PROJECT_PATH.into();
        self.saved_revision = None;
        self.browser_recovery_banner = false;
        self.browser_recovery_store_warning = None;
        self.browser_recovery_forget = true;
        self.browser_recovery_skip_store_at_revision = Some(self.revision);
        self.message = t!("web.recovery.discarded");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::Storage as _;
    use serde_json::Value;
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

    fn browser_app() -> App {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.browser = true;
        app.refresh();
        app
    }

    #[test]
    fn recovery_store_warning_is_announced_only_when_the_outcome_changes() -> Result<(), String> {
        let mut app = browser_app();
        note_recovery_store_outcome(&mut app, RecoveryStoreOutcome::NotStored);
        let first = app.message.clone();
        assert_eq!(
            app.browser_recovery_store_warning,
            Some(RecoveryStoreOutcome::NotStored)
        );
        note_recovery_store_outcome(&mut app, RecoveryStoreOutcome::NotStored);
        assert_eq!(app.message, first);
        note_recovery_store_outcome(&mut app, RecoveryStoreOutcome::TooLarge);
        assert_ne!(app.message, first);
        assert_eq!(
            app.browser_recovery_store_warning,
            Some(RecoveryStoreOutcome::TooLarge)
        );
        note_recovery_store_outcome(&mut app, RecoveryStoreOutcome::Stored);
        assert!(app.browser_recovery_store_warning.is_none());
        assert!(
            app.message.is_empty(),
            "a successful recovery store must clear the stale failure text in the status line"
        );
        Ok(())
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
            store_recovery(&mut storage, &project).outcome,
            RecoveryStoreOutcome::TooLarge,
            "a design over the IO limit must not be written to recovery storage"
        );
        assert!(
            storage.get_string("recovery").is_none(),
            "recovery storage stays empty for an oversized design"
        );
        Ok(())
    }

    fn browser_app_matching_recovery(storage: &MemoryStorage) -> Result<App, String> {
        let session = opening_session(Some(storage));
        let mut app = crate::e2e::support::create_app(
            pcbcraft_mcp::shared(session),
            Preferences::default(),
            None,
            None,
        );
        app.browser = true;
        apply_browser_recovery_banner(&mut app, Some(storage));
        app.refresh();
        Ok(app)
    }

    fn sample_with_marker_in_storage(storage: &mut MemoryStorage) -> Result<App, String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.browser = true;
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.tool_call(
            "component.add",
            json!({"kind":"resistor","position":{"x":40,"y":50}}),
        );
        eframe::App::save(&mut app, storage);
        browser_app_matching_recovery(storage)
    }

    #[test]
    fn assistant_new_design_hides_the_recovery_banner() -> Result<(), String> {
        let mut storage = MemoryStorage::default();
        let mut app = sample_with_marker_in_storage(&mut storage)?;
        assert!(
            app.browser_recovery_banner,
            "reload from recovery should turn the banner on"
        );
        app.preferences.assistant_mode = pcbcraft_assistant::Mode::All;
        let result = app.assistant_tool_call_for_tests("new_design", json!({}))?;
        if result.get("isError").and_then(Value::as_bool) == Some(true) {
            return Err(format!(
                "assistant new_design should succeed in a browser app: {result}"
            ));
        }
        assert!(
            !app.browser_recovery_banner,
            "assistant new_design should hide the recovery banner"
        );
        Ok(())
    }

    #[test]
    fn another_design_hides_the_recovery_banner() -> Result<(), String> {
        let mut storage = MemoryStorage::default();
        let mut app = sample_with_marker_in_storage(&mut storage)?;
        assert!(
            app.browser_recovery_banner,
            "reload from recovery should turn the banner on"
        );
        app.tool_call("sample_design", json!({}));
        assert!(
            !app.browser_recovery_banner,
            "starting another design should hide the banner"
        );
        app.tool_call("new_design", json!({}));
        assert!(
            !app.browser_recovery_banner,
            "a blank design should keep the banner off"
        );
        Ok(())
    }

    #[test]
    fn discard_then_save_leaves_no_recovery_copy() -> Result<(), String> {
        let mut storage = MemoryStorage::default();
        let mut app = sample_with_marker_in_storage(&mut storage)?;
        app.discard_browser_recovery();
        eframe::App::save(&mut app, &mut storage);
        assert!(
            recovery_project_from_storage(&storage).is_none(),
            "save after Discard with no edit must not put an empty design back into recovery"
        );
        assert!(
            !browser_recovery_banner_at_start(Some(&storage), &app.project),
            "a reload after Discard with no edit must not show the banner"
        );
        Ok(())
    }

    #[test]
    fn an_edit_after_discard_is_recovered() -> Result<(), String> {
        let mut storage = MemoryStorage::default();
        let mut app = sample_with_marker_in_storage(&mut storage)?;
        app.discard_browser_recovery();
        eframe::App::save(&mut app, &mut storage);
        assert!(
            recovery_project_from_storage(&storage).is_none(),
            "the first save after Discard should clear storage without writing the empty design"
        );
        app.tool_call(
            "component.add",
            json!({"kind":"resistor","position":{"x":12,"y":34}}),
        );
        eframe::App::save(&mut app, &mut storage);
        let stored = recovery_project_from_storage(&storage)
            .ok_or("an edit after Discard should be written to recovery storage on save")?;
        assert!(
            stored.components.iter().any(|c| {
                (c.position.x - 12.0).abs() < 0.01 && (c.position.y - 34.0).abs() < 0.01
            }),
            "recovery storage should hold the post-discard edit"
        );
        assert!(
            !stored
                .components
                .iter()
                .any(|c| (c.position.x - 40.0).abs() < 0.01),
            "recovery storage should not bring the discarded design back"
        );
        let opened = opening_session(Some(&storage));
        assert!(
            opened.project.components.iter().any(|c| {
                (c.position.x - 12.0).abs() < 0.01 && (c.position.y - 34.0).abs() < 0.01
            }),
            "opening_session should install the post-discard edit like the web entry point"
        );
        Ok(())
    }
}
