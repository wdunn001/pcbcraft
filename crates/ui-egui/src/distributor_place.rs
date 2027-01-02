//! The "Place a distributor part" dialog. A distributor row has words and
//! prices and no drawing, so picking one opens this: what was matched in the
//! project, installed, included and open libraries, a symbol and a footprint
//! the person can change, and the part's numbers, which go onto the placed
//! part.
//!
//! # Rules
//! - Nothing is placed until Place is pressed.
//! - A pin order has no default. A shape whose pins differ between makers
//!   needs the person's tick before it is placed.
//! - Placing runs `library.place_online`; ticked support parts use another command
//!   merged into the same undo step on success.
//! - Installed and open libraries are read on a worker.
//! - A library definition is preselected only when the match is certain; a
//!   choice the person made is never replaced by a later answer.
//! - A file is fetched from the open library only when its button is pressed.
//!
//! # Dependencies
//! - crates/library/src/distributor_place.rs (matching and symbols)
//! - crates/library/src/part_match.rs (ranking)
//! - crates/ui-egui/src/library_online.rs (`import_open`)
//! - crates/engine/src/online.rs
//! - crates/ui-egui/src/footprint_wizard.rs (`Wizard`, for a footprint made here)
use super::*;
use crate::a11y::Named;
use crate::circuit_offer::Offer;
use crate::file_dialogs::Mode;
use crate::footprint_wizard::{FAMILIES, Wizard};
use crate::library_dock::spawn_read;
use crate::library_online::import_open;
use crate::shared_library::Lookup;
use crate::ui_kit::dialog::{self, Dialog, Outcome};
use crate::ui_kit::select::select;
use pcbcraft_library::distributor_place::{
    PartShape, Suggestion, pad_numbers, place_name, place_symbol, suggest,
};
use pcbcraft_library::open_library::{FOOTPRINT_SKU_PREFIX, OpenLibrarySource};
use pcbcraft_library::part_draft::DraftedPart;
use pcbcraft_library::part_match::{
    Found, Ranking, Wanted, bundled, found_in, generated_footprint_confident,
};
use pcbcraft_library::shared_parts::{ReviewState, SharedPart};
use pcbcraft_library::sources::PartResult;
use pcbcraft_library::{FootprintDefinition, SymbolDefinition};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

type Reply = Receiver<Result<Value, String>>;

/// Width of the dialog in points.
const WIDTH: f32 = 520.0;
/// Width of the drop-down lists.
const LIST_WIDTH: f32 = 360.0;
/// Longest text the engine keeps for a description.
const TEXT_BYTES: usize = 256;
/// Seconds between asks while the browser waits for the open library.
const ASK_AGAIN: f64 = 0.25;
/// Most asks before the wait is given up.
const MAX_ASKS: u32 = 200;
/// Open-library buttons shown for each kind.
const OFFERED: usize = 4;

/// Which symbol the person has picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum SymbolPick {
    /// Nothing matched and nothing is picked yet.
    #[default]
    Choose,
    Shape(PartShape),
    /// The one the person made from the datasheet.
    Drafted,
    Project(String),
    Installed(String),
}

/// Which footprint the person has picked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FootPick {
    /// The package leaves a choice the person has to make.
    Choose,
    /// The one made from the package the source names.
    Matched,
    Project(String),
    Installed(String),
    /// Made here from typed numbers.
    Make,
    /// The one the person made from the datasheet.
    Drafted,
    /// The footprint of another part in the same package, from a shared library.
    Shared,
    /// The symbol alone.
    Without,
}

/// The dialog while it is open.
pub(crate) struct Draft {
    pub(crate) part: PartResult,
    target: String,
    at: Point,
    sheet: Option<Id>,
    pub(crate) suggestion: Suggestion,
    matched: Option<FootprintDefinition>,
    pub(crate) symbol: SymbolPick,
    pub(crate) footprint: FootPick,
    /// 1 based index into the shape's pin orders; 0 while none is chosen.
    pub(crate) order: usize,
    pub(crate) pins: u32,
    pub(crate) checked: bool,
    pub(crate) value: String,
    wizard: Wizard,
    wanted: Wanted,
    /// What the project and the app itself hold.
    project_found: Found,
    included: Found,
    /// What installed libraries hold, once the worker has answered.
    installed_found: Found,
    /// Open-library symbol and footprint rankings, once listed.
    pub(crate) online: Option<(Ranking, Ranking)>,
    online_search: Option<Reply>,
    asks: u32,
    ask_after: f64,
    /// The open-library file being fetched.
    fetching: Option<(Reply, String)>,
    /// Licence notices of fetched definitions, by definition name.
    notices: Vec<(String, Vec<String>)>,
    /// The person picked the symbol, so no later answer replaces it.
    pub(crate) touched_symbol: bool,
    /// The person picked the footprint, so no later answer replaces it.
    pub(crate) touched_footprint: bool,
    installed_name: String,
    pub(crate) installed_symbols: Vec<SymbolDefinition>,
    pub(crate) installed_footprints: Vec<FootprintDefinition>,
    library_search: Option<Reply>,
    footprint_search: Option<Reply>,
    /// The symbol and footprint names the person's server holds for this part.
    server_names: Option<Reply>,
    /// Set while the web app's page is still waiting for the server.
    server_names_waiting: bool,
    pub(crate) note: String,
    error: String,
    /// The part made from the datasheet, when the person has one.
    pub(crate) drafted: Option<DraftedPart>,
    /// What the shared libraries hold for this part.
    pub(crate) shared: Lookup,
    /// The parts its datasheet circuit asks for.
    pub(crate) circuit: Option<Offer>,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) draft: Option<Box<Draft>>,
}

fn shape_text(shape: PartShape) -> String {
    match shape {
        PartShape::Resistor => t!("library.place.shape.resistor"),
        PartShape::Capacitor => t!("library.place.shape.capacitor"),
        PartShape::PolarCapacitor => t!("library.place.shape.polar_capacitor"),
        PartShape::Inductor => t!("library.place.shape.inductor"),
        PartShape::Diode => t!("library.place.shape.diode"),
        PartShape::Led => t!("library.place.shape.led"),
        PartShape::Npn => t!("library.place.shape.npn"),
        PartShape::Pnp => t!("library.place.shape.pnp"),
        PartShape::NChannel => t!("library.place.shape.n_channel"),
        PartShape::PChannel => t!("library.place.shape.p_channel"),
        PartShape::Header => t!("library.place.shape.header"),
        PartShape::Numbered => t!("library.place.shape.numbered"),
    }
}

