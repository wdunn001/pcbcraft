//! Part sources in the library list: remote cards sit beside local parts. The open library (`OpenLibrarySource`) lists and imports them.
//!
//! # Rules
//! - Desktop uses `with_online_fetcher`. The browser uses `with_web_transport`. `CacheOnly` stays offline. Tests use `App::use_open_source`.
//! - A browser search repeats each frame until the transport is idle. A cross-origin refusal shows its explanation.
//! - The Online results line says what is kept locally. It says how old the oldest saved list is. Offline mode shows saved parts only.
//! - Open-library cards join distributor stock when a distributor is on. Parts are looked up one at
//!   a time on a worker, only after the distributor search has answered, so the search goes first.
//!
//! # Dependencies
//! - crates/library/src/open_library.rs
//! - crates/library/src/celestial.rs
//! - crates/library/src/cad_cache.rs
//! - crates/library/src/sources.rs
//! - crates/library/src/web_transport.rs
//! - crates/ui-egui/src/distributors.rs
use super::*;
use crate::library_workspace::sources::CELESTIAL_KEY;
use pcbcraft_library::cad::CadSource;
use pcbcraft_library::cad_cache::{CacheStats, CadCache};
use pcbcraft_library::celestial::{self, CelestialSource};
use pcbcraft_library::open_library::{self, CardScope, FetchError, Fetcher, OpenLibrarySource};
use pcbcraft_library::sources::{PartResult, PartSource, merge_distributor_fields, part_match_key};
use pcbcraft_library::web_transport::WebTransport;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

/// Longest pause between two stock lookups, whatever a distributor asks for. The answer cache
/// still holds a longer pause; this only bounds the timer.
const LONGEST_WAIT_SECS: u64 = 3600;

/// Offline transport: it answers nothing, so only files already kept here are served.
///
/// Contract: crates/library/src/open_library.rs (Fetcher)
pub(super) struct CacheOnly;

/// Contract: crates/library/src/open_library.rs
impl Fetcher for CacheOnly {
    fn get(&self, _url: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::Offline(
            "Online parts are read from this computer only for now.".into(),
        ))
    }
}

/// One transport for every online library, so they share its pace and its Offline switch.
struct Shared(Arc<dyn Fetcher>);

/// Contract: crates/library/src/open_library.rs
impl Fetcher for Shared {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.0.get(url)
    }
}

/// What a search was asked for, so a changed switch asks again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asked {
    scope: CardScope,
    open: bool,
    celestial: bool,
}

/// Whether a card comes from an online library whose files can be read, not from a shop.
pub(super) fn is_library_card(part: &PartResult) -> bool {
    part.source == open_library::SOURCE_NAME || part.source == celestial::SOURCE_NAME
}

/// The cards of every library asked, and why a library gave none. An error only when all failed.
///
/// # Rules
/// - A library that fails is named, and the other's cards still show.
fn search_libraries(
    open: Option<&OpenLibrarySource>,
    celestial: Option<&CelestialSource>,
    scope: CardScope,
    query: &str,
) -> Result<Value, String> {
    let answers = [
        open.map(|s| s.search_cards(scope, query)),
        celestial.map(|s| s.search_cards(scope, query)),
    ];
    let asked = answers.iter().flatten().count();
    let mut parts: Vec<PartResult> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for answer in answers.into_iter().flatten() {
        match answer {
            Ok(cards) => parts.extend(cards),
            Err(e) => failed.push(e.to_string()),
        }
    }
    let failed_text = failed.join(" ");
    if asked > 0 && failed.len() == asked {
        return Err(failed_text);
    }
    Ok(json!({"parts": parts, "failed": failed_text}))
}

/// An online search running on a worker.
struct Search {
    query: String,
    asked: Asked,
    rx: Receiver<Result<Value, String>>,
    /// Set by the worker when the browser transport left a request unanswered during this search.
    partial: Arc<AtomicBool>,
}

/// Distributor answers for the open-library cards of one query.
#[derive(Default)]
struct StockJoin {
    query: String,
    /// The Offline switch was on when these were asked.
    offline: bool,
    /// By `part_match_key`; `None` for a part the distributor does not carry or could not answer.
    found: BTreeMap<String, Option<PartResult>>,
    /// The part number being looked up, and where its answer arrives.
    lookup: Option<(String, library_dock::Reply)>,
    /// `egui` time before which no lookup starts.
    not_before: f64,
}

