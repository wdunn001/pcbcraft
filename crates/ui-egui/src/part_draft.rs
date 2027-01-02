//! "Make from datasheet": a part drafted from its datasheet and reviewed beside the page.
//!
//! Context: issue #1774. A distributor part with no symbol or footprint in any library is made
//! here. The left half shows the datasheet page, the right half the values taken from it, each
//! with the page it came from.
//!
//! # Rules
//! - Only `pcbcraft_library::part_draft::accept` makes a part; there is no way past the ticks.
//! - Saved parts stay in the person's own storage and are offered first the next time.
//! - The same window works in the browser: files come through the project host.
//! - Closing the window, saving the part, or opening another draft drops [`Open`], which cancels
//!   any in-flight model read the same way as Stop.
//!
//! # Dependencies
//! - crates/library/src/part_draft/mod.rs
//! - crates/ui-egui/src/distributor_place.rs (opens this window and places the result)
//! - crates/datasheet/src/document.rs
//! - crates/assistant/src/question.rs (ask, Question)
//! - crates/assistant/src/provider.rs (ModelProvider)
mod circuit_tab;

use super::*;
use crate::a11y::Named;
use crate::canvas::text_style::{TextRole, role_font};
use crate::targets::TapButton;
use crate::ui_kit::button::{Size, secondary_button};
use crate::ui_kit::checkbox::checkbox;
use crate::ui_kit::chip::BadgeKind;
use crate::ui_kit::dialog::{self, Dialog, Outcome};
use crate::ui_kit::select::select;
use crate::ui_kit::tab_bar::TabItem;
use egui::{Color32, Rect, Sense, TextureHandle, TextureOptions};
use pcbcraft_assistant::Question;
use pcbcraft_assistant::{ModelProvider, PromptPart};
use pcbcraft_datasheet::Document;
use pcbcraft_library::part_draft::{
    self as derive, DraftFamily, DraftPin, DraftedPart, Issue, IssueLevel, PackageField, PartDraft,
    Review, Section, SheetText, Span, Topic,
};
use pcbcraft_library::sources::PartResult;
use pcbcraft_library::{PinKind, content_sha256};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

/// Where the person's own drafted parts are stored between sessions.
pub(crate) const STORAGE_KEY: &str = "drafted_parts";
/// Most parts kept in that store.
const MAX_SAVED: usize = 500;
/// Widest the window gets, in points.
const WIDTH: f32 = 1180.0;
/// Below this width the page sits above the values.
const SIDE_BY_SIDE: f32 = 760.0;
/// Sharpness of the page picture.
const PAGE_DPI: f32 = 130.0;
/// Seconds of one frame spent reading page text.
const READ_BUDGET: f64 = 0.01;
/// Sharpness of a page picture sent to a model.
const ASK_DPI: f32 = 110.0;
/// Most page pictures sent with one question.
const ASK_PICTURES: usize = 4;
/// Issues listed above a section.
const LISTED: usize = 6;

#[cfg(test)]
type TestLoader = Arc<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;

/// One part the person has accepted, with the draft it came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub(crate) draft: PartDraft,
    pub(crate) made: DraftedPart,
}

/// The open datasheet and how far its text has been read.
struct Sheet {
    doc: Document,
    pages: Vec<String>,
    /// Page shown, counted from 0.
    page: usize,
    zoom: f32,
    picture: Option<(usize, TextureHandle)>,
    /// Numbers or words to box on the page.
    marks: Vec<String>,
}

/// A question a model is answering.
struct Asked {
    topic: Topic,
    pages: Vec<u32>,
    answer: Receiver<Result<String, String>>,
    stop: Question,
}

/// The window while it is open.
pub(crate) struct Open {
    pub(crate) draft: PartDraft,
    pub(crate) review: Review,
    sheet: Option<Sheet>,
    text: SheetText,
    loading: Option<Receiver<Result<Vec<u8>, String>>>,
    inbox: Arc<Mutex<Vec<library_drop::Read>>>,
    tab: usize,
    typed: HashMap<PackageField, String>,
    pub(crate) note: String,
    asked: Option<Asked>,
    /// The person said the pages may be sent to the model.
    may_send: bool,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.press_stop_read();
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) open: Option<Box<Open>>,
    pub(crate) saved: Vec<Saved>,
    /// Stored parts this version cannot read; written back untouched.
    unread: Vec<Value>,
    /// Test hook: datasheet bytes by address, in place of the network.
    #[cfg(test)]
    pub(crate) test_loader: Option<TestLoader>,
    /// Test hook: a model with recorded answers.
    #[cfg(test)]
    pub(crate) test_model: Option<Arc<pcbcraft_assistant::MemProvider>>,
}

impl State {
    /// The stored text: one entry per part.
    pub(crate) fn store(&self) -> String {
        let mut all = self.unread.clone();
        all.extend(
            self.saved
                .iter()
                .filter_map(|s| serde_json::to_value(s).ok()),
        );
        Value::Array(all).to_string()
    }

    /// Read what [`State::store`] wrote.
    ///
    /// # Rules
    /// - An entry from another version is kept as it is, so opening an older app loses nothing.
    pub(crate) fn load(&mut self, text: &str) {
        let entries: Vec<Value> = serde_json::from_str(text).unwrap_or_default();
        for entry in entries {
            match serde_json::from_value::<Saved>(entry.clone()) {
                Ok(mut saved) => {
                    saved.made.reconcile_record_height();
                    self.saved.push(saved);
                }
                Err(_) => self.unread.push(entry),
            }
        }
    }

    /// The part the person made before for this manufacturer and part number.
    pub(crate) fn find(&self, manufacturer: &str, mpn: &str) -> Option<&Saved> {
        self.saved.iter().find(|s| {
            s.made.part.mpn.eq_ignore_ascii_case(mpn)
                && s.made.part.manufacturer.eq_ignore_ascii_case(manufacturer)
        })
    }

    /// Keep an accepted part; an older one with the same number is replaced.
    pub(crate) fn keep(&mut self, saved: Saved) {
        let part = &saved.made.part;
        self.saved.retain(|s| {
            !(s.made.part.mpn.eq_ignore_ascii_case(&part.mpn)
                && s.made
                    .part
                    .manufacturer
                    .eq_ignore_ascii_case(&part.manufacturer))
        });
        self.saved.push(saved);
        let over = self.saved.len().saturating_sub(MAX_SAVED);
        self.saved.drain(..over);
    }
}

fn section_text(section: Section) -> (String, String) {
    match section {
        Section::Pins => (t!("part_draft.pins"), t!("part_draft.pins.tip")),
        Section::Package => (t!("part_draft.package"), t!("part_draft.package.tip")),
        Section::Land => (t!("part_draft.land"), t!("part_draft.land.tip")),
        Section::Circuit => (t!("part_draft.circuit"), t!("part_draft.circuit.tip")),
    }
}

fn tick_text(section: Section) -> String {
    match section {
        Section::Pins => t!("part_draft.tick.pins"),
        Section::Package => t!("part_draft.tick.package"),
        Section::Land => t!("part_draft.tick.land"),
        Section::Circuit => t!("part_draft.tick.circuit"),
    }
}

