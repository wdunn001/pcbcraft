//! Searches built-in, project, installed and online parts. Shows a card per part.
//! Connector series and the resistor, capacitor, inductor and timing part generators are entries of the same list;
//! choosing one opens its form under the row.
//!
//! # Rules
//! - Load installed libraries on a worker. Debounce typing. Drop stale replies.
//! - Show built-in and project parts until the person types or picks a category.
//! - Keep filters in `App::dock`. Hide a set from this list only.
//! - Dragging a card places the symbol or footprint as one undo step (`part.place`). An installed part is copied into the project library. While the pointer is over the schematic canvas during the drag, `canvas.rs` paints a ghost outline at the snapped drop point; elsewhere a name pill follows the pointer.
//! - Cache footprint cards as top-view textures. Store favourites in preferences. Rank typed searches with `library_rank`.
//!
//! # Dependencies
//! - crates/engine/src/library.rs (`list_over`, `resolve_footprint_over`)
//! - crates/ui-egui/src/library.rs (`library_geometry_paths`)
//! - crates/ui-egui/src/library_rank.rs (search ranking)

use super::*;
use crate::library_builtin;
use crate::library_dock_part::BuiltinPartRow;
use crate::library_dock_series::SeriesRow;
use crate::library_dock_test_point::OpenTestPoint;
use crate::library_workspace::Active;
use pcbcraft_library::BipolarPolarity;
use pcbcraft_library::header_generator::HeaderConnectorKind;
use pcbcraft_library::led_tvs_generator::LedTvsKind;
use pcbcraft_library::passive_series::PassiveKind;
use pcbcraft_library::polarized_capacitor_generator::PolarCapKind;
use pcbcraft_library::sources::{DISTRIBUTOR_KEY_HINT, PartResult};
use pcbcraft_library::timing_generator::TimingKind;
use pcbcraft_library::{FootprintDefinition, SymbolDefinition};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, channel};

/// Seconds the search box must rest before installed libraries are asked.
const DEBOUNCE_SECONDS: f64 = 0.2;
/// Clicks on one online card closer together than this are one gesture, such as a double click.
const REPEAT_CLICK_SECONDS: f64 = 0.3;
/// Requests allowed in flight; older ones are dropped, never applied.
const MAX_INFLIGHT: usize = 4;
/// Most keyword chips shown.
const MAX_TAGS: usize = 12;
/// Installed results kept per request (the engine caps a page at 100).
const PAGE: usize = 100;

/// Kind toggles: the name kept in state, its label and tip catalog keys, and
/// the categories it stands for. All but [`CARD_ONLY_CATEGORY`] are listing categories.
const KINDS: [(&str, &str, &str, &[&str]); 4] = [
    (
        "passive",
        "library.dock.kind.passive",
        "library.dock.kind.passive.tip",
        &[
            "resistor",
            "capacitor",
            "inductor",
            "diode",
            "led",
            "crystal",
        ],
    ),
    (
        "ic",
        "library.dock.kind.ic",
        "library.dock.kind.ic.tip",
        &[
            "ic_regulator",
            "ic_mcu",
            "ic_logic",
            "ic_analog",
            "transistor",
            "mosfet",
        ],
    ),
    (
        "connector",
        "library.dock.kind.connector",
        "library.dock.kind.connector.tip",
        &["connector"],
    ),
    (
        "mechanical",
        "library.dock.kind.mechanical",
        "library.dock.kind.mechanical.tip",
        &["mechanical", "module", CARD_ONLY_CATEGORY],
    ),
];

/// Keeps the test point cards under their kind toggle. `library.list` has no such category
/// and refuses a filter that names it, so it is never sent.
const CARD_ONLY_CATEGORY: &str = "test_point";

/// The categories `library.list` is asked for when these kind toggles are on.
fn listing_categories(kinds: &BTreeSet<String>) -> Vec<&'static str> {
    KINDS
        .iter()
        .filter(|(k, ..)| kinds.contains(*k))
        .flat_map(|(.., cats)| cats.iter().copied())
        .filter(|cat| *cat != CARD_ONLY_CATEGORY)
        .collect()
}

/// Height of one card row, thumbnail included.
const ROW_HEIGHT: f32 = 96.0;
/// Frames a newly opened form is scrolled into view; the first one can still lack its height.
const REVEAL_FRAMES: u8 = 3;
/// Side of the thumbnail on a card.
pub(crate) const THUMB: f32 = 72.0;

pub(crate) type Reply = Receiver<Result<Value, String>>;

/// One installed part as the listing reports it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Installed {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) package: String,
    pub(crate) category: String,
}

/// `library.import_online` params waiting on Replace / Keep both / Cancel.
#[derive(Clone)]
struct ImportConflictPending {
    sku: String,
    params: Value,
    /// Engine field: `symbol` or `footprint`.
    clash_what: String,
    clash_name: String,
}

/// Browser state: the filters, the last installed answer, and the drawings.
pub(crate) struct Dock {
    /// Seconds of silence before a request goes out; tests lower it.
    pub(crate) debounce: f64,
    /// Requests started so far.
    pub(crate) requests_sent: u64,
    /// Highest request number whose answer is on screen.
    pub(crate) applied: u64,
    pub(crate) items: Vec<Installed>,
    pub(crate) total: usize,
    pub(crate) error: String,
    /// Source chips switched off.
    pub(crate) hide_built_in: bool,
    pub(crate) hide_project: bool,
    pub(crate) hide_installed: bool,
    pub(crate) hide_online: bool,
    /// Which drawing the cards show; follows the tab until the person picks.
    pub(crate) view: ViewKind,
    view_tab: Option<Tab>,
    /// Last Symbols | Footprints | Both choice per workspace tab group.
    view_saved: [Option<ViewKind>; 3],
    /// A `--capture` image asks for the first online card to be placed once it is listed;
    /// holds the frame the placement was started on.
    pub(crate) capture_place: Option<Option<u32>>,
    /// Only starred parts.
    pub(crate) favourites_only: bool,
    /// Kind toggles switched on (`passive`, `ic`, `connector`, `mechanical`).
    pub(crate) kinds: BTreeSet<String>,
    /// Keyword chip switched on.
    pub(crate) tag: Option<String>,
    /// The connector series being configured, if any.
    pub(crate) series: crate::library_dock_series::SeriesState,
    /// The resistor or capacitor generator being configured, if any.
    pub(crate) passive: crate::library_dock_passive::PassiveState,
    /// The crystal or oscillator generator being configured, if any.
    pub(crate) timing: crate::library_dock_timing::TimingState,
    /// The chip inductor generator being configured, if any.
    pub(crate) inductor: crate::library_dock_inductor::InductorState,
    /// The NPN or PNP generator being configured, if any.
    pub(crate) bipolar: crate::library_dock_bipolar::BipolarState,
    /// The pin header or socket generator being configured, if any.
    pub(crate) header: crate::library_dock_header::HeaderState,
    /// Electrolytic or tantalum generator being configured, if any.
    pub(crate) polar_cap: crate::library_dock_polar_cap::PolarCapState,
    /// The cited built-in part being configured, if any.
    pub(crate) builtin_part: crate::library_dock_part::BuiltinPartState,
    /// The LED or TVS generator being configured, if any.
    pub(crate) led_tvs: crate::library_dock_led_tvs::LedTvsState,
    /// Resistor network and bridge rectifier generators.
    pub(crate) network: crate::library_dock_network::NetworkDockState,
    /// The test point generator being configured, if any.
    pub(crate) test_point: crate::library_dock_test_point::TestPointState,
    /// Frames left in which the row whose form was just opened scrolls to the top.
    reveal: u8,
    /// Symbol and footprint file import: the dialog and the files dropped on the window.
    pub(crate) drop: crate::library_drop::DropState,
    /// Latest part service link click, anywhere in the window; used for the next archive import.
    pub(crate) part_service_pick: Option<crate::part_service_ui::PartServicePick>,
    /// Folders to read instead of the user's installed ones (tests).
    pub(crate) roots: Option<Vec<std::path::PathBuf>>,
    sent: String,
    wanted: String,
    changed_at: f64,
    inflight: Vec<(u64, Reply)>,
    drawings: BTreeMap<String, Vec<Vec<Point>>>,
    drawing_request: Option<(String, Reply)>,
    /// Online parts read for their thumbnail: symbol and footprint by sku; `None` when unreadable.
    online: BTreeMap<String, Option<(SymbolDefinition, Option<FootprintDefinition>)>>,
    online_request: Option<(String, Reply)>,
    placing: Option<(String, String, Reply)>,
    /// Installed footprints by package text; `None` when none was found.
    footprints: BTreeMap<String, Option<FootprintDefinition>>,
    footprint_request: Option<(String, Reply)>,
    thumbs: BTreeMap<String, egui::TextureHandle>,
    thumb_theme: [Color32; 3],
    /// The card being dragged toward the drawing.
    dragged: Option<Card>,
    /// Pointer position in world millimetres where the press started, for angle snap.
    dragged_from: Option<Point>,
    /// The online card clicked last and when, so a double click places one part.
    online_clicked: Option<(egui::Id, f64)>,
    pending: Option<Pending>,
    /// Parameters for `library.import_online`, waiting on a name clash choice.
    import_conflict: Option<ImportConflictPending>,
    /// Last successful `library.import_online` parameters per open-library sku.
    pub(crate) online_import_params: BTreeMap<String, Value>,
    pub(super) online_update: crate::library_online_update::OnlineUpdateState,
    /// Long source line for one part record card (stories only; empty in release).
    pub(crate) part_record_card_source_for_test: BTreeMap<Id, String>,
}

/// What the cards draw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ViewKind {
    #[default]
    Symbols,
    Footprints,
    Both,
}

/// What to do with a part once its definitions are read.
#[derive(Clone)]
pub(crate) enum Intent {
    Place {
        target: String,
        at: Point,
        /// The schematic page that was open when the card was picked.
        sheet: Option<Id>,
    },
    Import,
    /// Add an online part with `library.import_online`; the worker's answer is its parameters.
    OnlineImport,
    /// Place an online part with `library.place_online`; the worker's answer is its parameters.
    Online {
        target: String,
        at: Point,
        /// The schematic page that was open when the card was picked.
        sheet: Option<Id>,
    },
    /// Replace a project-library part with a freshly fetched online copy.
    ReplaceOnline {
        symbol_name: String,
        footprint_name: Option<String>,
    },
}

/// Add the schematic page a part is placed on to the parameters of a placement.
pub(crate) fn with_sheet(mut params: Value, sheet: Option<Id>) -> Value {
    if let Some(sheet) = sheet {
        params["sheet"] = json!(sheet);
    }
    params
}

/// A read of an installed part's definitions on a worker.
pub(crate) struct Pending {
    pub(crate) intent: Intent,
    pub(crate) name: String,
    pub(crate) sku: Option<String>,
    pub(crate) rx: Reply,
}

/// Queue a library read for [`App::dock_poll`] from another dock module.
pub(crate) fn dock_set_pending(app: &mut App, pending: Pending) {
    app.dock.pending = Some(pending);
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            debounce: DEBOUNCE_SECONDS,
            requests_sent: 0,
            applied: 0,
            items: Vec::new(),
            total: 0,
            error: String::new(),
            hide_built_in: false,
            hide_project: false,
            hide_installed: false,
            hide_online: false,
            view: ViewKind::Symbols,
            view_tab: None,
            view_saved: [None; 3],
            capture_place: None,
            favourites_only: false,
            kinds: BTreeSet::new(),
            tag: None,
            series: Default::default(),
            passive: Default::default(),
            timing: Default::default(),
            inductor: Default::default(),
            bipolar: Default::default(),
            header: Default::default(),
            polar_cap: Default::default(),
            builtin_part: Default::default(),
            led_tvs: Default::default(),
            network: Default::default(),
            test_point: Default::default(),
            reveal: 0,
            drop: Default::default(),
            part_service_pick: None,
            roots: None,
            sent: String::new(),
            wanted: String::new(),
            changed_at: 0.0,
            inflight: Vec::new(),
            drawings: BTreeMap::new(),
            drawing_request: None,
            online: BTreeMap::new(),
            online_request: None,
            placing: None,
            footprints: BTreeMap::new(),
            footprint_request: None,
            thumbs: BTreeMap::new(),
            thumb_theme: [Color32::TRANSPARENT; 3],
            dragged: None,
            dragged_from: None,
            online_clicked: None,
            pending: None,
            import_conflict: None,
            online_import_params: BTreeMap::new(),
            online_update: Default::default(),
            part_record_card_source_for_test: BTreeMap::new(),
        }
    }
}

impl Dock {
    /// Cached schematic paths for a library card key.
    pub(crate) fn drawing(&self, key: &str) -> Option<&[Vec<Point>]> {
        self.drawings.get(key).map(Vec::as_slice)
    }

    /// The library card being dragged toward the canvas, if any.
    pub(crate) fn dragged_card(&self) -> Option<&Card> {
        self.dragged.as_ref()
    }

    /// World position where the press on the current library drag began, for angle snap.
    pub(crate) fn dragged_from(&self) -> Option<Point> {
        self.dragged_from
    }
}

/// A row of the visible list.
#[derive(Clone)]
pub(crate) enum Card {
    BuiltIn(&'static str, &'static str),
    Project(Box<SymbolDefinition>),
    /// A verified part bundle in the project library (`library.parts`).
    Record(Id),
    Installed(Installed),
    Online(Box<PartResult>, String),
}

impl Card {
    /// A stable name for favourites and caches. Distributor rows use the seller number so
    /// packaging variations with the same maker part number stay distinct.
    pub(crate) fn key(&self) -> String {
        match self {
            Card::BuiltIn(kind, _) => format!("built-in/{kind}"),
            Card::Project(d) => format!("project/{}", d.name),
            Card::Record(id) => format!("part-record/{id}"),
            Card::Installed(i) => format!("installed/{}/{}", i.path, i.name),
            Card::Online(p, _) => {
                if p.sku.is_empty() {
                    format!("online/{}/{}", p.source, p.mpn)
                } else {
                    format!("online/{}/{}", p.source, p.sku)
                }
            }
        }
    }

    /// Preference key from before distributor rows used the seller number in `key()`.
    pub(crate) fn legacy_favourite_key(&self) -> Option<String> {
        match self {
            Card::Online(p, _) if !p.sku.is_empty() => {
                Some(format!("online/{}/{}", p.source, p.mpn))
            }
            _ => None,
        }
    }

    /// Whether this card is starred, including keys saved before SKU-based identity.
    pub(crate) fn is_favourited(&self, favourites: &[String]) -> bool {
        if favourites.contains(&self.key()) {
            return true;
        }
        self.legacy_favourite_key()
            .is_some_and(|legacy| legacy != self.key() && favourites.contains(&legacy))
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Card::BuiltIn(_, label) => (*label).to_owned(),
            Card::Project(d) => d.name.clone(),
            Card::Record(id) => format!("part-record-{id}"),
            Card::Installed(i) => i.name.clone(),
            Card::Online(p, _) => p.mpn.clone(),
        }
    }
}

/// A built-in generator row in the library list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DockGenerator {
    Passive(PassiveKind),
    Bipolar(BipolarPolarity),
}

/// One entry of the dock's list. A series or a generator has no part until its form is filled in.
#[derive(Clone)]
enum Entry {
    Part(Card),
    Series(SeriesRow),
    Generator(DockGenerator),
    TimingGenerator(TimingKind),
    InductorGenerator,
    HeaderGenerator(HeaderConnectorKind),
    PolarCapGenerator(PolarCapKind),
    BuiltinPart(BuiltinPartRow),
    LedTvsGenerator(LedTvsKind),
    ResistorNetworkGenerator,
    BridgeGenerator,
    TestPoint(OpenTestPoint),
}

impl Entry {
    /// A stable name for favourites.
    fn key(&self) -> String {
        match self {
            Entry::Part(card) => card.key(),
            Entry::Series(row) => format!("series/{}", row.id),
            Entry::Generator(DockGenerator::Passive(PassiveKind::Resistor)) => {
                "generator/resistor".into()
            }
            Entry::Generator(DockGenerator::Passive(PassiveKind::Capacitor)) => {
                "generator/capacitor".into()
            }
            Entry::Generator(DockGenerator::Bipolar(BipolarPolarity::Npn)) => {
                "generator/npn".into()
            }
            Entry::Generator(DockGenerator::Bipolar(BipolarPolarity::Pnp)) => {
                "generator/pnp".into()
            }
            Entry::TimingGenerator(TimingKind::Crystal) => "generator/crystal".into(),
            Entry::TimingGenerator(TimingKind::Oscillator) => "generator/oscillator".into(),
            Entry::InductorGenerator => "generator/inductor".into(),
            Entry::HeaderGenerator(HeaderConnectorKind::PinHeader) => "generator/pin_header".into(),
            Entry::HeaderGenerator(HeaderConnectorKind::Socket) => "generator/socket".into(),
            Entry::PolarCapGenerator(PolarCapKind::Electrolytic) => "generator/electrolytic".into(),
            Entry::PolarCapGenerator(PolarCapKind::Tantalum) => "generator/tantalum".into(),
            Entry::BuiltinPart(row) => format!("builtin-part/{}", row.id),
            Entry::LedTvsGenerator(LedTvsKind::Led) => "generator/led".into(),
            Entry::LedTvsGenerator(LedTvsKind::Tvs) => "generator/tvs".into(),
            Entry::ResistorNetworkGenerator => "generator/resistor-network".into(),
            Entry::BridgeGenerator => "generator/bridge".into(),
            Entry::TestPoint(OpenTestPoint::RoundSmd) => "generator/test_point_smd".into(),
            Entry::TestPoint(OpenTestPoint::RoundThru) => "generator/test_point_thru".into(),
        }
    }

    fn is_favourited(&self, favourites: &[String]) -> bool {
        match self {
            Entry::Part(card) => card.is_favourited(favourites),
            _ => favourites.contains(&self.key()),
        }
    }

    fn has_footprint(&self) -> bool {
        match self {
            Entry::Part(card) => card_has_footprint(card),
            Entry::Series(_)
            | Entry::Generator(_)
            | Entry::TimingGenerator(_)
            | Entry::InductorGenerator
            | Entry::HeaderGenerator(_)
            | Entry::PolarCapGenerator(_)
            | Entry::BuiltinPart(_)
            | Entry::LedTvsGenerator(_)
            | Entry::ResistorNetworkGenerator
            | Entry::BridgeGenerator
            | Entry::TestPoint(_) => true,
        }
    }
}