#[derive(Default)]
/// Online part search state: transport, search request and results.
pub(super) struct PartSources {
    source: Option<Arc<OpenLibrarySource>>,
    /// The Celestial library over the same transport; asked only once switched on.
    celestial: Option<Arc<CelestialSource>>,
    /// Set by the desktop app so the Offline toggle can stop all requests.
    offline: Option<Arc<AtomicBool>>,
    /// The browser transport, when this is the web build.
    web: Option<Arc<WebTransport>>,
    /// The search in flight, and the last answer with the query it was for.
    search: Option<Search>,
    answer: Option<(String, Result<Vec<PartResult>, String>)>,
    /// What the last answer was asked for, so switching Symbols and Footprints asks again.
    answer_for: Option<Asked>,
    /// Why one of several libraries gave nothing for the last answer.
    answer_failed: String,
    stock: StockJoin,
    notice: String,
}

impl PartSources {
    /// Drop the joined distributor answers, after the keys or the switches changed.
    pub(super) fn forget_stock(&mut self) {
        self.stock = StockJoin::default();
    }
    /// The Offline switch, when the host gave one.
    pub(super) fn offline_flag(&self) -> Option<Arc<AtomicBool>> {
        self.offline.clone()
    }
    /// Whether the window runs in a browser page.
    pub(super) fn in_browser(&self) -> bool {
        self.web.is_some()
    }
    /// The open source, when it is switched on.
    pub(super) fn open(&self) -> Option<Arc<OpenLibrarySource>> {
        self.source.clone()
    }
    /// The first card of the last answer that came from the library called `name`.
    #[cfg(test)]
    pub(super) fn source_for_test(&self, name: &str) -> Option<PartResult> {
        let (_, parts) = self.answer.as_ref()?;
        parts
            .as_ref()
            .ok()?
            .iter()
            .find(|p| p.source == name)
            .cloned()
    }
    /// The online library a card came from.
    pub(super) fn library_of(&self, part: &PartResult) -> Option<Arc<dyn CadSource>> {
        if part.source == celestial::SOURCE_NAME {
            return self.celestial.clone().map(|s| s as Arc<dyn CadSource>);
        }
        self.source.clone().map(|s| s as Arc<dyn CadSource>)
    }
}

/// Bytes as a short size: `812 KB`, `3.2 MB`, `1.5 GB`.
fn short_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB * KB {
        format!("{:.0} KB", (b / KB).max(if bytes > 0 { 1.0 } else { 0.0 }))
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / (KB * KB))
    } else {
        format!("{:.1} GB", b / (KB * KB * KB))
    }
}

/// One plain line for a distributor search row: number, package when known, then stock and price.
pub(super) fn distributor_row_line(part: &PartResult) -> String {
    let mut bits = Vec::new();
    if !part.sku.is_empty() {
        bits.push(part.sku.as_str());
    }
    if !part.package.is_empty() {
        bits.push(part.package.as_str());
    }
    let stock = stock_line(part);
    bits.push(stock.as_str());
    bits.join(" \u{b7} ")
}

/// One plain line about a result's stock, plus the first price break if any.
pub(super) fn stock_line(part: &PartResult) -> String {
    let stock = if part.stock == 0 {
        "out of stock".to_string()
    } else {
        format!("{} in stock", part.stock)
    };
    let price = part.price_breaks.first().map(|b| {
        format!(
            "from {:.2} {} each at {}",
            b.unit_price, b.currency, b.quantity
        )
    });
    match price {
        Some(price) => format!("{stock} · {price}"),
        None => stock,
    }
}