fn family_text(family: DraftFamily) -> String {
    match family {
        DraftFamily::Sot => t!("part_draft.family.sot"),
        DraftFamily::DualLead => t!("part_draft.family.dual_lead"),
        DraftFamily::QuadLead => t!("part_draft.family.quad_lead"),
        DraftFamily::DualFlat => t!("part_draft.family.dual_flat"),
        DraftFamily::QuadFlat => t!("part_draft.family.quad_flat"),
        DraftFamily::Dip => t!("part_draft.family.dip"),
        DraftFamily::Module => t!("part_draft.family.module"),
    }
}

const KINDS: [PinKind; 13] = [
    PinKind::Passive,
    PinKind::Input,
    PinKind::Output,
    PinKind::Bidirectional,
    PinKind::PowerIn,
    PinKind::PowerOut,
    PinKind::Analog,
    PinKind::OpenDrain,
    PinKind::OpenCollector,
    PinKind::TriState,
    PinKind::Thermal,
    PinKind::Mechanical,
    PinKind::NoConnect,
];

fn kind_text(kind: PinKind) -> String {
    match kind {
        PinKind::Passive => t!("part_draft.kind.passive"),
        PinKind::Input => t!("part_draft.kind.input"),
        PinKind::Output => t!("part_draft.kind.output"),
        PinKind::Bidirectional => t!("part_draft.kind.bidirectional"),
        PinKind::PowerIn => t!("part_draft.kind.power_in"),
        PinKind::PowerOut => t!("part_draft.kind.power_out"),
        PinKind::Analog => t!("part_draft.kind.analog"),
        PinKind::OpenDrain => t!("part_draft.kind.open_drain"),
        PinKind::OpenCollector => t!("part_draft.kind.open_collector"),
        PinKind::TriState => t!("part_draft.kind.tri_state"),
        PinKind::Thermal => t!("part_draft.kind.thermal"),
        PinKind::Mechanical => t!("part_draft.kind.mechanical"),
        PinKind::NoConnect => t!("part_draft.kind.no_connect"),
    }
}

/// What a row asks of the window: show a page with these words boxed.
type Ask = Option<(u32, Vec<String>)>;

/// The page number of one value, with a button that shows it.
///
/// Returns true when the page changed.
fn page_cell(
    ui: &mut egui::Ui,
    page: &mut Option<u32>,
    what: &str,
    words: Vec<String>,
    ask: &mut Ask,
) -> bool {
    let mut at = page.unwrap_or(0);
    let name = t!("part_draft.page_of", what = what);
    let changed = ui
        .add(egui::DragValue::new(&mut at).range(0..=9999).speed(0.1))
        .named(&name)
        .on_hover_text(t!("part_draft.page_of.tip"))
        .changed();
    if changed {
        *page = (at > 0).then_some(at);
    }
    let show = t!("part_draft.show", what = what);
    if ui
        .add_enabled(
            page.is_some(),
            egui::Button::new(t!("part_draft.show.short"))
                .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
        )
        .named(&show)
        .on_hover_text(t!("part_draft.show.tip"))
        .clicked()
        && let Some(page) = page
    {
        *ask = Some((*page, words));
    }
    changed
}

/// The tick for a value the page text does not contain; true when it changed.
fn confirm_cell(ui: &mut egui::Ui, confirmed: &mut bool, needed: bool, what: &str) -> bool {
    if !needed && !*confirmed {
        return false;
    }
    ui.checkbox(confirmed, t!("part_draft.matches"))
        .named(&t!("part_draft.matches_of", what = what))
        .on_hover_text(t!("part_draft.matches.tip"))
        .changed()
}

/// A page picture as the text a model takes.
fn page_png(width: u32, height: u32, rgba: Vec<u8>) -> Option<String> {
    let picture = image::RgbaImage::from_raw(width, height, rgba)?;
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(pcbcraft_assistant::base64(png.get_ref()))
}

impl Sheet {
    fn open(bytes: Vec<u8>) -> Result<Self, String> {
        Ok(Self {
            doc: Document::open(bytes)?,
            pages: Vec::new(),
            page: 0,
            zoom: 1.0,
            picture: None,
            marks: Vec::new(),
        })
    }

    /// Boxes of `marks` on the shown page, in page units.
    fn boxes(&self) -> Vec<Rect> {
        let Ok(layer) = self.doc.text_layer(self.page) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for mark in &self.marks {
            let wanted: Vec<char> = mark.chars().filter(|c| !c.is_whitespace()).collect();
            if wanted.is_empty() {
                continue;
            }
            for start in layer.windows(wanted.len()) {
                if start.iter().zip(&wanted).all(|(b, c)| b.ch == *c) {
                    let mut found = Rect::NOTHING;
                    for b in start {
                        found = found.union(Rect::from_min_max(
                            egui::pos2(b.x0.min(b.x1), b.y0.min(b.y1)),
                            egui::pos2(b.x0.max(b.x1), b.y0.max(b.y1)),
                        ));
                    }
                    out.push(found);
                }
            }
        }
        out
    }

    fn ui(&mut self, ui: &mut egui::Ui, height: f32) {
        let pages = self.doc.page_count();
        ui.horizontal(|ui| {
            let step = |ui: &mut egui::Ui, label: String, tip: String, on: bool| {
                secondary_button(ui, None, &label, &tip, Size::Small, on).clicked()
            };
            if step(
                ui,
                t!("datasheet.pane.prev_page"),
                t!("datasheet.pane.prev_page.tip"),
                self.page > 0,
            ) {
                self.page = self.page.saturating_sub(1);
            }
            let mut shown = self.page + 1;
            if ui
                .add(
                    egui::DragValue::new(&mut shown)
                        .range(1..=pages.max(1))
                        .speed(0.1),
                )
                .named(&t!("part_draft.page"))
                .on_hover_text(t!("part_draft.page.tip"))
                .changed()
            {
                self.page = shown.saturating_sub(1);
            }
            ui.label(t!("part_draft.of_pages", pages = pages));
            if step(
                ui,
                t!("datasheet.pane.next_page"),
                t!("datasheet.pane.next_page.tip"),
                self.page + 1 < pages,
            ) {
                self.page += 1;
            }
            if step(
                ui,
                t!("part_draft.larger"),
                t!("part_draft.larger.tip"),
                self.zoom < 3.0,
            ) {
                self.zoom += 0.5;
            }
            if step(
                ui,
                t!("part_draft.smaller"),
                t!("part_draft.smaller.tip"),
                self.zoom > 1.0,
            ) {
                self.zoom -= 0.5;
            }
        });
        self.page = self.page.min(pages.saturating_sub(1));
        if self.picture.as_ref().is_none_or(|(p, _)| *p != self.page) {
            match self.doc.render(self.page, PAGE_DPI) {
                Ok(bmp) => {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [bmp.width as usize, bmp.height as usize],
                        &bmp.rgba,
                    );
                    let name = format!("part-draft-page-{}", self.page);
                    let texture = ui.ctx().load_texture(name, image, TextureOptions::LINEAR);
                    self.picture = Some((self.page, texture));
                }
                Err(why) => {
                    ui.label(why);
                    return;
                }
            }
        }
        let Some((_, texture)) = &self.picture else {
            return;
        };
        let gold = crate::theme::tokens(ui.ctx()).gold;
        egui::ScrollArea::both()
            .id_salt("part-draft-page")
            .max_height((height - 36.0).max(120.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let size = texture.size_vec2();
                let width = (ui.available_width() - 8.0).max(100.0) * self.zoom;
                let shown = egui::vec2(width, width * size.y / size.x.max(1.0));
                let (rect, response) = ui.allocate_exact_size(shown, Sense::hover());
                let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter()
                    .image(texture.id(), rect, whole, Color32::WHITE);
                a11y::name_control(&response, &t!("datasheet.pane.page_area"), None);
                if let Ok((w, h)) = self.doc.page_size(self.page) {
                    let scale = egui::vec2(rect.width() / w.max(1.0), rect.height() / h.max(1.0));
                    for b in self.boxes() {
                        let at = Rect::from_min_max(
                            rect.min + b.min.to_vec2() * scale,
                            rect.min + b.max.to_vec2() * scale,
                        );
                        ui.painter().rect_stroke(
                            at.expand(3.0),
                            2.0,
                            Stroke::new(2.0, gold),
                            egui::StrokeKind::Outside,
                        );
                    }
                }
            });
    }
}

