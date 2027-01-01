//! Adding a symbol or footprint file to the project library: the Import symbol/footprint file
//! button and its dialog, and files dropped on the Library tab or parts list.
//!
//! Local rules:
//! - No provider is named and none is contacted.
//! - File contents are sent to the engine import commands, so desktop and browser
//!   share one path: a browser has no file path to hand over. `.SchLib` and `.PcbLib`
//!   files are binary and travel as base64.
//! - What the engine left out of a binary file is shown with the result.
//! - The typed licence note travels with the import as one undoable step.
//!
//! Dependencies: `crates/engine/src/authoring.rs`
//! (`library.import_symbol_file`, `library.import_footprint_file`, `library.import_part_model`).
use super::*;
use base64::Engine as _;
use std::sync::{Arc, Mutex};

/// One dropped file after reading: its name and contents, or why it failed.
pub(crate) type Read = (String, Result<Vec<u8>, String>);

/// What the import dialog and the drop keep between frames.
#[derive(Default)]
pub(crate) struct DropState {
    /// True while the import dialog shows.
    pub(crate) open: bool,
    /// The licence note as typed; the default note until the person edits it.
    note: Option<String>,
    inbox: Arc<Mutex<Vec<Read>>>,
}

/// Endings of the binary library files, in lower case.
const BINARY_SYMBOLS: &str = ".schlib";
const BINARY_FOOTPRINTS: &str = ".pcblib";
const PART_MODEL: &str = ".xml";

/// Endings the library import chooser offers.
pub(crate) const PART_EXTENSIONS: &[&str] = &["kicad_sym", "kicad_mod", "schlib", "pcblib", "xml"];

/// True when the file name is a binary symbol or footprint library.
pub(crate) fn is_binary_library_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(BINARY_SYMBOLS) || lower.ends_with(BINARY_FOOTPRINTS)
}

/// True for imports that list what the file left out: binary libraries and PartModel files.
pub(crate) fn is_noted_library_file(name: &str) -> bool {
    is_binary_library_file(name) || name.to_ascii_lowercase().ends_with(PART_MODEL)
}

/// The import command for a file name, or `None` when it is no library file.
fn import_command(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".kicad_sym") || lower.ends_with(BINARY_SYMBOLS) {
        Some("library.import_symbol_file")
    } else if lower.ends_with(".kicad_mod") || lower.ends_with(BINARY_FOOTPRINTS) {
        Some("library.import_footprint_file")
    } else if lower.ends_with(PART_MODEL) {
        Some("library.import_part_model")
    } else if lower.ends_with(".zip") && !lower.ends_with(".pcbcraft.zip") {
        Some("library.import_part_archive")
    } else {
        None
    }
}

