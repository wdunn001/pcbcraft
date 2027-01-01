//! Open, Save and Export through the project host instead of file paths.
//!
//! Context: the browser build has no disk, so File > Open picks a file with the
//! browser picker (or takes one dropped on the window), File > Save downloads the
//! design and an export downloads its files (several files become one zip). The
//! app never asks "am I in a browser": it asks `ProjectHost::takes_bytes`, so the
//! desktop provider keeps the path-based pages and the in-memory provider lets the
//! headless stories prove the same flow.
//!
//! # Rules
//! - Every action goes through `App::host`; nothing here reads or writes a path.
//! - A file that does not parse leaves the open design and its revision untouched.
//!
//! # Dependencies
//! - crates/mcp/src/project_host.rs (`ProjectHost`, `replace_session_from_open`)
//! - crates/io/src/lib.rs (`open_document`, `save_bytes`)
//! - crates/mcp/src/tool_files.rs (`write_tool_files`, reached through `pcbcraft_mcp`)
//! - crates/ui-egui/src/file_dialogs.rs (calls `webfs_export` from `export_output`)
//! - crates/ui-egui/src/files_home.rs (`State::loading_step`, `loading_view::show`)
//!
//! # Do not
//! - Branch on `App::browser` here; ask the host.
//! - Add a second open path: the picker, drag and drop all end in `webfs_open_bytes`.
use crate::{
    App, Tab, file_dialogs::DialogState, files_home::Page, fonts, library_drop, t, theme, ui_kit,
};
use pcbcraft_datasheet::{HayroRenderer, PageRenderer, gate};
use pcbcraft_io::OpenKind;
use pcbcraft_io::formats::{FormatSpec, Run};
use serde_json::json;
use std::sync::{Arc, Mutex};

/// Opacity of the full-window dim behind the drop card.
const DROP_DIM_ALPHA: u8 = 120;
/// Diameter of the icon disc inside the drop card, matching `ui_kit::empty_state`.
const DROP_DISC_SIZE: f32 = 40.0;

/// How long a requested file picker is waited on before polling stops, in seconds.
const PICK_WAIT_SECONDS: f64 = 120.0;
/// Step indices passed to `files_home::loading_view` while a design opens from bytes.
const DESIGN_OPEN_STEPS: usize = 4;

/// A design picked in the browser that opens one loading step per frame.
struct PendingDesignOpen {
    name: String,
    bytes: Vec<u8>,
    step: usize,
    kind: Option<OpenKind>,
    /// Design revision when the open was queued; a change abandons the open before replace.
    revision_at_queue: u64,
}

/// What the app remembers about a picker it asked the host to show.
#[derive(Default)]
pub(crate) struct State {
    /// Set when the user asked for a picker; the next frame starts the wait.
    requested: bool,
    /// Frame time after which the app stops polling for the picked file.
    until: Option<f64>,
    /// A design open split across frames so the loading view can paint between steps.
    pending_design: Option<PendingDesignOpen>,
    /// What the file being waited on is for.
    purpose: Purpose,
    /// Files dropped onto the window while waiting for async browser reads.
    dropped_inbox: Arc<Mutex<Vec<library_drop::Read>>>,
}

/// Where a picked file goes.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// Open it as the design (the picker and drag and drop).
    #[default]
    Design,
    /// Load it as a library collection.
    Library,
    /// Compare the open design against it.
    Baseline,
    /// Fill the Import window when it arrives.
    Import,
    /// Preview as a rule profile.
    RuleProfile,
    /// Read a part from this datasheet.
    PartSheet,
    /// Add a symbol or footprint file to the project library.
    LibraryPart,
}