impl Open {
    fn new(part: &PartResult) -> Self {
        Self {
            draft: PartDraft {
                manufacturer: part.manufacturer.clone(),
                mpn: part.mpn.clone(),
                description: part.description.clone(),
                ..PartDraft::default()
            },
            review: Review::default(),
            sheet: None,
            text: SheetText::default(),
            loading: None,
            inbox: Arc::default(),
            tab: 0,
            typed: HashMap::new(),
            note: String::new(),
            asked: None,
            may_send: false,
        }
    }

    /// Take a datasheet file; a refused file leaves the open one.
    pub(crate) fn take_sheet(&mut self, name: &str, bytes: Vec<u8>) {
        if let Err(why) = pcbcraft_datasheet::gate::validate_pdf_bytes(&bytes) {
            self.note = why;
            return;
        }
        let digest = content_sha256(&bytes);
        match Sheet::open(bytes) {
            Ok(sheet) => {
                self.draft.sheet.name = name.to_owned();
                self.draft.sheet.sha256 = digest;
                self.draft.sheet.pages = u32::try_from(sheet.doc.page_count()).unwrap_or(0);
                self.text = SheetText::default();
                self.sheet = Some(sheet);
                self.note.clear();
            }
            Err(why) => self.note = why,
        }
    }

    /// Send the next question about this datasheet.
    ///
    /// # Rules
    /// - Only page text and page pictures of the open datasheet go out, never the design.
    /// - While the question is in flight, Stop can cancel it through [`Question::cancel`].
    fn ask_model(
        &mut self,
        ctx: &egui::Context,
        topic: Topic,
        provider: &dyn ModelProvider,
        pictures: bool,
    ) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        let question = derive::question(topic, &self.draft, &sheet.pages);
        if question.pages.is_empty() {
            self.note = t!("part_draft.read.no_pages");
            return;
        }
        let mut parts = vec![PromptPart::Text(question.text)];
        if pictures {
            for page in question.pages.iter().take(ASK_PICTURES) {
                let png = sheet
                    .doc
                    .render((*page as usize).saturating_sub(1), ASK_DPI)
                    .ok()
                    .and_then(|bmp| page_png(bmp.width, bmp.height, bmp.rgba.to_vec()));
                if let Ok(part) = pcbcraft_assistant::picture(true, png.as_deref()) {
                    parts.push(PromptPart::Text(format!("Picture of page {page}:")));
                    parts.push(part);
                }
            }
        }
        let (tx, answer) = channel();
        self.draft.reader = provider.label();
        let ctx = ctx.clone();
        let stop = pcbcraft_assistant::ask(
            provider,
            &question.system,
            &parts,
            Box::new(move |result| {
                let _ = tx.send(result);
                ctx.request_repaint();
            }),
        );
        self.asked = Some(Asked {
            topic,
            pages: question.pages,
            answer,
            stop,
        });
    }

    /// Press Stop on the read row; same as the person clicking it.
    pub(crate) fn press_stop_read(&mut self) {
        if let Some(asked) = self.asked.take() {
            asked.stop.cancel();
        }
    }

    /// Put an answer that has arrived into the values; the topic to ask about next, if any.
    fn take_answer(&mut self) -> Option<Topic> {
        let asked = self.asked.as_ref()?;
        let result = match asked.answer.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(t!("part_draft.read.stopped")),
        };
        let Asked { topic, pages, .. } = self.asked.take()?;
        let taken = result.and_then(|text| {
            derive::take_reply(topic, &text, &pages, &mut self.draft).map_err(|e| e.to_string())
        });
        self.typed.clear();
        match taken {
            Ok(()) => {
                // The first thing to compare is the pin table, so turn to it.
                if topic == Topic::Pins
                    && let Some(page) = self.draft.pins.iter().find_map(|p| p.page)
                    && let Some(sheet) = &mut self.sheet
                {
                    sheet.page = (page as usize).saturating_sub(1);
                }
                match topic {
                    Topic::Pins => Some(Topic::Package),
                    Topic::Package => Some(Topic::Circuit),
                    Topic::Circuit => None,
                }
            }
            Err(why) => {
                self.note = t!("part_draft.read.failed", reason = why);
                None
            }
        }
    }

    /// The row that lets a model fill in the values; true when the person starts it.
    fn read_ui(&mut self, ui: &mut egui::Ui, model: &Result<(String, bool), String>) -> bool {
        let mut start = false;
        if let Some(topic) = self.asked.as_ref().map(|a| a.topic) {
            let mut stop = false;
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(match topic {
                    Topic::Pins => t!("part_draft.read.pins"),
                    Topic::Package => t!("part_draft.read.package"),
                    Topic::Circuit => t!("part_draft.read.circuit"),
                });
                stop = secondary_button(
                    ui,
                    None,
                    &t!("part_draft.read.stop"),
                    &t!("part_draft.read.stop.tip"),
                    Size::Small,
                    true,
                )
                .clicked();
            });
            if stop {
                self.press_stop_read();
            }
            return false;
        }
        match model {
            Ok((label, _)) => {
                ui.horizontal(|ui| {
                    let consent = t!("part_draft.read.consent", model = label);
                    checkbox(
                        ui,
                        &mut self.may_send,
                        &consent,
                        &t!("part_draft.read.consent.tip"),
                    );
                    ui.add(egui::Label::new(consent).wrap());
                });
                start = secondary_button(
                    ui,
                    None,
                    &t!("part_draft.read"),
                    &t!("part_draft.read.tip"),
                    Size::Small,
                    self.may_send && self.text_ready(),
                )
                .clicked();
            }
            Err(why) => {
                ui.add(egui::Label::new(why).wrap());
            }
        }
        if !self.draft.reader.is_empty() {
            ui.label(t!("part_draft.read.by", model = self.draft.reader));
        }
        start
    }

    /// True once the text of every page has been read.
    pub(crate) fn text_ready(&self) -> bool {
        self.sheet
            .as_ref()
            .is_some_and(|s| s.pages.len() >= s.doc.page_count())
    }

    /// Read a little more page text; a long datasheet takes several frames.
    fn read_text(&mut self, ctx: &egui::Context) {
        let Some(sheet) = &mut self.sheet else {
            return;
        };
        let total = sheet.doc.page_count();
        if sheet.pages.len() >= total {
            return;
        }
        let start = pcbcraft_clock::instant_now();
        while sheet.pages.len() < total && start.elapsed().as_secs_f64() < READ_BUDGET {
            let text = sheet.doc.page_plain_text(sheet.pages.len());
            sheet.pages.push(text.unwrap_or_default());
        }
        if sheet.pages.len() >= total {
            self.text = SheetText::new(&sheet.pages);
        }
        ctx.request_repaint();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(Ok(bytes)) => {
                    self.loading = None;
                    let url = self.draft.sheet.url.clone();
                    let name = url.rsplit('/').next().unwrap_or_default().to_owned();
                    self.take_sheet(&name, bytes);
                }
                Ok(Err(why)) => {
                    self.loading = None;
                    self.note = t!("part_draft.fetch_failed", reason = why);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loading = None,
            }
        }
        let dropped = self
            .inbox
            .lock()
            .map(|mut inbox| std::mem::take(&mut *inbox))
            .unwrap_or_default();
        for (name, bytes) in dropped {
            match bytes {
                Ok(bytes) => self.take_sheet(&name, bytes),
                Err(why) => self.note = why,
            }
        }
        self.read_text(ctx);
    }

    fn pins_ui(&mut self, ui: &mut egui::Ui, issues: &[Issue], ask: &mut Ask) {
        let named = |ui: &mut egui::Ui, text: &mut String, label: String, tip: String| {
            ui.label(&label);
            ui.add(crate::targets::text_field(text).desired_width(150.0))
                .named(&label)
                .on_hover_text(tip);
        };
        ui.horizontal_wrapped(|ui| {
            named(
                ui,
                &mut self.draft.manufacturer,
                t!("part_draft.manufacturer"),
                t!("part_draft.manufacturer.tip"),
            );
            named(
                ui,
                &mut self.draft.mpn,
                t!("part_draft.mpn"),
                t!("part_draft.mpn.tip"),
            );
        });
        ui.add_space(6.0);
        let mut remove = None;
        egui::Grid::new("part-draft-pins")
            .num_columns(6)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for (row, pin) in self.draft.pins.iter_mut().enumerate() {
                    let what = t!("part_draft.pin", number = row + 1);
                    let mut changed = false;
                    for (text, width, name, tip) in [
                        (
                            &mut pin.number,
                            36.0,
                            t!("part_draft.pin_number", number = row + 1),
                            t!("part_draft.pin_number.tip"),
                        ),
                        (
                            &mut pin.name,
                            90.0,
                            t!("part_draft.pin_name", number = row + 1),
                            t!("part_draft.pin_name.tip"),
                        ),
                    ] {
                        changed |= ui
                            .add(crate::targets::text_field(text).desired_width(width))
                            .named(&name)
                            .on_hover_text(tip)
                            .changed();
                    }
                    let kinds: Vec<String> = KINDS.iter().map(|k| kind_text(*k)).collect();
                    let labels: Vec<&str> = kinds.iter().map(String::as_str).collect();
                    let mut at = KINDS.iter().position(|k| *k == pin.kind).unwrap_or(0);
                    select(
                        ui,
                        ("part-draft-kind", row),
                        &mut at,
                        &labels,
                        &t!("part_draft.pin_kind", number = row + 1),
                        &t!("part_draft.pin_kind.tip"),
                        110.0,
                    );
                    if let Some(kind) = KINDS.get(at) {
                        pin.kind = *kind;
                    }
                    ui.horizontal(|ui| {
                        changed |= page_cell(ui, &mut pin.page, &what, vec![pin.name.clone()], ask);
                    });
                    if changed {
                        pin.confirmed = false;
                    }
                    let unseen = issues
                        .iter()
                        .any(|i| i.pin == Some(row) && i.code == "not_on_page");
                    ui.horizontal(|ui| {
                        confirm_cell(ui, &mut pin.confirmed, unseen, &what);
                    });
                    let gone = t!("part_draft.remove_pin", number = row + 1);
                    if ui
                        .tap_button("\u{d7}")
                        .named(&gone)
                        .on_hover_text(&gone)
                        .clicked()
                    {
                        remove = Some(row);
                    }
                    ui.end_row();
                }
            });
        if let Some(row) = remove {
            self.draft.pins.remove(row);
        }
        ui.horizontal(|ui| {
            if secondary_button(
                ui,
                None,
                &t!("part_draft.add_pin"),
                &t!("part_draft.add_pin.tip"),
                Size::Small,
                self.draft.pins.len() < derive::MAX_DRAFT_PINS,
            )
            .clicked()
            {
                // The next row is usually on the same page as the last one.
                let page = self.draft.pins.last().and_then(|p| p.page);
                self.draft.pins.push(DraftPin {
                    number: (self.draft.pins.len() + 1).to_string(),
                    unit: 1,
                    page,
                    ..DraftPin::default()
                });
            }
        });
    }

    fn package_ui(&mut self, ui: &mut egui::Ui, issues: &[Issue], ask: &mut Ask) {
        let package = &mut self.draft.package;
        egui::Grid::new("part-draft-package")
            .num_columns(4)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                let label = t!("part_draft.label");
                ui.label(&label);
                ui.add(crate::targets::text_field(&mut package.label).desired_width(150.0))
                    .named(&label)
                    .on_hover_text(t!("part_draft.label.tip"));
                ui.end_row();

                let shape = t!("part_draft.family");
                ui.label(&shape);
                let mut names = vec![t!("part_draft.family.choose")];
                names.extend(DraftFamily::ALL.iter().map(|f| family_text(*f)));
                let labels: Vec<&str> = names.iter().map(String::as_str).collect();
                let held = package.family.value;
                let mut at = held
                    .and_then(|h| DraftFamily::ALL.iter().position(|f| *f == h))
                    .map_or(0, |i| i + 1);
                select(
                    ui,
                    "part-draft-family",
                    &mut at,
                    &labels,
                    &shape,
                    &t!("part_draft.family.tip"),
                    220.0,
                );
                let picked = at
                    .checked_sub(1)
                    .and_then(|i| DraftFamily::ALL.get(i))
                    .copied();
                if picked != held {
                    package.family.value = picked;
                    package.family.quote.clear();
                }
                ui.horizontal(|ui| {
                    let words = vec![package.family.quote.clone()];
                    page_cell(ui, &mut package.family.page, &shape, words, ask);
                });
                ui.end_row();

                let leads = t!("part_draft.leads");
                ui.label(&leads);
                let mut count = package.pin_count.value.unwrap_or(0);
                let mut changed = ui
                    .add(egui::DragValue::new(&mut count).range(0..=512).speed(0.1))
                    .named(&leads)
                    .on_hover_text(t!("part_draft.leads.tip"))
                    .changed();
                if changed {
                    package.pin_count.value = (count > 0).then_some(count);
                }
                ui.horizontal(|ui| {
                    let words = vec![count.to_string()];
                    changed |= page_cell(ui, &mut package.pin_count.page, &leads, words, ask);
                });
                if changed {
                    package.pin_count.confirmed = false;
                }
                let unseen = issues.iter().any(|i| {
                    i.code == "not_on_page" && i.section == Section::Package && i.field.is_none()
                });
                ui.horizontal(|ui| {
                    if confirm_cell(ui, &mut package.pin_count.confirmed, unseen, &leads) {
                        package.family.confirmed = package.pin_count.confirmed;
                    }
                });
                ui.end_row();

                if package.family.value == Some(DraftFamily::Module) {
                    let sides = t!("part_draft.sides");
                    ui.label(&sides);
                    let mut four = package.sides.value.unwrap_or_default();
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        for (n, name) in four.iter_mut().zip([
                            t!("part_draft.side.left"),
                            t!("part_draft.side.bottom"),
                            t!("part_draft.side.right"),
                            t!("part_draft.side.top"),
                        ]) {
                            changed |= ui
                                .add(egui::DragValue::new(n).range(0..=256).speed(0.1))
                                .named(&name)
                                .on_hover_text(&name)
                                .changed();
                        }
                    });
                    if changed {
                        package.sides.value = Some(four);
                    }
                    ui.horizontal(|ui| {
                        page_cell(ui, &mut package.sides.page, &sides, Vec::new(), ask);
                    });
                    ui.end_row();
                }
            });
        self.sizes_ui(ui, &PackageField::PACKAGE, issues, ask);
    }

    fn sizes_ui(
        &mut self,
        ui: &mut egui::Ui,
        fields: &[PackageField],
        issues: &[Issue],
        ask: &mut Ask,
    ) {
        let Some(family) = self.draft.package.family.value else {
            ui.label(t!("part_draft.family_first"));
            return;
        };
        egui::Grid::new(("part-draft-sizes", fields.first().map(|f| f.label())))
            .num_columns(4)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for field in fields.iter().copied().filter(|f| f.applies(family)) {
                    let label = field_text(field);
                    let fact = self.draft.field_mut(field);
                    ui.label(&label);
                    let id = egui::Id::new(("part-draft-size", field.label()));
                    let mut text = match self.typed.get(&field) {
                        Some(text) if ui.memory(|m| m.has_focus(id)) => text.clone(),
                        _ => fact.value.map(|s| s.text()).unwrap_or_default(),
                    };
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        let response = ui
                            .add(
                                crate::targets::text_field(&mut text)
                                    .id(id)
                                    .desired_width(110.0)
                                    .suffix(format!(" {}", t!("unit.mm"))),
                            )
                            .named(&label)
                            .on_hover_text(t!("part_draft.size.tip"));
                        if response.changed() {
                            fact.value = Span::parse(&text);
                            changed = true;
                        }
                    });
                    self.typed.insert(field, text);
                    ui.horizontal(|ui| {
                        let words = fact
                            .value
                            .iter()
                            .flat_map(Span::numbers)
                            .map(|n| n.to_string())
                            .collect();
                        changed |= page_cell(ui, &mut fact.page, &label, words, ask);
                    });
                    if changed {
                        fact.confirmed = false;
                    }
                    let unseen = issues
                        .iter()
                        .any(|i| i.field == Some(field) && i.code == "not_on_page");
                    ui.horizontal(|ui| {
                        confirm_cell(ui, &mut fact.confirmed, unseen, &label);
                    });
                    ui.end_row();
                }
            });
    }

    /// The drawing the section leads to: the symbol or the footprint.
    fn picture_ui(&self, ui: &mut egui::Ui, section: Section, colours: [Color32; 4]) {
        let (symbol, footprint) = derive::preview(&self.draft);
        let size = egui::vec2(ui.available_width().min(260.0), 200.0);
        let [ink, copper, muted, surface] = colours;
        match section {
            Section::Pins => {
                let Some(symbol) = symbol else { return };
                let units = symbol.graphics.iter().map(|g| g.unit).max().unwrap_or(1);
                ui.horizontal_wrapped(|ui| {
                    for unit in 1..=units.min(4) {
                        let paths = library::library_geometry_paths(Some(&symbol), None, unit);
                        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                        let (center, extent) = library::library_paths_extent(&paths);
                        let camera = Camera {
                            center,
                            zoom: ((rect.width() - 16.0) / extent.x as f32)
                                .min((rect.height() - 16.0) / extent.y as f32)
                                .clamp(0.01, 60.0),
                            mirror: false,
                            turns: Default::default(),
                            up: Default::default(),
                        };
                        let painter = ui.painter_at(rect);
                        library::paint_library_paths(&painter, rect, camera, &paths, ink);
                        for pin in symbol.pins.iter().filter(|p| p.unit == unit) {
                            let inner = camera.screen(pin.stem_end(), rect);
                            let left = pin.position.x < 0.0;
                            let (align, gap) = if left {
                                (egui::Align2::LEFT_CENTER, 3.0)
                            } else {
                                (egui::Align2::RIGHT_CENTER, -3.0)
                            };
                            painter.text(
                                inner + egui::vec2(gap, 0.0),
                                align,
                                &pin.name,
                                role_font(TextRole::PinName, camera.zoom),
                                muted,
                            );
                        }
                        a11y::name_control(&response, &t!("part_draft.symbol_picture"), None);
                    }
                });
            }
            Section::Package | Section::Land => {
                let Some(footprint) = footprint else { return };
                let image = library_dock::footprint_image(&footprint, copper, muted, surface);
                let texture =
                    ui.ctx()
                        .load_texture("part-draft-footprint", image, TextureOptions::LINEAR);
                let side = size.y.min(ui.available_width());
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(side, side), Sense::hover());
                let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter_at(rect)
                    .image(texture.id(), rect, whole, Color32::WHITE);
                a11y::name_control(&response, &t!("part_draft.footprint_picture"), None);
                let how = if derive::uses_maker_land(&self.draft) {
                    t!("part_draft.land_from_maker")
                } else {
                    t!("part_draft.land_worked_out")
                };
                ui.label(crate::fonts::caption(how).color(muted));
            }
            // The rows show the sizes; the drawing is the datasheet's own page beside them.
            Section::Circuit => {}
        }
    }

    fn section_ui(
        &mut self,
        ui: &mut egui::Ui,
        section: Section,
        issues: &[Issue],
        ask: &mut Ask,
        colours: [Color32; 4],
    ) {
        let tokens = crate::theme::tokens(ui.ctx());
        let own: Vec<&Issue> = issues.iter().filter(|i| i.section == section).collect();
        for issue in own.iter().take(LISTED) {
            let color = match issue.level {
                IssueLevel::Block => tokens.red,
                IssueLevel::Warn => tokens.gold,
            };
            ui.add(egui::Label::new(crate::fonts::caption(&issue.message).color(color)).wrap());
        }
        if own.len() > LISTED {
            let more = t!("part_draft.more_issues", count = own.len() - LISTED);
            ui.label(crate::fonts::caption(more));
        }
        ui.add_space(6.0);
        match section {
            Section::Pins => self.pins_ui(ui, issues, ask),
            Section::Package => self.package_ui(ui, issues, ask),
            Section::Land => {
                ui.add(egui::Label::new(t!("part_draft.land.hint")).wrap());
                self.sizes_ui(ui, &PackageField::LAND, issues, ask);
            }
            Section::Circuit => {
                self.circuit_ui(ui, issues, ask);
                if self.draft.circuit.is_none() {
                    return;
                }
            }
        }
        ui.add_space(8.0);
        self.picture_ui(ui, section, colours);
        ui.add_space(8.0);
        let mut ticked = self.review.is_ticked(&self.draft, section);
        let changed = ui
            .horizontal(|ui| {
                let boxed = checkbox(
                    ui,
                    &mut ticked,
                    &tick_text(section),
                    &t!("part_draft.tick.tip"),
                );
                let label = ui
                    .add(egui::Label::new(tick_text(section)).sense(Sense::click()))
                    .on_hover_text(t!("part_draft.tick.tip"));
                if label.clicked() {
                    ticked = !ticked;
                }
                boxed.changed() || label.clicked()
            })
            .inner;
        if changed {
            self.review.set(&self.draft, section, ticked);
        }
    }

    /// What the checks say about the draft, for a story that fails.
    #[cfg(test)]
    pub(crate) fn issues(&self) -> Vec<Issue> {
        derive::check(&self.draft, &self.text)
    }

    /// The finished part, or the plain reason there is none yet.
    pub(crate) fn finish(&self) -> Result<DraftedPart, String> {
        if self.sheet.is_none() {
            return Err(t!("part_draft.need_sheet"));
        }
        if !self.text_ready() {
            return Err(t!("part_draft.reading"));
        }
        derive::accept(&self.draft, &self.text, &self.review).map_err(|e| match e {
            derive::AcceptError::Issues(open) => {
                t!("part_draft.open_issues", count = open.len())
            }
            derive::AcceptError::NotReviewed(open) => {
                let names: Vec<String> = open.iter().map(|s| section_text(*s).0).collect();
                t!("part_draft.need_ticks", names = names.join(", "))
            }
            derive::AcceptError::Build(why) => why,
        })
    }
}