/// True when the file name is a symbol file, a footprint file, a PartModel file, or a part archive.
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
    /// The toolbar button that opens the import dialog.
    pub(crate) fn library_import_button(&mut self, ui: &mut egui::Ui) {
        if ui_kit::button::secondary_button(
            ui,
            None,
            &t!("library.drop.button"),
            &t!("library.drop.button.tip"),
            ui_kit::button::Size::Normal,
            true,
        )
        .clicked()
        {
            self.dock.drop.open = true;
        }
    }

    /// The import dialog: what happens, the licence note and Choose file.
    ///
    /// # Rules
    /// - Escape, Cancel and the close button close it and keep the note.
    pub(crate) fn library_import_window(&mut self, ctx: &egui::Context) {
        if !self.dock.drop.open {
            return;
        }
        let mut open = true;
        let (mut choose, mut cancel, mut escaped) = (false, false, false);
        egui::Window::new(t!("library.drop.title"))
            .id(egui::Id::new("library-file-import"))
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                escaped = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                ui.set_width(400.0_f32.min(ui.ctx().content_rect().width() - 48.0));
                ui.add(egui::Label::new(t!("library.drop.hint")).wrap());
                ui.add_space(6.0);
                ui.label(t!("library.drop.note"));
                let note = self
                    .dock
                    .drop
                    .note
                    .get_or_insert_with(|| t!("library.drop.default_note"));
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
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    choose = ui_kit::button::primary_button(
                        ui,
                        None,
                        &t!("library.drop.choose"),
                        &t!("library.drop.choose.tip"),
                        ui_kit::button::Size::Normal,
                        true,
                    )
                    .clicked();
                    cancel = ui_kit::button::secondary_button(
                        ui,
                        None,
                        &t!("chooser.cancel"),
                        &t!("chooser.cancel.tip"),
                        ui_kit::button::Size::Normal,
                        true,
                    )
                    .clicked();
                });
            });
        if choose {
            if self.host.takes_bytes() {
                self.webfs_pick_library_part();
            } else {
                self.open_chooser(crate::path_chooser::Purpose::LibraryPart);
            }
        }
        self.dock.drop.open = open && !choose && !cancel && !escaped;
    }

    /// True when a dropped symbol or footprint file is added to the library: anywhere on the
    /// Library tab, and beside a drawing while the parts list shows.
    pub(crate) fn library_drop_active(&mut self, ctx: &egui::Context) -> bool {
        if self.home_open {
            return false;
        }
        if self.tab == Tab::Library {
            return true;
        }
        let has_library = self
            .workspace()
            .left_tabs()
            .iter()
            .any(|t| t.id == "library");
        !Self::narrow_window(ctx) && has_library && self.region().left_tab == "library"
    }

    /// Once a frame: add files dropped on the Library tab or the parts list.
    pub(crate) fn library_drop_frame(&mut self, ctx: &egui::Context) {
        // An open Import window takes dropped files itself.
        if ctx.current_pass_index() == 0
            && !self.import_window_open()
            && !self.assistant_drop_here(ctx)
            && self.library_drop_active(ctx)
        {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            let host_takes_bytes = self.host.takes_bytes();
            for file in dropped {
                if host_takes_bytes && !is_library_file(&dropped_file_name(&file)) {
                    continue;
                }
                read(file, self.dock.drop.inbox.clone(), ctx.clone());
            }
        }
        let files = match self.dock.drop.inbox.lock() {
            Ok(mut inbox) => std::mem::take(&mut *inbox),
            Err(_) => return,
        };
        for (name, bytes) in files {
            self.import_library_file(&name, bytes);
        }
    }

    /// Add the file the chooser picked.
    pub(crate) fn import_library_path(&mut self, path: &str) {
        let name = std::path::Path::new(path)
            .file_name()
            .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = std::fs::read(path).map_err(|e| e.to_string());
        #[cfg(target_arch = "wasm32")]
        let bytes = Err(t!("library.drop.not_library", file = name));
        self.import_library_file(&name, bytes);
    }

    /// Send one file's text to the engine import command for its kind.
    pub(crate) fn import_library_file(&mut self, name: &str, bytes: Result<Vec<u8>, String>) {
        let Some(command) = import_command(name) else {
            self.message = t!("library.drop.not_library", file = name);
            return;
        };
        let note = match self.dock.drop.note.as_deref().map(str::trim) {
            Some(note) => note.to_owned(),
            None => t!("library.drop.default_note").to_string(),
        };
        if command == "library.import_part_archive" {
            match bytes {
                Ok(bytes) => {
                    let _ = self.import_part_archive(name, &bytes, Some(&note));
                }
                Err(why) => {
                    self.message = t!("library.drop.unreadable", file = name, why = why);
                }
            }
            return;
        }
        let bytes = match bytes {
            Ok(bytes) if is_noted_library_file(name) => {
                self.import_binary_library(name, &bytes, Some(&note));
                return;
            }
            other => other,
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
        if !note.is_empty() {
            params["notice"] = json!(note);
        }
        let before = self.revision;
        self.run(command, params);
        if self.revision != before {
            self.message = t!("library.dock.added", name = name);
        }
    }

    /// Add the binary library file at `path`; true when it was added.
    pub(crate) fn import_binary_library_path(&mut self, path: &str) -> bool {
        let name = std::path::Path::new(path)
            .file_name()
            .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
        match pcbcraft_io::read_bytes(std::path::Path::new(path)) {
            Ok(bytes) => self.import_binary_library(&name, &bytes, None),
            Err(why) => {
                self.message = t!("library.drop.unreadable", file = name, why = why);
                false
            }
        }
    }

    /// Add the symbols or footprints of a binary library file; true when they were added.
    ///
    /// # Rules
    /// - The message names what was left out, so nothing goes missing unnoticed.
    ///
    /// # Dependencies
    /// - crates/engine/src/library_binary.rs
    pub(crate) fn import_binary_library(
        &mut self,
        name: &str,
        bytes: &[u8],
        licence_note: Option<&str>,
    ) -> bool {
        let Some(command) = import_command(name) else {
            self.message = t!("library.drop.not_library", file = name);
            return false;
        };
        let mut params = json!({ "data": base64::engine::general_purpose::STANDARD.encode(bytes) });
        if let Some(note) = licence_note.filter(|n| !n.is_empty()) {
            params["notice"] = json!(note);
        }
        let result = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run.session_unavailable"))
            .and_then(|mut s| {
                s.execute(command, params, Some(self.revision))
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(answer) => {
                self.refresh();
                let notes: Vec<&str> = answer
                    .pointer("/result/notes")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                self.message = t!("library.dock.added", name = name);
                if let Some(first) = notes.first() {
                    self.message.push(' ');
                    self.message.push_str(first);
                }
                if notes.len() > 1 {
                    self.message.push(' ');
                    self.message
                        .push_str(&t!("library.drop.more_notes", count = notes.len() - 1));
                }
                true
            }
            Err(why) => {
                self.message = t!("library.drop.unreadable", file = name, why = why);
                false
            }
        }
    }
}