impl App {
    /// The line about the online cache: what it holds against its cap, and how
    /// old the oldest saved list is. `now` is seconds since the Unix epoch.
    ///
    /// # Rules
    /// - Ages are whole hours below two days and whole days above, never a date.
    /// - The text comes from the catalog; this only picks the key and the numbers.
    pub(super) fn cache_line(&self, stats: &CacheStats, now: u64) -> String {
        let size = short_size(stats.bytes + stats.listing_bytes);
        let cap = short_size(stats.cap);
        let age = match stats.oldest_age_secs(now) {
            None => t!("library.dock.cache_age.none"),
            Some(s) if s < 3600 => t!("library.dock.cache_age.fresh"),
            Some(s) if s < 48 * 3600 => self
                .catalog
                .plural("library.dock.cache_age.hours", s / 3600),
            Some(s) => self
                .catalog
                .plural("library.dock.cache_age.days", s / 86_400),
        };
        t!("library.dock.cache_line", size = size, cap = cap, age = age)
    }
    /// Online parts for the library list, with each source's credit line.
    ///
    /// # Rules
    /// - Reads go through the cached source; nothing is fetched without a query.
    /// - A browser search that left requests waiting is asked again next frame.
    /// - The Open library switch hides the open library alone; each distributor has its own.
    ///
    /// # Dependencies
    /// - crates/library/src/open_library.rs
    /// - crates/library/src/sources.rs
    pub(super) fn online_parts(&mut self, ui: &mut egui::Ui) -> Vec<(PartResult, String)> {
        let mut parts = self.distributor_parts(ui);
        if !self.dock.hide_online || self.celestial_on() {
            parts.extend(self.open_parts(ui));
        }
        parts
    }
    /// One line that offers the Celestial library while it is off, with its terms on hover.
    fn offer_celestial(&mut self, ui: &mut egui::Ui) {
        if self.celestial_on() {
            return;
        }
        if ui
            .button(t!("library.dock.turn_on_celestial"))
            .on_hover_text(t!("libws.sources.row.celestial.tip"))
            .clicked()
        {
            self.library_source_set(CELESTIAL_KEY, true);
        }
    }
    /// The online libraries' share of [`App::online_parts`].
    fn open_parts(&mut self, ui: &mut egui::Ui) -> Vec<(PartResult, String)> {
        let muted = self.muted();
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.label(crate::fonts::caption(text).color(muted));
        };
        {
            if let Some(why) = self.part_sources.web.as_ref().and_then(|w| w.blocked()) {
                note(ui, &why);
                return Vec::new();
            }
            if self.part_sources.source.is_none() {
                note(
                    ui,
                    "Part sources are off. Only parts on this computer are listed.",
                );
                if ui
                    .button(t!("library.dock.turn_on_open_library"))
                    .on_hover_text(t!("library.dock.turn_on_open_library.tip"))
                    .clicked()
                {
                    self.use_open_source(Box::new(CacheOnly), None);
                }
                if !self.part_sources.notice.is_empty() {
                    ui.label(crate::fonts::caption(&self.part_sources.notice));
                }
                return Vec::new();
            }
            let query = self.part_search.trim().to_owned();
            let scope = match self.dock.view {
                library_dock::ViewKind::Symbols => CardScope::Symbols,
                library_dock::ViewKind::Footprints => CardScope::Footprints,
                library_dock::ViewKind::Both => CardScope::Both,
            };
            if query.chars().count() < 2 {
                note(ui, "Type a part number or keyword to search the sources.");
                return Vec::new();
            }
            let Some(source) = self.part_sources.source.clone() else {
                return Vec::new();
            };
            let celestial = self
                .part_sources
                .celestial
                .clone()
                .filter(|_| self.celestial_on());
            let wanted = Asked {
                scope,
                open: !self.dock.hide_online,
                celestial: celestial.is_some(),
            };
            // Collect a finished search, then start the next one when the box changed.
            if let Some(search) = self.part_sources.search.take() {
                match search.rx.try_recv() {
                    Ok(_) if search.partial.load(Ordering::SeqCst) => {
                        // Requests are still out: this answer is partial, ask again next frame.
                        ui.ctx().request_repaint();
                    }
                    Ok(result) => {
                        let mut failed = String::new();
                        let parts = result.and_then(|mut v| {
                            failed = v["failed"].as_str().unwrap_or_default().to_owned();
                            serde_json::from_value::<Vec<PartResult>>(v["parts"].take())
                                .map_err(|e| e.to_string())
                        });
                        self.part_sources.answer = Some((search.query, parts));
                        self.part_sources.answer_for = Some(search.asked);
                        self.part_sources.answer_failed = failed;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        self.part_sources.search = Some(search);
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                }
            }
            let answered = self.part_sources.answer_for == Some(wanted)
                && self
                    .part_sources
                    .answer
                    .as_ref()
                    .is_some_and(|(q, _)| *q == query);
            if !answered && self.part_sources.search.is_none() {
                let (worker, asked) = (source.clone(), query.clone());
                let partial = Arc::new(AtomicBool::new(false));
                let (flag, web) = (partial.clone(), self.part_sources.web.clone());
                let reply = library_dock::spawn_read(ui.ctx(), move || {
                    let before = web.as_ref().map(|w| w.pending_served());
                    let open = wanted.open.then_some(worker.as_ref());
                    let out = search_libraries(open, celestial.as_deref(), scope, &asked);
                    if before != web.as_ref().map(|w| w.pending_served()) {
                        flag.store(true, Ordering::SeqCst);
                    }
                    out
                });
                self.part_sources.search = Some(Search {
                    query: query.clone(),
                    asked: wanted,
                    rx: reply,
                    partial,
                });
            }
            if self.part_sources.search.is_some() {
                note(ui, "Searching the open library...");
            }
            let offline = self
                .part_sources
                .offline
                .as_ref()
                .is_some_and(|f| f.load(Ordering::SeqCst));
            let line = self.cache_line(&source.cache().stats(), pcbcraft_clock::unix_secs());
            let line = if offline {
                t!("library.dock.offline_note", line = line)
            } else {
                line
            };
            ui.label(crate::fonts::caption(line).color(muted))
                .on_hover_text(t!("library.dock.cache_line.tip"));
            self.offer_celestial(ui);
            if !self.part_sources.answer_failed.is_empty() {
                note(ui, &self.part_sources.answer_failed);
            }
            let name = match (wanted.open, wanted.celestial) {
                (false, true) => celestial::SOURCE_NAME.to_owned(),
                (true, true) => format!(
                    "{}, {}",
                    PartSource::name(source.as_ref()),
                    celestial::SOURCE_NAME
                ),
                _ => PartSource::name(source.as_ref()).to_owned(),
            };
            let open_cards = match self.part_sources.answer.as_ref() {
                None => None,
                Some((_, Err(e))) => {
                    note(ui, e);
                    None
                }
                Some((q, Ok(parts))) if parts.is_empty() => {
                    note(ui, &format!("{name} has nothing for \"{q}\"."));
                    None
                }
                Some((_, Ok(parts))) => Some(parts.clone()),
            };
            match open_cards {
                None => Vec::new(),
                Some(cards) => self
                    .join_distributor_into_cards(ui, &query, offline, cards)
                    .into_iter()
                    .map(|p| {
                        let credit = self
                            .part_sources
                            .library_of(&p)
                            .map(|s| format!("{}. {}", s.license().name, s.attribution().text))
                            .unwrap_or_default();
                        (p, credit)
                    })
                    .collect(),
            }
        }
    }