fn field_text(field: PackageField) -> String {
    use PackageField as F;
    match field {
        F::Pitch => t!("part_draft.size.pitch"),
        F::BodyX => t!("part_draft.size.body_x"),
        F::BodyY => t!("part_draft.size.body_y"),
        F::Height => t!("part_draft.size.height"),
        F::LeadSpanX => t!("part_draft.size.lead_span_x"),
        F::LeadSpanY => t!("part_draft.size.lead_span_y"),
        F::LeadLength => t!("part_draft.size.lead_length"),
        F::LeadWidth => t!("part_draft.size.lead_width"),
        F::ExposedX => t!("part_draft.size.exposed_x"),
        F::ExposedY => t!("part_draft.size.exposed_y"),
        F::LandSpanX => t!("part_draft.size.land_span_x"),
        F::LandSpanY => t!("part_draft.size.land_span_y"),
        F::PadLength => t!("part_draft.size.pad_length"),
        F::PadWidth => t!("part_draft.size.pad_width"),
        F::LandExposedX => t!("part_draft.size.land_exposed_x"),
        F::LandExposedY => t!("part_draft.size.land_exposed_y"),
        F::Overhang => t!("part_draft.size.overhang"),
        F::FirstPad => t!("part_draft.size.first_pad"),
        F::ExposedLeft => t!("part_draft.size.exposed_left"),
        F::ExposedBottom => t!("part_draft.size.exposed_bottom"),
    }
}

