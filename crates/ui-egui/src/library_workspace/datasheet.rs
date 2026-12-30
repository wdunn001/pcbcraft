//! The Datasheet page: the datasheet link, the key details and PDF readers with search,
//! selectable text and a spoken description of the page.
//!
//! Context: issues #695, #713 and #364. Each open part keeps its own reader state (up to
//! eight). Two or three readers can show side by side with optional linked page scrolling.
//! The reader draws one page at a time, steps through pages, finds words across the whole
//! file, lets a person drag over text and copy it, and says plainly when a page has no text.
//!
//! Local rules: nothing is fetched and no file is read while painting. A PDF opens only when
//! the person presses Read here on a local PDF address, or from bytes handed to `open`. With
//! no document the page shows the link and the details only. Linked page index follows the
//! prev and next controls only; search hits and value jumps do not move the other readers.
//!
//! # Dependencies
//! - crates/datasheet/src/lib.rs (`Document`, `DocSearch`, `Selection`, `char_at_point`,
//!   `selected_text`, `page_has_text`, `plain_text`)
//! - crates/ui-egui/src/library_workspace/overview.rs (`key_parameters`, `value_row`)
//! - crates/ui-egui/src/ui_kit/button.rs (`secondary_button`)
//! - crates/ui-egui/src/ui_kit/card.rs (`card`)
//! - crates/ui-egui/src/theme.rs (`Tokens`, `SPACE`)
//! - crates/text/strings/en.json for `libws.ds.*`
//!
//! # Do not
//! - Download, read or cache a PDF from a frame.
//! - Put a raw colour or font size here; use the theme tokens and the font roles.
use std::collections::HashMap;

use pcbcraft_datasheet::{
    CharBox, DocSearch, Document, Selection, char_at_point, page_has_text, plain_text,
    selected_text,
};

use super::datasheet_values::{ValuesCache, target};
use super::overview::{key_parameters, value_row};
use super::*;
use crate::a11y::{self, Named};
use crate::ui_kit::card::card;

/// Resolution a page is drawn at, in dots per inch.
const PAGE_DPI: f32 = 120.0;
/// How many page pictures stay in memory.
const TEXTURE_KEEP: usize = 6;
/// Longest search text, in characters.
const SEARCH_MAX: usize = 128;
/// Width of the search box.
const SEARCH_WIDTH: f32 = 180.0;
/// Most part readers with cached textures at once.
pub(crate) const MAX_READERS: usize = 8;

/// One reader slot per open part, with split view and linked page controls.
#[derive(Default)]
pub(crate) struct ReaderBank {
    slots: HashMap<String, ViewerState>,
    order: Vec<String>,
    pub(crate) focus: String,
    /// How many parts to show side by side on the Datasheet page: 1, 2 or 3.
    pub(crate) split: usize,
    /// When true, changing the page in one split column moves the others too.
    pub(crate) linked_pages: bool,
}

impl ReaderBank {
    /// The reader slot for `key`, creating or touching it without changing focus.
    pub(crate) fn slot(&mut self, key: &str) -> &mut ViewerState {
        if !self.slots.contains_key(key) {
            while self.slots.len() >= MAX_READERS {
                let Some(old) = self.order.first().cloned() else {
                    break;
                };
                self.forget(&old);
            }
            self.order.push(key.to_owned());
        } else {
            self.order.retain(|k| k != key);
            self.order.push(key.to_owned());
        }
        let state = self.slots.entry(key.to_owned()).or_default();
        state.texture_scope = key.to_owned();
        state
    }

    /// Marks `key` as the reader that handled the last control click.
    pub(crate) fn focus_part(&mut self, key: &str) {
        if self.slots.contains_key(key) {
            self.focus = key.to_owned();
        }
    }

    /// Drop a part reader and its textures.
    pub(crate) fn forget(&mut self, key: &str) {
        if let Some(mut v) = self.slots.remove(key) {
            v.close();
        }
        self.order.retain(|k| k != key);
        if self.focus == key {
            self.focus = self.order.last().cloned().unwrap_or_default();
        }
    }

    /// Page pictures held across every open reader.
    #[cfg(test)]
    pub(crate) fn texture_total(&self) -> usize {
        self.slots.values().map(|v| v.texture_count()).sum()
    }

