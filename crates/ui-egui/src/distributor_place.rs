//! The "Place a distributor part" dialog. A distributor row has words and
//! prices and no drawing, so picking one opens this: what was matched, a
//! symbol and a footprint the person can change, and the part's numbers,
//! which go onto the placed part.
//!
//! # Rules
//! - Nothing is placed until Place is pressed.
//! - A pin order has no default. A shape whose pins differ between makers
//!   needs the person's tick before it is placed.
//! - Placing runs `library.place_online` once, so one undo takes it back.
//! - Installed libraries are read on a worker.
//!
//! # Dependencies
//! - crates/library/src/distributor_place.rs (matching and symbols)
//! - crates/engine/src/online.rs
//! - crates/ui-egui/src/footprint_wizard.rs (`Wizard`, for a footprint made here)
use super::*;
use crate::a11y::Named;
use crate::file_dialogs::Mode;
use crate::footprint_wizard::{FAMILIES, Wizard};
use crate::library_dock::spawn_read;
use crate::ui_kit::dialog::{self, Dialog, Outcome};
use crate::ui_kit::select::select;
use pcbcraft_library::distributor_place::{
    PartShape, Suggestion, pad_numbers, place_name, place_symbol, suggest,
};
use pcbcraft_library::sources::PartResult;
use pcbcraft_library::{FootprintDefinition, SymbolDefinition};
use std::collections::BTreeSet;
use std::sync::mpsc::Receiver;

type Reply = Receiver<Result<Value, String>>;

/// Width of the dialog in points.
const WIDTH: f32 = 520.0;
/// Width of the drop-down lists.
const LIST_WIDTH: f32 = 360.0;
/// Longest text the engine keeps for a description.
const TEXT_BYTES: usize = 256;

/// Which symbol the person has picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum SymbolPick {
    /// Nothing matched and nothing is picked yet.
    #[default]
    Choose,
    Shape(PartShape),
    Project(String),
    Installed(String),
}

/// Which footprint the person has picked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FootPick {
    /// The one made from the package the source names.
    Matched,
    Project(String),
    Installed(String),
    /// Made here from typed numbers.
    Make,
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
    installed_name: String,
    pub(crate) installed_symbols: Vec<SymbolDefinition>,
    pub(crate) installed_footprints: Vec<FootprintDefinition>,
    symbol_search: Option<Reply>,
    footprint_search: Option<Reply>,
    note: String,
    error: String,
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
        let symbol = suggestion
            .shape
            .map_or(SymbolPick::Choose, SymbolPick::Shape);
        let footprint = match (&matched, target) {
            (Some(_), _) => FootPick::Matched,
            (None, "board") => FootPick::Make,
            (None, _) => FootPick::Without,
        };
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
        Self {
            part,
            target: target.to_owned(),
            at,
            sheet,
            suggestion,
            matched,
            symbol,
            footprint,
            order: 0,
            pins,
            checked: false,
            value,
            wizard,
            installed_name: String::new(),
            installed_symbols: Vec::new(),
            installed_footprints: Vec::new(),
            symbol_search: None,
            footprint_search: None,
            note: String::new(),
            error: String::new(),
        }
    }

    /// The picked footprint, `None` for a symbol alone.
    fn footprint(
        &self,
        project: &pcbcraft_doc::Project,
    ) -> Result<Option<FootprintDefinition>, String> {
        Ok(match &self.footprint {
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
            FootPick::Without => None,
        })
    }

    /// True when the person must tick that they compared the pins.
    fn needs_check(&self) -> bool {
        match &self.symbol {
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
        let mut draft = Box::new(Draft::new(part, target, at, sheet));
        let mpn = draft.part.mpn.clone();
        let project = self.project.clone();
        let roots = self.dock.roots.clone();
        let config = self.user_config();
        draft.symbol_search = Some(spawn_read(ctx, move || {
            let args = json!({"filter": {"sources": ["installed"], "text": mpn}, "limit": 20});
            let listed = match roots {
                Some(roots) => {
                    pcbcraft_engine::library::list_over(&config, &args, Some(&project), roots)
                }
                None => pcbcraft_engine::library::list_with_project(&config, &args, Some(&project)),
            }?;
            let found: Vec<Value> = listed["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|i| {
                    i["source_ref"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(&mpn))
                })
                .filter_map(|i| {
                    pcbcraft_engine::library::read_tool(
                        &config,
                        "library.inspect_symbol",
                        &json!({"path": i["source_id"], "name": i["source_ref"]}),
                    )
                    .ok()
                    .and_then(|v| v.get("definition").cloned())
                })
                .collect();
            Ok(Value::Array(found))
        }));
        self.distributor_place.draft = Some(draft);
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
        if let Some(rx) = &draft.symbol_search {
            match rx.try_recv() {
                Ok(found) => {
                    draft.installed_symbols = found
                        .ok()
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_default();
                    draft.symbol_search = None;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => draft.symbol_search = None,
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
        // The Import window sits alone; this one comes back when it closes.
        if self.import_window_open() {
            return;
        }
        let Some(mut draft) = self.distributor_place.draft.take() else {
            return;
        };
        Self::distributor_place_poll(ctx, &mut draft);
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
        let mut tab = 0;
        let (outcome, import_pressed) = dialog::show_with_extra(
            ctx,
            &spec,
            &mut tab,
            Some((&import.0, &import.1)),
            false,
            |ui, _| find = self.distributor_place_body(ui, &mut draft, blocked.as_deref()),
        );
        let mut keep = true;
        match outcome {
            Outcome::Primary => keep = !self.distributor_place_run(&mut draft),
            Outcome::Cancel => keep = false,
            Outcome::Open => {}
        }
        if keep {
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
        if let Some(footprint) = footprint {
            params["footprint"] = json!(footprint);
        }
        if let Some(price) = price_text(&draft.part) {
            params["fields"] = json!([{"key": "Price", "value": price}]);
        }
        let before = self.project.components.len();
        self.run("library.place_online", params);
        if self.project.components.len() == before {
            draft.error = self.message.clone();
            return false;
        }
        if let Some(placed) = self.project.components.last() {
            let (id, reference) = (placed.id, placed.reference.clone());
            self.selected = Some(id);
            self.selected_unit = 1;
            self.message = t!(
                "library.place.done",
                reference = reference,
                mpn = draft.part.mpn
            );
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
        ui.add_space(8.0);

        ui.label(t!("library.place.symbol"));
        let mut symbols: Vec<(SymbolPick, String)> =
            vec![(SymbolPick::Choose, t!("library.place.symbol.choose"))];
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
        symbols.extend(draft.installed_symbols.iter().map(|s| {
            (
                SymbolPick::Installed(s.name.clone()),
                t!("library.place.installed", name = s.name),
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
        feet.extend(draft.installed_footprints.iter().map(|f| {
            (
                FootPick::Installed(f.name.clone()),
                t!("library.place.installed", name = f.name),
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
            make_footprint(ui, &mut draft.wizard);
        }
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
fn make_footprint(ui: &mut egui::Ui, w: &mut Wizard) {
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
            ui.add(
                egui::DragValue::new(value)
                    .speed(0.05)
                    .range(0.0..=200.0)
                    .suffix(" mm"),
            )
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