impl App {
    /// Open the window for a distributor part and start reading its datasheet.
    pub(crate) fn part_draft_open(&mut self, ctx: &egui::Context, part: &PartResult) {
        let mut open = Box::new(Open::new(part));
        if let Some(saved) = self.part_draft.find(&part.manufacturer, &part.mpn) {
            open.draft = saved.draft.clone();
        }
        let url = part.datasheet_url.trim().to_owned();
        if !url.is_empty() {
            open.draft.sheet.url = url.clone();
            self.part_draft_fetch(ctx, &mut open, url);
        }
        self.part_draft.open = Some(open);
    }

    fn part_draft_fetch(&self, ctx: &egui::Context, open: &mut Open, url: String) {
        #[cfg(test)]
        if let Some(load) = &self.part_draft.test_loader {
            let (tx, rx) = channel();
            let _ = tx.send(load(&url));
            open.loading = Some(rx);
            return;
        }
        if self.browser {
            // Makers' sites refuse downloads from another page; a copy kept earlier still opens.
            match crate::browser::load_by_url(&url) {
                Ok(Some(bytes)) => {
                    let (tx, rx) = channel();
                    let _ = tx.send(Ok(bytes));
                    open.loading = Some(rx);
                }
                _ => open.note = t!("part_draft.attach_in_browser"),
            }
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let (tx, rx) = channel();
                open.loading = Some(rx);
                let ctx = ctx.clone();
                let spawned = std::thread::Builder::new()
                    .name("pcbcraft-part-draft-load".into())
                    .spawn(move || {
                        let bytes = pcbcraft_datasheet::load_bytes(&url).map_err(|e| e.to_string());
                        let _ = tx.send(bytes);
                        ctx.request_repaint();
                    });
                if let Err(why) = spawned {
                    open.note = why.to_string();
                }
            }
        }
    }

    /// Take a PDF the person picked or dropped while the window is open.
    pub(crate) fn part_draft_take_file(&mut self, name: &str, bytes: Vec<u8>) {
        if let Some(open) = &mut self.part_draft.open {
            open.take_sheet(name, bytes);
        }
    }

    fn part_draft_attach(&mut self) {
        if self.host.takes_bytes() {
            self.webfs_pick_part_sheet();
        } else {
            self.open_chooser(crate::path_chooser::Purpose::PartSheet);
        }
    }

    /// Draw the window while it is open.
    pub(crate) fn part_draft_window(&mut self, ctx: &egui::Context) {
        let Some(mut open) = self.part_draft.open.take() else {
            return;
        };
        for file in ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files)) {
            library_drop::read(file, Arc::clone(&open.inbox), ctx.clone());
        }
        open.poll(ctx);
        let model = self.assistant_provider();
        let mut next = open.take_answer();
        let named = model
            .as_ref()
            .map(|(m, pictures)| (m.label(), *pictures))
            .map_err(Clone::clone);
        let issues = if open.text_ready() {
            derive::check(&open.draft, &open.text)
        } else {
            Vec::new()
        };
        let texts: Vec<(String, String)> = Section::ALL.map(section_text).to_vec();
        let tabs: Vec<TabItem<'_>> = Section::ALL
            .iter()
            .zip(&texts)
            .map(|(section, (label, tip))| {
                let mut item = TabItem::new(label, tip);
                let blocks = issues
                    .iter()
                    .filter(|i| i.section == *section && i.level == IssueLevel::Block)
                    .count();
                if blocks > 0 {
                    item.badge = Some((blocks.to_string(), BadgeKind::Error));
                } else if open.review.is_ticked(&open.draft, *section) {
                    item.badge = Some((t!("part_draft.compared"), BadgeKind::Success));
                }
                item
            })
            .collect();
        let finished = open.finish();
        let note = match (&finished, open.note.is_empty()) {
            (_, false) => Some(open.note.clone()),
            (Err(why), true) => Some(why.clone()),
            (Ok(_), true) => None,
        };
        let title = t!("part_draft.title", mpn = open.draft.mpn);
        let cancel = (t!("part_draft.cancel"), t!("part_draft.cancel.tip"));
        let save = (t!("part_draft.save"), t!("part_draft.save.tip"));
        let screen = ctx.content_rect();
        let width = WIDTH.min(screen.width() - 24.0);
        let spec = Dialog {
            id: "part-draft",
            title: &title,
            width,
            tabs: &tabs,
            note: note.as_deref(),
            cancel: Some((&cancel.0, &cancel.1)),
            primary: (&save.0, &save.1),
        };
        let theme = self.colours();
        let colours = [self.accent(), theme.canvas.pad, theme.muted, theme.surface];
        let mut tab = open.tab;
        let mut ask: Ask = None;
        let mut attach = false;
        let height = (screen.height() * 0.8 - 200.0).max(240.0);
        let busy = self.chooser_open();
        let (outcome, _) = dialog::show_with_extra(ctx, &spec, &mut tab, None, busy, |ui, tab| {
            let section = Section::ALL.get(tab).copied().unwrap_or(Section::Pins);
            let mut page = |ui: &mut egui::Ui, open: &mut Open, height: f32| {
                ui.horizontal_wrapped(|ui| {
                    attach |= secondary_button(
                        ui,
                        None,
                        &t!("part_draft.attach"),
                        &t!("part_draft.attach.tip"),
                        Size::Small,
                        true,
                    )
                    .clicked();
                    if !open.draft.sheet.url.is_empty() {
                        ui.hyperlink_to(t!("part_draft.web"), &open.draft.sheet.url)
                            .on_hover_text(t!("part_draft.web.tip"));
                    }
                    if open.loading.is_some() {
                        ui.label(t!("part_draft.loading"));
                    }
                });
                ui.add_space(4.0);
                match &mut open.sheet {
                    Some(sheet) => sheet.ui(ui, height - 32.0),
                    None => {
                        ui.add(egui::Label::new(t!("part_draft.no_sheet")).wrap());
                    }
                }
            };
            if width >= SIDE_BY_SIDE {
                ui.columns(2, |sides| {
                    if let [left, right] = sides {
                        page(left, &mut open, height);
                        egui::ScrollArea::vertical()
                            .id_salt(("part-draft-values", tab))
                            .max_height(height)
                            .auto_shrink([false, true])
                            .show(right, |ui| {
                                if open.read_ui(ui, &named) {
                                    next = Some(Topic::Pins);
                                }
                                ui.add_space(8.0);
                                open.section_ui(ui, section, &issues, &mut ask, colours);
                            });
                    }
                });
            } else {
                page(ui, &mut open, 300.0);
                ui.add_space(8.0);
                if open.read_ui(ui, &named) {
                    next = Some(Topic::Pins);
                }
                open.section_ui(ui, section, &issues, &mut ask, colours);
            }
        });
        open.tab = tab;
        if let (Some(topic), Ok((provider, pictures))) = (next, &model) {
            open.note.clear();
            open.ask_model(ctx, topic, provider.as_ref(), *pictures);
        }
        if let (Some((page, words)), Some(sheet)) = (ask, &mut open.sheet) {
            sheet.page = (page as usize).saturating_sub(1);
            sheet.marks = words;
            ctx.request_repaint();
        }
        if attach {
            self.part_draft_attach();
        }
        match outcome {
            Outcome::Primary => match open.finish() {
                Ok(made) => {
                    let saved = Saved {
                        draft: open.draft.clone(),
                        made,
                    };
                    self.message = t!("part_draft.saved", mpn = saved.made.part.mpn);
                    self.distributor_place_drafted(&saved);
                    self.part_draft.keep(saved);
                }
                Err(why) => {
                    open.note.clear();
                    self.message = why;
                    self.part_draft.open = Some(open);
                }
            },
            Outcome::Cancel => {}
            Outcome::Open => self.part_draft.open = Some(open),
        }
    }
}