impl App {
    /// Plug in the provider that picks, saves and exports files.
    ///
    /// Why: the browser shell gives the app its file picker and downloads, and the
    /// stories give it an in-memory provider; without a call the native provider stays.
    ///
    /// # Rules
    /// - Call once, right after `App::new`.
    ///
    /// # Dependencies
    /// - crates/mcp/src/project_host.rs (`ProjectHost`)
    ///
    /// # Do not
    /// - Swap the provider while a picker is open; the pick is lost.
    pub fn with_project_host(mut self, host: Box<dyn pcbcraft_mcp::ProjectHost>) -> Self {
        self.host = host;
        self
    }

    /// Open a URL in the user browser, for cloud sign-in and provider linking.
    pub fn with_cloud_open_url(mut self, open: crate::cloud::CloudOpenUrl) -> Self {
        self.cloud_open_url = Some(open);
        self
    }

    /// Ask the host for a file to open; false when the host leaves open to the Files page.
    ///
    /// # Rules
    /// - The file arrives on a later frame through `webfs_frame`.
    pub(crate) fn webfs_open(&mut self) -> bool {
        if !self.host.takes_bytes() {
            return false;
        }
        self.webfs_request(Purpose::Design);
        self.message = t!("webfs.pick_waiting");
        true
    }

    fn webfs_request(&mut self, purpose: Purpose) {
        self.host.request_open();
        self.webfs.requested = true;
        self.webfs.purpose = purpose;
    }

    fn webfs_request_types(&mut self, accept: &str, purpose: Purpose) {
        self.host.request_open_types(accept);
        self.webfs.requested = true;
        self.webfs.purpose = purpose;
    }

    /// Stop waiting for a baseline or library pick; a later pick opens as a design again.
    pub(crate) fn webfs_clear_pick_wait(&mut self) {
        self.webfs.requested = false;
        self.webfs.until = None;
        self.webfs.purpose = Purpose::Design;
    }

    /// Ask the host for the older design to compare against.
    ///
    /// # Rules
    /// - Only for hosts that move bytes; the file arrives on a later frame through `webfs_frame`.
    pub(crate) fn webfs_pick_baseline(&mut self) {
        self.webfs_request(Purpose::Baseline);
        self.message = t!("webfs.pick_waiting");
    }

    /// Ask the host for a library collection file; false when the host reads through paths.
    ///
    /// # Rules
    /// - The file arrives on a later frame through `webfs_frame` and goes to `library_load_text`.
    pub(crate) fn webfs_pick_library(&mut self) -> bool {
        if !self.host.takes_bytes() {
            return false;
        }
        self.webfs_request(Purpose::Library);
        true
    }

    /// Ask the host for a file the Import window brings in; it arrives in that window.
    pub(crate) fn webfs_pick_import(&mut self, accept: &str) {
        self.webfs_request_types(accept, Purpose::Import);
    }

    /// Ask the host for the datasheet a part is made from.
    pub(crate) fn webfs_pick_part_sheet(&mut self) {
        self.webfs_request_types(".pdf", Purpose::PartSheet);
    }

    /// Ask the host for a symbol or footprint file to add to the project library.
    pub(crate) fn webfs_pick_library_part(&mut self) {
        let endings: Vec<String> = library_drop::PART_EXTENSIONS
            .iter()
            .map(|e| format!(".{e}"))
            .collect();
        self.webfs_request_types(&endings.join(","), Purpose::LibraryPart);
    }

    /// Ask the host for a rule profile file; it is previewed when it arrives.
    pub(crate) fn webfs_pick_profile(&mut self) {
        self.webfs_request_types(".toml", Purpose::RuleProfile);
    }