/// The cards in the order the library crate ranks one search for `query`
/// (exact part number, package, name), a part held by two sources once.
/// An empty query leaves the list as it is.
///
/// # Rules
/// - A part record of the project never hides the card of a shop or library with the same number.
///
/// # Dependencies
/// - crates/ui-egui/src/library_rank.rs
/// - crates/library/src/listing_search.rs
fn ranked(query: &str, cards: Vec<Entry>, parts: &[pcbcraft_library::Part]) -> Vec<Entry> {
    use crate::library_rank::{CardFacts, found_for, order};
    use pcbcraft_library::listing::ListingSource;
    let found = cards
        .iter()
        .map(|entry| match entry {
            Entry::Series(row) => found_for(
                &CardFacts {
                    source: ListingSource::Generated,
                    source_id: "series",
                    source_ref: &row.id,
                    mpn: &row.id,
                    manufacturer: &row.maker,
                    description: &row.summary,
                    package: "",
                },
                None,
            ),
            Entry::Generator(generator) => {
                let name = generator_words(*generator).0;
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: "",
                        package: "",
                    },
                    None,
                )
            }
            Entry::TimingGenerator(kind) => {
                let (name, _, summary, _) = timing_words(*kind);
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: &summary,
                        package: "",
                    },
                    None,
                )
            }
            Entry::InductorGenerator => {
                let name = t!("library.dock.inductor.row");
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: "",
                        package: "",
                    },
                    None,
                )
            }
            Entry::HeaderGenerator(kind) => {
                let name = crate::library_dock_header::header_words(*kind).0;
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: "",
                        package: "",
                    },
                    None,
                )
            }
            Entry::PolarCapGenerator(kind) => {
                let (name, ..) = polar_cap_words(*kind);
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: "",
                        package: "",
                    },
                    None,
                )
            }
            Entry::BuiltinPart(row) => found_for(
                &CardFacts {
                    source: ListingSource::Generated,
                    source_id: "builtin-part",
                    source_ref: &row.id,
                    mpn: &row.mpn,
                    manufacturer: &row.maker,
                    description: &row.summary,
                    package: "",
                },
                None,
            ),
            Entry::LedTvsGenerator(kind) => {
                let (name, _, summary, _) = led_tvs_words(*kind);
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: &summary,
                        package: "",
                    },
                    None,
                )
            }
            Entry::ResistorNetworkGenerator => {
                let name = t!("library.dock.network.row");
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: "",
                        package: "",
                    },
                    None,
                )
            }
            Entry::BridgeGenerator => {
                let name = t!("library.dock.bridge.row");
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: "",
                        package: "",
                    },
                    None,
                )
            }
            Entry::TestPoint(kind) => {
                let (name, _, summary, _) = test_point_words(*kind);
                found_for(
                    &CardFacts {
                        source: ListingSource::Generated,
                        source_id: "generator",
                        source_ref: &name,
                        mpn: &name,
                        manufacturer: "",
                        description: &summary,
                        package: "",
                    },
                    None,
                )
            }
            Entry::Part(Card::BuiltIn(kind, label)) => found_for(
                &CardFacts {
                    source: ListingSource::Fixture,
                    source_id: "built-in",
                    source_ref: kind,
                    mpn: label,
                    manufacturer: "",
                    description: "",
                    package: "",
                },
                None,
            ),
            Entry::Part(Card::Project(d)) => found_for(
                &CardFacts {
                    source: ListingSource::Project,
                    source_id: "project",
                    source_ref: &d.name,
                    mpn: &d.name,
                    manufacturer: "",
                    description: &d.description,
                    package: d.footprint.trim(),
                },
                None,
            ),
            Entry::Part(Card::Record(id)) => {
                let part = parts.iter().find(|p| p.id == *id);
                let source_ref = id.to_string();
                let mpn = part.map(|p| p.mpn.as_str()).unwrap_or("");
                // The rank reads the description and never the maker, so the maker goes in here.
                let description = part
                    .map(|p| format!("{} {}", p.category, p.manufacturer))
                    .unwrap_or_default();
                let package = part.map(|p| p.footprint.as_str()).unwrap_or("");
                found_for(
                    &CardFacts {
                        source: ListingSource::Project,
                        source_id: "part-record",
                        source_ref: &source_ref,
                        mpn,
                        // A named maker would merge the shop's card into this one, and a
                        // record's card cannot place the part.
                        manufacturer: "",
                        description: description.trim(),
                        package,
                    },
                    None,
                )
            }
            Entry::Part(Card::Installed(i)) => found_for(
                &CardFacts {
                    source: ListingSource::Installed,
                    source_id: &i.path,
                    source_ref: &i.name,
                    mpn: &i.name,
                    manufacturer: "",
                    description: &i.description,
                    package: &i.package,
                },
                None,
            ),
            Entry::Part(Card::Online(p, _)) => {
                let open = sources::is_library_card(p);
                // A distributor answer may carry no stock number, so its maker and part
                // number tell its cards apart.
                let source_ref = if open {
                    p.sku.clone()
                } else {
                    format!("{}/{}/{}", p.sku, p.manufacturer, p.mpn)
                };
                found_for(
                    &CardFacts {
                        source: if open {
                            ListingSource::OpenLibrary
                        } else {
                            ListingSource::Distributor
                        },
                        source_id: &p.source,
                        source_ref: &source_ref,
                        mpn: &p.mpn,
                        manufacturer: &p.manufacturer,
                        description: &p.description,
                        package: "",
                    },
                    Some(p),
                )
            }
        })
        .collect();
    let mut slots: Vec<Option<Entry>> = cards.into_iter().map(Some).collect();
    order(query, found)
        .into_iter()
        .filter_map(|i| slots.get_mut(i).and_then(Option::take))
        .collect()
}