#[cfg(test)]
impl Open {
    /// The datasheet page on screen, counted from 1.
    pub(crate) fn shown_page(&self) -> Option<usize> {
        self.sheet.as_ref().map(|s| s.page + 1)
    }
}

#[cfg(test)]
mod record_height_load_tests {
    use super::Saved;
    use super::State;
    use pcbcraft_library::part_draft::{DraftedPart, PartDraft};
    use pcbcraft_library::{FootprintDefinition, PackageFamily, PackageKey, Part};
    use pcbcraft_library::{FootprintSource, MpnSource, SymbolDefinition, Verification};

    type Outcome = Result<(), String>;

    fn sample_part(height_mm: f64) -> Part {
        Part {
            id: 1,
            manufacturer: "M".into(),
            mpn: "P".into(),
            base_mpn: String::new(),
            orderables: Vec::new(),
            family: None,
            category: String::new(),
            lifecycle: String::new(),
            msl: None,
            datasheet: None,
            symbol: "S".into(),
            footprint: "F".into(),
            package_key: PackageKey {
                family: PackageFamily::Sot,
                pin_count: 5,
                pitch_mm: 0.95,
                body_length_mm: 2.9,
                body_width_mm: 1.6,
                lead_span_mm: 1.6,
                exposed_pad_mm: 0.0,
                height_mm,
                courtyard_half_x: None,
                courtyard_half_y: None,
            },
            footprint_source: FootprintSource::Generated,
            model3d: None,
            pins: vec![],
            limits: Default::default(),
            requirements: vec![],
            layout_notes: vec![],
            circuit: None,
            verification: Verification::default(),
            mpn_source: MpnSource::Distributor,
            attribution: vec![],
            import_warnings: vec![],
        }
    }