    /// The cards with the stock found so far, starting the next lookup when one is due.
    ///
    /// # Rules
    /// - One part is looked up at a time, on a worker; each answer shows as soon as it is in.
    /// - No lookup starts while either search is still running, so the distributor search never
    ///   waits behind the cards for its turn to ask.
    /// - A miss or a failure is kept for this query, so a card is not asked for again each frame.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/distributors.rs (`look_up`)
    /// - crates/library/src/sources.rs (`merge_distributor_fields`)
    fn join_distributor_into_cards(
        &mut self,
        ui: &egui::Ui,
        query: &str,
        offline: bool,
        cards: Vec<PartResult>,
    ) -> Vec<PartResult> {
        let now = ui.input(|i| i.time);
        let searched = self.distributors_settled() && self.part_sources.search.is_none();
        let stock = &mut self.part_sources.stock;
        if stock.query != query || stock.offline != offline {
            *stock = StockJoin {
                query: query.to_owned(),
                offline,
                ..StockJoin::default()
            };
        }
        if let Some((key, reply)) = stock.lookup.take() {
            match reply.try_recv() {
                Ok(Ok(answer)) => {
                    if let Some(secs) = answer["wait"].as_u64() {
                        stock.not_before = now + secs.min(LONGEST_WAIT_SECS) as f64;
                    } else {
                        let part = serde_json::from_value(answer["part"].clone());
                        stock.found.insert(key, part.unwrap_or_default());
                    }
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    stock.found.insert(key, None);
                }
                Err(TryRecvError::Empty) => stock.lookup = Some((key, reply)),
            }
        }
        if searched
            && stock.lookup.is_none()
            && let Some(card) = cards
                .iter()
                // The Celestial library names its parts maker first, which no shop would match.
                .filter(|c| c.source == open_library::SOURCE_NAME)
                .find(|c| !stock.found.contains_key(&part_match_key(&c.mpn)))
        {
            if now < stock.not_before {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(
                        stock.not_before - now,
                    ));
            } else if let Some(reply) = self.distributors.look_up(ui.ctx(), &card.mpn, offline) {
                stock.lookup = Some((part_match_key(&card.mpn), reply));
            }
        }
        cards
            .into_iter()
            .map(|card| match stock.found.get(&part_match_key(&card.mpn)) {
                Some(Some(part)) => merge_distributor_fields(card, part),
                _ => card,
            })
            .collect()
    }
    /// Switch the open source on over `fetcher`, keeping files in `cache_dir`
    /// (the default folder when `None` and the session has a settings folder, memory otherwise).
    pub(super) fn use_open_source(
        &mut self,
        fetcher: Box<dyn Fetcher>,
        cache_dir: Option<std::path::PathBuf>,
    ) {
        // The user cache folder is only for a window whose session has a settings folder;
        // a session without one (a test, an embedded host) keeps its answers in memory.
        let has_folder = self.user_config().folder().is_some();
        let from_settings = || {
            if has_folder {
                self.user_config().folder().map(|f| f.join("online"))
            } else {
                None
            }
        };
        let folder = cache_dir.or_else(from_settings);
        let cache = || match &folder {
            Some(dir) => CadCache::open(dir),
            None => CadCache::in_memory(),
        };
        let fetcher: Arc<dyn Fetcher> = Arc::from(fetcher);
        self.part_sources.celestial = Some(Arc::new(CelestialSource::new(
            Box::new(Shared(fetcher.clone())),
            cache(),
        )));
        self.part_sources.source = Some(Arc::new(OpenLibrarySource::new(
            Box::new(Shared(fetcher)),
            cache(),
        )));
        self.part_sources.search = None;
        self.part_sources.answer = None;
        self.part_sources.answer_for = None;
    }
    /// Hand the open source a live transport and its offline switch; the
    /// Online source is then on from the start. Called by the desktop app.
    pub fn with_online_fetcher(
        mut self,
        fetcher: Box<dyn Fetcher>,
        offline: Arc<AtomicBool>,
    ) -> Self {
        self.use_open_source(fetcher, None);
        self.part_sources.offline = Some(offline);
        self
    }
    /// Hand the open source the browser's transport. Called by the web build;
    /// the Online source is then on from the start.
    pub fn with_web_transport(
        mut self,
        transport: Arc<WebTransport>,
        offline: Arc<AtomicBool>,
    ) -> Self {
        self.use_open_source(Box::new(transport.clone()), None);
        self.part_sources.web = Some(transport);
        self.part_sources.offline = Some(offline);
        self
    }
    /// Give the open source an offline switch, as the desktop app does. Tests only.
    #[cfg(test)]
    pub(super) fn part_sources_offline_for_test(&mut self, flag: Arc<AtomicBool>) {
        self.part_sources.offline = Some(flag);
    }
    /// True when the stock lookup of this part number has ended, with or without a part.
    #[cfg(test)]
    pub(super) fn stock_lookup_ended(&self, mpn: &str) -> bool {
        self.part_sources
            .stock
            .found
            .contains_key(&part_match_key(mpn))
    }
    /// Seed the open-library search answer for a story (recorded CAD cards, no fetch).
    #[cfg(test)]
    pub(super) fn set_open_library_cards_for_test(
        &mut self,
        query: &str,
        scope: CardScope,
        parts: Vec<PartResult>,
    ) {
        self.part_sources.answer = Some((query.to_owned(), Ok(parts)));
        self.part_sources.answer_for = Some(Asked {
            scope,
            open: !self.dock.hide_online,
            celestial: self.celestial_on(),
        });
        self.part_sources.search = None;
        self.part_sources.forget_stock();
    }
    /// Where the part search stands, in words, for a failing story to print.
    #[cfg(test)]
    pub(super) fn part_sources_state(&self) -> String {
        let answer = match &self.part_sources.answer {
            None => "no answer yet".to_owned(),
            Some((query, Ok(parts))) => format!("{} parts for {query:?}", parts.len()),
            Some((query, Err(why))) => format!("failed for {query:?}: {why}"),
        };
        let running = self.part_sources.search.is_some();
        format!("search running: {running}, {answer}")
    }
    /// True when no online search is wanted or the one wanted has answered;
    /// a `--capture` image waits until enough cards have been read.
    pub(super) fn online_settled(&self) -> bool {
        if self.dock_capture_placing() && self.frames < 900 {
            return false;
        }
        let query = self.part_search.trim();
        let capturing = self.dock.capture_place.is_some();
        self.part_sources.source.is_none()
            || query.chars().count() < 2
            || (self.part_sources.search.is_none()
                && self.part_sources.answer_for.is_some()
                && self.part_sources.answer.as_ref().is_some_and(|(q, parts)| {
                    q == query
                        && match parts {
                            Err(_) => true,
                            Ok(hits) if hits.is_empty() => true,
                            Ok(_) => !capturing || self.dock_online_read(),
                        }
                }))
    }
    /// The Offline and Clear online cache items of the filter overflow menu.
    pub(super) fn online_menu(&mut self, ui: &mut egui::Ui) {
        self.shared_menu(ui);
        if let Some(flag) = self.part_sources.offline.clone() {
            let off = flag.load(Ordering::SeqCst);
            if ui
                .selectable_label(off, t!("library.dock.offline"))
                .on_hover_text(t!("library.dock.offline.tip"))
                .clicked()
            {
                flag.store(!off, Ordering::SeqCst);
                self.part_sources.answer = None;
                ui.close();
            }
        }
        if let Some(source) = self.part_sources.source.clone()
            && ui
                .button(t!("library.dock.clear_cache"))
                .on_hover_text(t!("library.dock.clear_cache.tip"))
                .clicked()
        {
            // Without a cache folder each library keeps its own copy in memory.
            let celestial = self.part_sources.celestial.clone();
            let cleared = source
                .cache()
                .purge()
                .and_then(|()| celestial.map_or(Ok(()), |c| c.clear()));
            self.message = match cleared {
                Ok(()) => t!("library.dock.cache_cleared"),
                Err(e) => e.to_string(),
            };
            self.part_sources.answer = None;
            ui.close();
        }
        if self.part_sources.source.is_some() {
            let mut on = self.preferences.fetch_open_library_3d;
            if ui
                .checkbox(&mut on, t!("library.dock.fetch_open_3d"))
                .on_hover_text(t!("library.dock.fetch_open_3d.tip"))
                .changed()
            {
                self.preferences.fetch_open_library_3d = on;
                self.dock.online_import_params.clear();
                ui.close();
            }
        }
    }
    /// After a source part is placed, write its maker and numbers onto the
    /// new component in one step.
    ///
    /// # Rules
    /// - Does nothing when no part is pending or the tool is not Place.
    /// - The write is the `part.attach_source` engine command.
    ///
    /// # Do not
    /// - Mutate the project directly; send an engine command instead.
    pub(super) fn attach_pending_source(&mut self, component: Id) {
        let Some(part) = self.pending_source.take() else {
            return;
        };
        if !matches!(self.tool, Tool::Place(_)) {
            return;
        }
        self.run(
            "part.attach_source",
            json!({"id":component,"manufacturer":part.manufacturer,"mpn":part.mpn,
                   "datasheet":part.datasheet_url,"distributor":part.distributor,"sku":part.sku,
                   "description":part.description,"lifecycle":part.lifecycle,
                   "product_url":part.product_url,"stock":part.stock,
                   "retrieved_at":part.retrieved_at}),
        );
    }
}