/// At most `TEXT_BYTES` of `text`, without control characters.
fn short(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > TEXT_BYTES {
            break;
        }
        out.push(c);
    }
    out
}

/// The unit price at the smallest quantity, such as `0.12 USD at 1`.
fn price_text(part: &PartResult) -> Option<String> {
    part.price_breaks
        .iter()
        .min_by_key(|b| b.quantity)
        .map(|b| format!("{} {} at {}", b.unit_price, b.currency, b.quantity))
}

impl Draft {
    fn new(part: PartResult, target: &str, at: Point, sheet: Option<Id>) -> Self {
        let suggestion = suggest(&part);
        let matched = suggestion.package.as_ref().and_then(|p| p.footprint());
        let pins = suggestion.pins.unwrap_or(0);
        let mut wizard = Wizard {
            name: place_name(&part.mpn),
            ..Wizard::default()
        };
        if pins == 2 {
            wizard.family = "chip_2terminal";
            wizard.body_length = 2.0;
            wizard.body_width = 1.25;
        } else if pins > 0 {
            wizard.pin_count = pins;
        }
        let value = suggestion.value.clone().unwrap_or_else(|| part.mpn.clone());
        let wanted = Wanted {
            mpn: part.mpn.clone(),
            package: suggestion.package.clone(),
            shape: suggestion.shape,
        };
        let included = bundled(&wanted, &format!("{} {}", part.kind, part.description));
        Self {
            wanted,
            project_found: Found::default(),
            included,
            installed_found: Found::default(),
            online: None,
            online_search: None,
            asks: 0,
            ask_after: 0.0,
            fetching: None,
            notices: Vec::new(),
            touched_symbol: false,
            touched_footprint: false,
            part,
            target: target.to_owned(),
            at,
            sheet,
            suggestion,
            matched,
            symbol: SymbolPick::Choose,
            footprint: FootPick::Choose,
            order: 0,
            pins,
            checked: false,
            value,
            wizard,
            installed_name: String::new(),
            installed_symbols: Vec::new(),
            installed_footprints: Vec::new(),
            library_search: None,
            footprint_search: None,
            server_names: None,
            server_names_waiting: false,
            note: String::new(),
            error: String::new(),
            drafted: None,
            shared: Lookup::default(),
            circuit: None,
        }
    }

    /// The circuit, when the part it belongs to is what will be placed on the schematic.
    fn offers_circuit(&self) -> bool {
        self.circuit.is_some()
            && self.target != "board"
            && self.symbol == SymbolPick::Drafted
            && self.footprint == FootPick::Drafted
    }

    /// The package as the distributor's text gives it, empty when it names none.
    fn package_text(&self) -> String {
        let package = self.suggestion.package.as_ref();
        package.map(|p| p.label()).unwrap_or_default()
    }

    /// Offer a part made from the datasheet, picked for both the symbol and the footprint.
    fn use_drafted(&mut self, mut made: DraftedPart) {
        made.reconcile_record_height();
        self.circuit = Offer::new(made.part.circuit.as_ref());
        self.drafted = Some(made);
        self.symbol = SymbolPick::Drafted;
        self.footprint = FootPick::Drafted;
        self.touched_symbol = true;
        self.touched_footprint = true;
        self.error.clear();
    }

    /// The part of a shared library that stands in [`Draft::drafted`].
    fn shared_part(&self) -> Option<&SharedPart> {
        let part = self.shared.answer.as_ref()?.part.as_ref()?;
        (self.drafted.as_ref() == Some(&part.made)).then_some(part)
    }

    /// The footprint offered for the package text.
    fn shared_footprint(&self) -> Option<&FootprintDefinition> {
        let other = self.shared.answer.as_ref()?.same_package.as_ref()?;
        Some(&other.made.footprint)
    }

    /// Take the shared libraries' part, unless the person has one of their own. What the person
    /// already picked stays picked.
    fn use_shared(&mut self) {
        let part = self.shared.answer.as_ref().and_then(|a| a.part.as_ref());
        if self.drafted.is_none()
            && let Some(made) = part.map(|p| p.made.clone())
        {
            let symbol = self.touched_symbol.then(|| self.symbol.clone());
            let footprint = self.touched_footprint.then(|| self.footprint.clone());
            self.use_drafted(made);
            self.symbol = symbol.unwrap_or(SymbolPick::Drafted);
            self.footprint = footprint.unwrap_or(FootPick::Drafted);
        }
    }

    /// The library matches, surest place first.
    fn found(&self) -> [&Found; 3] {
        [&self.project_found, &self.installed_found, &self.included]
    }

    /// Preselect what the matches allow, leaving the person's own picks.
    pub(crate) fn settle(&mut self) {
        let symbol = self
            .found()
            .iter()
            .enumerate()
            .find_map(|(place, found)| {
                let name = found.symbols.first().filter(|_| found.symbol_confident)?;
                Some(if place == 0 {
                    SymbolPick::Project(name.name.clone())
                } else {
                    SymbolPick::Installed(name.name.clone())
                })
            })
            .or_else(|| self.suggestion.shape.map(SymbolPick::Shape));
        let matched_confident = self.matched.is_some() && {
            let found = self.found();
            let names = found
                .iter()
                .flat_map(|found| found.footprints.iter().map(|f| ("", f.name.as_str())));
            generated_footprint_confident(&self.wanted, names)
        };
        let footprint = self
            .found()
            .iter()
            .enumerate()
            .find_map(|(place, found)| {
                let name = found
                    .footprints
                    .first()
                    .filter(|_| found.footprint_confident)?;
                Some(if place == 0 {
                    FootPick::Project(name.name.clone())
                } else {
                    FootPick::Installed(name.name.clone())
                })
            })
            .or_else(|| matched_confident.then_some(FootPick::Matched));
        if !self.touched_symbol {
            self.symbol = symbol.unwrap_or_default();
        }
        if !self.touched_footprint {
            let offered = self.found().iter().any(|f| !f.footprints.is_empty());
            // A part on the board is never given pads nobody chose.
            self.footprint = footprint.unwrap_or(if offered || self.target == "board" {
                FootPick::Choose
            } else {
                FootPick::Without
            });
        }
        let installed: Vec<SymbolDefinition> = self
            .installed_found
            .symbols
            .iter()
            .chain(&self.included.symbols)
            .cloned()
            .collect();
        for symbol in installed {
            if !self.installed_symbols.iter().any(|s| s.name == symbol.name) {
                self.installed_symbols.push(symbol);
            }
        }
        let installed: Vec<FootprintDefinition> = self
            .installed_found
            .footprints
            .iter()
            .chain(&self.included.footprints)
            .cloned()
            .collect();
        for footprint in installed {
            if !self
                .installed_footprints
                .iter()
                .any(|f| f.name == footprint.name)
            {
                self.installed_footprints.push(footprint);
            }
        }
    }