    #[cfg(test)]
    pub(crate) fn holds_reader(&self, key: &str) -> bool {
        self.slots.contains_key(key)
    }

    #[cfg(test)]
    pub(crate) fn texture_count_for(&self, key: &str) -> usize {
        self.slots.get(key).map(|v| v.texture_count()).unwrap_or(0)
    }

    #[cfg(test)]
    pub(crate) fn single(&self) -> Result<&ViewerState, String> {
        self.slots
            .get(&self.focus)
            .or_else(|| self.slots.values().next())
            .ok_or_else(|| "library datasheet stories open one reader at a time".into())
    }

    /// Move every reader in `keys` to `page` when linked pages is on.
    pub(crate) fn link_page(&mut self, source: &str, page: usize, keys: &[String]) {
        if let Some(v) = self.slots.get_mut(source) {
            v.go_to(page);
        }
        if !self.linked_pages {
            return;
        }
        for key in keys {
            if key != source
                && let Some(v) = self.slots.get_mut(key)
            {
                v.go_to(page);
            }
        }
    }
}

/// The reader: the open document, the page on show and everything cached for it.
pub(crate) struct ViewerState {
    /// The open document, when there is one.
    pub(crate) doc: Option<Document>,
    /// The datasheet address the document was read from; another address closes it.
    pub(crate) owner: String,
    /// The page on show, counted from zero.
    pub(crate) page: usize,
    /// The words typed in the search box.
    pub(crate) query: String,
    /// The last search result.
    pub(crate) search: DocSearch,
    /// True once a search ran for the words in the box.
    pub(crate) searched: bool,
    /// Text layers read so far, by page.
    pub(crate) layers: HashMap<usize, Vec<CharBox>>,
    /// Page pictures drawn so far, by page; `None` marks a page that would not draw.
    pub(crate) textures: HashMap<usize, Option<egui::TextureHandle>>,
    /// The dragged-over text: the page it is on and the span.
    pub(crate) selection: Option<(usize, Selection)>,
    /// What went wrong last, in the reader's own words.
    pub(crate) error: Option<String>,
    /// The values read from the datasheet, decoded from the project's extraction files.
    pub(crate) values: ValuesCache,
    /// Page zoom relative to the default fit-to-width scale.
    pub(crate) zoom: f32,
    /// Disambiguates egui texture names when several readers share a page index.
    texture_scope: String,
    /// Set when the person steps to another page; the bank may link other readers.
    pending_page: Option<usize>,
}

impl Default for ViewerState {
    fn default() -> Self {
        Self {
            doc: None,
            owner: String::new(),
            page: 0,
            query: String::new(),
            search: DocSearch::default(),
            searched: false,
            layers: HashMap::new(),
            textures: HashMap::new(),
            selection: None,
            error: None,
            values: ValuesCache::default(),
            zoom: 1.0,
            texture_scope: String::new(),
            pending_page: None,
        }
    }
}

impl ViewerState {
    /// Fit-to-width scale; unset zero means full width.
    fn display_zoom(&self) -> f32 {
        let z = if self.zoom == 0.0 { 1.0 } else { self.zoom };
        z.clamp(0.5, 3.0)
    }
    /// Open a PDF from bytes the person supplied.
    pub(crate) fn open(&mut self, source: &str, bytes: Vec<u8>) -> Result<(), String> {
        let doc = Document::open(bytes)?;
        self.close();
        self.doc = Some(doc);
        source.clone_into(&mut self.owner);
        Ok(())
    }

    /// Close the document and forget everything drawn from it.
    pub(crate) fn close(&mut self) {
        *self = Self::default();
    }

    /// True while a document is open.
    pub(crate) fn is_open(&self) -> bool {
        self.doc.is_some()
    }

    /// How many page textures are cached right now.
    #[cfg(test)]
    pub(crate) fn texture_count(&self) -> usize {
        self.textures.len()
    }

    #[cfg(test)]
    pub(crate) fn texture_name_for(&self, page: usize) -> Option<String> {
        self.textures
            .get(&page)
            .and_then(|slot| slot.as_ref())
            .map(|handle| format!("{:?}", handle.id()))
    }