    fn saved_with_heights(record_h: f64, body_h: f64) -> Saved {
        Saved {
            draft: PartDraft::default(),
            made: DraftedPart {
                symbol: SymbolDefinition {
                    name: String::new(),
                    reference: String::new(),
                    value: String::new(),
                    description: String::new(),
                    keywords: String::new(),
                    footprint: String::new(),
                    set: String::new(),
                    pins: vec![],
                    graphics: vec![],
                    extends: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    retained: vec![],
                },
                footprint: FootprintDefinition::default(),
                part: sample_part(record_h),
                body: serde_json::json!({
                    "family": "sot",
                    "height_mm": body_h,
                    "size_mm": [1.6, 2.9],
                })
                .to_string(),
            },
        }
    }

    #[test]
    fn stored_drafted_part_height_is_reconciled_when_storage_loads() -> Outcome {
        let saved = saved_with_heights(1.0, 1.45);
        let text = serde_json::to_string(&vec![saved]).map_err(|e| e.to_string())?;
        let mut state = State::default();
        state.load(&text);
        let height = state
            .saved
            .first()
            .ok_or("expected one saved part")?
            .made
            .part
            .package_key
            .height_mm;
        assert_eq!(height, 1.45);
        Ok(())
    }
}

#[cfg(test)]
mod read_stop_tests {
    use super::*;
    use pcbcraft_assistant::{ChatRequest, Done, MemProvider, ModelProvider, Protocol};
    use pcbcraft_library::part_draft::Topic;
    use pcbcraft_library::sources::PartResult;
    use serde_json::Value;
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    fn sample_part() -> PartResult {
        PartResult {
            source: "test".into(),
            mpn: "T".into(),
            manufacturer: "M".into(),
            description: String::new(),
            kind: String::new(),
            distributor: String::new(),
            sku: String::new(),
            stock: 0,
            price_breaks: Vec::new(),
            lifecycle: String::new(),
            datasheet_url: String::new(),
            product_url: String::new(),
            retrieved_at: 0,
            package: String::new(),
        }
    }