    /// The picked footprint, `None` for a symbol alone.
    fn footprint(
        &self,
        project: &pcbcraft_doc::Project,
    ) -> Result<Option<FootprintDefinition>, String> {
        Ok(match &self.footprint {
            FootPick::Choose if self.target == "board" => {
                let offered = !self.installed_footprints.is_empty();
                return Err(if offered {
                    t!("library.place.need_footprint_pick")
                } else {
                    t!("library.place.need_footprint")
                });
            }
            FootPick::Choose => None,
            FootPick::Matched => self.matched.clone(),
            FootPick::Project(name) => project
                .library
                .footprints
                .iter()
                .find(|f| &f.name == name)
                .cloned(),
            FootPick::Installed(name) => self
                .installed_footprints
                .iter()
                .find(|f| &f.name == name)
                .cloned(),
            FootPick::Make => Some(self.wizard.build()?),
            FootPick::Drafted => self.drafted.as_ref().map(|d| d.footprint.clone()),
            FootPick::Shared => self.shared_footprint().cloned(),
            FootPick::Without => None,
        })
    }

    /// True when the person must tick that they compared the pins.
    fn needs_check(&self) -> bool {
        match &self.symbol {
            // Its pins were compared with the datasheet when it was made.
            SymbolPick::Drafted => {
                self.footprint != FootPick::Drafted
                    || self
                        .shared_part()
                        .is_some_and(|p| p.state != ReviewState::Checked)
            }
            SymbolPick::Choose => false,
            SymbolPick::Shape(shape) => shape.needs_pin_check(),
            SymbolPick::Project(_) | SymbolPick::Installed(_) => true,
        }
    }

    /// The symbol and footprint to place, or the plain reason they cannot be yet.
    fn definitions(
        &self,
        project: &pcbcraft_doc::Project,
    ) -> Result<(SymbolDefinition, Option<FootprintDefinition>), String> {
        if self.symbol == SymbolPick::Choose {
            return Err(t!("library.place.need_symbol"));
        }
        let footprint = self.footprint(project)?;
        if self.target == "board" && footprint.is_none() {
            return Err(t!("library.place.need_footprint"));
        }
        let pads = footprint.as_ref().map(pad_numbers);
        let symbol = match &self.symbol {
            SymbolPick::Choose => return Err(t!("library.place.need_symbol")),
            SymbolPick::Drafted => self
                .drafted
                .as_ref()
                .map(|d| d.symbol.clone())
                .ok_or_else(|| t!("library.place.need_symbol"))?,
            SymbolPick::Project(name) => project
                .library
                .symbols
                .iter()
                .find(|s| &s.name == name)
                .cloned()
                .ok_or_else(|| t!("library.place.need_symbol"))?,
            SymbolPick::Installed(name) => self
                .installed_symbols
                .iter()
                .find(|s| &s.name == name)
                .cloned()
                .ok_or_else(|| t!("library.place.need_symbol"))?,
            SymbolPick::Shape(shape) => {
                if !shape.pin_orders().is_empty() && self.order == 0 {
                    return Err(t!("library.place.need_order"));
                }
                let numbers = match &pads {
                    Some(pads) => pads.clone(),
                    None => (1..=shape.fixed_pins().unwrap_or(self.pins))
                        .map(|n| n.to_string())
                        .collect(),
                };
                if numbers.is_empty() {
                    return Err(t!("library.place.need_pins"));
                }
                let mut symbol = place_symbol(
                    &place_name(&self.part.mpn),
                    *shape,
                    self.order.checked_sub(1),
                    &numbers,
                )?;
                symbol.description = short(&self.part.description);
                symbol.footprint = footprint
                    .as_ref()
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
                symbol
            }
        };
        if let Some(pads) = &pads {
            let pins: BTreeSet<&str> = symbol.pins.iter().map(|p| p.number.as_str()).collect();
            let pads: BTreeSet<&str> = pads.iter().map(String::as_str).collect();
            if pins != pads {
                return Err(t!(
                    "library.place.mismatch",
                    pins = pins.len(),
                    pads = pads.len()
                ));
            }
        }
        Ok((symbol, footprint))
    }

    /// Why Place does nothing yet, or what it would place.
    pub(crate) fn ready(
        &self,
        project: &pcbcraft_doc::Project,
    ) -> Result<(SymbolDefinition, Option<FootprintDefinition>), String> {
        let found = self.definitions(project)?;
        if self.needs_check() && !self.checked {
            return Err(t!("library.place.need_check"));
        }
        if self.offers_circuit()
            && let Some(why) = self.circuit.as_ref().and_then(Offer::trouble)
        {
            return Err(why);
        }
        Ok(found)
    }

    /// The typed sourcing record the placed part carries.
    fn sourcing(&self) -> pcbcraft_doc::Sourcing {
        let p = &self.part;
        let mut out = pcbcraft_doc::Sourcing {
            manufacturer: short(&p.manufacturer),
            mpn: short(&p.mpn),
            description: short(&p.description),
            stock: Some(p.stock),
            ..Default::default()
        };
        if !p.sku.trim().is_empty() {
            let url = Some(p.product_url.as_str())
                .filter(|u| !u.is_empty() && u.len() <= pcbcraft_doc::MAX_SUPPLIER_URL);
            // A number the record refuses is left off; the part still places.
            let _ = out.set_supplier(&p.source, Some(&short(&p.sku)), url);
        }
        out.datasheet_url = Some(p.datasheet_url.clone())
            .filter(|u| !u.is_empty() && u.len() <= pcbcraft_doc::MAX_SOURCING_URL);
        // A time outside the record's range is left off.
        let mut dated = out.clone();
        dated.retrieved_at = Some(p.retrieved_at);
        if dated.validate().is_ok() {
            out = dated;
        }
        out
    }
}