    /// Show another page and drop the text selection.
    pub(crate) fn go_to(&mut self, page: usize) {
        let last = self
            .doc
            .as_ref()
            .map_or(0, |d| d.page_count().saturating_sub(1));
        self.page = page.min(last);
        self.selection = None;
        self.error = None;
    }

    /// Search the whole document for the words in the box and show the first result.
    pub(crate) fn run_search(&mut self) {
        let words = self.query.trim().to_owned();
        self.selection = None;
        if words.is_empty() {
            self.search.clear();
            self.searched = false;
            return;
        }
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        match doc.search(&words) {
            Ok(found) => {
                let first = found.active_hit().map(|h| h.page);
                self.search = found;
                self.searched = true;
                self.error = None;
                if let Some(page) = first {
                    self.go_to(page);
                }
            }
            Err(e) => {
                self.search.clear();
                self.searched = false;
                self.error = Some(e);
            }
        }
    }

    /// Step to the next result (`1`) or the previous one (`-1`) and show its page.
    pub(crate) fn step_result(&mut self, delta: isize) {
        if let Some(page) = self.search.step(delta) {
            self.go_to(page);
        }
    }

    /// The words under the selection, in reading order.
    pub(crate) fn selected(&self) -> String {
        match (self.selection, self.layers.get(&self.page)) {
            (Some((page, sel)), Some(layer)) if page == self.page => selected_text(layer, sel),
            _ => String::new(),
        }
    }

    /// Read the text layer of a page once.
    fn ensure_layer(&mut self, page: usize) {
        if self.layers.contains_key(&page) {
            return;
        }
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        match doc.text_layer(page) {
            Ok(layer) => {
                self.layers.insert(page, layer);
            }
            Err(e) => {
                self.layers.insert(page, Vec::new());
                self.error = Some(e);
            }
        }
    }