/// What a card's menu or buttons asked for.
#[derive(Clone, Debug)]
enum CardAction {
    /// Open the manufacturer's product page in the browser.
    ManufacturerPage(String),
    Place(&'static str),
    Import,
    Favourite,
    Datasheet(String),
    Source,
    /// Open the part's page in the Library tab.
    OpenInLibrary,
    /// Add the part to the compare list and open the Library tab.
    Compare,
    /// Replace a project part with the current upstream file.
    UpdateOnline {
        symbol_name: String,
        footprint_name: Option<String>,
    },
    /// Arm the placement tool; the next click on the drawing places the part.
    Arm,
}

/// Run `work` off the frame and hand back where its answer will arrive. In
/// the browser build there are no threads, so it runs at once.
pub(crate) fn spawn_read(
    ctx: &egui::Context,
    work: impl FnOnce() -> Result<Value, String> + Send + 'static,
) -> Reply {
    let (tx, rx) = channel();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let ctx = ctx.clone();
        let failed = tx.clone();
        if std::thread::Builder::new()
            .name("pcbcraft-dock".into())
            .spawn(move || {
                let _ = tx.send(work());
                ctx.request_repaint();
            })
            .is_err()
        {
            let _ = failed.send(Err("the reader could not start".into()));
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        let _ = tx.send(work());
    }
    rx
}

/// The words of keyword lists across `definitions`, most frequent first.
fn top_tags(definitions: &[SymbolDefinition]) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for d in definitions {
        for word in d.keywords.split_whitespace() {
            if word.len() > 1 {
                *counts.entry(word.to_lowercase()).or_default() += 1;
            }
        }
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().take(MAX_TAGS).map(|(w, _)| w).collect()
}

/// True when the query finds this text: a plain substring or letters in order.
fn finds(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains(query) || fuzzy_match(query, &text)
}

/// True when a non-empty search query should keep this project part record in the dock list.
///
/// # Rules
/// - Same substring and fuzzy rules as symbol search (`finds`).
/// - Part number, maker, symbol, footprint and category are searched.
///
/// # Dependencies
/// - crates/ui-egui/src/library_dock.rs (`dock_gather_cards`)
fn part_record_matches_search(query: &str, part: &pcbcraft_library::Part) -> bool {
    query.is_empty()
        || finds(query, &part.mpn)
        || finds(query, &part.manufacturer)
        || finds(query, &part.symbol)
        || finds(query, &part.footprint)
        || finds(query, &part.category)
}

/// The listing category name the library's own table gives this text.
fn view_tab_bucket(tab: Tab) -> usize {
    match tab {
        Tab::Schematic => 0,
        Tab::Pcb => 1,
        _ => 2,
    }
}

/// Stable `record_icon` id for one control on a library card or generator row.
fn library_card_icon_id(kind: &str, card_key: &str) -> String {
    format!("library-card-{kind}-{card_key}")
}

/// The star in a row's corner.
fn star_button(ui: &mut egui::Ui, rect: Rect, starred: bool) -> egui::Response {
    let spot = Rect::from_min_size(
        egui::pos2(rect.right() - 12.0 - 26.0, rect.top() + 4.0),
        egui::Vec2::splat(26.0),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
    let (icon, tip) = if starred {
        ("star-filled", t!("library.dock.unstar.tip"))
    } else {
        ("star", t!("library.dock.star.tip"))
    };
    icons::icon_button(&mut child, icon, &tip, starred)
}

/// A test point generator row label, tooltip, description and picture.
fn test_point_words(kind: OpenTestPoint) -> (String, String, String, &'static str) {
    match kind {
        OpenTestPoint::RoundSmd => (
            t!("library.dock.test_point.smd.row"),
            t!("library.dock.test_point.smd.row.tip"),
            t!("library.dock.test_point.smd.summary"),
            "pad",
        ),
        OpenTestPoint::RoundThru => (
            t!("library.dock.test_point.thru.row"),
            t!("library.dock.test_point.thru.row.tip"),
            t!("library.dock.test_point.thru.summary"),
            "pad",
        ),
    }
}

/// A generator's name, tooltip, description and picture.
fn generator_words(generator: DockGenerator) -> (String, String, String, &'static str) {
    match generator {
        DockGenerator::Passive(PassiveKind::Resistor) => (
            t!("library.dock.passive.resistor.row"),
            t!("library.dock.passive.resistor.row.tip"),
            t!("library.dock.passive.resistor.summary"),
            "omega",
        ),
        DockGenerator::Passive(PassiveKind::Capacitor) => (
            t!("library.dock.passive.capacitor.row"),
            t!("library.dock.passive.capacitor.row.tip"),
            t!("library.dock.passive.capacitor.summary"),
            "omega",
        ),
        DockGenerator::Bipolar(BipolarPolarity::Npn) => (
            t!("library.dock.bipolar.npn.row"),
            t!("library.dock.bipolar.npn.row.tip"),
            t!("library.dock.bipolar.npn.summary"),
            "omega",
        ),
        DockGenerator::Bipolar(BipolarPolarity::Pnp) => (
            t!("library.dock.bipolar.pnp.row"),
            t!("library.dock.bipolar.pnp.row.tip"),
            t!("library.dock.bipolar.pnp.summary"),
            "omega",
        ),
    }
}

fn generator_is_open(dock: &Dock, generator: DockGenerator) -> bool {
    match generator {
        DockGenerator::Passive(k) => dock.passive.is_open(k),
        DockGenerator::Bipolar(p) => dock.bipolar.is_open(p),
    }
}

fn timing_words(kind: TimingKind) -> (String, String, String, &'static str) {
    match kind {
        TimingKind::Crystal => (
            t!("library.dock.timing.crystal.row"),
            t!("library.dock.timing.crystal.row.tip"),
            t!("library.dock.timing.crystal.summary"),
            "clock",
        ),
        TimingKind::Oscillator => (
            t!("library.dock.timing.osc.row"),
            t!("library.dock.timing.osc.row.tip"),
            t!("library.dock.timing.osc.summary"),
            "clock",
        ),
    }
}

fn polar_cap_words(kind: PolarCapKind) -> (String, String, String, &'static str) {
    match kind {
        PolarCapKind::Electrolytic => (
            t!("library.dock.polar_cap.electrolytic.row"),
            t!("library.dock.polar_cap.electrolytic.row.tip"),
            t!("library.dock.polar_cap.electrolytic.summary"),
            "omega",
        ),
        PolarCapKind::Tantalum => (
            t!("library.dock.polar_cap.tantalum.row"),
            t!("library.dock.polar_cap.tantalum.row.tip"),
            t!("library.dock.polar_cap.tantalum.summary"),
            "omega",
        ),
    }
}

fn led_tvs_words(kind: LedTvsKind) -> (String, String, String, &'static str) {
    match kind {
        LedTvsKind::Led => (
            t!("library.dock.led_tvs.led.row"),
            t!("library.dock.led_tvs.led.row.tip"),
            t!("library.dock.led_tvs.led.summary"),
            "circle",
        ),
        LedTvsKind::Tvs => (
            t!("library.dock.led_tvs.tvs.row"),
            t!("library.dock.led_tvs.tvs.row.tip"),
            t!("library.dock.led_tvs.tvs.summary"),
            "omega",
        ),
    }
}

fn card_has_footprint(card: &Card) -> bool {
    match card {
        Card::BuiltIn(..) | Card::Online(..) | Card::Record(_) => true,
        Card::Project(d) => !d.footprint.trim().is_empty(),
        Card::Installed(i) => !i.package.trim().is_empty(),
    }
}

/// What an online symbol card says about its footprint: the name, or the pin count without one.
///
/// # Rules
/// - A Celestial library symbol may name a footprint that is not in the library or lacks a pad,
///   so only the footprint that was found counts there.
pub(crate) fn footprint_words(
    symbol: &SymbolDefinition,
    found: Option<&FootprintDefinition>,
    celestial: bool,
) -> String {
    let name = if celestial {
        found.map_or("", |f| f.name.trim())
    } else {
        symbol.footprint.trim()
    };
    if !name.is_empty() {
        return name.to_owned();
    }
    let pins = t!("library.dock.pins", count = symbol.pins.len());
    if celestial {
        format!("{pins} \u{b7} {}", t!("library.dock.no_footprint"))
    } else {
        pins
    }
}

fn category_name(source: &str, text: &str) -> String {
    serde_json::to_value(pcbcraft_library::listing::category_from(source, text))
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// How many schematic parts already carry this library symbol by name.
fn symbol_use_count(project: &pcbcraft_doc::Project, name: &str) -> usize {
    project
        .components
        .iter()
        .filter(|c| {
            c.library_symbol
                .as_ref()
                .is_some_and(|s| s.definition.name == name)
        })
        .count()
}

impl App {
    /// The whole left-dock browser body: search, chips, sets, cards, sources.
    ///
    /// # Rules
    /// - Never waits for a library; see the file header.
    /// - Picking a card arms the placement tool and shows the schematic.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/library.rs#library_geometry_paths
    ///
    /// # Do not
    /// - Call `pcbcraft_engine::library` on the frame thread.
    pub(crate) fn library_dock_body(&mut self, ui: &mut egui::Ui, viewport: Rect) {
        let now = ui.input(|i| i.time);
        self.dock_drag_clear_stale(ui.ctx());
        self.dock_poll(ui.ctx());
        self.dock_follow_tab();
        let field = egui::Margin {
            left: 32,
            right: 8,
            top: 6,
            bottom: 6,
        };
        let search = ui
            .add(
                crate::targets::text_field(&mut self.part_search)
                    .hint_text(t!("library.browser.search_parts_by_name"))
                    .margin(field)
                    .desired_width(f32::INFINITY),
            )
            .on_hover_text(t!("library.browser.search_parts_by_name.tip"));
        if let Some(ws) = workspace::workspace_for(self.tab) {
            let id = format!("{}.library.search", ws.id());
            tour::anchor::anchor(ui, &id, &search);
        }
        icons::icon_at(
            ui,
            Rect::from_center_size(
                search.rect.left_center() + egui::vec2(16.0, 0.0),
                egui::Vec2::splat(16.0),
            ),
            "search",
            self.muted(),
        );
        let enabled = search.enabled();
        search.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::TextEdit,
                enabled,
                t!("library.browser.search_parts_by_name"),
            )
        });
        if self.part_search_focus {
            search.request_focus();
            self.part_search_focus = false;
        }
        ui.add_space(6.0);
        let query = self.part_search.trim().to_lowercase();
        let (mut cards, sets, view_counts) = self.dock_gather_cards(ui, &query);
        self.dock_view_switch(ui, view_counts);
        ui.add_space(6.0);
        self.dock_chips(ui);
        ui.add_space(4.0);
        // Above the cards: under a long list nobody would see why no badge shows.
        self.maybe_start_online_update_check(ui.ctx());
        if self.show_online_update_offline_note() {
            ui.label(
                egui::RichText::new(t!("library.dock.online_update.offline"))
                    .font(crate::fonts::Role::Caption.font())
                    .color(self.muted()),
            );
        }
        let want_installed =
            !self.dock.hide_installed && (!query.is_empty() || !self.dock.kinds.is_empty());
        let signature = if want_installed {
            format!("{query}|{:?}", self.dock.kinds)
        } else {
            String::new()
        };
        if signature != self.dock.wanted {
            self.dock.wanted = signature.clone();
            self.dock.changed_at = now;
        }
        if signature != self.dock.sent {
            if now - self.dock.changed_at >= self.dock.debounce {
                self.dock_request(ui.ctx(), &query, want_installed);
                self.dock.sent = signature;
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(self.dock.debounce));
            }
        }
        let project_parts: Vec<SymbolDefinition> = if self.dock.hide_project {
            Vec::new()
        } else {
            self.project.library.symbols.clone()
        };
        let tags = top_tags(&project_parts);
        if !tags.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for tag in &tags {
                    let on = self.dock.tag.as_deref() == Some(tag.as_str());
                    if ui
                        .add(
                            egui::Button::new(tag)
                                .selected(on)
                                .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
                        )
                        .on_hover_text(t!("library.dock.tag.tip", tag = tag))
                        .clicked()
                    {
                        self.dock.tag = if on { None } else { Some(tag.clone()) };
                        ui.ctx().request_repaint();
                    }
                }
            });
        }
        cards = ranked(&query, cards, &self.project.library.parts);
        if self.dock.view == ViewKind::Footprints {
            cards.retain(Entry::has_footprint);
        }
        if self.dock.capture_place == Some(None)
            && self.dock.pending.is_none()
            && let Some(card) = cards.iter().find_map(|e| match e {
                Entry::Part(card @ Card::Online(..)) => Some(card.clone()),
                _ => None,
            })
        {
            let (target, at) = if self.tab == Tab::Pcb {
                ("board", self.pcb.center)
            } else {
                ("schematic", self.schematic.center)
            };
            self.dock_place(ui.ctx(), &card, target, at, false);
            self.dock.capture_place = Some(Some(self.frames));
        }
        self.dock_sets(ui, &sets);
        if want_installed && !self.dock.inflight.is_empty() {
            ui.label(
                egui::RichText::new(t!("library.dock.searching"))
                    .font(crate::fonts::Role::Caption.font())
                    .color(self.muted()),
            );
        } else if !self.dock.error.is_empty() {
            ui.label(
                egui::RichText::new(self.dock.error.clone())
                    .font(crate::fonts::Role::Caption.font())
                    .color(self.muted()),
            );
        } else if self.dock.total > self.dock.items.len() && want_installed {
            ui.label(
                egui::RichText::new(t!(
                    "library.dock.more",
                    shown = self.dock.items.len(),
                    total = self.dock.total
                ))
                .font(crate::fonts::Role::Caption.font())
                .color(self.muted()),
            );
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        // The open form sits under its own entry and has its own height, so the rows
        // before and after it are laid out separately.
        let open = cards.iter().position(|e| match e {
            Entry::Series(row) => self.dock.series.is_open(&row.id),
            Entry::Generator(generator) => generator_is_open(&self.dock, *generator),
            Entry::TimingGenerator(kind) => self.dock.timing.is_open(*kind),
            Entry::InductorGenerator => self.dock.inductor.is_open(),
            Entry::HeaderGenerator(kind) => self.dock.header.is_open(*kind),
            Entry::PolarCapGenerator(kind) => self.dock.polar_cap.is_open(*kind),
            Entry::BuiltinPart(row) => self.dock.builtin_part.is_open(&row.id),
            Entry::LedTvsGenerator(kind) => self.dock.led_tvs.is_open(*kind),
            Entry::ResistorNetworkGenerator => self.dock.network.resistor.is_open(),
            Entry::BridgeGenerator => self.dock.network.bridge.is_open(),
            Entry::TestPoint(kind) => self.dock.test_point.is_open(*kind),
            Entry::Part(_) => false,
        });
        let split = open.map_or(cards.len(), |at| at + 1);
        let (above, below) = cards.split_at(split);
        self.dock_rows(ui, viewport, above);
        if let Some(entry) = open.and_then(|at| cards.get(at)) {
            ui.spacing_mut().item_spacing.y = 4.0;
            match entry {
                Entry::Series(row) => self.dock_series_panel(ui, &row.id),
                Entry::Generator(DockGenerator::Passive(kind)) => {
                    self.dock_passive_panel(ui, *kind);
                }
                Entry::Generator(DockGenerator::Bipolar(polarity)) => {
                    self.dock_bipolar_panel(ui, *polarity);
                }
                Entry::TimingGenerator(kind) => self.dock_timing_panel(ui, *kind),
                Entry::InductorGenerator => self.dock_inductor_panel(ui),
                Entry::HeaderGenerator(kind) => self.dock_header_panel(ui, *kind),
                Entry::PolarCapGenerator(kind) => self.dock_polar_cap_panel(ui, *kind),
                Entry::BuiltinPart(row) => self.dock_builtin_part_panel(ui, &row.id),
                Entry::LedTvsGenerator(kind) => self.dock_led_tvs_panel(ui, *kind),
                Entry::ResistorNetworkGenerator => self.dock_resistor_network_panel(ui),
                Entry::BridgeGenerator => self.dock_bridge_panel(ui),
                Entry::TestPoint(kind) => self.dock_test_point_panel(ui, *kind),
                Entry::Part(_) => {}
            }
            ui.spacing_mut().item_spacing.y = 0.0;
        }
        self.dock_rows(ui, viewport, below);
        ui.spacing_mut().item_spacing.y = 4.0;
        let hint = if cards.is_empty() {
            Some(t!(
                "library.browser.nothing_here_matches_trim_yet",
                trim = self.part_search.trim()
            ))
        } else if !want_installed && !self.dock.hide_installed {
            Some(t!("library.dock.type_for_installed"))
        } else {
            None
        };
        if let Some(text) = hint {
            self.dock_empty_state(ui, &text);
        }
        // Under the cards, so the links never push a result out of the dock.
        crate::part_service_ui::links(
            ui,
            self.part_search.trim(),
            self.muted(),
            &mut self.dock.part_service_pick,
            None,
        );
        self.dock_library_notices(ui);
    }

    /// Source and licence lines recorded with parts fetched from open libraries.
    fn dock_library_notices(&self, ui: &mut egui::Ui) {
        if self.project.library.notices.is_empty() {
            return;
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(t!("library.dock.notices_heading"))
                .strong()
                .font(crate::fonts::Role::Caption.font()),
        );
        ui.label(
            egui::RichText::new(t!("library.dock.notices_intro"))
                .font(crate::fonts::Role::Caption.font())
                .color(self.muted()),
        );
        for notice in &self.project.library.notices {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(notice.as_str())
                        .font(crate::fonts::Role::Caption.font())
                        .color(self.muted()),
                )
                .wrap(),
            );
        }
    }

    /// The message under or instead of the list: centred, wrapped, in the
    /// list area with real padding so it reads as the state of the list.
    fn dock_empty_state(&self, ui: &mut egui::Ui, text: &str) {
        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            ui.add(egui::Label::new(crate::fonts::caption(text).color(self.muted())).wrap());
        });
        ui.add_space(8.0);
    }

    /// True when no kind toggle is on, or this listing category is in one.
    pub(crate) fn kind_allows(&self, category: &str) -> bool {
        self.dock.kinds.is_empty()
            || KINDS
                .iter()
                .any(|(k, .., cats)| self.dock.kinds.contains(*k) && cats.contains(&category))
    }

    /// Follow the tab: symbols on the Schematic, footprints on the Layout,
    /// both elsewhere, unless the person already picked for this tab group.
    fn dock_follow_tab(&mut self) {
        if self.dock.view_tab != Some(self.tab) {
            self.dock.view_tab = Some(self.tab);
            match self.tab {
                Tab::Schematic => self.dock.view = ViewKind::Symbols,
                Tab::Pcb => self.dock.view = ViewKind::Footprints,
                Tab::Library => self.dock.view = ViewKind::Both,
                _ => {}
            }
        }
    }

    /// Build the filtered card list and live counts for the view switch.
    fn dock_gather_cards(
        &mut self,
        ui: &mut egui::Ui,
        query: &str,
    ) -> (Vec<Entry>, BTreeMap<String, usize>, [usize; 3]) {
        let project_parts: Vec<SymbolDefinition> = if self.dock.hide_project {
            Vec::new()
        } else {
            self.project.library.symbols.clone()
        };
        let mut cards: Vec<Entry> = Vec::new();
        let mut sets: BTreeMap<String, usize> = BTreeMap::new();
        for d in &project_parts {
            let matches = query.is_empty()
                || finds(query, &d.name)
                || d.keywords.to_lowercase().contains(query)
                || d.set.to_lowercase().contains(query);
            let tagged = self
                .dock
                .tag
                .as_ref()
                .is_none_or(|t| d.keywords.to_lowercase().split_whitespace().any(|w| w == t));
            let kind_ok =
                self.kind_allows(&category_name("", &format!("{} {}", d.keywords, d.name)));
            if matches && tagged && kind_ok {
                let set = d.set.trim().to_owned();
                if !set.is_empty() {
                    *sets.entry(set.clone()).or_default() += 1;
                }
                if set.is_empty() || !self.hidden_sets.contains(&set) {
                    cards.push(Entry::Part(Card::Project(Box::new(d.clone()))));
                }
            }
        }
        if !self.dock.hide_project {
            for part in &self.project.library.parts {
                let matches = part_record_matches_search(query, part);
                let kind_ok = self.kind_allows(&category_name("", &part.mpn));
                if matches && kind_ok {
                    cards.push(Entry::Part(Card::Record(part.id)));
                }
            }
        }
        if !self.dock.hide_built_in && self.dock.tag.is_none() {
            for t in TEMPLATES {
                let kind_ok = self.kind_allows(&category_name("", t.kind));
                if kind_ok && (query.is_empty() || finds(query, t.label) || t.kind.contains(query))
                {
                    cards.push(Entry::Part(Card::BuiltIn(t.kind, t.label)));
                }
            }
        }
        // Generators and series sit with the built in parts, so the plain resistor and
        // capacitor stay at the top and a long installed list cannot bury a series.
        if !self.dock.hide_built_in {
            cards.extend(
                self.dock_series_wanted(query)
                    .into_iter()
                    .map(Entry::Series),
            );
            cards.extend(
                self.dock_passive_wanted(query)
                    .into_iter()
                    .map(|k| Entry::Generator(DockGenerator::Passive(k))),
            );
            cards.extend(
                self.dock_bipolar_wanted(query)
                    .into_iter()
                    .map(|p| Entry::Generator(DockGenerator::Bipolar(p))),
            );
            if self.dock_inductor_wanted(query) {
                cards.push(Entry::InductorGenerator);
            }
            cards.extend(
                self.dock_timing_wanted(query)
                    .into_iter()
                    .map(Entry::TimingGenerator),
            );
            cards.extend(
                self.dock_header_wanted(query)
                    .into_iter()
                    .map(Entry::HeaderGenerator),
            );
            cards.extend(
                self.dock_polar_cap_wanted(query)
                    .into_iter()
                    .map(Entry::PolarCapGenerator),
            );
            cards.extend(
                self.dock_builtin_part_wanted(query)
                    .into_iter()
                    .map(Entry::BuiltinPart),
            );
            cards.extend(
                self.dock_led_tvs_wanted(query)
                    .into_iter()
                    .map(Entry::LedTvsGenerator),
            );
            for card in self.dock_network_wanted(query) {
                cards.push(match card {
                    crate::library_dock_network::NetworkCard::ResistorNetwork => {
                        Entry::ResistorNetworkGenerator
                    }
                    crate::library_dock_network::NetworkCard::Bridge => Entry::BridgeGenerator,
                });
            }
            cards.extend(
                self.dock_test_point_wanted(query)
                    .into_iter()
                    .map(Entry::TestPoint),
            );
        }
        if !self.dock.hide_installed && self.dock.tag.is_none() {
            for item in &self.dock.items {
                if self.library_folder_off(&item.path) {
                    continue;
                }
                cards.push(Entry::Part(Card::Installed(item.clone())));
            }
        }
        if self.dock.tag.is_none() {
            for (part, credit) in self.online_parts(ui) {
                cards.push(Entry::Part(Card::Online(Box::new(part), credit)));
            }
        }
        let favourites = self.preferences.library_favourites.clone();
        if self.dock.favourites_only {
            cards.retain(|c| c.is_favourited(&favourites));
        }
        let total = cards.len();
        let footprints = cards.iter().filter(|c| c.has_footprint()).count();
        (cards, sets, [total, footprints, total])
    }

    /// Full-width Symbols | Footprints | Both control under the search.
    fn dock_view_switch(&mut self, ui: &mut egui::Ui, counts: [usize; 3]) {
        use crate::ui_kit::segmented::{Segment, SegmentedStyle, segmented_styled};
        let mut selected = match self.dock.view {
            ViewKind::Symbols => 0,
            ViewKind::Footprints => 1,
            ViewKind::Both => 2,
        };
        let symbols = t!("library.dock.view.symbols");
        let footprints = t!("library.dock.view.footprints");
        let both = t!("library.dock.view.both");
        let (sym_tip, fp_tip, both_tip) = (
            t!("library.dock.view.symbols.tip"),
            t!("library.dock.view.footprints.tip"),
            t!("library.dock.view.both.tip"),
        );
        let footprints_empty = counts[1] == 0;
        let fp_disabled_reason = footprints_empty.then(|| t!("library.dock.view.footprints.empty"));
        let fp_disabled = fp_disabled_reason.as_deref();
        let items = [
            Segment {
                label: &symbols,
                tip: &sym_tip,
                icon: Some("sheet"),
                count: Some(counts[0]),
                disabled: None,
            },
            Segment {
                label: &footprints,
                tip: &fp_tip,
                icon: Some("footprint"),
                count: Some(counts[1]),
                disabled: fp_disabled,
            },
            Segment {
                label: &both,
                tip: &both_tip,
                icon: Some("layers"),
                count: Some(counts[2]),
                disabled: None,
            },
        ];
        let group = "Show";
        let changed = segmented_styled(
            ui,
            "library-view",
            &mut selected,
            &items,
            SegmentedStyle {
                full_width: true,
                group_name: Some(group),
                ..Default::default()
            },
        )
        .changed();
        let view = match selected {
            1 => ViewKind::Footprints,
            2 => ViewKind::Both,
            _ => ViewKind::Symbols,
        };
        if changed || self.dock.view != view {
            self.dock.view = view;
            self.dock.view_saved[view_tab_bucket(self.tab)] = Some(self.dock.view);
        }
    }

    /// One row of small icon toggles: four sources, three kinds, favourites,
    /// and a "..." menu for the rest (mechanical parts, clear all).
    fn dock_chips(&mut self, ui: &mut egui::Ui) {
        const SIDE: f32 = 24.0;
        // Wraps, so the last chips drop to a second line in a narrow dock.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().button_padding = egui::vec2(2.0, 2.0);
            let sources = [
                ("box", self.dock.hide_built_in, "library.dock.built_in.tip"),
                ("folder", self.dock.hide_project, "library.dock.project.tip"),
                (
                    "library",
                    self.dock.hide_installed,
                    "library.dock.installed.tip",
                ),
                ("globe", self.dock.hide_online, "library.dock.online.tip"),
            ];
            for (i, (icon, hidden, tip)) in sources.into_iter().enumerate() {
                if icons::icon_button_sized(
                    ui,
                    icon,
                    &pcbcraft_text::lookup(tip, &[]),
                    !hidden,
                    SIDE,
                )
                .clicked()
                {
                    match i {
                        0 => self.dock.hide_built_in = !hidden,
                        1 => self.dock.hide_project = !hidden,
                        2 => self.dock.hide_installed = !hidden,
                        _ => self.dock.hide_online = !hidden,
                    }
                }
            }
            let icon_names = ["omega", "cpu", "plug", "settings"];
            for ((name, _, tip, _), icon) in KINDS.iter().zip(icon_names).take(3) {
                let on = self.dock.kinds.contains(*name);
                if icons::icon_button_sized(ui, icon, &pcbcraft_text::lookup(tip, &[]), on, SIDE)
                    .clicked()
                {
                    if on {
                        self.dock.kinds.remove(*name);
                    } else {
                        self.dock.kinds.insert((*name).to_owned());
                    }
                }
            }
            if icons::icon_button_sized(
                ui,
                "star",
                &pcbcraft_text::lookup("library.dock.favourites.tip", &[]),
                self.dock.favourites_only,
                SIDE,
            )
            .clicked()
            {
                self.dock.favourites_only = !self.dock.favourites_only;
            }
            // A full 24 px target, like the icon buttons beside it.
            let more_button = egui::Button::new(t!("library.dock.more_filters.label"))
                .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET));
            let more = egui::containers::menu::MenuButton::from_button(more_button)
                .ui(ui, |ui| {
                    if let Some((name, _, tip, _)) = KINDS.get(3) {
                        let on = self.dock.kinds.contains(*name);
                        let label = pcbcraft_text::lookup("library.dock.kind.mechanical", &[]);
                        if ui
                            .selectable_label(on, label)
                            .on_hover_text(pcbcraft_text::lookup(tip, &[]))
                            .clicked()
                        {
                            if on {
                                self.dock.kinds.remove(*name);
                            } else {
                                self.dock.kinds.insert((*name).to_owned());
                            }
                            ui.close();
                        }
                    }
                    self.online_menu(ui);
                    if ui
                        .button(t!("library.dock.clear_filters"))
                        .on_hover_text(t!("library.dock.clear_filters.tip"))
                        .clicked()
                    {
                        self.dock.kinds.clear();
                        self.dock.favourites_only = false;
                        self.dock.tag = None;
                        self.dock.hide_built_in = false;
                        self.dock.hide_project = false;
                        self.dock.hide_installed = false;
                        self.dock.hide_online = false;
                        ui.close();
                    }
                })
                .0
                .on_hover_text(t!("library.dock.more_filters.tip"));
            crate::a11y::name_control(&more, &t!("library.dock.more_filters"), None);
        });
    }

    /// One tickbox per set of the project's parts.
    fn dock_sets(&mut self, ui: &mut egui::Ui, sets: &BTreeMap<String, usize>) {
        for (set, count) in sets {
            let mut shown = !self.hidden_sets.contains(set);
            let parts = self
                .catalog
                .plural("library.browser.set_len.parts", *count as u64);
            let row = ui
                .checkbox(
                    &mut shown,
                    egui::RichText::new(t!("library.browser.set_len", set = set, parts = parts))
                        .strong(),
                )
                .on_hover_text(t!("library.browser.set_len.tip"));
            if row.changed() {
                if shown {
                    self.hidden_sets.retain(|h| h != set);
                } else {
                    self.hidden_sets.push(set.clone());
                }
            }
        }
    }

    /// Start a `library.list` read for installed parts, or clear the answer
    /// when installed parts are not wanted any more.
    fn dock_request(&mut self, ctx: &egui::Context, query: &str, want_installed: bool) {
        self.dock.requests_sent += 1;
        let seq = self.dock.requests_sent;
        if !want_installed {
            self.dock.items.clear();
            self.dock.total = 0;
            self.dock.error.clear();
            self.dock.applied = seq;
            self.dock.inflight.clear();
            return;
        }
        let mut filter = json!({"sources": ["installed"]});
        if !query.is_empty() {
            filter["text"] = json!(query);
        }
        if !self.dock.kinds.is_empty() {
            filter["categories"] = json!(listing_categories(&self.dock.kinds));
        }
        let args = json!({"filter": filter, "limit": PAGE});
        let project = self.project.clone();
        let roots = self.dock.roots.clone();
        let config = self.user_config();
        let reply = spawn_read(ctx, move || match roots {
            Some(roots) => {
                pcbcraft_engine::library::list_over(&config, &args, Some(&project), roots)
            }
            None => pcbcraft_engine::library::list_with_project(&config, &args, Some(&project)),
        });
        self.dock.inflight.push((seq, reply));
        while self.dock.inflight.len() > MAX_INFLIGHT {
            self.dock.inflight.remove(0);
        }
    }

    /// Take in finished reads: a list answer only when it is newer than what
    /// is shown, a drawing for the cache, a part ready to place.
    fn dock_poll(&mut self, ctx: &egui::Context) {
        self.poll_online_update_check(ctx);
        let mut done: Vec<(u64, Result<Value, String>)> = Vec::new();
        self.dock.inflight.retain(|(seq, rx)| match rx.try_recv() {
            Ok(result) => {
                done.push((*seq, result));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        done.sort_by_key(|(seq, _)| *seq);
        for (seq, result) in done {
            if seq <= self.dock.applied {
                continue;
            }
            self.dock.applied = seq;
            match result {
                Ok(value) => {
                    self.dock.error.clear();
                    self.dock.total = value
                        .get("total_known")
                        .and_then(Value::as_u64)
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or(0);
                    self.dock.items = value
                        .get("items")
                        .and_then(Value::as_array)
                        .map(|all| {
                            all.iter()
                                .filter_map(|i| {
                                    Some(Installed {
                                        path: i.get("source_id")?.as_str()?.to_owned(),
                                        name: i.get("source_ref")?.as_str()?.to_owned(),
                                        description: i
                                            .get("description")
                                            .and_then(Value::as_str)
                                            .unwrap_or_default()
                                            .to_owned(),
                                        package: i
                                            .get("package_text")
                                            .and_then(Value::as_str)
                                            .unwrap_or_default()
                                            .to_owned(),
                                        category: i
                                            .get("category")
                                            .and_then(Value::as_str)
                                            .unwrap_or_default()
                                            .to_owned(),
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                }
                Err(e) => {
                    self.dock.items.clear();
                    self.dock.total = 0;
                    self.dock.error = e;
                }
            }
        }
        if let Some((key, rx)) = &self.dock.drawing_request {
            match rx.try_recv() {
                Ok(result) => {
                    let paths = result
                        .ok()
                        .and_then(|v| v.get("definition").cloned())
                        .and_then(|d| serde_json::from_value::<SymbolDefinition>(d).ok())
                        .map(|d| library::library_geometry_paths(Some(&d), None, 1))
                        .unwrap_or_default();
                    self.dock.drawings.insert(key.clone(), paths);
                    self.dock.drawing_request = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.dock.drawing_request = None;
                }
            }
        }
        if let Some((sku, rx)) = &self.dock.online_request {
            let sku = sku.clone();
            match rx.try_recv() {
                Ok(result) => {
                    let found = result.ok().and_then(|v| {
                        let symbol =
                            serde_json::from_value::<SymbolDefinition>(v.get("symbol")?.clone())
                                .ok()?;
                        let footprint = v.get("footprint").and_then(|f| {
                            serde_json::from_value::<FootprintDefinition>(f.clone()).ok()
                        });
                        Some((symbol, footprint))
                    });
                    if let Some((symbol, _)) = &found {
                        self.dock.drawings.insert(
                            format!("online/{sku}"),
                            library::library_geometry_paths(Some(symbol), None, 1),
                        );
                    }
                    self.dock.online.insert(sku, found);
                    self.dock.online_request = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.dock.online.insert(sku, None);
                    self.dock.online_request = None;
                }
            }
        }
        if let Some((package, rx)) = &self.dock.footprint_request {
            let package = package.clone();
            match rx.try_recv() {
                Ok(result) => {
                    let found = result
                        .ok()
                        .and_then(|v| serde_json::from_value::<FootprintDefinition>(v).ok());
                    self.dock.footprints.insert(package, found);
                    self.dock.footprint_request = None;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.dock.footprints.insert(package, None);
                    self.dock.footprint_request = None;
                }
            }
        }
        if let Some(pending) = self.dock.pending.take() {
            match pending.rx.try_recv() {
                Ok(result) => self.dock_finish(pending.intent, &pending.name, pending.sku, result),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    self.dock.pending = Some(pending);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        if let Some((path, name, rx)) = &self.dock.placing {
            match rx.try_recv() {
                Ok(result) => {
                    let (path, name) = (path.clone(), name.clone());
                    self.dock.placing = None;
                    match result
                        .ok()
                        .and_then(|v| v.get("definition").cloned())
                        .and_then(|d| serde_json::from_value::<SymbolDefinition>(d).ok())
                    {
                        Some(def) => {
                            self.change_tab(Tab::Schematic);
                            self.tool = Tool::LibraryPlace(path, name, Box::new(def));
                        }
                        None => self.message = t!("library.dock.could_not_read", name = name),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.dock.placing = None,
            }
        }
    }

    /// The entries that are in view, with space held for the rest.
    fn dock_rows(&mut self, ui: &mut egui::Ui, viewport: Rect, entries: &[Entry]) {
        let top = ui.cursor().min.y - ui.min_rect().min.y;
        let first =
            (((viewport.min.y - top) / ROW_HEIGHT).floor().max(0.0) as usize).min(entries.len());
        let last =
            (((viewport.max.y - top) / ROW_HEIGHT).ceil().max(0.0) as usize + 1).min(entries.len());
        ui.add_space(first as f32 * ROW_HEIGHT);
        for entry in &entries[first..last] {
            match entry {
                Entry::Part(card) => self.dock_card(ui, card),
                Entry::Series(_)
                | Entry::Generator(_)
                | Entry::TimingGenerator(_)
                | Entry::InductorGenerator
                | Entry::HeaderGenerator(_)
                | Entry::PolarCapGenerator(_)
                | Entry::BuiltinPart(_)
                | Entry::LedTvsGenerator(_)
                | Entry::ResistorNetworkGenerator
                | Entry::BridgeGenerator
                | Entry::TestPoint(_) => self.dock_form_card(ui, entry),
            }
        }
        ui.add_space((entries.len() - last) as f32 * ROW_HEIGHT);
    }

    /// The row of a series or a generator, drawn like any part; a click opens or closes its form.
    fn dock_form_card(&mut self, ui: &mut egui::Ui, entry: &Entry) {
        let (label, tip, name, what, source, meta, icon, open) = match entry {
            Entry::Series(row) => (
                t!("library.dock.series.row", id = row.id, maker = row.maker),
                t!(
                    "library.dock.series.row.tip",
                    id = row.id,
                    maker = row.maker
                ),
                t!("library.dock.series.name", id = row.id),
                row.summary.clone(),
                row.maker.clone(),
                row.detail.clone(),
                "plug",
                self.dock.series.is_open(&row.id),
            ),
            Entry::Generator(generator) => {
                let (name, tip, summary, icon) = generator_words(*generator);
                (
                    name.clone(),
                    tip,
                    name,
                    summary,
                    t!("library.dock.note.built_in"),
                    String::new(),
                    icon,
                    generator_is_open(&self.dock, *generator),
                )
            }
            Entry::TimingGenerator(kind) => {
                let (name, tip, summary, icon) = timing_words(*kind);
                (
                    name.clone(),
                    tip,
                    name,
                    summary,
                    t!("library.dock.note.built_in"),
                    String::new(),
                    icon,
                    self.dock.timing.is_open(*kind),
                )
            }
            Entry::InductorGenerator => (
                t!("library.dock.inductor.row"),
                t!("library.dock.inductor.row.tip"),
                t!("library.dock.inductor.row"),
                t!("library.dock.inductor.summary"),
                t!("library.dock.note.built_in"),
                String::new(),
                "omega",
                self.dock.inductor.is_open(),
            ),
            Entry::HeaderGenerator(kind) => {
                let (name, tip, summary, icon) = crate::library_dock_header::header_words(*kind);
                (
                    name.clone(),
                    tip,
                    name,
                    summary,
                    t!("library.dock.note.built_in"),
                    String::new(),
                    icon,
                    self.dock.header.is_open(*kind),
                )
            }
            Entry::PolarCapGenerator(kind) => {
                let (name, tip, summary, icon) = polar_cap_words(*kind);
                (
                    name.clone(),
                    tip,
                    name,
                    summary,
                    t!("library.dock.note.built_in"),
                    String::new(),
                    icon,
                    self.dock.polar_cap.is_open(*kind),
                )
            }
            Entry::BuiltinPart(row) => (
                t!("library.dock.part.row", mpn = row.mpn, maker = row.maker),
                t!(
                    "library.dock.part.row.tip",
                    mpn = row.mpn,
                    maker = row.maker
                ),
                row.mpn.clone(),
                row.summary.clone(),
                row.maker.clone(),
                row.detail.clone(),
                "cpu",
                self.dock.builtin_part.is_open(&row.id),
            ),
            Entry::LedTvsGenerator(kind) => {
                let (name, tip, summary, icon) = led_tvs_words(*kind);
                (
                    name.clone(),
                    tip,
                    name,
                    summary,
                    t!("library.dock.note.built_in"),
                    String::new(),
                    icon,
                    self.dock.led_tvs.is_open(*kind),
                )
            }
            Entry::ResistorNetworkGenerator => (
                t!("library.dock.network.row"),
                t!("library.dock.network.row.tip"),
                t!("library.dock.network.row"),
                t!("library.dock.network.summary"),
                t!("library.dock.note.built_in"),
                String::new(),
                "omega",
                self.dock.network.resistor.is_open(),
            ),
            Entry::BridgeGenerator => (
                t!("library.dock.bridge.row"),
                t!("library.dock.bridge.row.tip"),
                t!("library.dock.bridge.row"),
                t!("library.dock.bridge.summary"),
                t!("library.dock.note.built_in"),
                String::new(),
                "omega",
                self.dock.network.bridge.is_open(),
            ),
            Entry::TestPoint(kind) => {
                let (name, tip, summary, icon) = test_point_words(*kind);
                (
                    name.clone(),
                    tip,
                    name,
                    summary,
                    t!("library.dock.note.built_in"),
                    String::new(),
                    icon,
                    self.dock.test_point.is_open(*kind),
                )
            }
            Entry::Part(_) => return,
        };
        let key = entry.key();
        let starred = self.preferences.library_favourites.contains(&key);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), ROW_HEIGHT),
            egui::Sense::click(),
        );
        let enabled = response.enabled();
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, open, label.clone())
        });
        let response = response.on_hover_text(tip);
        let hovered = ui.rect_contains_pointer(rect);
        let thumb = self.paint_card_frame(ui, rect, open, hovered);
        icons::icon_at(
            ui,
            Rect::from_center_size(thumb.center(), thumb.size() * 0.45),
            icon,
            self.muted(),
        );
        let _ = self.paint_card_text(
            ui,
            rect,
            thumb.right() + 12.0,
            &name,
            &what,
            &source,
            false,
            false,
            None,
            None,
            &meta,
            None,
            std::iter::empty(),
        );
        // The form opens under the row, so bring the row up to where the form can be seen.
        if open && self.dock.reveal > 0 {
            self.dock.reveal -= 1;
            ui.scroll_to_rect_animation(
                rect,
                Some(egui::Align::TOP),
                egui::style::ScrollAnimation::none(),
            );
            ui.ctx().request_repaint();
        }
        let mut over_star = false;
        if hovered || starred {
            let star = star_button(ui, rect, starred);
            self.record_icon(&library_card_icon_id("star", &key), star.rect);
            over_star = ui.rect_contains_pointer(star.rect);
            if star.clicked() {
                self.dock_toggle_favourite(key);
            }
        }
        if response.clicked() && !(over_star && response.clicked_by(egui::PointerButton::Primary)) {
            self.dock.reveal = if open { 0 } else { REVEAL_FRAMES };
            match entry {
                Entry::Series(row) => self.dock_series_toggle(&row.id),
                Entry::Generator(DockGenerator::Passive(kind)) => {
                    self.dock_passive_toggle(*kind);
                }
                Entry::Generator(DockGenerator::Bipolar(polarity)) => {
                    self.dock_bipolar_toggle(*polarity);
                }
                Entry::TimingGenerator(kind) => self.dock_timing_toggle(*kind),
                Entry::InductorGenerator => self.dock_inductor_toggle(),
                Entry::HeaderGenerator(kind) => self.dock_header_toggle(*kind),
                Entry::PolarCapGenerator(kind) => self.dock_polar_cap_toggle(*kind),
                Entry::BuiltinPart(row) => self.dock_builtin_part_toggle(&row.id),
                Entry::LedTvsGenerator(kind) => self.dock_led_tvs_toggle(*kind),
                Entry::ResistorNetworkGenerator => self.dock_resistor_network_toggle(),
                Entry::BridgeGenerator => self.dock_bridge_toggle(),
                Entry::TestPoint(kind) => self.dock_test_point_toggle(*kind),
                Entry::Part(_) => {}
            }
        }
    }

    /// The background, divider and picture box every row has. Returns the picture box.
    fn paint_card_frame(&self, ui: &egui::Ui, rect: Rect, armed: bool, hovered: bool) -> Rect {
        let accent = self.accent();
        let painter = ui.painter_at(rect);
        if armed {
            painter.rect_filled(rect, 0.0, accent.gamma_multiply(0.16));
            painter.rect_filled(
                Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                0.0,
                accent,
            );
        } else if hovered {
            painter.rect_filled(rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        painter.hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
        let thumb = Rect::from_min_size(
            rect.min + egui::vec2(12.0, (ROW_HEIGHT - THUMB) / 2.0),
            egui::Vec2::splat(THUMB),
        );
        painter.rect_filled(thumb, 6.0, self.surface());
        thumb
    }

    /// Times this card's symbol or built-in kind is already on the schematic.
    fn card_used_count(&self, card: &Card) -> usize {
        match card {
            Card::BuiltIn(kind, _) => self
                .project
                .components
                .iter()
                .filter(|c| c.kind == *kind)
                .count(),
            Card::Project(d) => symbol_use_count(&self.project, &d.name),
            Card::Installed(i) => symbol_use_count(&self.project, &i.name),
            Card::Online(p, _) => symbol_use_count(&self.project, &p.mpn),
            Card::Record(id) => self
                .project
                .components
                .iter()
                .filter(|c| c.part == Some(*id))
                .count(),
        }
    }

    /// Facts a card shows, gathered before it is drawn.
    fn card_facts(&mut self, ui: &egui::Ui, card: &Card) -> CardFacts {
        match card {
            Card::BuiltIn(kind, label) => CardFacts {
                name: (*label).to_owned(),
                what: library_builtin::describe(kind),
                source: t!(
                    "library.dock.note.built_in_licence",
                    licence = env!("CARGO_PKG_LICENSE")
                ),
                meta: t!("library.dock.builtin.meta"),
                licence: None,
                outside: false,
                imported: false,
                armed: matches!(&self.tool, Tool::Place(k) if k == kind),
                symbol: None,
            },
            Card::Project(d) => {
                let key = format!("project/{}/{}", d.name, d.graphics.len() + d.pins.len());
                if !self.dock.drawings.contains_key(&key) {
                    let paths = library::library_geometry_paths(Some(d), None, 1);
                    self.dock.drawings.insert(key.clone(), paths);
                }
                let mut facts: Vec<String> = Vec::new();
                if !d.footprint.trim().is_empty() {
                    facts.push(d.footprint.trim().to_owned());
                }
                if !d.pins.is_empty() {
                    facts.push(t!("library.dock.pins", count = d.pins.len()));
                }
                let source = if d.set.trim().is_empty() {
                    t!("library.dock.note.project")
                } else {
                    d.set.trim().to_owned()
                };
                CardFacts {
                    name: d.name.clone(),
                    what: d.description.trim().to_owned(),
                    source,
                    meta: facts.join(" \u{b7} "),
                    licence: None,
                    outside: false,
                    imported: false,
                    armed: matches!(&self.tool, Tool::CustomPlace(n, _) if *n == d.name),
                    symbol: Some(key),
                }
            }
            Card::Record(id) => {
                let empty = CardFacts {
                    name: t!("part.record.missing"),
                    what: String::new(),
                    source: t!("library.dock.note.project"),
                    meta: String::new(),
                    licence: None,
                    outside: false,
                    imported: false,
                    armed: false,
                    symbol: None,
                };
                let Some(part) = self.project_part_record(*id).cloned() else {
                    return empty;
                };
                let sym = self
                    .project
                    .library
                    .symbols
                    .iter()
                    .find(|s| s.name == part.symbol);
                let key = format!("part-record/{}/{}", part.id, part.symbol);
                if let Some(d) = sym
                    && !self.dock.drawings.contains_key(&key)
                {
                    let paths = library::library_geometry_paths(Some(d), None, 1);
                    self.dock.drawings.insert(key.clone(), paths);
                }
                let meta = [part.symbol.as_str(), part.footprint.as_str()]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" \u{b7} ");
                let source = self
                    .dock
                    .part_record_card_source_for_test
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| t!("part.record.card.source"));
                CardFacts {
                    name: part.mpn.clone(),
                    what: part.manufacturer.clone(),
                    source,
                    meta,
                    licence: None,
                    outside: false,
                    imported: false,
                    armed: false,
                    symbol: sym.map(|_| key),
                }
            }
            Card::Installed(i) => {
                let library = i
                    .path
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(&i.path)
                    .trim_end_matches(".kicad_sym")
                    .to_owned();
                let key = format!("installed/{}/{}", i.path, i.name);
                if !self.dock.drawings.contains_key(&key) && self.dock.drawing_request.is_none() {
                    let (path, name) = (i.path.clone(), i.name.clone());
                    let config = self.user_config();
                    let reply = spawn_read(ui.ctx(), move || {
                        pcbcraft_engine::library::read_tool(
                            &config,
                            "library.inspect_symbol",
                            &json!({"path": path, "name": name}),
                        )
                    });
                    self.dock.drawing_request = Some((key.clone(), reply));
                }
                CardFacts {
                    name: i.name.clone(),
                    what: i.description.trim().to_owned(),
                    licence: Some(t!("library.dock.licence.installed", library = library)),
                    source: library,
                    meta: i.package.clone(),
                    outside: true,
                    imported: false,
                    armed: matches!(&self.tool, Tool::LibraryPlace(p, n, _) if *p == i.path && *n == i.name),
                    symbol: Some(key),
                }
            }
            Card::Online(p, credit) => {
                let from_open = sources::is_library_card(p);
                if from_open
                    && !self.dock.online.contains_key(&p.sku)
                    && self.dock.online_request.is_none()
                    && let Some(source) = self.part_sources.library_of(p)
                {
                    let sku = p.sku.clone();
                    let reply = spawn_read(ui.ctx(), {
                        let sku = sku.clone();
                        move || library_online::peek_open(source.as_ref(), &sku)
                    });
                    self.dock.online_request = Some((sku, reply));
                }
                let def = self.dock.online.get(&p.sku).and_then(Option::as_ref);
                let own = def
                    .map(|(d, _)| {
                        let words = d.keywords.trim();
                        match (d.description.trim(), words.is_empty()) {
                            ("", true) => String::new(),
                            ("", false) => words.to_owned(),
                            (text, true) => text.to_owned(),
                            (text, false) => format!("{text} \u{b7} {words}"),
                        }
                    })
                    .filter(|t| !t.is_empty());
                let alone = p
                    .sku
                    .strip_prefix(pcbcraft_library::open_library::FOOTPRINT_SKU_PREFIX);
                let celestial = p.source == pcbcraft_library::celestial::SOURCE_NAME;
                let mut meta = if celestial {
                    let place = alone.unwrap_or(&p.sku);
                    place.split('/').next().unwrap_or_default().to_owned()
                } else if from_open
                    && !self.has_distributor_key()
                    && p.distributor.is_empty()
                    && p.price_breaks.is_empty()
                {
                    DISTRIBUTOR_KEY_HINT.to_owned()
                } else if let Some(rest) = alone {
                    rest.split('/').next().unwrap_or_default().to_owned()
                } else if p.distributor.is_empty() && p.price_breaks.is_empty() {
                    p.sku.clone()
                } else {
                    sources::distributor_row_line(p)
                };
                if let (Some(_), Some((_, Some(fp)))) = (alone, def) {
                    meta = format!(
                        "{meta} \u{b7} {}",
                        t!("library.dock.pads", count = fp.pads.len())
                    );
                } else if let Some((d, fp)) = def {
                    let extra = footprint_words(d, fp.as_ref(), celestial);
                    meta = format!("{meta} \u{b7} {extra}");
                }
                let licence_name = credit.split(". ").next().unwrap_or_default();
                let imported = from_open && self.online_part_imported(&p.sku, &p.mpn, def);
                CardFacts {
                    name: p.mpn.clone(),
                    what: own.unwrap_or_else(|| {
                        if !from_open {
                            p.description.clone()
                        } else if def.is_some() || self.dock.online.contains_key(&p.sku) {
                            String::new()
                        } else {
                            t!("library.dock.loading")
                        }
                    }),
                    source: if !from_open || licence_name.is_empty() {
                        p.source.clone()
                    } else {
                        format!("{} \u{b7} {licence_name}", p.source)
                    },
                    meta,
                    licence: if credit.is_empty() {
                        None
                    } else {
                        Some(credit.clone())
                    },
                    imported,
                    outside: !imported,
                    armed: false,
                    symbol: def.map(|_| format!("online/{}", p.sku)),
                }
            }
        }
    }

    /// True when the project library already holds this online part's definitions.
    pub(crate) fn online_part_imported(
        &self,
        sku: &str,
        _mpn: &str,
        def: Option<&(SymbolDefinition, Option<FootprintDefinition>)>,
    ) -> bool {
        let packed = self
            .dock
            .online_import_params
            .get(sku)
            .and_then(Self::import_params_definitions)
            .or_else(|| def.map(|(sym, fp)| (sym.clone(), fp.clone())))
            .or_else(|| {
                self.dock
                    .online
                    .get(sku)
                    .and_then(|entry| entry.as_ref().map(|(sym, fp)| (sym.clone(), fp.clone())))
            });
        let Some((sym, fp_opt)) = packed else {
            return false;
        };
        if !self
            .project
            .library
            .symbols
            .iter()
            .any(|s| Self::symbol_same_content(s, &sym))
        {
            return false;
        }
        match fp_opt {
            None => true,
            Some(fp) => self
                .project
                .library
                .footprints
                .iter()
                .any(|f| Self::footprint_same_content(f, &fp)),
        }
    }

    /// Symbol and footprint from cached `library.import_online` params after a successful import.
    fn import_params_definitions(
        params: &Value,
    ) -> Option<(SymbolDefinition, Option<FootprintDefinition>)> {
        let sym = serde_json::from_value(params.get("symbol")?.clone()).ok()?;
        let fp = match params.get("footprint") {
            None | Some(Value::Null) => None,
            Some(v) => serde_json::from_value(v.clone()).ok(),
        };
        Some((sym, fp))
    }

    /// True when the project library still holds what `params` imported, under the same names.
    fn import_params_held(&self, params: &Value) -> bool {
        let Some((sym, fp)) = Self::import_params_definitions(params) else {
            return false;
        };
        let library = &self.project.library;
        library
            .symbols
            .iter()
            .any(|s| s.name == sym.name && Self::symbol_same_content(s, &sym))
            && fp.is_none_or(|fp| {
                library
                    .footprints
                    .iter()
                    .any(|f| f.name == fp.name && Self::footprint_same_content(f, &fp))
            })
    }

    /// Same symbol geometry and metadata as `other`, ignoring library names.
    fn symbol_same_content(a: &SymbolDefinition, b: &SymbolDefinition) -> bool {
        let mut a = a.clone();
        let mut b = b.clone();
        a.name.clear();
        b.name.clear();
        a.footprint.clear();
        b.footprint.clear();
        a == b
    }

    /// Same footprint geometry and metadata as `other`, ignoring library names.
    fn footprint_same_content(a: &FootprintDefinition, b: &FootprintDefinition) -> bool {
        let mut a = a.clone();
        let mut b = b.clone();
        a.name.clear();
        b.name.clear();
        a.model = None;
        b.model = None;
        a == b
    }

    /// The footprint picture of a card as a texture, drawing and caching it
    /// on first sight; installed packages are looked up on a worker.
    fn footprint_art(&mut self, ctx: &egui::Context, card: &Card) -> Option<egui::TextureId> {
        let theme = self.colours();
        let tints = [theme.canvas.pad, theme.muted, theme.surface];
        if self.dock.thumb_theme != tints {
            self.dock.thumbs.clear();
            self.dock.thumb_theme = tints;
        }
        let (key, found) = match card {
            Card::Project(d) if !d.footprint.trim().is_empty() => {
                let def = self
                    .project
                    .library
                    .footprints
                    .iter()
                    .find(|f| f.name == d.footprint)?;
                (
                    format!(
                        "project/{}/{}/{}",
                        def.name,
                        def.pads.len(),
                        def.graphics.len()
                    ),
                    Some(def.clone()),
                )
            }
            Card::Installed(i) if !i.package.trim().is_empty() => {
                let package = i.package.trim().to_owned();
                if let Some(found) = self.dock.footprints.get(&package) {
                    (format!("installed/{package}"), found.clone())
                } else {
                    if self.dock.footprint_request.is_none() {
                        let (want, roots) = (package.clone(), self.dock.roots.clone());
                        let config = self.user_config();
                        let reply = spawn_read(ctx, move || {
                            match roots {
                                Some(roots) => pcbcraft_engine::library::resolve_footprint_over(
                                    &config, roots, &want,
                                ),
                                None => pcbcraft_engine::library::resolve_footprint(&config, &want),
                            }
                            .and_then(|d| serde_json::to_value(d).map_err(|e| e.to_string()))
                        });
                        self.dock.footprint_request = Some((package, reply));
                    }
                    return None;
                }
            }
            Card::Online(p, _) => {
                let def = self
                    .dock
                    .online
                    .get(&p.sku)
                    .and_then(Option::as_ref)
                    .and_then(|(_, f)| f.clone())?;
                (format!("online/{}", p.sku), Some(def))
            }
            Card::BuiltIn(kind, _) => {
                (format!("built-in/{kind}"), library_builtin::footprint(kind))
            }
            Card::Record(id) => {
                let part = self.project_part_record(*id)?;
                if part.footprint.trim().is_empty() {
                    return None;
                }
                let def = self
                    .project
                    .library
                    .footprints
                    .iter()
                    .find(|f| f.name == part.footprint)?;
                (
                    format!("part-record/{}/{}/{}", part.id, def.name, def.pads.len()),
                    Some(def.clone()),
                )
            }
            _ => return None,
        };
        if let Some(texture) = self.dock.thumbs.get(&key) {
            return Some(texture.id());
        }
        let definition = found?;
        let image = footprint_image(&definition, tints[0], tints[1], tints[2]);
        let texture = ctx.load_texture(
            format!("footprint:{key}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        let id = texture.id();
        self.dock.thumbs.insert(key, texture);
        Some(id)
    }

    /// Draw the card's symbol large inside `rect`, as the card's own thumbnail
    /// does. Returns false when there is nothing to draw yet (an online or
    /// installed symbol still being read).
    ///
    /// # Rules
    /// - Reads the same drawing cache the cards fill; it never starts a second read.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/library.rs (`paint_library_paths`)
    pub(crate) fn dock_paint_symbol(&mut self, ui: &mut egui::Ui, rect: Rect, card: &Card) -> bool {
        let facts = self.card_facts(ui, card);
        let painter = ui.painter_at(rect);
        let drawn = facts
            .symbol
            .as_ref()
            .and_then(|k| self.dock.drawings.get(k))
            .filter(|p| !p.is_empty())
            .cloned();
        if let Some(paths) = drawn {
            let (center, extent) = library::library_paths_extent(&paths);
            let camera = Camera {
                center,
                zoom: ((rect.width() - 24.0) / extent.x as f32)
                    .min((rect.height() - 24.0) / extent.y as f32)
                    .clamp(0.01, 60.0),
                mirror: false,
                turns: Default::default(),
                up: Default::default(),
            };
            library::paint_library_paths(&painter, rect, camera, &paths, self.accent());
            return true;
        }
        if let Card::BuiltIn(kind, _) = card
            && let Some(part) =
                pcbcraft_doc::component_template(kind, 0, String::new(), Point::new(0.0, 0.0))
        {
            let camera = Camera {
                center: Point::new(0.0, 0.0),
                zoom: (rect.height() / 14.0).clamp(2.0, 12.0),
                mirror: false,
                turns: Default::default(),
                up: Default::default(),
            };
            for view in part.schematic_views() {
                self.symbol(
                    &painter.with_clip_rect(rect),
                    rect,
                    camera,
                    &view,
                    false,
                    true,
                );
            }
            return true;
        }
        false
    }

    /// True while a library card drag payload is in flight.
    pub(crate) fn dock_part_dnd_active(ctx: &egui::Context) -> bool {
        egui::DragAndDrop::payload::<Value>(ctx)
            .is_some_and(|p| p.get("kind").and_then(Value::as_str) == Some("dock_part"))
    }

    /// Clears a card left over from a drag that did not land on the drawing.
    pub(crate) fn dock_drag_clear_stale(&mut self, ctx: &egui::Context) {
        if self.dock.dragged.is_some() && !Self::dock_part_dnd_active(ctx) {
            self.dock.dragged = None;
            self.dock.dragged_from = None;
        }
    }

    /// A small name pill that follows the pointer while a library card is
    /// dragged where the schematic does not paint its symbol ghost.
    fn paint_library_dock_drag_pill(&self, ui: &egui::Ui, name: &str, accent: Color32) {
        let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let layer = egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("library-dock-drag-ghost"),
        );
        let ghost = ui.ctx().layer_painter(layer);
        let galley = ghost.layout_no_wrap(
            name.to_owned(),
            crate::fonts::Role::Body.font(),
            ui.visuals().strong_text_color(),
        );
        let pill = Rect::from_min_size(
            pointer + egui::vec2(12.0, 12.0),
            galley.size() + egui::vec2(16.0, 8.0),
        );
        ghost.rect_filled(pill, 6.0, self.surface());
        ghost.rect_stroke(
            pill,
            6.0,
            Stroke::new(1.0, accent),
            egui::StrokeKind::Inside,
        );
        ghost.galley(pill.min + egui::vec2(8.0, 4.0), galley, Color32::WHITE);
    }

    /// Draw the card's footprint picture inside `rect`. Returns false while
    /// the footprint is unknown or still being looked up.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/library_dock.rs (`footprint_art`, which caches the picture)
    pub(crate) fn dock_paint_footprint(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        card: &Card,
    ) -> bool {
        self.dock_paint_footprint_sized(ui, rect, card)
    }

    /// Draw the footprint picture inside `rect` without expanding past its size.
    pub(crate) fn dock_paint_footprint_sized(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        card: &Card,
    ) -> bool {
        match self.footprint_art(ui.ctx(), card) {
            Some(texture) => {
                let at = Rect::from_center_size(
                    rect.center(),
                    egui::Vec2::new(
                        rect.width().min(rect.height()),
                        rect.height().min(rect.width()),
                    ),
                );
                ui.painter_at(rect).image(
                    texture,
                    at,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                true
            }
            None => false,
        }
    }

    /// The words a card shows: name, what it is, where it is from and its
    /// line of facts, for the Library tab's page of the same part.
    pub(crate) fn dock_summary(
        &mut self,
        ui: &egui::Ui,
        card: &Card,
    ) -> (String, String, String, String) {
        let f = self.card_facts(ui, card);
        (f.name, f.what, f.source, f.meta)
    }

    /// One part card: a thumbnail, the name, a two-line description, the
    /// source in the accent colour, a muted line of facts and, for a part
    /// not in the project, a badge and its licence. The whole card picks the
    /// part, drags onto the drawing, opens a menu on right click, and shows
    /// a star and an Add to project button on hover.
    fn dock_card(&mut self, ui: &mut egui::Ui, card: &Card) {
        let facts = self.card_facts(ui, card);
        let record_badge_tip = match card {
            Card::Record(id) => self
                .project_part_record(*id)
                .map(Self::part_record_badge_tip),
            _ => None,
        };
        let update_badge = match card {
            Card::Project(d) if self.symbol_has_online_update(&d.name) => {
                Some(t!("library.dock.online_update.badge"))
            }
            Card::Record(id) => self
                .project_part_record(*id)
                .map(|part| Self::part_record_badge(part).0),
            _ => None,
        };
        let badge_ink = match card {
            Card::Record(id)
                if self
                    .project_part_record(*id)
                    .is_some_and(|part| part.verification.verified) =>
            {
                crate::theme::tokens(ui.ctx()).mask
            }
            _ => Color32::from_rgb(230, 180, 60),
        };
        let key = card.key();
        let starred = card.is_favourited(&self.preferences.library_favourites);
        let width = ui.available_width();
        // The id comes from the part, not from its place in the list: a line that comes or goes
        // above the cards while a search runs would otherwise close this card's open menu.
        let id = match card {
            Card::Online(p, _) => ui.id().with(("library-card", &key, &p.distributor, &p.sku)),
            _ => ui.id().with(("library-card", &key)),
        };
        let (_, rect) = ui.allocate_space(egui::vec2(width, ROW_HEIGHT));
        let response = ui.interact(rect, id, egui::Sense::click_and_drag());
        let enabled = response.enabled();
        let label = format!("{}, {}", facts.name, facts.source);
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                enabled,
                facts.armed,
                label.clone(),
            )
        });
        let hovered = ui.rect_contains_pointer(rect);
        let accent = self.accent();
        let thumb = self.paint_card_frame(ui, rect, facts.armed, hovered);
        let painter = ui.painter_at(rect);
        let want_symbol = self.dock.view != ViewKind::Footprints;
        let want_footprint = self.dock.view != ViewKind::Symbols;
        let art = if want_footprint {
            self.footprint_art(ui.ctx(), card)
        } else {
            None
        };
        let drawn = if want_symbol {
            facts
                .symbol
                .as_ref()
                .and_then(|k| self.dock.drawings.get(k))
                .filter(|p| !p.is_empty())
                .cloned()
        } else {
            None
        };
        let both = want_symbol && want_footprint;
        let picture = if both {
            Rect::from_min_size(thumb.min, egui::Vec2::splat(THUMB))
        } else {
            thumb
        };
        if let Some(paths) = &drawn {
            let (center, extent) = library::library_paths_extent(paths);
            let camera = Camera {
                center,
                zoom: ((picture.width() - 12.0) / extent.x as f32)
                    .min((picture.height() - 12.0) / extent.y as f32)
                    .clamp(0.01, 40.0),
                mirror: false,
                turns: 0,
                up: false,
            };
            library::paint_library_paths(&painter, picture, camera, paths, accent);
        } else if want_symbol
            && let Card::BuiltIn(kind, _) = card
            && let Some(part) =
                pcbcraft_doc::component_template(kind, 0, String::new(), Point::new(0.0, 0.0))
        {
            let camera = Camera {
                center: Point::new(0.0, 0.0),
                zoom: 3.6,
                mirror: false,
                turns: 0,
                up: false,
            };
            for view in part.schematic_views() {
                self.symbol(
                    &painter.with_clip_rect(picture),
                    picture,
                    camera,
                    &view,
                    false,
                    true,
                );
            }
        } else if want_symbol && !want_footprint {
            painter.text(
                thumb.center(),
                egui::Align2::CENTER_CENTER,
                facts
                    .name
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string(),
                crate::fonts::Role::Display.font(),
                self.muted(),
            );
        }
        if want_footprint {
            let spot = if both {
                Rect::from_min_size(
                    thumb.right_bottom() - egui::Vec2::splat(THUMB * 0.5 + 2.0),
                    egui::Vec2::splat(THUMB * 0.5),
                )
            } else {
                thumb
            };
            if both {
                painter.rect_filled(spot, 4.0, self.surface());
                painter.rect_stroke(
                    spot,
                    4.0,
                    Stroke::new(1.0, self.muted().gamma_multiply(0.5)),
                    egui::StrokeKind::Inside,
                );
            }
            match art {
                Some(texture) => {
                    painter.image(
                        texture,
                        spot.shrink(2.0),
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                None => {
                    // A part with no footprint of its own shows its symbol,
                    // never the generic chip.
                    let symbol = facts
                        .symbol
                        .as_ref()
                        .and_then(|k| self.dock.drawings.get(k))
                        .filter(|p| !p.is_empty())
                        .cloned();
                    if let (Card::Online(..), Some(paths)) = (card, symbol) {
                        let (center, extent) = library::library_paths_extent(&paths);
                        let camera = Camera {
                            center,
                            zoom: ((spot.width() - 12.0) / extent.x as f32)
                                .min((spot.height() - 12.0) / extent.y as f32)
                                .clamp(0.01, 40.0),
                            mirror: false,
                            turns: 0,
                            up: false,
                        };
                        library::paint_library_paths(&painter, spot, camera, &paths, accent);
                    } else {
                        icons::icon_at(
                            ui,
                            Rect::from_center_size(spot.center(), spot.size() * 0.45),
                            "footprint",
                            self.muted(),
                        );
                    }
                }
            }
        }
        if let Card::Record(id) = card
            && ui.is_rect_visible(rect)
            && let Some(part) = self.project_part_record(*id).cloned()
            && part.model3d.is_some()
        {
            let side = THUMB * 0.45;
            let spot = Rect::from_min_size(
                egui::pos2(thumb.left() + 2.0, thumb.bottom() - side - 2.0),
                egui::Vec2::splat(side),
            );
            painter.rect_filled(spot, 4.0, self.surface());
            painter.rect_stroke(
                spot,
                4.0,
                Stroke::new(1.0, self.muted().gamma_multiply(0.5)),
                egui::StrokeKind::Inside,
            );
            self.paint_part_record_3d_thumb(ui, &part, spot.shrink(1.0));
        }
        // Only an open library part has a drawing to read; a shop's answer is complete.
        if let Card::Online(p, _) = card
            && sources::is_library_card(p)
            && !self.dock.online.contains_key(&p.sku)
        {
            let spot = Rect::from_center_size(
                thumb.right_bottom() - egui::vec2(10.0, 10.0),
                egui::Vec2::splat(12.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
            child.add(egui::Spinner::new().size(12.0).color(self.muted()));
        }
        let used = t!("library.dock.used", count = self.card_used_count(card));
        let record_badge_pill = self.paint_card_text(
            ui,
            rect,
            thumb.right() + 12.0,
            &facts.name,
            &facts.what,
            &facts.source,
            facts.outside,
            facts.imported,
            update_badge.as_deref().map(|text| (text, badge_ink)),
            record_badge_tip.as_deref(),
            &facts.meta,
            Some(used.as_str()),
            facts.licence.clone().into_iter(),
        );
        let mut action: Option<CardAction> = None;
        let mut over_button = false;
        if hovered || starred {
            let star = star_button(ui, rect, starred);
            self.record_icon(&library_card_icon_id("star", &key), star.rect);
            over_button |= ui.rect_contains_pointer(star.rect);
            if star.clicked() {
                action = Some(CardAction::Favourite);
            }
        }
        if hovered && self.tab != Tab::Library {
            let spot = Rect::from_min_size(
                egui::pos2(rect.right() - 12.0 - 26.0 - 28.0, rect.top() + 4.0),
                egui::Vec2::splat(26.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
            let open = icons::icon_button(
                &mut child,
                "open",
                &t!("library.dock.open_in_library.tip"),
                false,
            );
            self.record_icon(&library_card_icon_id("open", &key), open.rect);
            over_button |= ui.rect_contains_pointer(open.rect);
            if open.clicked() {
                action = Some(CardAction::OpenInLibrary);
            }
        }
        if hovered && facts.outside && matches!(card, Card::Installed(_)) {
            let spot = Rect::from_min_size(
                egui::pos2(rect.right() - 12.0 - 132.0, rect.bottom() - 30.0),
                egui::vec2(132.0, 24.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
            let add = icons::icon_label_button(
                &mut child,
                "add",
                &t!("library.dock.add_to_project"),
                &t!("library.dock.add_to_project.tip"),
                false,
            );
            self.record_icon(&library_card_icon_id("add", &key), add.rect);
            over_button |= ui.rect_contains_pointer(add.rect);
            if add.clicked() {
                action = Some(CardAction::Import);
            }
        }
        let online_importable = matches!(
            card,
            Card::Online(p, _) if sources::is_library_card(p)
        );
        if hovered && facts.outside && online_importable {
            let spot = Rect::from_min_size(
                egui::pos2(rect.right() - 12.0 - 92.0, rect.bottom() - 30.0),
                egui::vec2(92.0, 24.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
            if icons::icon_label_button(
                &mut child,
                "import",
                &t!("library.dock.import_online"),
                &t!("library.dock.import_online.tip"),
                false,
            )
            .clicked()
            {
                action = Some(CardAction::Import);
            }
        }
        if self.tab != Tab::Library && (hovered || facts.armed) {
            let mut spot = Rect::from_min_size(
                egui::pos2(rect.right() - 12.0 - 74.0, rect.bottom() - 30.0),
                egui::vec2(74.0, 24.0),
            );
            if hovered && facts.outside && matches!(card, Card::Installed(_)) {
                spot = spot.translate(egui::vec2(-140.0, 0.0));
            }
            if hovered && facts.outside && online_importable {
                spot = spot.translate(egui::vec2(-100.0, 0.0));
            }
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
            let place = icons::icon_label_button(
                &mut child,
                "move",
                &t!("library.dock.place_two_click"),
                &t!("library.dock.place_two_click.tip"),
                facts.armed,
            );
            self.record_icon(&library_card_icon_id("place", &key), place.rect);
            over_button |= ui.rect_contains_pointer(place.rect);
            if place.clicked() {
                action = Some(CardAction::Arm);
            }
        }
        if let Some(pill) = record_badge_pill {
            over_button |= ui.rect_contains_pointer(pill);
        }
        if !over_button {
            let row = response.clone();
            let _ = match card {
                Card::Online(_, credit) if !credit.is_empty() => row
                    .on_hover_text(t!("library.dock.pick.tip"))
                    .on_hover_text(t!("library.dock.licence.online", credit = credit)),
                Card::Project(_) if update_badge.is_some() => row
                    .on_hover_text(t!("library.dock.pick.tip"))
                    .on_hover_text(t!("library.dock.online_update.badge.tip")),
                _ => row.on_hover_text(t!("library.dock.pick.tip")),
            };
        }
        if let (Some(pill), Some(tip)) = (record_badge_pill, record_badge_tip.as_ref()) {
            let pill_response =
                ui.interact(pill, id.with("record-verify-pill"), egui::Sense::hover());
            pill_response.on_hover_text(tip);
        }
        if let Some(picked) = crate::ui_kit::menu::context(&response, "library-card", || {
            use crate::ui_kit::menu::{Item, Menu};
            use crate::ui_kit::menu_icons as glyph;
            let mut place = vec![
                Item::new(
                    CardAction::Place("schematic"),
                    t!("library.dock.place_schematic"),
                    t!("library.dock.place_schematic.tip"),
                )
                .icon(glyph::PLACE)
                .into(),
            ];
            if self.tab == Tab::Pcb {
                place.push(
                    Item::new(
                        CardAction::Place("board"),
                        t!("library.dock.place_board"),
                        t!("library.dock.place_board.tip"),
                    )
                    .icon(glyph::PLACE)
                    .into(),
                );
            }
            let mut edit = Vec::new();
            if self.tab != Tab::Library {
                edit.push(
                    Item::new(
                        CardAction::OpenInLibrary,
                        t!("library.dock.open_in_library"),
                        t!("library.dock.open_in_library.tip"),
                    )
                    .icon(glyph::PROPERTIES)
                    .into(),
                );
            }
            if matches!(card, Card::Installed(_)) {
                edit.push(
                    Item::new(
                        CardAction::Import,
                        t!("library.dock.add_to_project"),
                        t!("library.dock.add_to_project.tip"),
                    )
                    .icon(glyph::IMPORT)
                    .into(),
                );
            }
            if facts.outside
                && matches!(
                    card,
                    Card::Online(p, _) if sources::is_library_card(p)
                )
            {
                edit.push(
                    Item::new(
                        CardAction::Import,
                        t!("library.dock.import_online"),
                        t!("library.dock.import_online.tip"),
                    )
                    .icon(glyph::IMPORT)
                    .into(),
                );
            }
            if let Card::Project(d) = card
                && self.symbol_has_online_update(&d.name)
            {
                let footprint_name = self.resolve_refresh_footprint_name(&d.name);
                edit.push(
                    Item::new(
                        CardAction::UpdateOnline {
                            symbol_name: d.name.clone(),
                            footprint_name,
                        },
                        t!("library.dock.online_update.action"),
                        t!("library.dock.online_update.action.tip"),
                    )
                    .icon(glyph::IMPORT)
                    .into(),
                );
            }
            let (star, tip) = if starred {
                (t!("library.dock.unstar"), t!("library.dock.unstar.tip"))
            } else {
                (t!("library.dock.star"), t!("library.dock.star.tip"))
            };
            edit.push(
                Item::new(CardAction::Favourite, star, tip)
                    .icon(if starred {
                        glyph::STAR_FILLED
                    } else {
                        glyph::STAR
                    })
                    .into(),
            );
            let mut about = Vec::new();
            if let Card::Online(p, _) = card
                && !p.datasheet_url.is_empty()
            {
                about.push(
                    Item::new(
                        CardAction::Datasheet(p.datasheet_url.clone()),
                        t!("library.dock.datasheet"),
                        t!("library.dock.datasheet.tip"),
                    )
                    .icon(glyph::DATASHEET)
                    .into(),
                );
            }
            if let Card::Online(p, _) = card
                && p.manufacturer == "Samtec"
                && !p.mpn.is_empty()
                && let Ok(url) = pcbcraft_library::samtec::manufacturer_page_url(&p.mpn)
            {
                about.push(
                    Item::new(
                        CardAction::ManufacturerPage(url),
                        t!("library.dock.manufacturer_page"),
                        t!("library.dock.manufacturer_page.tip"),
                    )
                    .icon(glyph::DATASHEET)
                    .into(),
                );
            }
            about.push(
                Item::new(
                    CardAction::Source,
                    t!("library.dock.show_source"),
                    t!("library.dock.show_source.tip"),
                )
                .icon(glyph::INFO)
                .into(),
            );
            about.push(
                Item::new(
                    CardAction::Compare,
                    t!("library.dock.compare"),
                    t!("library.dock.compare.tip"),
                )
                .icon(glyph::COMPARE)
                .into(),
            );
            Menu::new().group(place).group(edit).group(about).entries()
        }) {
            action = Some(picked);
        }
        if response.drag_started() {
            self.dock.dragged = Some(card.clone());
            self.dock.dragged_from = ui.ctx().input(|i| i.pointer.press_origin()).map(|p| {
                if self.tab == Tab::Pcb {
                    self.pcb.world(p, self.canvas_rect)
                } else {
                    self.schematic.world(p, self.canvas_rect)
                }
            });
        }
        if response.dragged() {
            response.dnd_set_drag_payload(json!({"kind": "dock_part", "name": facts.name}));
            let on_schematic_canvas = self.tab == Tab::Schematic
                && ui
                    .ctx()
                    .input(|i| i.pointer.interact_pos())
                    .is_some_and(|p| {
                        self.canvas_rect.is_positive() && self.canvas_rect.contains(p)
                    });
            let ghost_on_schematic =
                on_schematic_canvas && self.library_dock_schematic_ghost_will_paint(card);
            if !ghost_on_schematic {
                self.paint_library_dock_drag_pill(ui, &facts.name, accent);
            }
        }
        let picks_online =
            self.tab != Tab::Library && matches!(card, Card::Online(..) | Card::Record(_));
        if action.is_none() && response.double_clicked() && self.tab == Tab::Library {
            self.library_open_part(ui.ctx(), card);
        } else if action.is_none() && response.clicked() && picks_online {
            self.dock_pick_online_once(ui, id, card);
        } else if action.is_none() && response.double_clicked() {
            let tab_target = if self.tab == Tab::Pcb {
                "board"
            } else {
                "schematic"
            };
            action = Some(CardAction::Place(tab_target));
        } else if action.is_none() && response.clicked() {
            self.dock_pick(ui, card);
        }
        if let Some(action) = action {
            if matches!(action, CardAction::Arm) && picks_online {
                self.dock_pick_online_once(ui, id, card);
            } else if matches!(action, CardAction::Arm) {
                self.dock_pick(ui, card);
            } else {
                self.dock_act(ui.ctx(), card, action);
            }
        }
    }

    /// The words of a row: name, description, where it comes from, then the small lines.
    #[expect(
        clippy::too_many_arguments,
        reason = "each line of a row is its own word from a different source"
    )]
    fn paint_card_text(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        text_left: f32,
        name: &str,
        what: &str,
        source: &str,
        outside: bool,
        imported: bool,
        badge: Option<(&str, Color32)>,
        badge_tip: Option<&str>,
        meta: &str,
        used_count: Option<&str>,
        extra_lines: impl Iterator<Item = String>,
    ) -> Option<Rect> {
        let accent = self.accent();
        let painter = ui.painter_at(rect);
        let text_width = (rect.right() - 12.0 - text_left).max(40.0);
        let mut y = rect.top() + 9.0;
        let title = painter.layout(
            name.to_owned(),
            crate::fonts::Role::Body.font(),
            ui.visuals().strong_text_color(),
            (text_width - 26.0).max(40.0),
        );
        let title_height = title.size().y;
        painter.galley(egui::pos2(text_left, y), title, Color32::WHITE);
        y += title_height + 2.0;
        let caption_font = crate::fonts::Role::Caption.font();
        let record_verification = badge_tip.is_some() && !imported && !outside;
        // Decided before any line under the title is laid out, because a pill on a line of its
        // own leaves the manufacturer and the source one row each on the fixed height card.
        let record_pill_wraps = record_verification
            && badge.is_some_and(|(label, ink)| {
                let pill = painter.layout_no_wrap(label.to_owned(), caption_font.clone(), ink);
                let full =
                    painter.layout(source.to_owned(), caption_font.clone(), accent, text_width);
                let beside = text_left + full.size().x + 6.0;
                beside + pill.size().x + 8.0 >= rect.right() - 6.0
            });
        if !what.is_empty() {
            let mut job = egui::text::LayoutJob::simple(
                what.to_owned(),
                crate::fonts::Role::Body.font(),
                self.muted(),
                text_width,
            );
            // The Imported badge may need a line of its own, so its card keeps one for it.
            // A part record card does the same once its verification pill has to wrap.
            job.wrap.max_rows = if imported || record_pill_wraps { 1 } else { 2 };
            job.wrap.break_anywhere = false;
            job.wrap.overflow_character = Some('\u{2026}');
            let galley = painter.layout_job(job);
            let h = galley.size().y;
            painter.galley(egui::pos2(text_left, y), galley, Color32::WHITE);
            y += h + 2.0;
        }
        let mut source_job =
            egui::text::LayoutJob::simple(source.to_owned(), caption_font, accent, text_width);
        if record_pill_wraps {
            source_job.wrap.max_rows = 1;
            source_job.wrap.break_anywhere = false;
            source_job.wrap.overflow_character = Some('\u{2026}');
        }
        let source_galley = painter.layout_job(source_job);
        let mut line_height = source_galley.size().y;
        let source_width = source_galley.size().x;
        painter.galley(egui::pos2(text_left, y), source_galley, Color32::WHITE);
        let pill_text = if imported {
            Some((
                t!("library.dock.imported"),
                Color32::from_rgb(230, 180, 60),
                Color32::from_rgb(230, 180, 60).gamma_multiply(0.8),
            ))
        } else if outside {
            Some((
                t!("library.dock.not_in_project"),
                self.muted(),
                self.muted().gamma_multiply(0.7),
            ))
        } else {
            badge.map(|(text, ink)| (text.to_owned(), ink, ink.gamma_multiply(0.8)))
        };
        let mut record_badge_pill = None;
        if let Some((label, ink, stroke)) = pill_text {
            let badge = painter.layout_no_wrap(label, crate::fonts::Role::Caption.font(), ink);
            let beside = text_left + source_width + 6.0;
            let fits = !record_pill_wraps && beside + badge.size().x + 8.0 < rect.right() - 6.0;
            let left = if fits { beside } else { text_left };
            // An open library card names its source and licence, which fills the line at the
            // default dock width. The Imported badge then goes under it instead of vanishing.
            // A part record verification pill uses the same wrap when the source line is full.
            if !fits && (imported || record_verification) {
                y += line_height + 2.0;
                line_height = badge.size().y + 1.0;
            }
            if fits || imported || record_verification {
                let pill = Rect::from_min_size(
                    egui::pos2(left, y - 1.0),
                    badge.size() + egui::vec2(8.0, 2.0),
                );
                painter.rect_stroke(
                    pill,
                    7.0,
                    Stroke::new(1.0, stroke),
                    egui::StrokeKind::Inside,
                );
                painter.galley(pill.min + egui::vec2(4.0, 1.0), badge, Color32::WHITE);
                if record_verification {
                    record_badge_pill = Some(pill);
                }
            }
        }
        y += line_height + 1.0;
        let caption = crate::fonts::Role::Caption.font();
        let muted = self.muted();
        let used_on_meta = used_count.filter(|s| !s.is_empty());
        if (!meta.is_empty() || used_on_meta.is_some()) && y + 12.0 < rect.bottom() {
            let suffix = used_on_meta
                .map(|label| painter.layout_no_wrap(label.to_owned(), caption.clone(), muted));
            let suffix_w = suffix.as_ref().map_or(0.0, |g| g.size().x);
            let gap = if meta.is_empty() || suffix_w == 0.0 {
                0.0
            } else {
                6.0
            };
            let mut row_h = 0.0_f32;
            if !meta.is_empty() {
                let meta_width = (text_width - suffix_w - gap).max(20.0);
                let mut job = egui::text::LayoutJob::simple(
                    meta.to_owned(),
                    caption.clone(),
                    muted,
                    meta_width,
                );
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                job.wrap.overflow_character = Some('\u{2026}');
                let galley = painter.layout_job(job);
                row_h = row_h.max(galley.size().y);
                painter.galley(egui::pos2(text_left, y), galley, Color32::WHITE);
            }
            if let Some(galley) = suffix {
                row_h = row_h.max(galley.size().y);
                let x = rect.right() - 12.0 - galley.size().x;
                painter.galley(egui::pos2(x, y), galley, Color32::WHITE);
            }
            y += row_h + 1.0;
        }
        for line in extra_lines.filter(|l| !l.is_empty()) {
            if y + 12.0 < rect.bottom() {
                let mut job =
                    egui::text::LayoutJob::simple(line, caption.clone(), muted, text_width);
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                job.wrap.overflow_character = Some('\u{2026}');
                let galley = painter.layout_job(job);
                let h = galley.size().y;
                painter.galley(egui::pos2(text_left, y), galley, Color32::WHITE);
                y += h + 1.0;
            }
        }
        record_badge_pill
    }

    fn dock_toggle_favourite(&mut self, key: String) {
        let all = &mut self.preferences.library_favourites;
        if let Some(at) = all.iter().position(|k| *k == key) {
            all.remove(at);
        } else {
            all.push(key);
        }
    }

    fn dock_toggle_favourite_card(&mut self, card: &Card) {
        let all = &mut self.preferences.library_favourites;
        if card.is_favourited(all) {
            let key = card.key();
            all.retain(|k| k != &key);
            if let Some(legacy) = card.legacy_favourite_key() {
                all.retain(|k| k != &legacy);
            }
        } else {
            all.push(card.key());
        }
    }

    /// Place an online card on the first of several quick clicks on it.
    ///
    /// # Rules
    /// - One click already places the part, so a double or triple click must not add another.
    /// - Clicks are timed per card. The toolkit's click count also counts a click made just
    ///   before on another control, so it cannot tell which click on this card is the first.
    fn dock_pick_online_once(&mut self, ui: &egui::Ui, id: egui::Id, card: &Card) {
        let now = ui.input(|i| i.time);
        let repeat = self
            .dock
            .online_clicked
            .is_some_and(|(last, at)| last == id && now - at < REPEAT_CLICK_SECONDS);
        self.dock.online_clicked = Some((id, now));
        if !repeat {
            self.dock_pick(ui, card);
        }
    }

    /// A click on a card: arm the placement tool, place online or record parts, or open details.
    fn dock_pick(&mut self, ui: &egui::Ui, card: &Card) {
        if self.tab == Tab::Library {
            self.library_open_part(ui.ctx(), card);
            return;
        }
        match card {
            Card::BuiltIn(kind, _) => {
                self.change_tab(Tab::Schematic);
                self.tool = Tool::Place((*kind).into());
            }
            Card::Project(d) => {
                self.change_tab(Tab::Schematic);
                self.tool = Tool::CustomPlace(d.name.clone(), d.clone());
            }
            Card::Installed(i) => {
                let (path, name) = (i.path.clone(), i.name.clone());
                let (p, n) = (path.clone(), name.clone());
                let config = self.user_config();
                let reply = spawn_read(ui.ctx(), move || {
                    pcbcraft_engine::library::read_tool(
                        &config,
                        "library.inspect_symbol",
                        &json!({"path": p, "name": n}),
                    )
                });
                self.dock.placing = Some((path, name, reply));
            }
            Card::Online(..) | Card::Record(_) => {
                let (target, at) = if self.tab == Tab::Pcb {
                    ("board", self.pcb.center)
                } else {
                    ("schematic", self.schematic.center)
                };
                self.dock_place(ui.ctx(), card, target, at, false);
            }
        }
    }

    /// Carry out what a card's button or menu asked for.
    fn dock_act(&mut self, ctx: &egui::Context, card: &Card, action: CardAction) {
        match action {
            CardAction::Place(target) => {
                if target == "schematic" && self.tab != Tab::Schematic {
                    self.change_tab(Tab::Schematic);
                }
                let at = if target == "board" {
                    self.pcb.center
                } else {
                    self.schematic.center
                };
                self.dock_place(ctx, card, target, at, false);
            }
            CardAction::Import => match card {
                Card::Installed(i) => self.dock_fetch(ctx, i, Intent::Import),
                Card::Online(part, _) => self.dock_fetch_online_import(ctx, part),
                _ => {}
            },
            CardAction::Favourite => self.dock_toggle_favourite_card(card),
            CardAction::Datasheet(url) => {
                self.open_datasheet(ctx, url);
            }
            CardAction::ManufacturerPage(url) => {
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
            CardAction::OpenInLibrary => self.library_open_part(ctx, card),
            CardAction::Source => {
                let (source, licence) = match card {
                    Card::BuiltIn(..) => (
                        t!("library.dock.note.built_in"),
                        t!("library.dock.licence.built_in"),
                    ),
                    Card::Project(_) => (
                        t!("library.dock.note.project"),
                        t!("library.dock.licence.project"),
                    ),
                    Card::Record(_) => (
                        t!("part.record.card.source"),
                        t!("part.record.card.licence"),
                    ),
                    Card::Installed(i) => {
                        let library = i
                            .path
                            .rsplit(['/', '\\'])
                            .next()
                            .unwrap_or(&i.path)
                            .trim_end_matches(".kicad_sym")
                            .to_owned();
                        (
                            library.clone(),
                            t!("library.dock.licence.installed", library = library),
                        )
                    }
                    Card::Online(p, credit) => (
                        p.source.clone(),
                        if credit.is_empty() {
                            t!("library.dock.licence.online_plain", source = p.source)
                        } else {
                            t!("library.dock.licence.online", credit = credit)
                        },
                    ),
                };
                self.message = t!(
                    "library.dock.source_line",
                    name = card.name(),
                    source = source,
                    licence = licence
                );
            }
            CardAction::Compare => {
                self.library_open_part(ctx, card);
                self.libws.active = Active::Compare;
            }
            CardAction::UpdateOnline {
                symbol_name,
                footprint_name,
            } => self.start_online_part_update(ctx, &symbol_name, footprint_name.as_deref()),
            CardAction::Arm => {}
        }
    }

    /// Place a card's part on the schematic, as its Place button does, from the Library tab.
    pub(crate) fn dock_place_card(&mut self, ctx: &egui::Context, card: &Card) {
        self.dock_act(ctx, card, CardAction::Place("schematic"));
    }

    /// Copy a card's symbol and footprint into the project's own library.
    pub(crate) fn dock_import_card(&mut self, ctx: &egui::Context, card: &Card) {
        self.dock_act(ctx, card, CardAction::Import);
    }

    /// True while a library card worker read has not finished yet.
    #[cfg(test)]
    pub(crate) fn dock_worker_busy(&self) -> bool {
        self.dock.pending.is_some()
    }

    /// True while the import name clash window is waiting for a choice.
    #[cfg(test)]
    pub(crate) fn dock_import_conflict_open(&self) -> bool {
        self.dock.import_conflict.is_some()
    }

    /// The symbol read for an online part, when it has been read.
    pub(crate) fn dock_online_symbol(&self, sku: &str) -> Option<SymbolDefinition> {
        self.dock
            .online
            .get(sku)
            .and_then(Option::as_ref)
            .map(|(d, _)| d.clone())
    }

    /// The footprint of a card when it is known now: built in, the project's, one already
    /// looked up for an installed package, or one read for an online part.
    pub(crate) fn dock_card_footprint(&self, card: &Card) -> Option<FootprintDefinition> {
        match card {
            Card::BuiltIn(kind, _) => library_builtin::footprint(kind),
            Card::Project(d) => self
                .project
                .library
                .footprints
                .iter()
                .find(|f| f.name == d.footprint)
                .cloned(),
            Card::Installed(i) => self
                .dock
                .footprints
                .get(i.package.trim())
                .and_then(Clone::clone),
            Card::Online(p, _) => self
                .dock
                .online
                .get(&p.sku)
                .and_then(Option::as_ref)
                .and_then(|(_, f)| f.clone()),
            Card::Record(id) => self.project_part_record(*id).and_then(|part| {
                self.project
                    .library
                    .footprints
                    .iter()
                    .find(|f| f.name == part.footprint)
                    .cloned()
            }),
        }
    }

    /// A card let go over the drawing: place it where the pointer is.
    pub(crate) fn dock_drop(&mut self, ctx: &egui::Context, payload: &Value, world: Point) -> bool {
        if payload.get("kind").and_then(Value::as_str) != Some("dock_part") {
            return false;
        }
        let Some(card) = self.dock.dragged.take() else {
            return false;
        };
        let target = if self.tab == Tab::Pcb {
            "board"
        } else {
            "schematic"
        };
        self.dock_place(ctx, &card, target, world, true);
        self.dock.dragged_from = None;
        true
    }

    /// Grid-snapped drop position for a card placement.
    ///
    /// # Rules
    /// - Angle snap with Shift applies only for a schematic drag-and-drop when
    ///   the library drag ghost would paint, matching where the ghost is drawn.
    /// - Place, double click and other direct placements use grid snap only.
    pub(crate) fn dock_place_position(
        &self,
        card: &Card,
        target: &str,
        at: Point,
        from_library_drag: bool,
    ) -> Point {
        let at = canvas::snap(at);
        if from_library_drag
            && target == "schematic"
            && self.library_dock_schematic_ghost_will_paint(card)
        {
            self.constrained(at)
        } else {
            at
        }
    }

    /// Place a project-library part record and link the new component to it.
    ///
    /// # Rules
    /// - One undo step: `part.place` then `part.attach`.
    fn dock_place_record(&mut self, part_id: Id, target: &str, at: Point, sheet: Option<Id>) {
        let Some(part) = self.project_part_record(part_id).cloned() else {
            return;
        };
        if part.symbol.trim().is_empty() {
            return;
        }
        let component_id = match self.session.lock() {
            Ok(s) => s.collab_next_id(),
            Err(_) => {
                self.message = t!("dialogs.run.session_unavailable");
                return;
            }
        };
        let place_params = with_sheet(
            json!({
                "target": target,
                "position": at,
                "name": part.symbol,
                "value": part.mpn,
            }),
            sheet,
        );
        let attach_params = json!({"component": component_id, "part": part_id});
        let ok = self.run_together(&[
            pcbcraft_engine::Command {
                command: "part.place".into(),
                params: place_params,
            },
            pcbcraft_engine::Command {
                command: "part.attach".into(),
                params: attach_params,
            },
        ]);
        if ok {
            if self.selected != Some(component_id) {
                self.selected_unit = 1;
            }
            self.selected = Some(component_id);
            self.dock_after_place(target);
        }
    }

    /// Put a part on the drawing: the symbol on the schematic, or the
    /// footprint on the board with the part added to the schematic.
    ///
    /// # Rules
    /// - One undo step per part (`part.place`, or place plus attach for a record).
    /// - An installed part is read on a worker first, then placed.
    fn dock_place(
        &mut self,
        ctx: &egui::Context,
        card: &Card,
        target: &str,
        at: Point,
        from_library_drag: bool,
    ) {
        let at = self.dock_place_position(card, target, at, from_library_drag);
        let sheet = self.dock_sheet(target);
        match card {
            Card::Project(d) => {
                self.run(
                    "part.place",
                    with_sheet(
                        json!({"target": target, "position": at, "name": d.name}),
                        sheet,
                    ),
                );
                self.dock_after_place(target);
            }
            Card::BuiltIn(kind, _) => {
                self.run(
                    "part.place",
                    with_sheet(
                        json!({"target": target, "position": at, "kind": kind}),
                        sheet,
                    ),
                );
                self.dock_after_place(target);
            }
            Card::Online(part, _) => self.dock_fetch_online(ctx, part, target, at, sheet),
            Card::Installed(i) => self.dock_fetch(
                ctx,
                i,
                Intent::Place {
                    target: target.to_owned(),
                    at,
                    sheet,
                },
            ),
            Card::Record(id) => self.dock_place_record(*id, target, at, sheet),
        }
    }

    /// The schematic page a card placed now belongs to: the page being drawn on, when the
    /// part goes on the schematic and that page is not Main.
    ///
    /// # Rules
    /// - A board placement has no page; the part joins Main until it is moved.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/pages.rs (`on_current_page`, the one rule for the target page)
    pub(crate) fn dock_sheet(&self, target: &str) -> Option<Id> {
        if target != "schematic" {
            return None;
        }
        self.on_current_page(json!({}))
            .get("sheet")
            .and_then(Value::as_u64)
    }

    /// After a board placement the selection is the new footprint, so the
    /// inspector shows it.
    pub(crate) fn dock_after_place(&mut self, target: &str) {
        if target != "board" {
            return;
        }
        if let Some(id) = self.selected
            && let Some(f) = self
                .project
                .board
                .footprints
                .iter()
                .find(|f| f.component == id)
        {
            self.selected = Some(f.id);
        }
    }

    /// Read an installed part's symbol and footprint on a worker, then do
    /// `intent` with them.
    fn dock_fetch(&mut self, ctx: &egui::Context, part: &Installed, intent: Intent) {
        let (path, name, package) = (part.path.clone(), part.name.clone(), part.package.clone());
        let roots = self.dock.roots.clone();
        let library = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&path)
            .trim_end_matches(".kicad_sym")
            .to_owned();
        let notice = t!(
            "library.dock.imported_notice",
            name = name,
            library = library
        );
        let config = self.user_config();
        let reply = spawn_read(ctx, move || {
            let read = pcbcraft_engine::library::read_tool(
                &config,
                "library.inspect_symbol",
                &json!({"path": path, "name": name}),
            )?;
            let symbol = read
                .get("definition")
                .cloned()
                .ok_or("the library gave no definition")?;
            let footprint = if package.trim().is_empty() {
                Value::Null
            } else {
                match roots {
                    Some(roots) => pcbcraft_engine::library::resolve_footprint_over(
                        &config,
                        roots,
                        package.trim(),
                    ),
                    None => pcbcraft_engine::library::resolve_footprint(&config, package.trim()),
                }
                .ok()
                .and_then(|d| serde_json::to_value(d).ok())
                .unwrap_or(Value::Null)
            };
            Ok(json!({"symbol": symbol, "footprint": footprint, "notice": notice}))
        });
        self.dock.pending = Some(Pending {
            intent,
            name: part.name.clone(),
            sku: None,
            rx: reply,
        });
    }

    /// Read an online part on a worker, then add it with `library.import_online`.
    fn dock_fetch_online_import(&mut self, ctx: &egui::Context, part: &PartResult) {
        if let Some(pending) = self.dock.import_conflict.as_ref() {
            self.message = t!(
                "library.dock.import_conflict.hint",
                name = pending.clash_name.as_str()
            );
            return;
        }
        if !sources::is_library_card(part) {
            self.message = t!("library.dock.distributor_no_cad", source = part.source);
            return;
        }
        let Some(source) = self.part_sources.library_of(part) else {
            self.message = t!("library.dock.online_off");
            return;
        };
        let sku = part.sku.clone();
        // The kept parameters carry the names this import was stored under. After an undo, an
        // edit or another project those names mean nothing, so the part is read afresh.
        if let Some(params) = self.dock.online_import_params.remove(&sku)
            && self.import_params_held(&params)
        {
            self.dock_run_import_online(&sku, params);
            return;
        }
        let fetch_3d = self.preferences.fetch_open_library_3d;
        let reply = spawn_read(ctx, move || {
            library_online::import_open(source.as_ref(), &sku, fetch_3d)
        });
        self.dock.pending = Some(Pending {
            intent: Intent::OnlineImport,
            name: part.mpn.clone(),
            sku: Some(part.sku.clone()),
            rx: reply,
        });
    }

    /// Paint the import name-clash window from the top-level frame loop.
    pub(crate) fn dock_import_conflict_frame(&mut self, ctx: &egui::Context) {
        self.dock_import_conflict_window(ctx);
    }

    /// Run `library.import_online`, or ask what to do when the name is taken.
    fn dock_run_import_online(&mut self, sku: &str, mut params: Value) {
        if let Some(map) = params.as_object_mut() {
            // `import_open` shapes place params; only `library.place_online` reads `fields`.
            map.remove("fields");
        }
        if self.main_refuses("library.import_online", &params) {
            return;
        }
        let name = Self::dock_import_name(&params).to_owned();
        let outcome = self
            .session
            .lock()
            .map_err(|_| {
                pcbcraft_engine::Error::Invalid(t!("dialogs.run_and_keep.session_unavailable"))
            })
            .and_then(|mut s| {
                s.execute("library.import_online", params.clone(), Some(self.revision))
            });
        let result = match outcome {
            Ok(v) => v.pointer("/result").cloned().unwrap_or(Value::Null),
            Err(e) if e.import_name_conflict() => {
                let Some((what, clash_name)) = e.import_name_conflict_detail() else {
                    self.message = e.to_string();
                    return;
                };
                self.dock.import_conflict = Some(ImportConflictPending {
                    sku: sku.to_owned(),
                    params,
                    clash_what: what.to_owned(),
                    clash_name: clash_name.to_owned(),
                });
                self.message = t!("library.dock.import_conflict.hint", name = clash_name);
                return;
            }
            Err(e) => {
                self.message = e.to_string();
                return;
            }
        };
        if result.is_null() {
            self.message = t!(
                "dialogs.run_and_keep.command_reported",
                command = "library.import_online"
            );
            return;
        }
        self.refresh();
        let cached = Self::dock_import_params_for_cache(params, &result);
        self.dock
            .online_import_params
            .insert(sku.to_owned(), cached);
        let resolved_name = result
            .get("symbol")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(name.as_str());
        if result.get("unchanged").and_then(Value::as_bool) == Some(true) {
            self.message = t!("library.dock.already_imported");
        } else {
            self.message = t!("library.dock.added", name = resolved_name);
        }
    }

    /// Params to cache after a successful import: resolved names and no one-shot clash mode.
    fn dock_import_params_for_cache(params: Value, result: &Value) -> Value {
        let mut out = params;
        if let Some(name) = result.get("symbol").and_then(Value::as_str)
            && let Some(sym) = out.get_mut("symbol").and_then(Value::as_object_mut)
        {
            sym.insert("name".into(), json!(name));
        }
        if let Some(name) = result.get("footprint").and_then(Value::as_str)
            && let Some(fp) = out.get_mut("footprint").and_then(Value::as_object_mut)
        {
            fp.insert("name".into(), json!(name));
        }
        if let Some(obj) = out.as_object_mut() {
            obj.remove("on_conflict");
        }
        out
    }

    fn dock_import_name(params: &Value) -> &str {
        params
            .get("symbol")
            .and_then(|s| s.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    /// The choice window when an import would overwrite another part with the same name.
    fn dock_import_conflict_window(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.dock.import_conflict.clone() else {
            return;
        };
        let body = if pending.clash_what == "footprint" {
            t!(
                "library.dock.import_conflict.body_footprint",
                name = pending.clash_name
            )
        } else if pending.clash_what == "symbol" {
            t!(
                "library.dock.import_conflict.body_symbol",
                name = pending.clash_name
            )
        } else {
            t!(
                "library.dock.import_conflict.body",
                name = pending.clash_name
            )
        };
        let sku = pending.sku;
        let params = pending.params;
        let mut picked = None::<&'static str>;
        egui::Window::new(t!("library.dock.import_conflict.title"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(body);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if crate::ui_kit::button::secondary_button(
                        ui,
                        None,
                        &t!("library.dock.import.cancel"),
                        &t!("library.dock.import.cancel.tip"),
                        crate::ui_kit::button::Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        picked = Some("cancel");
                    }
                    if crate::ui_kit::button::secondary_button(
                        ui,
                        None,
                        &t!("library.dock.import.keep_both"),
                        &t!("library.dock.import.keep_both.tip"),
                        crate::ui_kit::button::Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        picked = Some("keep_both");
                    }
                    if crate::ui_kit::button::primary_button(
                        ui,
                        None,
                        &t!("library.dock.import.replace"),
                        &t!("library.dock.import.replace.tip"),
                        crate::ui_kit::button::Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        picked = Some("replace");
                    }
                });
            });
        if picked == Some("cancel") {
            self.dock.import_conflict = None;
        } else if let Some(mode) = picked {
            let mut retry = params;
            retry["on_conflict"] = json!(mode);
            self.dock.import_conflict = None;
            self.dock_run_import_online(&sku, retry);
        }
    }

    /// Read an online part on a worker, then place it with
    /// `library.place_online` (one undo step; a board drop also adds the
    /// symbol to the schematic).
    ///
    /// # Rules
    /// - Needs the open source switched on; otherwise says so and does nothing.
    fn dock_fetch_online(
        &mut self,
        ctx: &egui::Context,
        part: &PartResult,
        target: &str,
        at: Point,
        sheet: Option<Id>,
    ) {
        if !sources::is_library_card(part) {
            self.distributor_place_open(ctx, part.clone(), target, at, sheet);
            return;
        }
        let Some(source) = self.part_sources.library_of(part) else {
            self.message = t!("library.dock.online_off");
            return;
        };
        let sku = part.sku.clone();
        let fetch_3d = self.preferences.fetch_open_library_3d;
        let reply = spawn_read(ctx, move || {
            library_online::import_open(source.as_ref(), &sku, fetch_3d)
        });
        self.dock.pending = Some(Pending {
            intent: Intent::Online {
                target: target.to_owned(),
                at,
                sheet,
            },
            name: part.mpn.clone(),
            sku: None,
            rx: reply,
        });
    }

    /// Ask a `--capture` image to place the first online card once it is listed,
    /// the way a person picking it would.
    pub fn with_capture_place(mut self, on: bool) -> Self {
        self.dock.capture_place = on.then_some(None);
        self
    }

    /// True while a requested capture placement has not been drawn yet.
    pub(crate) fn dock_capture_placing(&self) -> bool {
        match self.dock.capture_place {
            None => false,
            Some(None) => true,
            Some(Some(at)) => self.dock.pending.is_some() || self.frames < at + 30,
        }
    }

    /// True when enough online cards have been read for a capture image, or
    /// the wait has gone on long enough.
    pub(crate) fn dock_online_read(&self) -> bool {
        self.dock.online.len() >= 8 || self.frames >= 900
    }

    /// Test hook: paint a long source line on one part record card.
    #[cfg(test)]
    pub(crate) fn set_part_record_card_source_for_test(&mut self, id: Id, source: String) {
        self.dock
            .part_record_card_source_for_test
            .insert(id, source);
    }

    /// Test hook: place an online part the way a card pick does.
    #[cfg(test)]
    pub(crate) fn place_online_for_test(
        &mut self,
        ctx: &egui::Context,
        part: &PartResult,
        target: &str,
        at: Point,
    ) {
        let sheet = self.dock_sheet(target);
        self.dock_fetch_online(ctx, part, target, at, sheet);
    }

    /// Commits a fetched upstream copy as `library.import_online` replace, then
    /// optionally offers to refresh placed parts.
    fn finish_replace_online_import(
        &mut self,
        value: Value,
        symbol_name: &str,
        footprint_name: Option<String>,
    ) {
        let from_fetch = Self::footprint_name_from_import_params(&value);
        let mut params = value;
        if let Some(map) = params.as_object_mut() {
            // `import_open` shapes place params; only `library.place_online` reads `fields`.
            map.remove("fields");
        }
        params["on_conflict"] = json!("replace");
        let ok = !self.run_and_keep("library.import_online", params).is_null();
        self.refresh();
        let known = board_side::footprint_ids(&self.project);
        self.adopt_active_layer(&known);
        if ok {
            let footprint_name = from_fetch.or(footprint_name);
            self.online_update_replace_done(symbol_name, footprint_name);
        }
    }

    /// Test hook: same replace path as `dock_finish` after a worker fetch.
    #[cfg(test)]
    pub(crate) fn replace_online_import_for_test(
        &mut self,
        value: Value,
        symbol_name: &str,
        footprint_name: Option<String>,
    ) {
        self.finish_replace_online_import(value, symbol_name, footprint_name);
    }

    /// A worker read finished: import or place the part.
    fn dock_finish(
        &mut self,
        intent: Intent,
        name: &str,
        sku: Option<String>,
        result: Result<Value, String>,
    ) {
        let value = match result {
            Ok(v) => v,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        if let Intent::OnlineImport = intent {
            let sku = sku.unwrap_or_default();
            self.dock_run_import_online(&sku, value);
            return;
        }
        if let Intent::Online { target, at, sheet } = intent {
            let mut params = with_sheet(value, sheet);
            params["target"] = json!(if target == "board" {
                "layout"
            } else {
                "schematic"
            });
            params["position"] = json!(at);
            self.run("library.place_online", params);
            self.dock_after_place(&target);
            return;
        }
        if let Intent::ReplaceOnline {
            symbol_name,
            footprint_name,
        } = intent
        {
            self.finish_replace_online_import(value, &symbol_name, footprint_name);
            return;
        }
        let mut params = json!({"symbol": value["symbol"], "notice": value["notice"]});
        if !value["footprint"].is_null() {
            params["footprint"] = value["footprint"].clone();
        }
        match intent {
            Intent::Place { target, at, sheet } => {
                params = with_sheet(params, sheet);
                params["target"] = json!(target);
                params["position"] = json!(at);
                self.run("part.place", params);
                self.dock_after_place(&target);
            }
            Intent::Online { .. } | Intent::OnlineImport | Intent::ReplaceOnline { .. } => {}
            Intent::Import => {
                self.run("library.import_part", params);
                self.message = t!("library.dock.added", name = name);
            }
        }
    }
}

/// What one card shows.
struct CardFacts {
    name: String,
    what: String,
    source: String,
    meta: String,
    licence: Option<String>,
    /// Not in the project yet: shows the badge and the licence line.
    outside: bool,
    /// Already copied into the project library from an online card.
    imported: bool,
    armed: bool,
    /// Key of the symbol drawing in the cache.
    symbol: Option<String>,
}

/// Side of a footprint picture in pixels; shown smaller, so edges stay clean.
const THUMB_PX: usize = 160;

/// A footprint seen from above as a small image: copper pads, drill holes,
/// outline and silk lines, in the colours given. Pure; no UI state.
///
/// # Rules
/// - Scaled to fit with a margin; a part is never drawn bigger than 120 px/mm.
/// - Pads come from the same outlines the board draws, so shapes agree.
pub(crate) fn footprint_image(
    def: &FootprintDefinition,
    copper: Color32,
    ink: Color32,
    hole: Color32,
) -> egui::ColorImage {
    let n = THUMB_PX;
    let mut pixels = vec![Color32::TRANSPARENT; n * n];
    let all = library::library_geometry_paths(None, Some(def), 1);
    let (center, extent) = library::library_paths_extent(&all);
    let scale = ((n as f64 - 20.0) / extent.x.max(extent.y)).min(120.0);
    let to_px = |p: Point| {
        (
            ((p.x - center.x) * scale + n as f64 / 2.0) as f32,
            ((p.y - center.y) * scale + n as f64 / 2.0) as f32,
        )
    };
    let stamp = |pixels: &mut Vec<Color32>, x: f32, y: f32, r: f32, color: Color32| {
        let (x0, x1) = ((x - r).floor().max(0.0) as usize, (x + r).ceil() as usize);
        let (y0, y1) = ((y - r).floor().max(0.0) as usize, (y + r).ceil() as usize);
        for py in y0..=y1.min(n - 1) {
            for px in x0..=x1.min(n - 1) {
                let (dx, dy) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                if dx * dx + dy * dy <= r * r {
                    pixels[py * n + px] = color;
                }
            }
        }
    };
    let line = |pixels: &mut Vec<Color32>, path: &[Point], color: Color32| {
        for pair in path.windows(2) {
            let (a, b) = (to_px(pair[0]), to_px(pair[1]));
            let length = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            let steps = (length * 2.0).ceil().max(1.0) as usize;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                stamp(
                    pixels,
                    a.0 + (b.0 - a.0) * t,
                    a.1 + (b.1 - a.1) * t,
                    1.5,
                    color,
                );
            }
        }
    };
    let fill = |pixels: &mut Vec<Color32>, path: &[Point], color: Color32| {
        let pts: Vec<(f32, f32)> = path.iter().map(|p| to_px(*p)).collect();
        if pts.len() < 3 {
            return;
        }
        for row in 0..n {
            let y = row as f32 + 0.5;
            let mut crossings: Vec<f32> = Vec::new();
            for (i, a) in pts.iter().enumerate() {
                let b = pts[(i + 1) % pts.len()];
                if (a.1 <= y && b.1 > y) || (b.1 <= y && a.1 > y) {
                    crossings.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
            crossings.sort_by(f32::total_cmp);
            for pair in crossings.as_chunks::<2>().0 {
                let from = (pair[0] - 0.5).ceil().max(0.0) as usize;
                let to = (pair[1] - 0.5).floor().min(n as f32 - 1.0);
                if to >= 0.0 {
                    for px in from..=(to as usize) {
                        pixels[row * n + px] = color;
                    }
                }
            }
        }
    };
    for graphic in &def.graphics {
        line(&mut pixels, &graphic.path_points(), ink);
    }
    let pads: Vec<pcbcraft_doc::Pad> = def
        .pads
        .iter()
        .map(|p| pcbcraft_doc::Pad {
            number: p.number.clone(),
            offset: p.position,
            diameter: p.size.x.min(p.size.y),
            net: None,
            castellated: None,
            geometry: Some(p.clone()),
        })
        .collect();
    for pad in &pads {
        fill(&mut pixels, &pad.outline_points(), copper);
    }
    for pad in &pads {
        fill(&mut pixels, &pad.drill_outline_points(), hole);
    }
    egui::ColorImage::new([n, n], pixels)
}

#[cfg(test)]
mod kind_category_tests {
    use super::{KINDS, listing_categories};
    use pcbcraft_library::listing::PartFilter;
    use serde_json::json;
    use std::collections::BTreeSet;

    #[test]
    fn the_listing_accepts_the_categories_of_every_kind_chip_together() -> Result<(), String> {
        let all: BTreeSet<String> = KINDS.iter().map(|(name, ..)| (*name).to_owned()).collect();
        let filter: PartFilter =
            serde_json::from_value(json!({"categories": listing_categories(&all)}))
                .map_err(|e| e.to_string())?;
        filter.validate()
    }

    #[test]
    fn the_test_point_cards_stay_visible_when_the_mechanical_kind_chip_is_on() {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::App::create(shared, crate::Preferences::default(), None, None);
        app.dock.kinds.insert("mechanical".to_owned());
        assert!(
            !app.dock_test_point_wanted("").is_empty(),
            "the mechanical kind chip must still list the test point generators"
        );
    }
}

#[cfg(test)]
mod place_position_tests {
    use super::{App, Card, Preferences};
    use crate::Tool;
    use crate::canvas;
    use crate::tool_modifiers::{self, Phase, ToolKind};
    use pcbcraft_doc::PinRef;
    use pcbcraft_geom::Point;
    use serde_json::json;

    fn app_with_shifted_wire_anchor() -> App {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.tool_call("sample_design", json!({}));
        let center = app.schematic.center;
        // Off every 45 degree line through the view centre, so the angle
        // constraint has to move the centre point.
        let anchor = Point::new(center.x - 50.0, center.y - 10.0);
        app.tool = Tool::Wire(Some(PinRef {
            component: 0,
            pin: "1".into(),
            unit: None,
        }));
        app.wire_route = vec![anchor];
        let held = tool_modifiers::Held {
            shift: true,
            primary: false,
            alt: false,
            other: false,
        };
        app.edit.live = tool_modifiers::active(
            &app.preferences.modifiers,
            ToolKind::Wire,
            held,
            Phase::Live,
        );
        app
    }

    #[test]
    fn place_and_double_click_positions_ignore_the_library_drag_angle_constraint() {
        let ctx = egui::Context::default();
        let mut app = app_with_shifted_wire_anchor();
        let center = app.schematic.center;
        let card = Card::BuiltIn("resistor", "Resistor");
        let expected = canvas::snap(center);
        assert!(matches!(app.tool, Tool::Wire(Some(_))));
        assert!(!app.wire_route.is_empty());
        let constrained = app.constrained(expected);
        assert!(
            (constrained.x - expected.x).abs() > 1e-6 || (constrained.y - expected.y).abs() > 1e-6,
            "Shift with the wire anchor must move the point off the view centre alone"
        );
        let before = app.project.components.len();
        app.dock_place(&ctx, &card, "schematic", center, false);
        assert_eq!(
            app.project.components.len(),
            before + 1,
            "direct placement adds one part: {}",
            app.message
        );
        let placed = &app.project.components[before];
        assert!(
            (placed.position.x - expected.x).abs() < 1e-9
                && (placed.position.y - expected.y).abs() < 1e-9,
            "Place on schematic stays at the view centre with Shift held: {:?} vs {:?}",
            placed.position,
            expected
        );
        let dragged = app.dock_place_position(&card, "schematic", center, true);
        assert!(
            (dragged.x - expected.x).abs() > 1e-6 || (dragged.y - expected.y).abs() > 1e-6,
            "a drag drop still follows the angle constraint when Shift is held"
        );
    }
}

#[cfg(test)]
mod footprint_preview_corner {
    use super::footprint_image;
    use egui::Color32;
    use pcbcraft_geom::Point;
    use pcbcraft_library::{FootprintDefinition, read_footprint};

    type CopperBlob = (Point, usize);
    type TwoCopperBlobs = (CopperBlob, CopperBlob);

    const SKEWED: &str = "(footprint \"Skewed\" (layer \"F.Cu\") \
        (pad \"1\" smd rect (at -2 -1) (size 1 1) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\")) \
        (pad \"2\" smd rect (at 2 1) (size 2 2) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\")))";

    fn near_color(got: Color32, want: Color32) -> bool {
        let [r1, g1, b1, _] = got.to_srgba_unmultiplied();
        let [r2, g2, b2, _] = want.to_srgba_unmultiplied();
        r1.abs_diff(r2) <= 2 && g1.abs_diff(g2) <= 2 && b1.abs_diff(b2) <= 2
    }

    fn copper_blob_centroids(
        image: &egui::ColorImage,
        copper: Color32,
    ) -> Result<TwoCopperBlobs, String> {
        let w = image.width();
        let mid = w / 2;
        let mut left = Vec::new();
        let mut right = Vec::new();
        for row in 0..image.height() {
            for col in 0..w {
                if near_color(image[(col, row)], copper) {
                    let p = Point::new(col as f64, row as f64);
                    if col < mid {
                        left.push(p);
                    } else {
                        right.push(p);
                    }
                }
            }
        }
        if left.len() < 4 || right.len() < 4 {
            return Err(format!(
                "expected two copper pads in the preview, saw {} and {} pixels",
                left.len(),
                right.len()
            ));
        }
        let (mut pad_one, mut pad_two) = (
            (centroid(&left), left.len()),
            (centroid(&right), right.len()),
        );
        if pad_one.0.x > pad_two.0.x {
            std::mem::swap(&mut pad_one, &mut pad_two);
        }
        Ok((pad_one, pad_two))
    }

    fn centroid(pts: &[Point]) -> Point {
        let n = pts.len() as f64;
        let (sx, sy) = pts.iter().fold((0.0, 0.0), |(x, y), p| (x + p.x, y + p.y));
        Point::new(sx / n, sy / n)
    }

    fn pad_centres(def: &FootprintDefinition) -> Result<(Point, Point), String> {
        let one = def
            .pads
            .iter()
            .find(|p| p.number == "1")
            .map(|p| p.position)
            .ok_or("pad 1 missing")?;
        let two = def
            .pads
            .iter()
            .find(|p| p.number == "2")
            .map(|p| p.position)
            .ok_or("pad 2 missing")?;
        Ok((one, two))
    }

    #[test]
    fn footprint_preview_image_puts_pad_one_top_left() -> Result<(), String> {
        let def = read_footprint(SKEWED).map_err(|e| e.to_string())?;
        let (one, two) = pad_centres(&def)?;
        assert!(
            one.x < two.x && one.y < two.y,
            "datasheet space should put pad 1 top left: {one:?} vs {two:?}"
        );
        let image = footprint_image(&def, Color32::WHITE, Color32::GRAY, Color32::BLACK);
        let ((one_px, one_px_count), (two_px, two_px_count)) =
            copper_blob_centroids(&image, Color32::WHITE)?;
        assert!(
            one_px.x < two_px.x && one_px.y < two_px.y,
            "pad 1 should paint north west of pad 2 in the preview image: {one_px:?} vs {two_px:?}"
        );
        assert!(
            one_px_count * 2 < two_px_count,
            "pad 2 is twice the size of pad 1 in the footprint file: {one_px_count} vs {two_px_count} pixels"
        );
        Ok(())
    }
}

#[cfg(test)]
mod dock_test_stub_part {
    //! Builds minimal library `Part` values for `library_dock` unit tests.

    use pcbcraft_library::{
        FootprintSource, MpnSource, PackageFamily, PackageKey, Part, Verification,
    };

    /// Fields the two dock test modules may set; defaults match `ranked_record_tests`.
    pub(crate) struct StubPartFields {
        pub id: u64,
        pub mpn: String,
        pub manufacturer: String,
        pub category: String,
        pub symbol: String,
        pub footprint: String,
        pub package_key: PackageKey,
    }

    impl StubPartFields {
        pub(crate) fn for_ranked(id: u64, mpn: &str, manufacturer: &str, category: &str) -> Self {
            Self {
                id,
                mpn: mpn.to_owned(),
                manufacturer: manufacturer.to_owned(),
                category: category.to_owned(),
                symbol: "U".to_owned(),
                footprint: "LQFP-64".to_owned(),
                package_key: lqfp64_package_key(),
            }
        }

        pub(crate) fn for_filter(
            id: u64,
            mpn: &str,
            manufacturer: &str,
            symbol: &str,
            footprint: &str,
            category: &str,
        ) -> Self {
            Self {
                id,
                mpn: mpn.to_owned(),
                manufacturer: manufacturer.to_owned(),
                category: category.to_owned(),
                symbol: symbol.to_owned(),
                footprint: footprint.to_owned(),
                package_key: soic8_package_key(),
            }
        }

        pub(crate) fn package_key(mut self, key: PackageKey) -> Self {
            self.package_key = key;
            self
        }
    }

    fn soic8_package_key() -> PackageKey {
        PackageKey {
            family: PackageFamily::GullWing,
            pin_count: 8,
            pitch_mm: 1.0,
            body_length_mm: 3.0,
            body_width_mm: 3.0,
            lead_span_mm: 3.0,
            exposed_pad_mm: 0.0,
            height_mm: 0.0,
            courtyard_half_x: None,
            courtyard_half_y: None,
        }
    }

    fn lqfp64_package_key() -> PackageKey {
        PackageKey {
            family: PackageFamily::GullWing,
            pin_count: 64,
            pitch_mm: 0.5,
            body_length_mm: 10.0,
            body_width_mm: 10.0,
            lead_span_mm: 10.0,
            exposed_pad_mm: 0.0,
            height_mm: 0.0,
            courtyard_half_x: None,
            courtyard_half_y: None,
        }
    }

    pub(crate) fn build_stub_part(fields: StubPartFields) -> Part {
        Part {
            id: fields.id,
            manufacturer: fields.manufacturer,
            mpn: fields.mpn.clone(),
            base_mpn: fields.mpn,
            orderables: vec![],
            family: None,
            category: fields.category,
            lifecycle: String::new(),
            msl: None,
            datasheet: None,
            symbol: fields.symbol,
            footprint: fields.footprint,
            package_key: fields.package_key,
            footprint_source: FootprintSource::Generated,
            model3d: None,
            pins: vec![],
            limits: Default::default(),
            requirements: vec![],
            layout_notes: vec![],
            circuit: None,
            verification: Verification::default(),
            mpn_source: MpnSource::Library,
            attribution: vec![],
            import_warnings: vec![],
        }
    }

    #[test]
    fn one_shared_stub_part_helper_builds_part() {
        let part = build_stub_part(StubPartFields::for_ranked(
            1,
            "NE555",
            "Texas Instruments",
            "timer",
        ));
        assert_eq!(part.id, 1);
        assert_eq!(part.mpn, "NE555");
        assert_eq!(part.package_key.pin_count, 64);
    }

    #[test]
    fn part_record_filter_and_ranked_record_tests_still_pass() {
        use super::{Card, Entry, part_record_matches_search, ranked};

        let filter_part = build_stub_part(
            StubPartFields::for_filter(
                7,
                "QX-77",
                "North Pole Labs",
                "Q",
                "PKG-0402",
                "ferroelectric",
            )
            .package_key(lqfp64_package_key()),
        );
        assert_eq!(filter_part.package_key.pin_count, 64);
        assert!(part_record_matches_search("ferroelectric", &filter_part));

        let parts = vec![
            build_stub_part(StubPartFields::for_ranked(
                1,
                "NE555",
                "Texas Instruments",
                "timer",
            )),
            build_stub_part(StubPartFields::for_ranked(
                2,
                "STM32F103R8",
                "STMicroelectronics",
                "microcontroller",
            )),
        ];
        let cards = vec![Entry::Part(Card::Record(1)), Entry::Part(Card::Record(2))];
        let ordered = ranked("STM32F103R8", cards, &parts);
        assert_eq!(
            match &ordered[0] {
                Entry::Part(Card::Record(id)) => *id,
                _ => 0,
            },
            2
        );
    }
}

#[cfg(test)]
mod part_record_filter_tests {
    use super::dock_test_stub_part::{StubPartFields, build_stub_part};
    use super::part_record_matches_search;
    use pcbcraft_library::Part;

    /// Filter used before `ranked`; omits category to prove the live filter needs it.
    fn part_record_matches_search_without_category(query: &str, part: &Part) -> bool {
        query.is_empty()
            || super::finds(query, &part.mpn)
            || super::finds(query, &part.manufacturer)
            || super::finds(query, &part.symbol)
            || super::finds(query, &part.footprint)
    }

    #[test]
    fn part_record_filter_tests_use_shared_stub_and_set_fields() {
        let part = build_stub_part(StubPartFields::for_filter(
            1, "ABC", "Maker", "R", "R_0805", "resistor",
        ));
        assert_eq!(part.symbol, "R");
        assert_eq!(part.footprint, "R_0805");
        assert_eq!(part.package_key.pin_count, 8);
    }

    #[test]
    fn typed_search_matches_part_records_by_category_through_dock_filter() {
        let part = build_stub_part(StubPartFields::for_filter(
            7,
            "QX-77",
            "North Pole Labs",
            "Q",
            "PKG-0402",
            "ferroelectric",
        ));
        let query = "ferroelectric";
        assert!(
            !super::finds(query, &part.mpn)
                && !super::finds(query, &part.manufacturer)
                && !super::finds(query, &part.symbol)
                && !super::finds(query, &part.footprint)
        );
        assert!(part_record_matches_search(query, &part));
    }

    #[test]
    fn typed_search_by_category_fails_without_category_in_filter() {
        let part = build_stub_part(StubPartFields::for_filter(
            8,
            "QX-88",
            "South Pole Labs",
            "Q",
            "PKG-0603",
            "piezoelectric",
        ));
        let query = "piezoelectric";
        assert!(part_record_matches_search(query, &part));
        assert!(!part_record_matches_search_without_category(query, &part));
    }

    #[test]
    fn typed_search_still_matches_part_records_by_mpn_symbol_and_footprint() {
        let part = build_stub_part(StubPartFields::for_filter(
            9, "ABC-123", "Maker", "U", "SOIC-8", "misc",
        ));
        assert!(part_record_matches_search("abc-123", &part));
        assert!(part_record_matches_search("maker", &part));
        assert!(part_record_matches_search("soic", &part));
        assert!(!part_record_matches_search("nomatch", &part));
    }
}

#[cfg(test)]
mod ranked_record_tests {
    use super::dock_test_stub_part::{StubPartFields, build_stub_part};
    use super::{Card, Entry, PartResult, ranked};

    #[test]
    fn ranked_record_tests_use_shared_stub_and_set_fields() {
        let part = build_stub_part(StubPartFields::for_ranked(
            3,
            "LM358",
            "Analog Devices",
            "op_amp",
        ));
        assert_eq!(part.footprint, "LQFP-64");
        assert_eq!(part.package_key.pin_count, 64);
        assert_eq!(part.symbol, "U");
    }

    fn record_id(entry: &Entry) -> Option<u64> {
        match entry {
            Entry::Part(Card::Record(id)) => Some(*id),
            _ => None,
        }
    }

    #[test]
    fn typed_search_puts_the_exact_part_number_record_first() {
        let parts = vec![
            build_stub_part(StubPartFields::for_ranked(
                1,
                "NE555",
                "Texas Instruments",
                "timer",
            )),
            build_stub_part(StubPartFields::for_ranked(
                2,
                "STM32F103R8",
                "STMicroelectronics",
                "microcontroller",
            )),
        ];
        let cards = vec![Entry::Part(Card::Record(1)), Entry::Part(Card::Record(2))];
        let ordered = ranked("STM32F103R8", cards, &parts);
        assert_eq!(record_id(&ordered[0]), Some(2));
    }

    #[test]
    fn typed_search_matches_part_records_by_category_description() {
        let parts = vec![
            build_stub_part(StubPartFields::for_ranked(
                1, "PART-A", "WidgetCo", "resistor",
            )),
            build_stub_part(StubPartFields::for_ranked(
                2,
                "PART-B",
                "Acme Semiconductors",
                "microcontroller",
            )),
        ];
        let cards = vec![Entry::Part(Card::Record(1)), Entry::Part(Card::Record(2))];
        let ordered = ranked("microcontroller", cards, &parts);
        assert_eq!(record_id(&ordered[0]), Some(2));
    }

    #[test]
    fn typed_search_ranks_part_records_by_maker() {
        let parts = vec![
            build_stub_part(StubPartFields::for_ranked(
                1, "PART-A", "WidgetCo", "resistor",
            )),
            build_stub_part(StubPartFields::for_ranked(
                2,
                "PART-B",
                "Acme Semiconductors",
                "microcontroller",
            )),
        ];
        let cards = vec![Entry::Part(Card::Record(1)), Entry::Part(Card::Record(2))];
        let ordered = ranked("acme", cards, &parts);
        assert_eq!(record_id(&ordered[0]), Some(2));
    }

    #[test]
    fn a_part_record_does_not_hide_the_distributor_card_of_the_same_part() {
        let parts = vec![build_stub_part(StubPartFields::for_ranked(
            1,
            "NE555",
            "Texas Instruments",
            "timer",
        ))];
        let offer = PartResult {
            source: "Shop".to_owned(),
            mpn: "NE555".to_owned(),
            manufacturer: "Texas Instruments".to_owned(),
            description: String::new(),
            kind: String::new(),
            distributor: "Shop".to_owned(),
            sku: "1-NE555".to_owned(),
            stock: 10,
            price_breaks: vec![],
            lifecycle: String::new(),
            datasheet_url: String::new(),
            product_url: String::new(),
            retrieved_at: 0,
            package: String::new(),
        };
        let cards = vec![
            Entry::Part(Card::Online(Box::new(offer), String::new())),
            Entry::Part(Card::Record(1)),
        ];
        let ordered = ranked("ne555", cards, &parts);
        assert_eq!(ordered.len(), 2, "both cards stay in the list");
        assert_eq!(record_id(&ordered[0]), Some(1), "the record comes first");
        assert!(
            matches!(ordered[1], Entry::Part(Card::Online(..))),
            "the distributor's card can still be picked to place the part again"
        );
    }
}