    fn ready_open() -> Result<Open, String> {
        let mut open = Open::new(&sample_part());
        let pages = vec!["Pin Functions\n1 IN+".to_string()];
        let bytes = pcbcraft_datasheet::fixtures::text_pages(&pages);
        open.take_sheet("t.pdf", bytes);
        if open.sheet.is_none() {
            return Err(format!("the test sheet did not open: {}", open.note));
        }
        // The window reads page text a little per frame, so read until every page is in.
        let ctx = egui::Context::default();
        while !open.text_ready() {
            open.read_text(&ctx);
        }
        Ok(open)
    }

    /// A pin table of one row, as a model would send it.
    fn one_pin(name: &str) -> Value {
        MemProvider::text_reply(&format!(
            r#"{{"package": "SOT-23-5", "pins": [{{"number": "1", "name": "{name}", "kind": "output", "unit": 1, "page": 1}}]}}"#
        ))
    }

    /// Keeps the request and its callback until the test answers it.
    #[derive(Default)]
    struct HeldProvider(Mutex<Option<(ChatRequest, Done<Value>)>>);

    impl HeldProvider {
        fn take(&self) -> Result<(ChatRequest, Done<Value>), String> {
            let held = self.0.lock().map_err(|e| e.to_string())?.take();
            held.ok_or_else(|| "no question reached the provider".into())
        }
    }

    /// Contract: crates/assistant/src/provider.rs
    impl ModelProvider for HeldProvider {
        fn kind(&self) -> pcbcraft_assistant::ProviderKind {
            pcbcraft_assistant::ProviderKind::Cloud
        }
        fn wire(&self) -> pcbcraft_assistant::Protocol {
            Protocol::OpenAi
        }
        fn label(&self) -> String {
            "held".into()
        }
        fn send(&self, request: ChatRequest, done: Done<Value>) {
            if let Ok(mut slot) = self.0.lock() {
                *slot = Some((request, done));
            }
        }
    }

    #[test]
    fn pressing_stop_leaves_draft_values_unchanged() -> Result<(), String> {
        let mut open = ready_open()?;
        let ctx = egui::Context::default();
        let provider = HeldProvider::default();
        open.ask_model(&ctx, Topic::Pins, &provider, false);
        assert!(open.asked.is_some());
        let before = open.draft.clone();
        open.press_stop_read();
        let (_, done) = provider.take()?;
        done(Ok(one_pin("LATE")));
        assert!(open.take_answer().is_none());
        assert_eq!(open.draft, before);
        Ok(())
    }

    #[test]
    fn pressing_stop_sends_no_follow_on_question() -> Result<(), String> {
        let mut open = ready_open()?;
        let provider = MemProvider::new(
            Protocol::OpenAi,
            vec![
                Ok(one_pin("OUT")),
                Ok(MemProvider::text_reply("{}")),
                Ok(MemProvider::text_reply("{}")),
            ],
        );
        let ctx = egui::Context::default();
        open.may_send = true;
        open.ask_model(&ctx, Topic::Pins, &provider, false);
        open.press_stop_read();
        assert!(open.take_answer().is_none());
        assert_eq!(provider.requests(), 1);
        Ok(())
    }

    #[test]
    fn new_read_after_stop_works_and_late_stopped_reply_does_not_apply() -> Result<(), String> {
        let mut open = ready_open()?;
        let ctx = egui::Context::default();
        let stopped = HeldProvider::default();
        open.ask_model(&ctx, Topic::Pins, &stopped, false);
        open.press_stop_read();
        assert!(open.draft.pins.is_empty());
        let provider = MemProvider::new(Protocol::OpenAi, vec![Ok(one_pin("OUT"))]);
        open.ask_model(&ctx, Topic::Pins, &provider, false);
        let (_, done) = stopped.take()?;
        done(Ok(one_pin("LATE")));
        assert!(open.take_answer().is_some());
        assert_eq!(provider.requests(), 1);
        let names: Vec<&str> = open.draft.pins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["OUT"]);
        Ok(())
    }

    #[test]
    fn pressing_stop_read_must_cancel_the_in_flight_question() -> Result<(), String> {
        let mut open = ready_open()?;
        let ctx = egui::Context::default();
        let provider = HeldProvider::default();
        open.ask_model(&ctx, Topic::Pins, &provider, false);
        let (request, _done) = provider.take()?;
        let flag = request.cancel.ok_or("the question has no cancel flag")?;
        assert!(!flag.load(Ordering::Relaxed));
        open.press_stop_read();
        assert!(
            flag.load(Ordering::Relaxed),
            "Stop did not cancel the question"
        );
        Ok(())
    }

    #[test]
    fn closing_make_from_datasheet_while_read_in_flight_sets_cancel_flag() -> Result<(), String> {
        let mut open = ready_open()?;
        let ctx = egui::Context::default();
        let provider = HeldProvider::default();
        open.ask_model(&ctx, Topic::Pins, &provider, false);
        let (request, _done) = provider.take()?;
        let flag = request.cancel.ok_or("the question has no cancel flag")?;
        assert!(!flag.load(Ordering::Relaxed));
        drop(open);
        assert!(
            flag.load(Ordering::Relaxed),
            "closing the window did not cancel the question"
        );
        Ok(())
    }

    #[test]
    fn saving_part_while_read_in_flight_sets_cancel_flag() -> Result<(), String> {
        let mut open = ready_open()?;
        let ctx = egui::Context::default();
        let provider = HeldProvider::default();
        open.ask_model(&ctx, Topic::Pins, &provider, false);
        let (request, _done) = provider.take()?;
        let flag = request.cancel.ok_or("the question has no cancel flag")?;
        assert!(!flag.load(Ordering::Relaxed));
        // Saving accepts the part and drops the window without putting it back.
        drop(open);
        assert!(
            flag.load(Ordering::Relaxed),
            "saving the part did not cancel the question"
        );
        Ok(())
    }

    #[test]
    fn replacing_open_draft_while_read_in_flight_sets_cancel_flag() -> Result<(), String> {
        let mut state = State::default();
        let mut open = ready_open()?;
        let ctx = egui::Context::default();
        let provider = HeldProvider::default();
        open.ask_model(&ctx, Topic::Pins, &provider, false);
        let (request, _done) = provider.take()?;
        let flag = request.cancel.ok_or("the question has no cancel flag")?;
        state.open = Some(Box::new(open));
        state.open = Some(Box::new(Open::new(&sample_part())));
        assert!(
            flag.load(Ordering::Relaxed),
            "replacing the draft did not cancel the question"
        );
        Ok(())
    }
}