    /// Draw a page to a picture once and keep it.
    fn ensure_texture(&mut self, ctx: &egui::Context, page: usize) {
        if self.textures.contains_key(&page) {
            return;
        }
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        if self.textures.len() >= TEXTURE_KEEP {
            self.textures.clear();
        }
        match doc.render(page, PAGE_DPI) {
            Ok(bitmap) => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [bitmap.width as usize, bitmap.height as usize],
                    &bitmap.rgba,
                );
                let scope = if self.texture_scope.is_empty() {
                    "reader"
                } else {
                    self.texture_scope.as_str()
                };
                let handle = ctx.load_texture(
                    format!("library-datasheet-{scope}-page-{page}"),
                    image,
                    egui::TextureOptions::LINEAR,
                );
                self.textures.insert(page, Some(handle));
            }
            Err(e) => {
                self.textures.insert(page, None);
                self.error = Some(e);
            }
        }
    }

    /// Read the local PDF the person asked for and open it.
    pub(crate) fn read_local(&mut self, url: &str) {
        let Some((_, bytes)) = crate::datasheet::read_file_url(url) else {
            self.error = Some(t!("libws.ds.read_failed"));
            return;
        };
        if let Err(e) = self.open(url, bytes) {
            self.error = Some(t!("libws.ds.open_failed", reason = e));
        }
    }

    /// The row with the page controls and the copy button.
    fn page_bar(&mut self, ui: &mut egui::Ui, pages: usize, t: &theme::Tokens) -> bool {
        self.pending_page = None;
        let mut used = false;
        ui.horizontal_wrapped(|ui| {
            if secondary_button(
                ui,
                None,
                &t!("libws.ds.zoom_out"),
                &t!("libws.ds.zoom_out.tip"),
                Size::Small,
                self.display_zoom() > 0.5,
            )
            .clicked()
            {
                self.zoom = (self.display_zoom() - 0.25).max(0.5);
                used = true;
            }
            if secondary_button(
                ui,
                None,
                &t!("libws.ds.zoom_in"),
                &t!("libws.ds.zoom_in.tip"),
                Size::Small,
                self.display_zoom() < 3.0,
            )
            .clicked()
            {
                self.zoom = (self.display_zoom() + 0.25).min(3.0);
                used = true;
            }
            if secondary_button(
                ui,
                None,
                &t!("libws.ds.prev_page"),
                &t!("libws.ds.prev_page.tip"),
                Size::Small,
                self.page > 0,
            )
            .clicked()
            {
                let page = self.page.saturating_sub(1);
                self.pending_page = Some(page);
                self.go_to(page);
                used = true;
            }
            ui.label(
                fonts::text(
                    fonts::Role::Body,
                    t!("libws.ds.page_of", page = self.page + 1, pages = pages),
                )
                .color(t.muted),
            );
            if secondary_button(
                ui,
                None,
                &t!("libws.ds.next_page"),
                &t!("libws.ds.next_page.tip"),
                Size::Small,
                self.page + 1 < pages,
            )
            .clicked()
            {
                let page = (self.page + 1).min(pages.saturating_sub(1));
                self.pending_page = Some(page);
                self.go_to(page);
                used = true;
            }
            let chosen = self.selected();
            if secondary_button(
                ui,
                None,
                &t!("libws.ds.copy"),
                &t!("libws.ds.copy.tip"),
                Size::Small,
                !chosen.is_empty(),
            )
            .clicked()
            {
                ui.ctx().copy_text(chosen);
                used = true;
            }
        });
        used
    }

    /// The row with the search box, Find, the result count and the result steppers.
    fn search_bar(&mut self, ui: &mut egui::Ui, t: &theme::Tokens) -> bool {
        let mut used = false;
        ui.horizontal_wrapped(|ui| {
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(t!("libws.ds.search"))
                        .desired_width(SEARCH_WIDTH),
                )
                .named(&t!("libws.ds.search"))
                .on_hover_text(t!("libws.ds.search.tip"));
            if field.changed() && self.query.chars().count() > SEARCH_MAX {
                self.query = self.query.chars().take(SEARCH_MAX).collect();
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let find = secondary_button(
                ui,
                None,
                &t!("libws.ds.find"),
                &t!("libws.ds.find.tip"),
                Size::Small,
                !self.query.trim().is_empty(),
            );
            if find.clicked() || enter {
                self.run_search();
                used = true;
            }
            let count = self.search.count();
            if count > 0 {
                ui.label(
                    fonts::text(
                        fonts::Role::Body,
                        t!(
                            "libws.ds.result_of",
                            n = self.search.active + 1,
                            total = count
                        ),
                    )
                    .color(t.muted),
                );
                if secondary_button(
                    ui,
                    None,
                    &t!("libws.ds.prev"),
                    &t!("libws.ds.prev.tip"),
                    Size::Small,
                    true,
                )
                .clicked()
                {
                    self.step_result(-1);
                    used = true;
                }
                if secondary_button(
                    ui,
                    None,
                    &t!("libws.ds.next"),
                    &t!("libws.ds.next.tip"),
                    Size::Small,
                    true,
                )
                .clicked()
                {
                    self.step_result(1);
                    used = true;
                }
            } else if self.searched {
                ui.label(fonts::text(fonts::Role::Body, t!("libws.ds.no_results")).color(t.muted));
            }
        });
        used
    }

    /// The page picture with the search marks, the selection and the drag handling.
    fn page_body(&mut self, ui: &mut egui::Ui, t: &theme::Tokens) {
        let page = self.page;
        self.ensure_layer(page);
        self.ensure_texture(ui.ctx(), page);
        let Some((pw, ph)) = self.doc.as_ref().and_then(|d| d.page_size(page).ok()) else {
            return;
        };
        if pw <= 0.0 || ph <= 0.0 {
            return;
        }
        let has_text = self.layers.get(&page).is_some_and(|l| page_has_text(l));
        if !has_text {
            ui.label(fonts::text(fonts::Role::Body, t!("libws.ds.no_text")).color(t.muted));
        }
        let zoom = self.display_zoom();
        let width = ui.available_width() * zoom;
        let size = egui::vec2(width, width * ph / pw);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        let to_page = |pos: egui::Pos2| {
            let rel = pos - rect.min;
            (
                rel.x * pw / rect.width().max(1.0),
                rel.y * ph / rect.height().max(1.0),
            )
        };
        let to_screen = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let (sx, sy) = (rect.width() / pw, rect.height() / ph);
            egui::Rect::from_min_max(
                rect.min + egui::vec2(x0 * sx, y0 * sy),
                rect.min + egui::vec2(x1 * sx, y1 * sy),
            )
        };
        if let Some(Some(tex)) = self.textures.get(&page) {
            ui.painter().image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        let painter = ui.painter_at(rect);
        for (i, hit) in self.search.hits.iter().enumerate() {
            if hit.page != page {
                continue;
            }
            let fill = if i == self.search.active {
                t.copper.gamma_multiply(0.6)
            } else {
                t.gold.gamma_multiply(0.5)
            };
            let b = &hit.bounds;
            painter.rect_filled(to_screen(b.x0, b.y0, b.x1, b.y1), 0.0, fill);
        }
        if let (Some((sel_page, sel)), Some(layer)) = (self.selection, self.layers.get(&page))
            && sel_page == page
            && !layer.is_empty()
        {
            let (lo, hi) = sel.range(layer.len());
            for c in layer[lo..=hi].iter().filter(|c| !c.ch.is_whitespace()) {
                painter.rect_filled(
                    to_screen(c.x0, c.y0, c.x1, c.y1),
                    0.0,
                    t.cyan.gamma_multiply(0.4),
                );
            }
        }
        if has_text {
            let layer = self.layers.get(&page).map(Vec::as_slice).unwrap_or(&[]);
            if response.drag_started()
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            {
                let (x, y) = to_page(origin);
                self.selection = char_at_point(layer, x, y).map(|at| {
                    (
                        page,
                        Selection {
                            anchor: at,
                            focus: at,
                        },
                    )
                });
            }
            if response.dragged()
                && let Some(pos) = response.interact_pointer_pos()
                && let Some((_, sel)) = self.selection.as_mut()
            {
                let (x, y) = to_page(pos);
                if let Some(at) = char_at_point(layer, x, y) {
                    sel.focus = at;
                }
            }
        }
        if response.clicked() {
            self.selection = None;
        }
        let layer = self.layers.get(&page);
        ui.ctx().accesskit_node_builder(response.id, |node| {
            if let Some(layer) = layer {
                node.set_description(plain_text(layer));
            }
        });
        a11y::name_control(&response, &t!("libws.ds.page_area"), None);
        response.on_hover_text(t!("libws.ds.page_area.tip"));
    }

    /// The reader card: controls above, the page below.
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        t: &theme::Tokens,
        title: &str,
        allow_close: bool,
    ) -> (bool, bool) {
        let Some(pages) = self.doc.as_ref().map(Document::page_count) else {
            return (false, false);
        };
        let mut close = false;
        let mut header_used = false;
        let mut body_used = false;
        card(
            ui,
            title,
            None,
            |ui| {
                if allow_close
                    && secondary_button(
                        ui,
                        None,
                        &t!("libws.ds.close"),
                        &t!("libws.ds.close.tip"),
                        Size::Small,
                        true,
                    )
                    .clicked()
                {
                    close = true;
                    header_used = true;
                }
            },
            |ui| {
                body_used |= self.page_bar(ui, pages, t);
                body_used |= self.search_bar(ui, t);
                if let Some(problem) = self.error.clone() {
                    ui.label(
                        fonts::text(fonts::Role::Body, t!("libws.ds.problem", reason = problem))
                            .color(t.red),
                    );
                }
                ui.add_space(theme::SPACE[1]);
                self.page_body(ui, t);
            },
        );
        (close, header_used || body_used)
    }
}

