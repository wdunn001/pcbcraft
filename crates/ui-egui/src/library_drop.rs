//! "Add downloaded file": some sites forbid automated access, so the person
//! downloads a symbol or footprint file and drops it on the Library aside.
//!
//! Local rules:
//! - No provider is named and none is contacted.
//! - Files are read as text and sent to the engine import commands, so desktop
//!   and browser share one path: a browser has no file path to hand over.
//! - The typed licence note travels with the import as one undoable step.
//!
//! Dependencies: `crates/engine/src/authoring.rs`
//! (`library.import_symbol_file`, `library.import_footprint_file`).
use super::*;
use std::sync::{Arc, Mutex};

/// One dropped file after reading: its name and contents, or why it failed.
pub(crate) type Read = (String, Result<Vec<u8>, String>);

/// What the drop area keeps between frames.
#[derive(Default)]
pub(crate) struct DropState {
    /// The licence note as typed; the default note until the person edits it.
    note: Option<String>,
    inbox: Arc<Mutex<Vec<Read>>>,
}

/// The import command for a file name, or `None` when it is no library file.
fn import_command(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".kicad_sym") {
        Some("library.import_symbol_file")
    } else if lower.ends_with(".kicad_mod") {
        Some("library.import_footprint_file")
    } else {
        None
    }
}

/// True when the file name is a symbol or footprint library file for the aside drop area.
pub(crate) fn is_library_file(name: &str) -> bool {
    import_command(name).is_some()
}

/// Best-effort file name for a dropped handle.
pub(crate) fn dropped_file_name(file: &egui::DroppedFileHandle) -> String {
    file.path().file_name().map_or_else(
        || file.path().display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Read a dropped file into the inbox; a browser read finishes later.
pub(crate) fn read(
    file: egui::DroppedFileHandle,
    inbox: Arc<Mutex<Vec<Read>>>,
    ctx: egui::Context,
) {
    let name = dropped_file_name(&file);
    let done = move |bytes: Result<Vec<u8>, String>| {
        if let Ok(mut inbox) = inbox.lock() {
            inbox.push((name, bytes));
        }
        ctx.request_repaint();
    };
    #[cfg(not(target_arch = "wasm32"))]
    done(file.bytes());
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move { done(file.bytes_async().await) });
}

impl App {
    /// The collapsible drop area of the Library aside. Files dropped while the
    /// aside shows are imported, open or not.
    pub(crate) fn dock_file_drop(&mut self, ui: &mut egui::Ui) {
        let (dropped, hovering) =
            ui.input(|i| (i.raw.dropped_files.clone(), !i.raw.hovered_files.is_empty()));
        let host_takes_bytes = self.host.takes_bytes();
        // An open Import window takes dropped files itself.
        for file in dropped.into_iter().filter(|_| !self.import_window_open()) {
            if host_takes_bytes && !is_library_file(&dropped_file_name(&file)) {
                continue;
            }
            read(file, self.dock.drop.inbox.clone(), ui.ctx().clone());
        }
        let default_note = t!("library.drop.default_note");
        egui::CollapsingHeader::new(t!("library.drop.title"))
            .id_salt("library-file-drop")
            .open(hovering.then_some(true))
            .show(ui, |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(t!("library.drop.hint")).wrap());
                        ui.add_space(6.0);
                        ui.label(t!("library.drop.note"));
                        let note = self
                            .dock
                            .drop
                            .note
                            .get_or_insert_with(|| default_note.to_string());
                        let field = ui
                            .add(
                                crate::targets::text_field(note)
                                    .char_limit(250)
                                    .desired_width(f32::INFINITY),
                            )
                            .on_hover_text(t!("library.drop.note.tip"));
                        let enabled = field.enabled();
                        field.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::TextEdit,
                                enabled,
                                t!("library.drop.note"),
                            )
                        });
                    });
            })
            .header_response
            .on_hover_text(t!("library.drop.title.tip"));
        ui.add_space(4.0);
        let files = match self.dock.drop.inbox.lock() {
            Ok(mut inbox) => std::mem::take(&mut *inbox),
            Err(_) => return,
        };
        for (name, bytes) in files {
            self.import_dropped(&name, bytes);
        }
    }

    fn import_dropped(&mut self, name: &str, bytes: Result<Vec<u8>, String>) {
        let Some(command) = import_command(name) else {
            self.message = t!("library.drop.not_library", file = name);
            return;
        };
        let text = bytes.and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()));
        let text = match text {
            Ok(text) => text,
            Err(why) => {
                self.message = t!("library.drop.unreadable", file = name, why = why);
                return;
            }
        };
        let mut params = json!({ "text": text });
        let note = self.dock.drop.note.as_deref().map(str::trim);
        let note = match note {
            Some(note) => note.to_owned(),
            None => t!("library.drop.default_note").to_string(),
        };
        if !note.is_empty() {
            params["notice"] = json!(note);
        }
        let before = self.revision;
        self.run(command, params);
        if self.revision != before {
            self.message = t!("library.dock.added", name = name);
        }
    }
}