impl App {
    /// Open the dialog for one distributor row, to place at `at`.
    pub(crate) fn distributor_place_open(
        &mut self,
        ctx: &egui::Context,
        part: PartResult,
        target: &str,
        at: Point,
        sheet: Option<Id>,
    ) {
        self.clear_part_service_pick();
        let mut draft = Box::new(Draft::new(part, target, at, sheet));
        draft.project_found = found_in(
            &draft.wanted,
            &self.project.library.symbols,
            &self.project.library.footprints,
        );
        draft.settle();
        let wanted = draft.wanted.clone();
        let roots = self.dock.roots.clone();
        let config = self.user_config();
        draft.library_search = Some(spawn_read(ctx, move || {
            let found = match roots {
                Some(roots) => pcbcraft_engine::library::match_part_over(&config, roots, &wanted),
                None => pcbcraft_engine::library::match_part(&config, &wanted),
            }?;
            serde_json::to_value(found).map_err(|e| e.to_string())
        }));
        // A server the person runs may name the symbol and footprint of this part.
        self.distributor_place_read_names(ctx, &mut draft);
        if let Some(source) = self.distributor_place_source() {
            draft.online_search = Some(search_open(ctx, source, draft.wanted.clone()));
        }
        if let Some(saved) = self
            .part_draft
            .find(&draft.part.manufacturer, &draft.part.mpn)
        {
            draft.use_drafted(saved.made.clone());
        }
        draft.shared = self.shared_ask(
            ctx,
            &draft.part.manufacturer,
            &draft.part.mpn,
            draft.package_text(),
        );
        self.distributor_place.draft = Some(draft);
    }

    /// Ask the part's server for its symbol and footprint names. A null answer means the
    /// web app's page has sent a request that has no reply yet.
    fn distributor_place_read_names(&self, ctx: &egui::Context, draft: &mut Draft) {
        let (Some(source), Some(route)) = (
            self.distributor_source(&draft.part.source),
            self.distributor_route(),
        ) else {
            return;
        };
        let mpn = draft.part.mpn.clone();
        draft.server_names_waiting = false;
        draft.server_names = Some(spawn_read(ctx, move || {
            let before = route.pending_served();
            let names = source.attributes(&mpn);
            if route.pending_served() != before {
                return Ok(Value::Null);
            }
            serde_json::to_value(names).map_err(|e| e.to_string())
        }));
    }

    /// Pick the part just made from its datasheet in the open dialog.
    pub(crate) fn distributor_place_drafted(&mut self, saved: &crate::part_draft::Saved) {
        if let Some(draft) = &mut self.distributor_place.draft {
            draft.use_drafted(saved.made.clone());
        }
    }

    /// The open library, when it is switched on.
    fn distributor_place_source(&self) -> Option<Arc<OpenLibrarySource>> {
        self.part_sources.open().filter(|_| !self.dock.hide_online)
    }