impl App {
    /// The Datasheet page: the link, the key details, then the reader when a PDF is open.
    pub(super) fn library_datasheet_page(
        &mut self,
        ui: &mut egui::Ui,
        part_card: &library_dock::Card,
        f: &PartFacts,
    ) {
        let t = theme::tokens(ui.ctx());
        let key = part_card.key();
        let open_keys: Vec<String> = self.libws.parts.iter().map(|p| p.card.key()).collect();
        {
            let viewer = self.libws.datasheet.slot(&key);
            if viewer.is_open()
                && f.datasheet
                    .as_deref()
                    .is_some_and(|u| u != viewer.owner.as_str())
            {
                viewer.close();
            }
        }
        if open_keys.len() >= 2 {
            self.library_datasheet_split_bar(ui, &open_keys, &key);
        }
        let reader_open = self.libws.datasheet.slot(&key).is_open();
        let reader_error = self.libws.datasheet.slot(&key).error.clone();
        let local_pdf = f.datasheet.as_deref().is_some_and(is_local_pdf);
        let mut read_here = false;
        card(
            ui,
            &t!("libws.ds.title"),
            None,
            |_| {},
            |ui| {
                match &f.datasheet {
                    Some(url) => {
                        ui.label(fonts::mono(url).color(t.text));
                        if secondary_button(
                            ui,
                            None,
                            &t!("library.dock.datasheet"),
                            &t!("library.dock.datasheet.tip"),
                            Size::Normal,
                            url.starts_with("http://") || url.starts_with("https://"),
                        )
                        .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                        }
                        if !reader_open
                            && secondary_button(
                                ui,
                                None,
                                &t!("libws.ds.read"),
                                &t!("libws.ds.read.tip"),
                                Size::Normal,
                                local_pdf,
                            )
                            .clicked()
                        {
                            read_here = true;
                        }
                    }
                    None => {
                        ui.label(
                            fonts::text(fonts::Role::Body, t!("libws.ds.no_link")).color(t.muted),
                        );
                    }
                }
                if !reader_open && let Some(problem) = reader_error {
                    ui.label(
                        fonts::text(fonts::Role::Body, t!("libws.ds.problem", reason = problem))
                            .color(t.red),
                    );
                }
            },
        );
        if read_here && let Some(url) = f.datasheet.as_deref() {
            self.libws.datasheet.slot(&key).read_local(url);
            self.libws.datasheet.focus_part(&key);
        }
        card(
            ui,
            &t!("libws.ds.details"),
            None,
            |_| {},
            |ui| {
                for (label, value) in key_parameters(f) {
                    value_row(ui, &label, value);
                }
            },
        );
        let groups = self
            .libws
            .datasheet
            .slot(&key)
            .values
            .groups(&self.project.files, f)
            .to_vec();
        let mut jump = None;
        if !groups.is_empty() {
            card(
                ui,
                &t!("libws.ds.values"),
                None,
                |_| {},
                |ui| {
                    for group in &groups {
                        ui.label(
                            fonts::text(fonts::Role::Body, group.title.clone()).color(t.muted),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for row in &group.rows {
                                let place = target(&row.source);
                                let tip = if place.is_some() {
                                    t!("libws.ds.value_button.tip")
                                } else {
                                    t!("libws.ds.value_nosource.tip")
                                };
                                let pressed = secondary_button(
                                    ui,
                                    None,
                                    &row.label,
                                    &tip,
                                    Size::Small,
                                    place.is_some(),
                                )
                                .clicked();
                                if pressed {
                                    jump = place;
                                }
                            }
                        });
                    }
                },
            );
        }
        let split = self
            .libws
            .datasheet
            .split
            .clamp(1, 3)
            .min(open_keys.len().max(1));
        let mut page_links: Vec<(String, usize)> = Vec::new();
        if split <= 1 {
            let (close, used) =
                self.libws
                    .datasheet
                    .slot(&key)
                    .show(ui, &t, &t!("libws.ds.reader"), true);
            if used {
                self.libws.datasheet.focus_part(&key);
            }
            if let Some(page) = self.libws.datasheet.slot(&key).pending_page {
                page_links.push((key.clone(), page));
            }
            if close {
                self.libws.datasheet.slot(&key).close();
            }
        } else {
            let keys: Vec<String> = open_keys.iter().take(split).cloned().collect();
            let titles: Vec<String> = self
                .libws
                .parts
                .iter()
                .filter(|p| keys.iter().any(|k| k == &p.card.key()))
                .map(|p| t!("libws.ds.reader_for", name = p.card.name()))
                .collect();
            let datasheet_urls: Vec<(String, Option<String>)> = keys
                .iter()
                .filter_map(|part_key| {
                    let part_card = self
                        .libws
                        .parts
                        .iter()
                        .find(|p| p.card.key() == *part_key)
                        .map(|p| p.card.clone())?;
                    let facts = self.library_facts(ui, &part_card);
                    Some((part_key.clone(), facts.datasheet))
                })
                .collect();
            // A reader left open on an address the part no longer has is closed.
            for (part_key, url) in &datasheet_urls {
                let viewer = self.libws.datasheet.slot(part_key);
                if viewer.is_open() && url.as_deref().is_some_and(|u| viewer.owner != u) {
                    viewer.close();
                }
            }
            ui.columns(split, |cols| {
                for (((col, part_key), title), (_, url)) in
                    cols.iter_mut().zip(&keys).zip(&titles).zip(&datasheet_urls)
                {
                    let column_name = self
                        .libws
                        .parts
                        .iter()
                        .find(|p| p.card.key() == *part_key)
                        .map(|p| p.card.name())
                        .unwrap_or_default();
                    let open = self.libws.datasheet.slot(part_key).is_open();
                    let column_error = self.libws.datasheet.slot(part_key).error.clone();
                    if !open {
                        // A part without a readable PDF keeps its titled column.
                        let why = match (&column_error, url) {
                            (Some(reason), _) => t!("libws.ds.problem", reason = reason),
                            (None, Some(_)) => t!("libws.ds.source_unavailable"),
                            (None, None) => t!("libws.ds.no_link"),
                        };
                        // The part in focus already has Read here above the columns.
                        let local = url
                            .as_deref()
                            .filter(|u| *part_key != key && is_local_pdf(u));
                        let mut read = false;
                        card(
                            col,
                            title,
                            None,
                            |_| {},
                            |ui| {
                                ui.label(fonts::text(fonts::Role::Body, why).color(t.muted));
                                if local.is_some() {
                                    read = secondary_button(
                                        ui,
                                        None,
                                        &t!("libws.ds.read_for", name = column_name),
                                        &t!("libws.ds.read.tip"),
                                        Size::Normal,
                                        true,
                                    )
                                    .clicked();
                                }
                            },
                        );
                        if read && let Some(url) = local {
                            self.libws.datasheet.slot(part_key).read_local(url);
                            self.libws.datasheet.focus_part(part_key);
                        }
                        continue;
                    }
                    let (close, used) = self
                        .libws
                        .datasheet
                        .slot(part_key)
                        .show(col, &t, title, false);
                    if used {
                        self.libws.datasheet.focus_part(part_key);
                    }
                    if let Some(page) = self.libws.datasheet.slot(part_key).pending_page {
                        page_links.push((part_key.clone(), page));
                    }
                    if close {
                        self.libws.datasheet.slot(part_key).close();
                    }
                }
            });
        }
        let link_keys: Vec<String> = if split <= 1 {
            open_keys
        } else {
            open_keys.iter().take(split).cloned().collect()
        };
        for (source, page) in page_links {
            self.libws
                .datasheet
                .link_page(&source, page, link_keys.as_slice());
        }
        if let Some((page, rect)) = jump {
            self.show_value_source(ui.ctx(), f.datasheet.as_deref(), page, rect);
        }
        self.library_manufacturer_page(ui, f);
    }

    /// Reader tabs, split count and linked page scrolling for the Datasheet page.
    fn library_datasheet_split_bar(
        &mut self,
        ui: &mut egui::Ui,
        open_keys: &[String],
        showing_key: &str,
    ) {
        let labels: Vec<(String, String)> = self
            .libws
            .parts
            .iter()
            .map(|p| {
                (
                    p.card.name(),
                    t!("libws.ds.reader_tab.tip", name = p.card.name()),
                )
            })
            .collect();
        let items: Vec<crate::ui_kit::tab_bar::TabItem<'_>> = labels
            .iter()
            .map(|(l, tip)| crate::ui_kit::tab_bar::TabItem::new(l, tip))
            .collect();
        let mut current = open_keys
            .iter()
            .position(|k| k == showing_key)
            .unwrap_or(0)
            .min(items.len().saturating_sub(1));
        let was = current;
        let mut pick = None;
        crate::ui_kit::tab_bar::tab_bar(
            ui,
            "library-ds-reader-tabs",
            &mut current,
            &items,
            crate::ui_kit::tab_bar::TabSize::Aside,
            crate::ui_kit::tab_bar::TabBarExtras::minimal(&mut pick),
        );
        if current != was
            && let Some(part_key) = open_keys.get(current)
            && let Some(i) = self
                .libws
                .parts
                .iter()
                .position(|p| p.card.key() == *part_key)
        {
            self.libws.active = super::Active::Part(i);
        }
        ui.horizontal(|ui| {
            let choices = [
                (t!("libws.ds.split_one"), t!("libws.ds.split_one.tip")),
                (t!("libws.ds.split_two"), t!("libws.ds.split_two.tip")),
                (t!("libws.ds.split_three"), t!("libws.ds.split_three.tip")),
            ];
            let disabled_reasons: Vec<Option<String>> = choices
                .iter()
                .enumerate()
                .map(|(i, _)| {
                    let need = i + 1;
                    if need > open_keys.len() {
                        Some(t!("libws.ds.split_need_parts", count = need))
                    } else {
                        None
                    }
                })
                .collect();
            let segments: Vec<crate::ui_kit::segmented::Segment<'_>> = choices
                .iter()
                .enumerate()
                .map(|(i, (label, tip))| crate::ui_kit::segmented::Segment {
                    label,
                    tip,
                    count: Default::default(),
                    disabled: disabled_reasons[i].as_deref(),
                    icon: Default::default(),
                })
                .collect();
            let mut split = self.libws.datasheet.split.clamp(1, 3).saturating_sub(1);
            crate::ui_kit::segmented::segmented(ui, "library-ds-split", &mut split, &segments);
            self.libws.datasheet.split = split + 1;
            crate::ui_kit::checkbox::checkbox(
                ui,
                &mut self.libws.datasheet.linked_pages,
                &t!("libws.ds.linked_pages"),
                &t!("libws.ds.linked_pages.tip"),
            );
        });
    }
}