    /// Per frame: collect a picked or dropped file from the host and open it.
    pub(crate) fn webfs_frame(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if !self.compare_open
            && matches!(self.webfs.purpose, Purpose::Baseline)
            && self.webfs.until.is_some()
        {
            self.webfs_clear_pick_wait();
        }
        if std::mem::take(&mut self.webfs.requested) {
            self.webfs.until = Some(now + PICK_WAIT_SECONDS);
        }
        let picked = self.host.pick_open();
        if let Some((name, bytes)) = picked {
            self.webfs.until = None;
            let import_open = self.import_window_open();
            match std::mem::take(&mut self.webfs.purpose) {
                Purpose::Import if import_open => self.import_take(name, bytes),
                Purpose::Import => self.message = t!("import.pick_after_close"),
                Purpose::Design if import_open => self.import_take(name, bytes),
                Purpose::Design => self.webfs_open_bytes(&name, &bytes, ctx),
                Purpose::PartSheet => self.part_draft_take_file(&name, bytes),
                Purpose::Library => self.library_load_text(&name, &bytes),
                Purpose::LibraryPart => self.import_library_file(&name, Ok(bytes)),
                Purpose::Baseline => self.webfs_compare_bytes(&name, &bytes),
                Purpose::RuleProfile => match String::from_utf8(bytes) {
                    Ok(text) => self.preview_profile(json!({ "text": text })),
                    Err(_) => self.message = t!("import.not_text", name = name),
                },
            }
        } else {
            self.webfs_tick_design_open(ctx);
            if self.webfs.until.is_some() && self.host.take_open_cancelled() {
                self.webfs_clear_pick_wait();
            }
        }
        if self.host.takes_bytes() {
            self.webfs_strip_dropped_pdfs(ctx);
            self.webfs_drop_frame(ctx);
        }
        if self.webfs.until.is_some_and(|until| now < until) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else if self.webfs.until.is_some() {
            self.webfs_clear_pick_wait();
        }
    }

    /// Compare the open design with a picked design file, leaving the design as it is.
    fn webfs_compare_bytes(&mut self, name: &str, bytes: &[u8]) {
        match pcbcraft_io::open_document(bytes, name) {
            Ok(pcbcraft_io::OpenKind::Project(baseline)) => self.compare_with(&baseline),
            Ok(_) => self.message = t!("webfs.not_a_design", name = name),
            Err(e) => self.message = t!("webfs.open_failed", name = name, reason = e),
        }
    }

    /// Pull PDF drops out of egui's list so the library aside does not also claim them.
    fn webfs_strip_dropped_pdfs(&mut self, ctx: &egui::Context) {
        if self.import_window_open() || self.part_draft.open.is_some() {
            return;
        }
        let dropped = ctx.input_mut(|i| {
            let mut taken = Vec::new();
            i.raw.dropped_files.retain(|file| {
                let name = library_drop::dropped_file_name(file);
                if name.to_ascii_lowercase().ends_with(".pdf") {
                    taken.push(file.clone());
                    false
                } else {
                    true
                }
            });
            taken
        });
        let inbox = Arc::clone(&self.webfs.dropped_inbox);
        for file in dropped {
            library_drop::read(file, Arc::clone(&inbox), ctx.clone());
        }
    }

    /// Read files dropped on the browser window and open designs or PDFs from bytes.
    fn webfs_drop_frame(&mut self, ctx: &egui::Context) {
        // An open Import window takes dropped files itself.
        let import_open = self.import_window_open() || self.part_draft.open.is_some();
        let library_active = self.library_drop_active(ctx);
        let show_overlay = ctx.input(|i| {
            !import_open
                && !i.raw.hovered_files.is_empty()
                && !(library_active
                    && i.raw.hovered_files.iter().all(|f| {
                        f.path
                            .as_ref()
                            .and_then(|p| p.to_str())
                            .is_some_and(library_drop::is_library_file)
                    }))
        });
        if show_overlay {
            Self::webfs_drop_overlay(ctx, library_active);
        }
        if !import_open && ctx.current_pass_index() == 0 {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            for file in dropped {
                let name = library_drop::dropped_file_name(&file);
                if !webfs_window_drop_queues_read(&name, library_active) {
                    continue;
                }
                library_drop::read(file, self.webfs.dropped_inbox.clone(), ctx.clone());
            }
        }
        let ready = self
            .webfs
            .dropped_inbox
            .lock()
            .map(|mut inbox| std::mem::take(&mut *inbox))
            .unwrap_or_default();
        for (name, bytes) in ready {
            match bytes {
                Ok(bytes) => self.webfs_open_bytes(&name, &bytes, ctx),
                Err(why) => {
                    self.message = t!("webfs.open_failed", name = name, reason = why);
                }
            }
        }
    }

