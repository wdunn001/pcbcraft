//! Distributor part sources, built from the keys a person stored.
//! The distributors are Digi-Key, Mouser, element14, LCSC and JLCPCB; Part-DB, InvenTree and a
//! parts database on the person's own server have the same cards, with an address for a key. The Library dock asks
//! every configured source that is switched on. The Sources page of the Library tab holds one
//! setup card per distributor, which takes the person's own key, and one row with an On switch
//! for each distributor with a stored key.
//!
//! The requests take the route the host hands in ([`HttpClient`]): the desktop client, or the
//! web page's own fetch. A distributor the route cannot reach gets no card and no search;
//! the Sources page of the Library tab says so in one line.
//!
//! # Rules
//! - A source exists only while every one of its stored values is non-empty and its switch is
//!   on. With no key the dock builds no source and shows no error, only one line that opens
//!   the Sources page.
//! - The dock never draws a key field or a setup card.
//! - With no key at all the first card starts open; the others wait for a click.
//! - Saving or removing a key switches that distributor on again.
//! - The key is read and written through the `KeyStore` the host gave the window. A project
//!   file never holds it.
//! - One source object lives as long as its keys do, so its request pacing carries across
//!   searches. Every search goes through the dated answer cache (`PartSourceCache`): a fresh
//!   answer is reused, an old one is asked again, and each answer shows the date it was taken.
//! - The cache folder comes from the app's own cache location; with none, answers stay in memory.
//! - A route that cannot wait answers "not yet"; that search or key test is dropped and run
//!   again once nothing is waiting.
//! - Saving or removing the key empties the cache, so one account's answers never reach another.
//! - Test key runs against the typed values in a throwaway store and saves nothing.
//! - The secret field is masked, is emptied after Save and is never logged.
//! - The Offline switch stops every request here and answers from the saved answers instead,
//!   with their date; a search never made says there is nothing saved.
//!
//! # Dependencies
//! - crates/library/src/credentials.rs
//! - crates/library/src/digikey.rs
//! - crates/library/src/mouser.rs
//! - crates/library/src/element14.rs
//! - crates/library/src/lcsc.rs
//! - crates/library/src/jlcpcb.rs
//! - crates/library/src/server_sources.rs
//! - crates/library/src/sources.rs
//! - crates/engine/src/source_cache.rs
//! - crates/ui-egui/src/sources.rs
//! - crates/ui-egui/src/library_workspace/sources.rs
//!
//! # Do not
//! - Derive `Debug` on the card state; it holds a secret while it is typed.
use super::*;
use crate::library_workspace::facts::date_text;
use crate::library_workspace::sources::DISTRIBUTOR_PREFIX;
use pcbcraft_engine::source_cache::{CachedSearch, PartSourceCache, default_response_cache_dir};
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore, keys};
use pcbcraft_library::digikey::DigiKeySource;
use pcbcraft_library::element14::Element14Source;
use pcbcraft_library::http_client::HttpClient;
use pcbcraft_library::jlcpcb::JlcpcbSource;
use pcbcraft_library::lcsc::LcscSource;
use pcbcraft_library::mouser::MouserSource;
use pcbcraft_library::server_sources::{ServerKind, ServerSource, check_address};
use pcbcraft_library::sources::{PartResult, PartSource, SourceError};
use pcbcraft_library::web_http::web_can_reach;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

/// A pacing wait this short is waited out once on the search worker instead of shown as an error.
const SHORT_WAIT_SECS: u64 = 2;
/// How often the window looks again while a route that cannot wait has requests out.
const POLL: std::time::Duration = std::time::Duration::from_millis(100);
/// Seconds the typed part search must sit still before distributors are asked.
const SEARCH_DEBOUNCE_SECS: f64 = 0.4;
/// A key test's answer while the route has not replied.
const NOT_YET: &str = "not yet";