/// True for an address Read here can open: a PDF on this computer.
fn is_local_pdf(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("file://") && lower.ends_with(".pdf")
}

impl App {
    /// Open the datasheet reader window on a page and flash the rectangle a value came from.
    ///
    /// # Rules
    /// - A reader window with no document first reads the part's own datasheet, which must be a
    ///   local PDF; with no way to open it the person is told so and nothing else changes.
    fn show_value_source(
        &mut self,
        ctx: &egui::Context,
        datasheet: Option<&str>,
        page: usize,
        rect: [f32; 4],
    ) {
        if !self.datasheet_pane.has_document() {
            let opened = datasheet.is_some_and(|url| self.datasheet_pane.open_file_url(url, ctx));
            if !opened {
                self.message = t!("libws.ds.source_unavailable");
                return;
            }
        }
        let now = ctx.input(|i| i.time);
        self.datasheet_pane.show_source(page, rect, now);
    }
}

impl App {
    /// Manufacturer page and import for user-downloaded Samtec files.
    pub(super) fn library_manufacturer_page(&mut self, ui: &mut egui::Ui, f: &PartFacts) {
        if f.manufacturer != "Samtec" || f.mpn.is_empty() {
            return;
        }
        let t = theme::tokens(ui.ctx());
        let url = match pcbcraft_library::samtec::manufacturer_page_url(&f.mpn) {
            Ok(u) => u,
            Err(_) => return,
        };
        card(
            ui,
            &t!("libws.manufacturer.title"),
            None,
            |_| {},
            |ui| {
                ui.label(fonts::mono(&url).color(t.text));
                if secondary_button(
                    ui,
                    None,
                    &t!("library.dock.manufacturer_page"),
                    &t!("library.dock.manufacturer_page.tip"),
                    Size::Normal,
                    true,
                )
                .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
                ui.separator();
                ui.label(
                    fonts::text(fonts::Role::Body, t!("libws.manufacturer.drop_tip"))
                        .color(t.muted),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        crate::targets::text_field(&mut self.libws.manufacturer_path)
                            .hint_text(t!("libws.manufacturer.path_hint"))
                            .desired_width(300.0),
                    )
                    .named(&t!("libws.manufacturer.path_hint"))
                    .on_hover_text(t!("libws.manufacturer.path_tip"));
                    let path = self.libws.manufacturer_path.trim().to_owned();
                    if secondary_button(
                        ui,
                        None,
                        &t!("libws.manufacturer.import"),
                        &t!("libws.manufacturer.import.tip"),
                        Size::Normal,
                        !path.is_empty(),
                    )
                    .clicked()
                    {
                        let params = json!({
                            "manufacturer": "samtec",
                            "mpn": f.mpn,
                            "path": path
                        });
                        self.run("library.import_manufacturer_file", params);
                    }
                });
            },
        );
    }
}