    /// Paint a non-interactive foreground overlay while a file is dragged over the window.
    fn webfs_drop_overlay(ctx: &egui::Context, library_active: bool) {
        let t = theme::tokens(ctx);
        let hint = if library_active {
            t!("webfs.drop.hint.with_library")
        } else {
            t!("webfs.drop.hint")
        };
        let screen = ctx.content_rect();
        let dim_painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("webfs-drop-overlay"),
        ));
        dim_painter.rect_filled(screen, 0.0, egui::Color32::from_black_alpha(DROP_DIM_ALPHA));
        egui::Area::new(egui::Id::new("webfs-drop-card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(t.panel)
                    .stroke(egui::Stroke::new(theme::FOCUS_STROKE, t.copper))
                    .corner_radius(theme::RADIUS_CARD)
                    .inner_margin(egui::Margin::same(theme::SPACE[4] as i8))
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                            let (disc, _) = ui.allocate_exact_size(
                                egui::Vec2::splat(DROP_DISC_SIZE),
                                egui::Sense::hover(),
                            );
                            ui.painter().circle_filled(
                                disc.center(),
                                DROP_DISC_SIZE / 2.0,
                                t.copper_tint,
                            );
                            let icon_r = ui_kit::icons::icon_rect(egui::Rect::from_center_size(
                                disc.center(),
                                egui::Vec2::splat(ui_kit::icons::ICON_SIZE),
                            ));
                            (ui_kit::icons::UPLOAD.0)(ui.painter(), icon_r, t.copper);
                            ui.add_space(theme::SPACE[1]);
                            ui.label(fonts::strong(t!("webfs.drop.title")).color(t.text));
                            ui.label(fonts::text(fonts::Role::Body, hint).color(t.muted));
                        });
                    });
            });
    }

    /// Open a design or PDF from bytes, the one path the picker and drag and drop share.
    pub(crate) fn webfs_open_bytes(&mut self, name: &str, bytes: &[u8], ctx: &egui::Context) {
        if name.to_ascii_lowercase().ends_with(".pdf") {
            let attach_url = if self.host.takes_bytes() && self.library_link_out_on_screen() {
                self.datasheet
                    .http_source_for_cache_attach()
                    .map(str::to_owned)
            } else {
                None
            };
            if let Some(url) = attach_url {
                if let Err(reason) = gate::validate_pdf_bytes(bytes) {
                    self.message = t!("webfs.open_failed", name = name, reason = reason);
                    return;
                }
                match HayroRenderer.open(bytes) {
                    Ok(_) => {
                        self.open_library_sources();
                        self.library.editor.mode = 1;
                        let recovery_chars = serde_json::to_string(&self.project)
                            .map(|text| text.len())
                            .unwrap_or(0);
                        match crate::browser::store_pdf(
                            bytes.to_vec(),
                            Some(url.as_str()),
                            recovery_chars,
                        ) {
                            Ok(()) => {
                                self.datasheet.open_source(ctx, url);
                                self.message = t!("webfs.datasheet_attached");
                            }
                            Err(err) => {
                                let reason = crate::browser::browser_cache_message(&err);
                                if let Err(e) = self.datasheet.open_attached_bytes(&url, bytes) {
                                    self.message = t!("webfs.open_failed", name = name, reason = e);
                                } else {
                                    self.message =
                                        t!("webfs.datasheet_open_not_saved", reason = reason);
                                }
                            }
                        }
                    }
                    Err(e) => {
                        self.message = t!("webfs.open_failed", name = name, reason = e.to_string());
                    }
                }
                return;
            }
            if let Err(reason) = gate::validate_pdf_bytes(bytes) {
                self.message = t!("webfs.open_failed", name = name, reason = reason);
                return;
            }
            let failure = self
                .datasheet_pane
                .open_bytes(name.to_owned(), bytes.to_vec(), ctx);
            if !failure.is_empty() {
                self.message = t!("webfs.open_failed", name = name, reason = failure);
                return;
            }
            self.message = t!("webfs.pdf_opened", name = name);
            return;
        }
        self.webfs_queue_design_open(name, bytes.to_vec(), ctx);
    }

    /// Cancel any in-flight open and queue a design to open across `DESIGN_OPEN_STEPS` frames.
    fn webfs_queue_design_open(&mut self, name: &str, bytes: Vec<u8>, ctx: &egui::Context) {
        self.webfs.pending_design = Some(PendingDesignOpen {
            name: name.to_owned(),
            bytes,
            step: 0,
            kind: None,
            revision_at_queue: self.revision,
        });
        self.files_home.loading_step = Some((0, DESIGN_OPEN_STEPS));
        self.files_home.error.clear();
        self.home_open = false;
        self.show_files(Page::Home);
        ctx.request_repaint();
    }

    /// Run one design-open step when no new file arrived this frame.
    fn webfs_tick_design_open(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.webfs.pending_design.take() else {
            return;
        };
        let name = pending.name.clone();
        let mut finished = false;
        let mut failed = false;

        match pending.step {
            0 => pending.step = 1,
            1 => match pcbcraft_io::open_document(&pending.bytes, &name) {
                Ok(kind) => {
                    if matches!(kind, OpenKind::Project(_)) {
                        pending.kind = Some(kind);
                        pending.step = 2;
                    } else {
                        self.message = t!("webfs.not_a_design", name = name);
                        failed = true;
                    }
                }
                Err(e) => {
                    self.message = t!("webfs.open_failed", name = name, reason = e);
                    failed = true;
                }
            },
            2 => {
                if pending.kind.is_none() {
                    let reason = t!("webfs.missing_parsed_design");
                    self.message = t!("webfs.open_failed", name = name, reason = reason);
                    failed = true;
                } else {
                    pending.step = 3;
                }
            }
            3 => {
                if self.revision != pending.revision_at_queue {
                    let reason = t!("webfs.open_design_changed_during_load");
                    self.message = t!("webfs.open_failed", name = name, reason = reason);
                    failed = true;
                } else {
                    match pending.kind.take() {
                        Some(kind) => {
                            if let Err(e) =
                                pcbcraft_mcp::replace_session_from_open(&self.session, kind)
                            {
                                self.message = t!("webfs.open_failed", name = name, reason = e);
                                failed = true;
                            } else {
                                self.refresh();
                                self.select(None);
                                self.path = name.clone();
                                self.saved_revision = Some(self.revision);
                                self.cloud_document_replaced();
                                self.assistant_design_opened("open");
                                self.needs_fit = true;
                                self.files_home.error.clear();
                                self.change_tab(Tab::Schematic);
                                self.home_open = false;
                                self.message = t!("webfs.opened", name = name);
                                self.note_reroute();
                                finished = true;
                            }
                        }
                        None => {
                            let reason = t!("webfs.missing_parsed_design");
                            self.message = t!("webfs.open_failed", name = name, reason = reason);
                            failed = true;
                        }
                    }
                }
            }
            _ => {
                let reason = t!("webfs.unexpected_open_step");
                self.message = t!("webfs.open_failed", name = name, reason = reason);
                failed = true;
            }
        }

        if finished || failed {
            self.webfs.pending_design = None;
            self.files_home.loading_step = None;
        } else {
            self.files_home.loading_step = Some((pending.step, DESIGN_OPEN_STEPS));
            self.webfs.pending_design = Some(pending);
            ctx.request_repaint();
        }
    }

    /// Hand the design to the host as a download; false when the host saves through paths.
    pub(crate) fn webfs_save(&mut self) -> bool {
        if crate::cloud::available(self) && crate::cloud::has_target(self) {
            // A refused cloud save is reported; it never turns into a local write.
            if let Err(why) = crate::cloud::save(self) {
                self.message = why;
            }
            return true;
        }
        if !self.host.takes_bytes() {
            return false;
        }
        let name = self.webfs_download_name();
        let bytes = match pcbcraft_io::save_bytes(&self.project) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.message = t!("webfs.save_failed", reason = e);
                return true;
            }
        };
        match self.host.save_download(&name, &bytes) {
            Ok(()) => {
                self.saved_revision = Some(self.revision);
                self.message = t!("status.done.save", file = name);
            }
            Err(e) => self.message = t!("webfs.save_failed", reason = e),
        }
        true
    }

    /// The suggested file name: the open file's stem, or the design name, plus `.pcbcraft`.
    fn webfs_download_name(&self) -> String {
        let stem = std::path::Path::new(&self.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("design");
        format!("{stem}.pcbcraft")
    }

    /// Export the chosen format through the host; true when it was handed over.
    ///
    /// # Rules
    /// - One file downloads as itself, several files download as one zip.
    /// - A format with no byte writer says so and writes nothing.
    pub(crate) fn webfs_export(&mut self, f: &FormatSpec, d: &DialogState) -> bool {
        let stem = std::path::Path::new(&self.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("design")
            .to_owned();
        let files = if f.id == "bom" {
            let o = crate::bom_export::Options::from_values(&self.project, &d.values, &d.only);
            crate::bom_export::table(&self.project, &o).map(|table| {
                let text = crate::bom_export::render(&table, &o.file_type);
                vec![(crate::bom_export::file_name(&o), text.into_bytes())]
            })
        } else {
            match f.export {
                Some(Run::Engine("gerber.files")) => {
                    pcbcraft_mcp::write_tool_files(&self.session, "gerber.export", &json!({}))
                }
                Some(Run::Tool("export")) => {
                    let ext = f.extensions.first().copied().unwrap_or("png");
                    let picture = f.id == "picture";
                    let mut params = json!({
                        "path": format!("{stem}.{ext}"),
                        "format": if picture { "png" } else { "kicad_pcb" },
                    });
                    if picture {
                        params["view"] = json!(d.values.get("View").map_or("pcb", String::as_str));
                    }
                    pcbcraft_mcp::write_tool_files(&self.session, "export", &params)
                }
                _ => Err(t!("webfs.export_unavailable", format = f.label)),
            }
        };
        let files = match files {
            Ok(files) if !files.is_empty() => files,
            Ok(_) => {
                self.message = t!("webfs.export_unavailable", format = f.label);
                return false;
            }
            Err(e) => {
                self.message = e;
                return false;
            }
        };
        let handed = if let [(name, bytes)] = files.as_slice() {
            self.host.save_download(name, bytes)
        } else {
            self.host.save_zip(&format!("{stem}-{}.zip", f.id), &files)
        };
        match handed {
            Ok(()) => {
                self.message = t!("webfs.exported", format = f.label);
                true
            }
            Err(e) => {
                self.message = e;
                false
            }
        }
    }
}

/// True when the window drop handler should queue a file for read on the first pass.
fn webfs_window_drop_queues_read(name: &str, library_active: bool) -> bool {
    if name.to_ascii_lowercase().ends_with(".pdf") {
        return false;
    }
    !(library_active && library_drop::is_library_file(name))
}

#[cfg(test)]
mod window_drop_tests {
    use super::*;

    #[test]
    fn the_window_drop_handler_skips_pdfs() {
        assert!(
            !webfs_window_drop_queues_read("sheet.pdf", false),
            "PDF drops are left for webfs_strip_dropped_pdfs and webfs_open_bytes"
        );
        assert!(
            webfs_window_drop_queues_read("design.pcbcraft", false),
            "non-PDF drops are still queued for read"
        );
    }
}