/// What the key test last said.
#[derive(Default)]
enum KeyStatus {
    #[default]
    Idle,
    Testing(Receiver<Result<Value, String>>, Vec<(&'static str, String)>),
    /// The route has not answered yet; test these values again when it has.
    Retrying(Vec<(&'static str, String)>),
    Connected,
    Rejected(String),
    Saved,
    SaveFailed(String),
    Removed,
}

/// One value a setup card asks for.
struct Field {
    key: &'static str,
    label: FieldLabel,
    secret: bool,
}

#[derive(Clone, Copy)]
enum FieldLabel {
    ClientId,
    ClientSecret,
    ApiKey,
    ApiSecret,
    StoreId,
    AppId,
    AccessKey,
    SecretKey,
    ServerAddress,
    ServerToken,
}

impl FieldLabel {
    fn text(self) -> String {
        match self {
            Self::ClientId => t!("library.dock.source.client_id"),
            Self::ClientSecret => t!("library.dock.source.client_secret"),
            Self::ApiKey => t!("library.dock.source.api_key"),
            Self::ApiSecret => t!("library.dock.source.api_secret"),
            Self::StoreId => t!("library.dock.source.store_id"),
            Self::AppId => t!("library.dock.source.app_id"),
            Self::AccessKey => t!("library.dock.source.access_key"),
            Self::SecretKey => t!("library.dock.source.secret_key"),
            Self::ServerAddress => t!("library.dock.source.server_address"),
            Self::ServerToken => t!("library.dock.source.server_token"),
        }
    }
}

/// Makes a distributor's source from the transport and the key store.
type Build = fn(Arc<dyn HttpClient>, Arc<dyn KeyStore>) -> Arc<dyn PartSource>;

/// A distributor the Sources page has a card for.
struct Vendor {
    /// The name its source reports on every part.
    name: &'static str,
    /// The host of its documented API; empty for a server the person runs.
    host: &'static str,
    card_id: &'static str,
    fields: &'static [Field],
    /// The search that proves a key works.
    test_query: &'static str,
    build: Build,
}

/// The distributors, in the order their cards are listed and the dock asks them.
const VENDORS: &[Vendor] = &[
    Vendor {
        name: "Digi-Key",
        host: "api.digikey.com",
        card_id: "digikey_card",
        fields: &[
            Field {
                key: keys::DIGIKEY_CLIENT_ID,
                label: FieldLabel::ClientId,
                secret: false,
            },
            Field {
                key: keys::DIGIKEY_CLIENT_SECRET,
                label: FieldLabel::ClientSecret,
                secret: true,
            },
        ],
        test_query: "resistor",
        build: |http, store| Arc::new(DigiKeySource::new(http, store)),
    },
    Vendor {
        name: "Mouser",
        host: "api.mouser.com",
        card_id: "mouser_card",
        fields: &[Field {
            key: keys::MOUSER_API_KEY,
            label: FieldLabel::ApiKey,
            secret: true,
        }],
        test_query: "resistor",
        build: |http, store| Arc::new(MouserSource::new(http, store)),
    },
    Vendor {
        name: "element14",
        host: "api.element14.com",
        card_id: "element14_card",
        fields: &[
            Field {
                key: keys::ELEMENT14_API_KEY,
                label: FieldLabel::ApiKey,
                secret: true,
            },
            Field {
                key: keys::ELEMENT14_STORE_ID,
                label: FieldLabel::StoreId,
                secret: false,
            },
        ],
        test_query: "resistor",
        build: |http, store| Arc::new(Element14Source::new(http, store)),
    },
    Vendor {
        name: "LCSC",
        host: "www.lcsc.com",
        card_id: "lcsc_card",
        fields: &[
            Field {
                key: keys::LCSC_API_KEY,
                label: FieldLabel::ApiKey,
                secret: true,
            },
            Field {
                key: keys::LCSC_API_SECRET,
                label: FieldLabel::ApiSecret,
                secret: true,
            },
        ],
        test_query: "resistor",
        build: |http, store| Arc::new(LcscSource::new(http, store)),
    },
    Vendor {
        name: "JLCPCB",
        host: "open.jlcpcb.com",
        card_id: "jlcpcb_card",
        fields: &[
            Field {
                key: keys::JLCPCB_APP_ID,
                label: FieldLabel::AppId,
                secret: false,
            },
            Field {
                key: keys::JLCPCB_ACCESS_KEY,
                label: FieldLabel::AccessKey,
                secret: true,
            },
            Field {
                key: keys::JLCPCB_SECRET_KEY,
                label: FieldLabel::SecretKey,
                secret: true,
            },
        ],
        test_query: "C1525",
        build: |http, store| Arc::new(JlcpcbSource::new(http, store)),
    },
    Vendor {
        name: "Part-DB",
        host: "",
        card_id: "partdb_card",
        fields: &[
            Field {
                key: ServerKind::PartDb.address_key(),
                label: FieldLabel::ServerAddress,
                secret: false,
            },
            Field {
                key: ServerKind::PartDb.token_key(),
                label: FieldLabel::ServerToken,
                secret: true,
            },
        ],
        test_query: "resistor",
        build: |http, store| Arc::new(ServerSource::new(ServerKind::PartDb, http, store)),
    },
    Vendor {
        name: "InvenTree",
        host: "",
        card_id: "inventree_card",
        fields: &[
            Field {
                key: ServerKind::InvenTree.address_key(),
                label: FieldLabel::ServerAddress,
                secret: false,
            },
            Field {
                key: ServerKind::InvenTree.token_key(),
                label: FieldLabel::ServerToken,
                secret: true,
            },
        ],
        test_query: "resistor",
        build: |http, store| Arc::new(ServerSource::new(ServerKind::InvenTree, http, store)),
    },
    Vendor {
        name: "Parts database",
        host: "",
        card_id: "parts_library_card",
        fields: &[
            Field {
                key: ServerKind::PartsLibrary.address_key(),
                label: FieldLabel::ServerAddress,
                secret: false,
            },
            Field {
                key: ServerKind::PartsLibrary.token_key(),
                label: FieldLabel::ServerToken,
                secret: true,
            },
        ],
        test_query: "resistor",
        build: |http, store| Arc::new(ServerSource::new(ServerKind::PartsLibrary, http, store)),
    },
];

/// The typed values and last test of one distributor's card.
#[derive(Default)]
struct Card {
    /// One typed value per field of the vendor.
    typed: Vec<String>,
    status: KeyStatus,
    stored: bool,
    /// Opens or closes the card on the next frame, then clears.
    force_open: Option<bool>,
}

/// A search over the configured sources, and what it answered.
struct Asked {
    query: String,
    offline: bool,
    rx: Receiver<Result<Value, String>>,
}

/// Parts and one-line notes from all configured sources for one query.
struct Answer {
    query: String,
    /// The Offline switch was on when this was asked.
    offline: bool,
    parts: Vec<PartResult>,
    notes: Vec<String>,
}

/// The setup cards and the sources built from stored keys.
#[derive(Default)]
pub(super) struct Distributors {
    access: Option<(Arc<dyn HttpClient>, Arc<dyn KeyStore>)>,
    sources: Vec<Arc<dyn PartSource>>,
    cache: Arc<Mutex<PartSourceCache>>,
    /// Keys were stored or removed since the sources were built.
    dirty: bool,
    /// The switched off distributors the sources were built without.
    off: Vec<String>,
    asked: Option<Asked>,
    answer: Option<Answer>,
    /// Last trimmed `part_search` seen by the dock search.
    search_wanted: String,
    /// `egui` time when `search_wanted` last changed.
    search_changed_at: f64,
    /// Set when a partial answer for the current query must be asked again without waiting.
    search_retry: bool,
    /// One per entry of `VENDORS`.
    cards: Vec<Card>,
}

/// True when the route can call the vendor. A server the person runs has no host known
/// ahead; every route permits its address when it is called.
fn reachable(vendor: &Vendor, http: &dyn HttpClient) -> bool {
    vendor.host.is_empty() || http.reaches(vendor.host)
}

/// True when every value of the vendor is stored and not blank.
fn has_keys(vendor: &Vendor, keys_in: &dyn KeyStore) -> bool {
    vendor.fields.iter().all(|field| {
        keys_in
            .get(field.key)
            .ok()
            .flatten()
            .is_some_and(|v| !v.trim().is_empty())
    })
}

/// The sources the stored keys allow, in the order the dock asks them.
///
/// # Rules
/// - A source is on when every one of its values is stored and not blank.
/// - A key store that cannot be read counts as no key.
pub(super) fn configured_sources(
    keys_in: &dyn KeyStore,
    http: &Arc<dyn HttpClient>,
    store: &Arc<dyn KeyStore>,
) -> Vec<Arc<dyn PartSource>> {
    VENDORS
        .iter()
        .filter(|v| reachable(v, http.as_ref()) && has_keys(v, keys_in))
        .map(|v| (v.build)(http.clone(), store.clone()))
        .collect()
}

/// Judge one test search: any answer from the source, even an empty one, means the key works.
fn judge(result: Result<Vec<PartResult>, SourceError>) -> Result<Value, String> {
    match result {
        Ok(_) | Err(SourceError::NotFound(_)) => Ok(Value::Null),
        Err(e) => Err(e.to_string()),
    }
}

impl App {
    /// Give the window the transport and key store for distributor sources. The
    /// desktop app calls this; a build without them shows no distributor card or row.
    pub fn with_distributors(
        mut self,
        http: Arc<dyn HttpClient>,
        store: Arc<dyn KeyStore>,
    ) -> Self {
        self.distributors.access = Some((http, store));
        self.distributors.cards = VENDORS
            .iter()
            .map(|v| Card {
                typed: vec![String::new(); v.fields.len()],
                ..Card::default()
            })
            .collect();
        self.distributors.dirty = true;
        self.distributors_refresh();
        // In the web app no key card opens by itself.
        let opens = !self.has_distributor_key() && !self.part_sources.in_browser();
        let first = self.first_reachable_card();
        if let Some(first) = self.distributors.cards.get_mut(first) {
            first.force_open = Some(opens);
        }
        self
    }

    /// The card that opens by itself in the desktop app while no key is stored.
    fn first_reachable_card(&self) -> usize {
        let Some((http, _)) = &self.distributors.access else {
            return 0;
        };
        VENDORS
            .iter()
            .position(|v| reachable(v, http.as_ref()))
            .unwrap_or(0)
    }

    /// True when at least one distributor has every value of its key stored.
    pub(super) fn has_distributor_key(&self) -> bool {
        self.distributors.cards.iter().any(|c| c.stored)
    }

    /// The name and API host of each reachable distributor with a stored key.
    pub(super) fn configured_distributors(&self) -> Vec<(&'static str, &'static str)> {
        let Some((http, _)) = &self.distributors.access else {
            return Vec::new();
        };
        VENDORS
            .iter()
            .zip(&self.distributors.cards)
            .filter(|(v, card)| card.stored && reachable(v, http.as_ref()))
            .map(|(v, _)| (v.name, v.host))
            .collect()
    }

    /// True when the window's route reaches at least one distributor.
    pub(super) fn has_reachable_distributor(&self) -> bool {
        self.distributors
            .access
            .as_ref()
            .is_some_and(|(http, _)| VENDORS.iter().any(|v| reachable(v, http.as_ref())))
    }

    /// The distributors the window's route cannot reach, by name.
    pub(super) fn unreachable_distributors(&self) -> Vec<&'static str> {
        let Some((http, _)) = &self.distributors.access else {
            return Vec::new();
        };
        VENDORS
            .iter()
            .filter(|v| !reachable(v, http.as_ref()))
            .map(|v| v.name)
            .collect()
    }

    /// Rebuild the source list when the stored keys or the switches changed.
    fn distributors_refresh(&mut self) {
        let off: Vec<String> = self
            .preferences
            .library_sources_off
            .iter()
            .filter(|n| n.starts_with(DISTRIBUTOR_PREFIX))
            .cloned()
            .collect();
        let d = &mut self.distributors;
        if !d.dirty && d.off == off {
            return;
        }
        d.dirty = false;
        d.off = off;
        let Some((http, store)) = d.access.clone() else {
            return;
        };
        d.sources = configured_sources(store.as_ref(), &http, &store);
        let off = &d.off;
        d.sources.retain(|s| {
            !off.iter()
                .any(|n| n.strip_prefix(DISTRIBUTOR_PREFIX) == Some(s.name()))
        });
        for (vendor, card) in VENDORS.iter().zip(&mut d.cards) {
            card.stored = has_keys(vendor, store.as_ref());
        }
        d.asked = None;
        d.answer = None;
        d.search_wanted.clear();
        d.search_changed_at = 0.0;
        d.search_retry = false;
        self.part_sources.forget_stock();
        self.distributors_expire();
    }

    /// The configured source with this shown name.
    pub(super) fn distributor_source(&self, name: &str) -> Option<Arc<dyn PartSource>> {
        self.distributors
            .sources
            .iter()
            .find(|s| s.name() == name)
            .cloned()
    }

    /// The window's route for part sources.
    pub(super) fn distributor_route(&self) -> Option<Arc<dyn HttpClient>> {
        self.distributors
            .access
            .as_ref()
            .map(|(http, _)| http.clone())
    }

    /// Keep the saved answers in `dir`, or in memory alone with `None`. Call after `with_distributors`.
    #[cfg(not(target_arch = "wasm32"))]
    ///
    /// # Rules
    /// - Answers older than their source's window are deleted from the folder right away.
    pub fn with_distributor_cache_dir(mut self, dir: Option<std::path::PathBuf>) -> Self {
        let cache = match dir {
            Some(dir) => PartSourceCache::open(&dir),
            None => PartSourceCache::in_memory(),
        };
        self.distributors.cache = Arc::new(Mutex::new(cache));
        self.distributors_expire();
        self
    }

    /// Keep the saved answers in the app's own cache folder.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_default_distributor_cache(self) -> Self {
        self.with_distributor_cache_dir(default_response_cache_dir())
    }

    /// Delete saved answers that are past their source's window.
    fn distributors_expire(&self) {
        let now = pcbcraft_clock::unix_secs();
        let Some((http, store)) = self.distributors.access.as_ref() else {
            return;
        };
        if let Ok(cache) = self.distributors.cache.lock() {
            for source in configured_sources(store.as_ref(), http, store) {
                // A folder that cannot be cleaned only keeps old files; the search still dates them.
                let _ = cache.purge_expired(source.as_ref(), now);
            }
        }
    }

    /// Empty every saved answer, after the key changed.
    fn distributors_forget(&self) {
        if let Ok(mut cache) = self.distributors.cache.lock() {
            let _ = cache.purge();
        }
    }

    /// One setup card for each distributor the route can reach, for the Sources page.
    pub(super) fn distributor_setup_cards(&mut self, ui: &mut egui::Ui) {
        let Some((http, _)) = self.distributors.access.clone() else {
            return;
        };
        self.distributors_refresh();
        for (index, vendor) in VENDORS.iter().enumerate() {
            if reachable(vendor, http.as_ref()) {
                self.source_card(ui, index);
            }
        }
    }

    /// The results of the configured sources for the typed query, for the Library dock.
    ///
    /// # Rules
    /// - Nothing is drawn when the host gave no key store.
    /// - With no key stored the only thing drawn is one button that opens the Sources page.
    /// - No search runs with no key, offline, or for a query shorter than two letters.
    /// - A new search waits until the query has been still for [`SEARCH_DEBOUNCE_SECS`].
    /// - While that pause runs, the dock names the sources as searching.
    pub(super) fn distributor_parts(&mut self, ui: &mut egui::Ui) -> Vec<(PartResult, String)> {
        let Some((http, _)) = self.distributors.access.clone() else {
            return Vec::new();
        };
        let now = ui.input(|i| i.time);
        self.distributors_refresh();
        if !self.has_distributor_key()
            && self.has_reachable_distributor()
            && ui
                .button(t!("library.dock.source.setup_link"))
                .on_hover_text(t!("library.dock.source.setup_link.tip"))
                .clicked()
        {
            self.open_library_sources();
            self.libws.sources_scroll = Some(crate::library_workspace::sources::Section::Keys);
        }
        if self.distributors.sources.is_empty() {
            return Vec::new();
        }
        let muted = self.muted();
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.label(crate::fonts::caption(text).color(muted));
        };
        let offline = self
            .part_sources
            .offline_flag()
            .is_some_and(|f| f.load(Ordering::SeqCst));
        let names = self
            .distributors
            .sources
            .iter()
            .map(|s| s.name().to_owned())
            .collect::<Vec<_>>()
            .join(", ");
        if offline {
            note(ui, &t!("library.dock.source.offline", name = names));
        }
        let query = self.part_search.trim().to_owned();
        if query.chars().count() < 2 {
            return Vec::new();
        }
        if self.distributors.search_wanted != query {
            self.distributors.search_wanted = query.clone();
            self.distributors.search_changed_at = now;
            self.distributors.search_retry = false;
        }
        if let Some(asked) = self.distributors.asked.take() {
            match asked.rx.try_recv() {
                // Part of the answer is still on its way; ask again when it is in.
                Ok(Ok(done)) if done["partial"] == true => {
                    if asked.query == query {
                        self.distributors.search_retry = true;
                    }
                }
                Ok(done) => {
                    self.distributors.answer = Some(answer_of(asked.query, asked.offline, done));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.distributors.asked = Some(asked);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        let answered = self
            .distributors
            .answer
            .as_ref()
            .is_some_and(|a| a.query == query && a.offline == offline);
        let stale_ask = self
            .distributors
            .asked
            .as_ref()
            .is_some_and(|a| a.offline != offline);
        if stale_ask {
            // The switch moved while a search ran; its answer is for the other mode.
            self.distributors.asked = None;
        }
        let debounce_ready = self.distributors.search_retry
            || now - self.distributors.search_changed_at >= SEARCH_DEBOUNCE_SECS;
        if !answered && self.distributors.asked.is_none() && http.waiting() == 0 {
            if debounce_ready {
                self.distributors.search_retry = false;
                let sources = self.distributors.sources.clone();
                let cache = self.distributors.cache.clone();
                let asked = query.clone();
                let route = http.clone();
                let rx = library_dock::spawn_read(ui.ctx(), move || {
                    Ok(search_all(
                        route.as_ref(),
                        &sources,
                        &cache,
                        &asked,
                        offline,
                    ))
                });
                self.distributors.asked = Some(Asked {
                    query: query.clone(),
                    offline,
                    rx,
                });
            } else {
                let remain = SEARCH_DEBOUNCE_SECS - (now - self.distributors.search_changed_at);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(remain));
            }
        }
        let unfinished = !http.blocks() && !answered;
        let waiting_to_ask = !answered
            && self.distributors.asked.is_none()
            && http.waiting() == 0
            && !debounce_ready;
        if self.distributors.asked.is_some() || unfinished || waiting_to_ask {
            note(ui, &t!("library.dock.source.searching", name = names));
        }
        if unfinished {
            // Nothing wakes the window when the page's reply arrives.
            ui.ctx().request_repaint_after(POLL);
        }
        let Some(answer) = self.distributors.answer.as_ref() else {
            return Vec::new();
        };
        for line in &answer.notes {
            note(ui, line);
        }
        if answer.parts.is_empty() && answer.notes.is_empty() && answer.query == query {
            note(
                ui,
                &t!(
                    "library.dock.source.nothing",
                    name = names,
                    query = answer.query
                ),
            );
        }
        answer
            .parts
            .iter()
            .map(|p| {
                let credit = self
                    .distributors
                    .sources
                    .iter()
                    .find(|s| s.name() == p.source)
                    .map(|s| s.attribution().text)
                    .unwrap_or_default();
                (p.clone(), credit)
            })
            .collect()
    }

    /// One setup card: steps, the fields, Save, Test and Remove, and where the key lives.
    fn source_card(&mut self, ui: &mut egui::Ui, index: usize) {
        let Some((http, store)) = self.distributors.access.clone() else {
            return;
        };
        let muted = self.muted();
        let opens_first = !self.part_sources.in_browser()
            && !self.has_distributor_key()
            && index == self.first_reachable_card();
        let (Some(vendor), Some(card)) =
            (VENDORS.get(index), self.distributors.cards.get_mut(index))
        else {
            return;
        };
        let name = vendor.name;
        let setup = (vendor.build)(http.clone(), store.clone()).setup();
        // A finished test replaces the "testing" line.
        let mut again = None;
        if let KeyStatus::Testing(rx, values) = &card.status {
            match rx.try_recv() {
                Ok(Ok(done)) if done == NOT_YET => {
                    card.status = KeyStatus::Retrying(values.clone());
                    ui.ctx().request_repaint_after(POLL);
                }
                Ok(Ok(_)) => card.status = KeyStatus::Connected,
                Ok(Err(why)) => card.status = KeyStatus::Rejected(why),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    card.status = KeyStatus::Rejected(String::new());
                }
            }
        }
        if let KeyStatus::Retrying(values) = &card.status {
            if http.waiting() == 0 {
                again = Some(values.clone());
            } else {
                ui.ctx().request_repaint_after(POLL);
            }
        }
        let open = card.force_open.take();
        let (mut save, mut test, mut remove) = (false, false, false);
        egui::CollapsingHeader::new(t!("library.dock.source.title", name = name))
            .id_salt(vendor.card_id)
            .default_open(opens_first)
            .open(open)
            .show(ui, |ui| {
                ui.label(egui::RichText::new(t!("library.dock.source.steps")).strong());
                for (n, step) in setup.steps.iter().enumerate() {
                    ui.label(t!(
                        "library.dock.source.step_line",
                        n = n + 1,
                        step = step.as_str()
                    ));
                }
                if vendor.host.is_empty() && !http.blocks() {
                    ui.label(t!("library.dock.source.server_cors"));
                }
                if !setup.portal_url.is_empty() {
                    ui.hyperlink_to(
                        t!("library.dock.source.portal", name = name),
                        &setup.portal_url,
                    )
                    .on_hover_text(t!("library.dock.source.portal.tip"));
                }
                for (field, value) in vendor.fields.iter().zip(&mut card.typed) {
                    let label = field.label.text();
                    ui.label(&label);
                    let edit = ui.add(
                        egui::TextEdit::singleline(value)
                            .password(field.secret)
                            .desired_width(f32::INFINITY),
                    );
                    let enabled = edit.enabled();
                    edit.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::TextEdit,
                            enabled,
                            label.clone(),
                        )
                    });
                }
                ui.horizontal(|ui| {
                    save = ui
                        .button(t!("library.dock.source.save"))
                        .on_hover_text(t!("library.dock.source.save.tip", name = name))
                        .clicked();
                    test = ui
                        .button(t!("library.dock.source.test"))
                        .on_hover_text(t!("library.dock.source.test.tip", name = name))
                        .clicked();
                    remove = card.stored
                        && ui
                            .button(t!("library.dock.source.remove"))
                            .on_hover_text(t!("library.dock.source.remove.tip"))
                            .clicked();
                });
                let line = match &card.status {
                    KeyStatus::Idle if card.stored => t!("library.dock.source.stored_now"),
                    KeyStatus::Idle => t!("library.dock.source.no_key"),
                    KeyStatus::Testing(..) | KeyStatus::Retrying(_) => {
                        t!("library.dock.source.testing")
                    }
                    KeyStatus::Connected => t!("library.dock.source.connected", name = name),
                    KeyStatus::Rejected(why) => {
                        t!("library.dock.source.rejected", name = name, why = why)
                    }
                    KeyStatus::Saved => t!("library.dock.source.saved", name = name),
                    KeyStatus::SaveFailed(why) => {
                        t!("library.dock.source.save_failed", why = why)
                    }
                    KeyStatus::Removed => t!("library.dock.source.removed"),
                };
                ui.label(line);
                let where_kept = match store.storage_warning() {
                    Some(warning) => t!("library.dock.source.where_file", warning = warning),
                    None => t!("library.dock.source.where_keychain"),
                };
                ui.label(crate::fonts::caption(where_kept).color(muted));
            });
        if save {
            self.source_save(index, store.as_ref(), http.as_ref());
        }
        if test {
            self.source_test(ui.ctx(), index, http.clone(), store.as_ref());
        }
        if remove {
            self.source_remove(index, store.as_ref());
        }
        if let Some(values) = again
            && !(save || test || remove)
        {
            self.source_try(ui.ctx(), index, http, values);
        }
    }

    /// Store every typed value, then empty the fields.
    fn source_save(&mut self, index: usize, store: &dyn KeyStore, http: &dyn HttpClient) {
        let (Some(vendor), Some(card)) =
            (VENDORS.get(index), self.distributors.cards.get_mut(index))
        else {
            return;
        };
        if card.typed.iter().any(|v| v.trim().is_empty()) {
            card.status = KeyStatus::SaveFailed(t!("library.dock.source.need_all"));
            return;
        }
        for (field, value) in vendor.fields.iter().zip(&card.typed) {
            if matches!(field.label, FieldLabel::ServerAddress)
                && let Err(e) = check_address(value)
            {
                card.status = KeyStatus::SaveFailed(e.to_string());
                return;
            }
            // The web app's page cannot call plain http beyond this computer.
            if matches!(field.label, FieldLabel::ServerAddress)
                && !http.blocks()
                && !web_can_reach(value)
            {
                card.status = KeyStatus::SaveFailed(t!("library.dock.source.server_https"));
                return;
            }
        }
        let saved = vendor
            .fields
            .iter()
            .zip(&card.typed)
            .try_for_each(|(field, value)| store.set(field.key, value.trim()));
        if let Err(e) = saved {
            card.status = KeyStatus::SaveFailed(e.to_string());
            return;
        }
        card.status = KeyStatus::Saved;
        card.typed.iter_mut().for_each(String::clear);
        self.library_source_set(&format!("{DISTRIBUTOR_PREFIX}{}", vendor.name), true);
        self.distributors_forget();
        self.distributors.dirty = true;
        self.distributors_refresh();
    }

    /// Run one search with the typed values, or the stored ones for empty fields.
    fn source_test(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        http: Arc<dyn HttpClient>,
        store: &dyn KeyStore,
    ) {
        let (Some(vendor), Some(card)) =
            (VENDORS.get(index), self.distributors.cards.get_mut(index))
        else {
            return;
        };
        let values: Option<Vec<(&'static str, String)>> = vendor
            .fields
            .iter()
            .zip(&card.typed)
            .map(|(field, typed)| {
                Some(typed.trim().to_owned())
                    .filter(|v| !v.is_empty())
                    .or_else(|| store.get(field.key).ok().flatten())
                    .map(|v| (field.key, v))
            })
            .collect();
        let Some(values) = values else {
            card.status = KeyStatus::Rejected(t!("library.dock.source.need_all"));
            return;
        };
        self.source_try(ctx, index, http, values);
    }

    /// Run the test search with `values` in a store of its own.
    fn source_try(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        http: Arc<dyn HttpClient>,
        values: Vec<(&'static str, String)>,
    ) {
        let (Some(vendor), Some(card)) =
            (VENDORS.get(index), self.distributors.cards.get_mut(index))
        else {
            return;
        };
        let (build, query) = (vendor.build, vendor.test_query);
        let used = values.clone();
        let rx = library_dock::spawn_read(ctx, move || {
            let temp: Arc<dyn KeyStore> = Arc::new(MemoryKeyStore::default());
            for (key, value) in &used {
                temp.set(key, value).map_err(|e| e.to_string())?;
            }
            let before = http.pending_served();
            let result = build(http.clone(), temp).search(query);
            if http.pending_served() != before {
                return Ok(Value::from(NOT_YET));
            }
            judge(result)
        });
        card.status = KeyStatus::Testing(rx, values);
    }

    /// Delete the vendor's stored values and return its card to its first state.
    fn source_remove(&mut self, index: usize, store: &dyn KeyStore) {
        let (Some(vendor), Some(card)) =
            (VENDORS.get(index), self.distributors.cards.get_mut(index))
        else {
            return;
        };
        let gone = vendor
            .fields
            .iter()
            .try_for_each(|field| store.delete(field.key));
        card.typed.iter_mut().for_each(String::clear);
        card.status = match gone {
            Ok(()) => KeyStatus::Removed,
            Err(e) => KeyStatus::SaveFailed(e.to_string()),
        };
        card.force_open = Some(true);
        self.library_source_set(&format!("{DISTRIBUTOR_PREFIX}{}", vendor.name), true);
        self.distributors_forget();
        self.distributors.dirty = true;
        self.distributors_refresh();
    }

    /// True when no search is wanted or the wanted one has answered.
    pub(super) fn distributors_settled(&self) -> bool {
        let d = &self.distributors;
        let query = self.part_search.trim();
        let offline = self
            .part_sources
            .offline_flag()
            .is_some_and(|f| f.load(Ordering::SeqCst));
        d.sources.is_empty()
            || query.chars().count() < 2
            || (d.asked.is_none()
                && d.answer
                    .as_ref()
                    .is_some_and(|a| a.query == query && a.offline == offline))
    }

    /// Where the cards stand, for a failing story to print.
    #[cfg(test)]
    pub(super) fn distributors_state(&self) -> String {
        let d = &self.distributors;
        format!(
            "sources: {}, search running: {}, answered: {}",
            d.sources.len(),
            d.asked.is_some(),
            d.answer.as_ref().map_or(0, |a| a.parts.len())
        )
    }
}

/// Ask one source through the answer cache. A pacing wait of a second or two is waited out once.
fn ask(
    cache: &Mutex<PartSourceCache>,
    source: &dyn PartSource,
    query: &str,
    offline: bool,
    may_wait: bool,
) -> Result<CachedSearch, SourceError> {
    let mut waited = false;
    loop {
        let now = pcbcraft_clock::unix_secs();
        let found = match cache.lock() {
            Ok(mut c) => {
                c.set_offline(offline);
                c.search(source, query, now)
            }
            Err(_) => Err(SourceError::Unavailable("the answer cache failed".into())),
        };
        match found {
            Err(SourceError::RateLimited { retry_after_secs })
                if may_wait && !waited && !offline && retry_after_secs <= SHORT_WAIT_SECS =>
            {
                waited = true;
                std::thread::sleep(std::time::Duration::from_secs(retry_after_secs));
            }
            other => return other,
        }
    }
}

impl Distributors {
    /// Look one part number up at the first configured source, on a worker.
    ///
    /// # Rules
    /// - `None` when no source is on, or while a route that cannot wait has requests out.
    /// - The answer is `{"part": part or null}`, or `{"wait": seconds}` when it must be asked again.
    /// - The cache is locked for this one lookup only, never across a pacing wait.
    ///
    /// # Dependencies
    /// - crates/engine/src/source_cache.rs `PartSourceCache::fetch_part`
    pub(super) fn look_up(
        &self,
        ctx: &egui::Context,
        mpn: &str,
        offline: bool,
    ) -> Option<library_dock::Reply> {
        let (http, _) = self.access.as_ref()?;
        let source = self.sources.first()?.clone();
        if http.waiting() > 0 {
            ctx.request_repaint_after(POLL);
            return None;
        }
        let (route, cache, mpn) = (http.clone(), self.cache.clone(), mpn.to_owned());
        let reply = library_dock::spawn_read(ctx, move || {
            Ok(fetch_one(
                route.as_ref(),
                &cache,
                source.as_ref(),
                &mpn,
                offline,
            ))
        });
        if !http.blocks() {
            // The page has no worker to wake the window when the answer is in.
            ctx.request_repaint();
        }
        Some(reply)
    }
}

/// The worker side of [`Distributors::look_up`]. A failed lookup answers no part, so it is not
/// asked again for the same list.
fn fetch_one(
    http: &dyn HttpClient,
    cache: &Mutex<PartSourceCache>,
    source: &dyn PartSource,
    mpn: &str,
    offline: bool,
) -> Value {
    let before = http.pending_served();
    let now = pcbcraft_clock::unix_secs();
    let found = match cache.lock() {
        Ok(mut c) => {
            c.set_offline(offline);
            c.fetch_part(source, mpn, now)
        }
        Err(_) => Err(SourceError::Unavailable("the answer cache failed".into())),
    };
    match found {
        Ok(found) => serde_json::json!({"part": found.results.first()}),
        Err(SourceError::RateLimited { retry_after_secs }) => {
            serde_json::json!({"wait": retry_after_secs})
        }
        // The page has sent the request; ask again when its reply is in.
        Err(_) if http.pending_served() != before => serde_json::json!({"wait": 0}),
        Err(_) => serde_json::json!({"part": null}),
    }
}

/// The line that dates an answer: the oldest price in it, online or saved.
fn dated_note(name: &str, found: &CachedSearch, offline: bool) -> Option<String> {
    let taken = found.results.iter().map(|p| p.retrieved_at).min()?;
    let date = date_text(taken);
    Some(if offline {
        t!("library.dock.source.saved_from", name = name, date = date)
    } else {
        t!("library.dock.source.dated", name = name, date = date)
    })
}

/// Ask every source, each through the shared dated answer cache, and gather parts and notes.
fn search_all(
    http: &dyn HttpClient,
    sources: &[Arc<dyn PartSource>],
    cache: &Mutex<PartSourceCache>,
    query: &str,
    offline: bool,
) -> Value {
    let mut parts: Vec<PartResult> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let before = http.pending_served();
    let mut held = false;
    for source in sources {
        match ask(cache, source.as_ref(), query, offline, http.blocks()) {
            Ok(mut found) => {
                notes.extend(dated_note(source.name(), &found, offline));
                parts.append(&mut found.results);
            }
            Err(SourceError::NotFound(_)) => {}
            // A route that cannot wait comes back for the pacing wait instead of sleeping.
            Err(SourceError::RateLimited { retry_after_secs })
                if !http.blocks() && retry_after_secs <= SHORT_WAIT_SECS =>
            {
                held = true;
            }
            Err(SourceError::Unavailable(_)) if offline => {
                notes.push(t!(
                    "library.dock.source.nothing_stored",
                    name = source.name(),
                    query = query
                ));
            }
            Err(e) => notes.push(t!(
                "library.dock.source.failed",
                name = source.name(),
                why = e.to_string()
            )),
        }
    }
    let partial = held || http.pending_served() != before;
    serde_json::json!({"parts": parts, "notes": notes, "partial": partial})
}

/// Read a worker's answer back into parts and notes.
fn answer_of(query: String, offline: bool, done: Result<Value, String>) -> Answer {
    match done {
        Ok(v) => Answer {
            query,
            offline,
            parts: serde_json::from_value(v["parts"].clone()).unwrap_or_default(),
            notes: serde_json::from_value(v["notes"].clone()).unwrap_or_default(),
        },
        Err(why) => Answer {
            query,
            offline,
            parts: Vec::new(),
            notes: vec![why],
        },
    }
}