    /// Take in the open library's names and fetched files.
    fn distributor_place_poll_open(&mut self, ctx: &egui::Context, draft: &mut Draft) {
        if let Some(rx) = &draft.online_search {
            match rx.try_recv() {
                Ok(Ok(value)) => {
                    let online = open_search_take(value).unwrap_or_default();
                    draft.online = Some(online);
                    draft.online_search = None;
                }
                Ok(Err(why)) if why.contains("still answering") && draft.asks < MAX_ASKS => {
                    // The browser has no worker to wait on, so ask again shortly.
                    let now = ctx.input(|i| i.time);
                    if draft.ask_after <= 0.0 {
                        draft.ask_after = now + ASK_AGAIN;
                    } else if now >= draft.ask_after
                        && let Some(source) = self.distributor_place_source()
                    {
                        draft.ask_after = 0.0;
                        draft.asks += 1;
                        draft.online_search = Some(search_open(ctx, source, draft.wanted.clone()));
                        return;
                    } else {
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                        return;
                    }
                    // Keep the answer's place until it is time to ask.
                    let (tx, rx) = std::sync::mpsc::channel();
                    let _ = tx.send(Err(why));
                    draft.online_search = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Ok(Err(why)) => {
                    draft.note = why;
                    draft.online_search = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => draft.online_search = None,
            }
        }
        if let Some((rx, sku)) = &draft.fetching {
            match rx.try_recv() {
                Ok(Ok(params)) => {
                    let footprint_only = sku.starts_with(FOOTPRINT_SKU_PREFIX);
                    draft.fetching = None;
                    draft.take_fetched(&params, footprint_only);
                }
                Ok(Err(why)) => {
                    draft.note = why;
                    draft.fetching = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => draft.fetching = None,
            }
        }
    }

    /// Look for an installed footprint by the typed name.
    fn distributor_place_find_footprint(&mut self, ctx: &egui::Context) {
        let roots = self.dock.roots.clone();
        let config = self.user_config();
        let Some(draft) = self.distributor_place.draft.as_mut() else {
            return;
        };
        let name = draft.installed_name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        draft.note.clear();
        draft.footprint_search = Some(spawn_read(ctx, move || {
            let found = match roots {
                Some(roots) => {
                    pcbcraft_engine::library::resolve_footprint_over(&config, roots, &name)
                }
                None => pcbcraft_engine::library::resolve_footprint(&config, &name),
            }?;
            serde_json::to_value(found).map_err(|e| e.to_string())
        }));
    }

    /// Take in what the installed library searches found.
    fn distributor_place_poll(ctx: &egui::Context, draft: &mut Draft) {
        if let Some(rx) = &draft.library_search {
            match rx.try_recv() {
                Ok(found) => {
                    draft.installed_found = found
                        .ok()
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_default();
                    draft.library_search = None;
                    draft.settle();
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => draft.library_search = None,
            }
        }
        if let Some(rx) = &draft.server_names {
            match rx.try_recv() {
                Ok(Ok(Value::Null)) => {
                    draft.server_names = None;
                    draft.server_names_waiting = true;
                    ctx.request_repaint();
                }
                Ok(found) => {
                    let names: std::collections::BTreeMap<String, String> = found
                        .ok()
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_default();
                    // Names are written as library:name; the name alone is searched for.
                    let short = |key: &str| {
                        names
                            .get(key)
                            .map(|n| n.rsplit(':').next().unwrap_or(n).to_owned())
                    };
                    if let Some(footprint) = short("Footprint") {
                        draft.note = t!(
                            "library.place.server_names",
                            symbol = short("Symbol").unwrap_or_default(),
                            footprint = footprint
                        );
                        draft.installed_name = footprint;
                    }
                    draft.server_names = None;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => draft.server_names = None,
            }
        }
        if let Some(rx) = &draft.footprint_search {
            match rx.try_recv() {
                Ok(found) => {
                    match found.and_then(|v| {
                        serde_json::from_value::<FootprintDefinition>(v).map_err(|e| e.to_string())
                    }) {
                        Ok(footprint) => {
                            draft.footprint = FootPick::Installed(footprint.name.clone());
                            draft.touched_footprint = true;
                            draft
                                .installed_footprints
                                .retain(|f| f.name != footprint.name);
                            draft.installed_footprints.push(footprint);
                            draft.checked = false;
                        }
                        Err(why) => draft.note = why,
                    }
                    draft.footprint_search = None;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => draft.footprint_search = None,
            }
        }
    }

    /// Draw the dialog while it is open.
    pub(crate) fn distributor_place_window(&mut self, ctx: &egui::Context) {
        // These windows sit alone; this one comes back when they close.
        if self.import_window_open() || self.part_draft.open.is_some() {
            return;
        }
        let Some(mut draft) = self.distributor_place.draft.take() else {
            return;
        };
        Self::distributor_place_poll(ctx, &mut draft);
        if draft.server_names_waiting {
            if self.distributor_route().is_some_and(|r| r.waiting() == 0) {
                self.distributor_place_read_names(ctx, &mut draft);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let (maker, mpn) = (draft.part.manufacturer.clone(), draft.part.mpn.clone());
        if self.shared_poll(ctx, &mut draft.shared, &maker, &mpn) {
            draft.use_shared();
        }
        let own = self.part_draft.find(&maker, &mpn).cloned();
        self.distributor_place_poll_open(ctx, &mut draft);
        let title = t!("library.place.title", mpn = draft.part.mpn);
        let cancel = (t!("library.place.cancel"), t!("library.place.cancel.tip"));
        let place = (t!("library.place.place"), t!("library.place.place.tip"));
        let import = (t!("library.place.import"), t!("library.place.import.tip"));
        let spec = Dialog {
            id: "distributor-place",
            title: &title,
            width: WIDTH.min(ctx.content_rect().width() - 24.0),
            tabs: &[],
            note: None,
            cancel: Some((&cancel.0, &cancel.1)),
            primary: (&place.0, &place.1),
        };
        let blocked = draft.ready(&self.project).err();
        let mut find = false;
        let mut pressed = Row::None;
        let mut tab = 0;
        let (outcome, import_pressed) = dialog::show_with_extra(
            ctx,
            &spec,
            &mut tab,
            Some((&import.0, &import.1)),
            false,
            |ui, _| {
                pressed = draft_row(ui, own.is_some());
                find = self.distributor_place_body(ui, &mut draft, blocked.as_deref());
            },
        );
        let mut keep = true;
        match outcome {
            Outcome::Primary => keep = !self.distributor_place_run(&mut draft),
            Outcome::Cancel => keep = false,
            Outcome::Open => {}
        }
        if !keep {
            self.clear_part_service_pick();
        }
        if keep {
            match (pressed, &own) {
                (Row::Make, _) => self.part_draft_open(ctx, &draft.part),
                (Row::Share, Some(own)) => self.shared_export(own, &draft.package_text()),
                _ => {}
            }
            self.distributor_place.draft = Some(draft);
            if import_pressed {
                self.open_dialog(Mode::Import, None, None, Vec::new());
            }
            if find {
                self.distributor_place_find_footprint(ctx);
            }
        }
    }

    /// Place the part. True when it is on the drawing.
    pub(crate) fn distributor_place_run(&mut self, draft: &mut Draft) -> bool {
        let (symbol, footprint) = match draft.ready(&self.project) {
            Ok(found) => found,
            Err(why) => {
                draft.error = why;
                return false;
            }
        };
        let board = draft.target == "board";
        let mut params = crate::library_dock::with_sheet(
            json!({
                "symbol": symbol,
                "target": if board { "layout" } else { "schematic" },
                "position": draft.at,
                "value": short(draft.value.trim()),
                "sourcing": draft.sourcing(),
                "on_conflict": "keep_both",
            }),
            draft.sheet,
        );
        let used = [
            Some(
                params["symbol"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            ),
            footprint.as_ref().map(|f| f.name.clone()),
        ];
        let notices: BTreeSet<&String> = draft
            .notices
            .iter()
            .filter(|(name, _)| used.iter().flatten().any(|u| u == name))
            .flat_map(|(_, notices)| notices)
            .collect();
        if !notices.is_empty() {
            params["notices"] = json!(notices);
        }
        if let Some(footprint) = footprint {
            params["footprint"] = json!(footprint);
        }
        if draft.symbol == SymbolPick::Drafted
            && draft.footprint == FootPick::Drafted
            && let Some(made) = &draft.drafted
        {
            params["part"] = json!(made.part);
        }
        let mut fields = Vec::new();
        if let Some(price) = price_text(&draft.part) {
            fields.push(json!({"key": "Price", "value": price}));
        }
        if draft.footprint == FootPick::Drafted
            && let Some(made) = draft.drafted.as_ref().filter(|d| !d.body.is_empty())
        {
            // The 3D view and the exports read the body from this field.
            fields.push(json!({"key": "body", "value": made.body}));
        }
        if !fields.is_empty() {
            params["fields"] = json!(fields);
        }
        let revision_before = self.revision;
        let before = self.project.components.len();
        self.run("library.place_online", params);
        if self.project.components.len() == before {
            draft.error = self.message.clone();
            return false;
        }
        if let Some(placed) = self.project.components.last() {
            let (id, reference) = (placed.id, placed.reference.clone());
            let circuit = draft
                .circuit
                .as_ref()
                .filter(|_| draft.offers_circuit())
                .and_then(|offer| offer.params(id));
            let mut around = 0;
            let mut trouble = None;
            if let Some(params) = circuit {
                let before_support = self.project.components.len();
                self.run("library.add_circuit", params);
                around = self.project.components.len().saturating_sub(before_support);
                trouble = (around == 0).then(|| self.message.clone());
                if around > 0
                    && let Ok(mut session) = self.session.lock()
                {
                    let count = session.revision.saturating_sub(revision_before) as usize;
                    session.squash_last_undo(count);
                }
            }
            self.selected = Some(id);
            self.selected_unit = 1;
            self.message = match (trouble, around) {
                // The chip is on the drawing either way, so the reason goes with that news.
                (Some(why), _) => t!("library.circuit.failed", reference = reference, why = why),
                (None, 0) => t!(
                    "library.place.done",
                    reference = reference,
                    mpn = draft.part.mpn
                ),
                (None, count) => t!("library.circuit.done", reference = reference, count = count),
            };
        }
        self.dock_after_place(&draft.target);
        true
    }

    /// The dialog's rows. True when Find was pressed.
    fn distributor_place_body(
        &mut self,
        ui: &mut egui::Ui,
        draft: &mut Draft,
        blocked: Option<&str>,
    ) -> bool {
        let muted = self.muted();
        let small = |ui: &mut egui::Ui, text: String| {
            ui.add(egui::Label::new(crate::fonts::caption(text).color(muted)).wrap());
        };
        let before = (draft.symbol.clone(), draft.footprint.clone(), draft.order);
        let part = &draft.part;
        ui.add(egui::Label::new(part.description.clone()).wrap());
        let mut facts = vec![part.manufacturer.clone(), part.mpn.clone()];
        if !part.sku.is_empty() {
            facts.push(t!(
                "library.place.their_number",
                source = part.source,
                number = part.sku
            ));
        }
        facts.extend(price_text(part));
        facts.retain(|f| !f.is_empty());
        small(ui, facts.join(" \u{b7} "));
        let s = &draft.suggestion;
        let matched: Vec<String> = [
            s.shape.map(shape_text),
            s.package.as_ref().map(|p| p.label()),
            s.pins.map(|n| t!("library.dock.pins", count = n)),
        ]
        .into_iter()
        .flatten()
        .collect();
        if matched.is_empty() {
            small(ui, t!("library.place.nothing_matched"));
        } else {
            small(ui, t!("library.place.matched", what = matched.join(", ")));
        }
        crate::shared_library::answer_ui(ui, &draft.shared, draft.circuit.as_ref(), muted);
        ui.add_space(8.0);

        ui.label(t!("library.place.symbol"));
        let drafted = match (draft.shared_part(), &draft.shared.answer) {
            (Some(_), Some(answer)) => crate::shared_library::pick_label(answer),
            _ => t!("library.place.drafted"),
        };
        let mut symbols: Vec<(SymbolPick, String)> =
            vec![(SymbolPick::Choose, t!("library.place.symbol.choose"))];
        if draft.drafted.is_some() {
            symbols.push((SymbolPick::Drafted, drafted.clone()));
        }
        // Matches first, so they are seen before the plain shapes.
        symbols.extend(draft.installed_symbols.iter().map(|s| {
            let included = draft.included.symbols.iter().any(|i| i.name == s.name);
            (
                SymbolPick::Installed(s.name.clone()),
                if included {
                    t!("library.place.included", name = s.name)
                } else {
                    t!("library.place.installed", name = s.name)
                },
            )
        }));
        symbols.extend(
            PartShape::ALL
                .iter()
                .map(|s| (SymbolPick::Shape(*s), shape_text(*s))),
        );
        symbols.extend(self.project.library.symbols.iter().map(|s| {
            (
                SymbolPick::Project(s.name.clone()),
                t!("library.place.from_project", name = s.name),
            )
        }));
        choose(
            ui,
            "distributor-symbol",
            &symbols,
            &mut draft.symbol,
            &t!("library.place.symbol"),
            &t!("library.place.symbol.tip"),
        );

        if let SymbolPick::Shape(shape) = draft.symbol {
            if !shape.pin_orders().is_empty() {
                let mut orders: Vec<(usize, String)> = vec![(0, t!("library.place.order.choose"))];
                orders.extend(shape.pin_orders().iter().enumerate().map(|(i, names)| {
                    let text = names
                        .iter()
                        .enumerate()
                        .map(|(pad, name)| format!("{} = {name}", pad + 1))
                        .collect::<Vec<_>>()
                        .join(", ");
                    (i + 1, text)
                }));
                ui.label(t!("library.place.order"));
                choose(
                    ui,
                    "distributor-order",
                    &orders,
                    &mut draft.order,
                    &t!("library.place.order"),
                    &t!("library.place.order.tip"),
                );
            }
            if shape.fixed_pins().is_none() {
                ui.horizontal(|ui| {
                    ui.label(t!("library.place.pins"));
                    ui.add(egui::DragValue::new(&mut draft.pins).range(0..=256))
                        .named(&t!("library.place.pins"))
                        .on_hover_text(t!("library.place.pins.tip"));
                });
            }
        }

        ui.add_space(4.0);
        ui.label(t!("library.place.footprint"));
        let mut feet: Vec<(FootPick, String)> = Vec::new();
        if draft.footprint == FootPick::Choose {
            feet.push((FootPick::Choose, t!("library.place.footprint.choose")));
        }
        if draft.drafted.is_some() {
            feet.push((FootPick::Drafted, drafted));
        }
        if let (Some(f), Some(answer)) = (draft.shared_footprint(), &draft.shared.answer) {
            feet.push((
                FootPick::Shared,
                format!("{}: {}", crate::shared_library::pick_label(answer), f.name),
            ));
        }
        feet.extend(draft.installed_footprints.iter().map(|f| {
            let included = draft.included.footprints.iter().any(|i| i.name == f.name);
            (
                FootPick::Installed(f.name.clone()),
                if included {
                    t!("library.place.included", name = f.name)
                } else {
                    t!("library.place.installed", name = f.name)
                },
            )
        }));
        if let Some(f) = &draft.matched {
            feet.push((
                FootPick::Matched,
                t!("library.place.footprint.matched", name = f.name),
            ));
        }
        feet.extend(self.project.library.footprints.iter().map(|f| {
            (
                FootPick::Project(f.name.clone()),
                t!("library.place.from_project", name = f.name),
            )
        }));
        feet.push((FootPick::Make, t!("library.place.footprint.make")));
        if draft.target != "board" {
            feet.push((FootPick::Without, t!("library.place.footprint.without")));
        }
        choose(
            ui,
            "distributor-footprint",
            &feet,
            &mut draft.footprint,
            &t!("library.place.footprint"),
            &t!("library.place.footprint.tip"),
        );
        if draft.footprint == FootPick::Make {
            make_footprint(ui, &mut draft.wizard, self.project.unit.as_str());
        }
        self.distributor_place_open_rows(ui, draft);
        let catalogue = pcbcraft_library::lcsc_drawings::catalogue_page_for_row(
            &draft.part.source,
            &draft.part.sku,
            &draft.part.product_url,
        );
        crate::part_service_ui::links(
            ui,
            &draft.part.mpn,
            muted,
            &mut self.dock.part_service_pick,
            catalogue.as_deref(),
        );
        let mut find = false;
        ui.horizontal(|ui| {
            let field = ui
                .add(
                    crate::targets::text_field(&mut draft.installed_name)
                        .hint_text(t!("library.place.find.hint"))
                        .desired_width(LIST_WIDTH - 80.0),
                )
                .named(&t!("library.place.find.hint"))
                .on_hover_text(t!("library.place.find.tip"));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            find = ui
                .button(t!("library.place.find"))
                .on_hover_text(t!("library.place.find.tip"))
                .clicked()
                || enter;
        });
        if !draft.note.is_empty() {
            small(ui, draft.note.clone());
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(t!("library.place.value"));
            ui.add(crate::targets::text_field(&mut draft.value).desired_width(200.0))
                .named(&t!("library.place.value"))
                .on_hover_text(t!("library.place.value.tip"));
        });

        draft.touched_symbol |= before.0 != draft.symbol;
        draft.touched_footprint |= before.1 != draft.footprint;
        if draft.offers_circuit()
            && let Some(offer) = &mut draft.circuit
        {
            offer.ui(ui);
        }
        if before != (draft.symbol.clone(), draft.footprint.clone(), draft.order) {
            draft.checked = false;
            draft.error.clear();
        }
        if draft.needs_check() {
            ui.add_space(6.0);
            ui.add(egui::Label::new(t!("library.place.unknown_pinout")).wrap());
            ui.checkbox(&mut draft.checked, t!("library.place.checked"))
                .on_hover_text(t!("library.place.checked.tip"));
        }
        if let Some(why) = blocked {
            ui.add_space(6.0);
            small(ui, why.to_owned());
        }
        if !draft.error.is_empty() && Some(draft.error.as_str()) != blocked {
            let red = crate::theme::tokens(ui.ctx()).red;
            ui.label(crate::fonts::text(crate::fonts::Role::Body, &draft.error).color(red));
        }
        find
    }
}

impl App {
    /// What the open library holds for the part, one button per file.
    fn distributor_place_open_rows(&mut self, ui: &mut egui::Ui, draft: &mut Draft) {
        let muted = self.muted();
        let small = |ui: &mut egui::Ui, text: String| {
            ui.add(egui::Label::new(crate::fonts::caption(text).color(muted)).wrap());
        };
        ui.add_space(4.0);
        let Some(source) = self.distributor_place_source() else {
            small(ui, t!("library.place.open.off"));
            if ui
                .button(t!("library.place.open.on"))
                .on_hover_text(t!("library.place.open.on.tip"))
                .clicked()
            {
                self.dock.hide_online = false;
                if self.part_sources.open().is_none() {
                    self.use_open_source(Box::new(crate::sources::CacheOnly), None);
                }
                if let Some(source) = self.distributor_place_source() {
                    draft.online_search = Some(search_open(ui.ctx(), source, draft.wanted.clone()));
                }
            }
            return;
        };
        if draft.fetching.is_some() {
            small(ui, t!("library.place.open.fetching"));
            return;
        }
        let Some((symbols, footprints)) = &draft.online else {
            if draft.online_search.is_some() {
                small(ui, t!("library.place.open.looking"));
            }
            return;
        };
        let mut offered: Vec<(String, String)> = symbols
            .candidates
            .iter()
            .take(OFFERED)
            .map(|c| {
                let path = format!("{}/{}", c.library, c.name);
                (path.clone(), path)
            })
            .collect();
        // A certain local footprint needs no other.
        if !draft.found().iter().any(|f| f.footprint_confident) {
            offered.extend(footprints.candidates.iter().take(OFFERED).map(|c| {
                let path = format!("{}/{}", c.library, c.name);
                (path.clone(), format!("{FOOTPRINT_SKU_PREFIX}{path}"))
            }));
        }
        if offered.is_empty() {
            small(ui, t!("library.place.open.nothing"));
            return;
        }
        small(ui, t!("library.place.open.holds"));
        let mut wanted = None;
        ui.horizontal_wrapped(|ui| {
            for (path, sku) in &offered {
                let text = if sku.starts_with(FOOTPRINT_SKU_PREFIX) {
                    t!("library.place.open.get_footprint", name = path)
                } else {
                    t!("library.place.open.get_part", name = path)
                };
                if ui
                    .button(text)
                    .on_hover_text(t!("library.place.open.get.tip"))
                    .clicked()
                {
                    wanted = Some(sku.clone());
                }
            }
        });
        if let Some(sku) = wanted {
            let fetch_3d = self.preferences.fetch_open_library_3d;
            let asked = sku.clone();
            draft.note.clear();
            draft.fetching = Some((
                spawn_read(ui.ctx(), move || {
                    import_open(source.as_ref(), &asked, fetch_3d)
                }),
                sku,
            ));
        }
    }
}

impl Draft {
    /// Put a fetched part among the choices and pick it.
    fn take_fetched(&mut self, params: &Value, footprint_only: bool) {
        let notices: Vec<String> =
            serde_json::from_value(params["notices"].clone()).unwrap_or_default();
        let symbol: Option<SymbolDefinition> =
            serde_json::from_value(params["symbol"].clone()).ok();
        let footprint: Option<FootprintDefinition> =
            serde_json::from_value(params["footprint"].clone()).ok();
        // A footprint alone comes with a stand-in symbol, which is not offered.
        if !footprint_only && let Some(symbol) = symbol {
            self.notices.push((symbol.name.clone(), notices.clone()));
            self.installed_symbols.retain(|s| s.name != symbol.name);
            self.symbol = SymbolPick::Installed(symbol.name.clone());
            self.touched_symbol = true;
            self.installed_symbols.insert(0, symbol);
        }
        if let Some(footprint) = footprint {
            self.notices.push((footprint.name.clone(), notices));
            self.installed_footprints
                .retain(|f| f.name != footprint.name);
            self.footprint = FootPick::Installed(footprint.name.clone());
            self.touched_footprint = true;
            self.installed_footprints.insert(0, footprint);
        }
        self.checked = false;
        self.error.clear();
    }
}

/// The button that was pressed in the row above the picks.
enum Row {
    None,
    /// Open the datasheet window.
    Make,
    /// Write the person's own part for a shared library.
    Share,
}

/// The row that leads to the datasheet window, and for a part of the person's own to sharing it.
fn draft_row(ui: &mut egui::Ui, own: bool) -> Row {
    let mut pressed = Row::None;
    ui.horizontal_wrapped(|ui| {
        let label = if own {
            t!("library.place.redraft")
        } else {
            t!("library.place.from_sheet")
        };
        if ui
            .button(label)
            .on_hover_text(t!("library.place.from_sheet.tip"))
            .clicked()
        {
            pressed = Row::Make;
        }
        if own
            && ui
                .button(t!("library.shared.save"))
                .on_hover_text(t!("library.shared.save.tip"))
                .clicked()
        {
            pressed = Row::Share;
        }
    });
    ui.add_space(6.0);
    pressed
}

/// JSON the open-library worker sends to the UI thread.
fn open_search_reply(symbols: Ranking, footprints: Ranking) -> Result<Value, String> {
    serde_json::to_value((symbols, footprints)).map_err(|e| e.to_string())
}

/// Read rankings from a worker reply.
fn open_search_take(value: Value) -> Option<(Ranking, Ranking)> {
    serde_json::from_value(value).ok()
}

/// List the open library's matching names off the frame.
fn search_open(ctx: &egui::Context, source: Arc<OpenLibrarySource>, wanted: Wanted) -> Reply {
    spawn_read(ctx, move || {
        let (symbols, footprints) = source.match_part(&wanted).map_err(|e| e.to_string())?;
        open_search_reply(symbols, footprints)
    })
}

/// A drop-down over `(value, label)` pairs that keeps `picked` by value.
fn choose<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    salt: &str,
    options: &[(T, String)],
    picked: &mut T,
    name: &str,
    tip: &str,
) {
    let labels: Vec<&str> = options.iter().map(|(_, l)| l.as_str()).collect();
    let mut at = options.iter().position(|(v, _)| v == picked).unwrap_or(0);
    select(ui, salt, &mut at, &labels, name, tip, LIST_WIDTH);
    if let Some((value, _)) = options.get(at) {
        *picked = value.clone();
    }
}

/// The numbers a footprint is made from, and why they do not work yet.
fn make_footprint(ui: &mut egui::Ui, w: &mut Wizard, project_unit: &str) {
    let families: Vec<(&str, String)> = FAMILIES
        .iter()
        .map(|(id, label)| (*id, (*label).to_owned()))
        .collect();
    choose(
        ui,
        "distributor-family",
        &families,
        &mut w.family,
        &t!("a11y.package_family"),
        &t!("library.place.family.tip"),
    );
    ui.horizontal_wrapped(|ui| {
        let number = |ui: &mut egui::Ui, label: String, value: &mut f64| {
            ui.label(&label);
            crate::number_entry::length_mm_drag(ui, value, project_unit, 3, |d| {
                d.speed(pcbcraft_text::length_mm_to_project(0.05, project_unit))
                    .range(pcbcraft_text::length_mm_range(0.0, 200.0, project_unit))
            })
            .named(&label)
            .on_hover_text(t!("library.place.number.tip"));
        };
        number(ui, t!("library.place.pitch"), &mut w.pitch);
        number(ui, t!("library.place.body_length"), &mut w.body_length);
        number(ui, t!("library.place.body_width"), &mut w.body_width);
        let pins = t!("library.place.pins");
        ui.label(&pins);
        ui.add(egui::DragValue::new(&mut w.pin_count).range(1..=256))
            .named(&pins)
            .on_hover_text(t!("library.place.pins.tip"));
    });
    if let Err(why) = w.build() {
        ui.add(egui::Label::new(crate::fonts::caption(why)).wrap());
    }
}

#[cfg(test)]
mod open_search_wire {
    use super::{open_search_reply, open_search_take};
    use pcbcraft_library::part_match::{CONFIDENT, Ranking, Wanted, rank_symbols};

    #[test]
    fn worker_reply_keeps_scores_and_confidence() -> Result<(), String> {
        let wanted = Wanted {
            mpn: "STM32F103C8T6".into(),
            package: None,
            shape: None,
        };
        let symbols = rank_symbols(&wanted, [("MCU_ST_STM32F1", "STM32F103C8T6")]);
        let footprints = Ranking::default();
        let top = symbols
            .candidates
            .first()
            .ok_or("expected a symbol candidate")?;
        if top.score < CONFIDENT {
            return Err("the symbol should rank as a confident match".into());
        }
        if !symbols.confident {
            return Err("confidence should be set before the wire".into());
        }
        let value = open_search_reply(symbols.clone(), footprints.clone())?;
        let (back_symbols, back_footprints) =
            open_search_take(value).ok_or_else(|| "reply did not decode".to_owned())?;
        if back_symbols != symbols {
            return Err("symbol ranking changed across the wire".into());
        }
        if back_footprints != footprints {
            return Err("footprint ranking changed across the wire".into());
        }
        Ok(())
    }
}
