//! Help Reference panel: glossary search and read-only calculators.
//!
//! # Rules
//! - Glossary data comes from `help.glossary` and `help.term` through `App::run_and_keep`.
//! - Calculator metadata and numeric results come from `pcbcraft_calc`.
//!
//! # Dependencies
//! - crates/ui-egui/src/help_reference_calc.rs
//! - crates/engine/src/lib.rs
//! - `help.glossary`
//! - crates/engine/src/lib.rs
//! - `help.term`

use crate::a11y::Named;
use crate::help_reference_calc::{evaluate, seed_inputs};
use crate::targets::{TapButton, text_field};
use pcbcraft_calc::meta;
use pcbcraft_text::t;
use serde_json::Value;
use std::collections::BTreeMap;

/// Which screen of the panel is active.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum View {
    #[default]
    Browse,
    Term {
        id: String,
    },
    Calculator {
        id: String,
    },
}

/// One row in the combined browse list for keyboard navigation.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ListKind {
    Term(String),
    Calculator(String),
}

/// Panel state held on [`crate::App`].
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub open: bool,
    pub focus: bool,
    pub query: String,
    pub index: usize,
    pub scroll: bool,
    pub view: View,
    pub hits: Vec<Value>,
    pub footer: String,
    pub term: Value,
    pub calc_inputs: BTreeMap<String, String>,
    pub calc_error: String,
    pub calc_rows: Vec<(String, String)>,
    list: Vec<ListKind>,
    last_query: String,
    browse_loaded: bool,
}

impl State {
    fn rebuild_list(&mut self, calc_filter: &str) {
        self.list.clear();
        for hit in &self.hits {
            if hit["kind"].as_str() == Some("term")
                && let Some(id) = hit["id"].as_str()
            {
                self.list.push(ListKind::Term(id.to_string()));
            }
        }
        let q = calc_filter.to_ascii_lowercase();
        for c in meta::CALCULATORS.iter() {
            if q.is_empty()
                || c.id.contains(&q)
                || c.name.to_ascii_lowercase().contains(&q)
                || c.summary.to_ascii_lowercase().contains(&q)
            {
                self.list.push(ListKind::Calculator(c.id.to_string()));
            }
        }
        if self.index >= self.list.len() {
            self.index = self.list.len().saturating_sub(1);
        }
    }

    #[cfg(test)]
    fn term_hit_count(&self) -> usize {
        self.hits
            .iter()
            .filter(|h| h["kind"].as_str() == Some("term"))
            .count()
    }

    #[cfg(test)]
    fn list_row_count(&self) -> usize {
        self.list.len()
    }
}

fn step_index(current: usize, count: usize, delta: isize) -> usize {
    if count == 0 {
        return 0;
    }
    let next = current as isize + delta;
    if next < 0 {
        count - 1
    } else {
        (next as usize) % count
    }
}

fn group_label(group: &str) -> String {
    let key = format!("help.reference.group.{group}");
    pcbcraft_text::lookup(&key, &[])
}

fn category_label(category: &str) -> String {
    if category.is_empty() {
        return String::new();
    }
    let key = format!("help.reference.category.{category}");
    pcbcraft_text::lookup(&key, &[])
}

fn accuracy_label(accuracy: &str) -> String {
    let word = match accuracy {
        "exact" => t!("help.reference.accuracy.exact"),
        "model" => t!("help.reference.accuracy.model"),
        _ => t!("help.reference.accuracy.estimate"),
    };
    t!("help.reference.accuracy.caption", kind = word.as_str())
}

fn inputs_for_id(state: &State, id: &str) -> BTreeMap<String, String> {
    let prefix = format!("{id}.");
    state
        .calc_inputs
        .iter()
        .filter_map(|(k, v)| {
            k.strip_prefix(&prefix)
                .map(|field| (field.to_string(), v.clone()))
        })
        .collect()
}

fn recompute_calc(state: &mut State, id: &str) {
    let inputs = inputs_for_id(state, id);
    match evaluate(id, &inputs) {
        Ok(rows) => {
            state.calc_error.clear();
            state.calc_rows = rows;
        }
        Err(err) => {
            state.calc_rows.clear();
            state.calc_error = err;
        }
    }
}

impl crate::App {
    /// Toggle the Help Reference panel from the menu or a shortcut.
    pub(crate) fn toggle_help_reference(&mut self, focus: bool) {
        self.help_reference.open = !self.help_reference.open;
        if self.help_reference.open && focus {
            self.help_reference.focus = true;
            self.help_reference.view = View::Browse;
            self.help_reference.index = 0;
        }
    }

    pub(crate) fn refresh_glossary_hits(&mut self) {
        let query = self.help_reference.query.clone();
        let q = query.trim();
        if q.is_empty() {
            if self.help_reference.browse_loaded && self.help_reference.last_query.is_empty() {
                self.help_reference.rebuild_list(&query);
                return;
            }
            let out = self.run_and_keep(
                "help.glossary",
                serde_json::json!({"query": "", "limit": 256}),
            );
            self.help_reference.hits = out["hits"].as_array().cloned().unwrap_or_default();
            if out.is_null() {
                self.help_reference.footer = self.message.clone();
            } else {
                self.help_reference.footer.clear();
            }
            self.help_reference.last_query.clear();
            self.help_reference.browse_loaded = true;
            self.help_reference.index = 0;
            self.help_reference.rebuild_list(&query);
            return;
        }
        self.help_reference.browse_loaded = false;
        let last = self.help_reference.last_query.clone();
        if q == last {
            return;
        }
        let out = self.run_and_keep(
            "help.glossary",
            serde_json::json!({"query": q, "limit": 50}),
        );
        self.help_reference.hits = out["hits"].as_array().cloned().unwrap_or_default();
        if out.is_null() {
            self.help_reference.footer = self.message.clone();
        } else {
            self.help_reference.footer.clear();
        }
        self.help_reference.last_query = q.to_string();
        self.help_reference.index = 0;
        self.help_reference.rebuild_list(&query);
    }

    pub(crate) fn open_term(&mut self, id: &str) {
        let out = self.run_and_keep("help.term", serde_json::json!({"id": id}));
        if out.is_null() {
            self.help_reference.footer = self.message.clone();
            return;
        }
        self.help_reference.term = out;
        self.help_reference.view = View::Term { id: id.to_string() };
        self.help_reference.footer.clear();
    }

    fn open_calculator(&mut self, id: &str) {
        let Some(meta) = meta::calculator(id) else {
            self.help_reference.footer = t!("help.reference.unknown_calculator", id = id);
            return;
        };
        let prefix = format!("{id}.");
        let seeded = self
            .help_reference
            .calc_inputs
            .keys()
            .any(|k| k.starts_with(&prefix));
        if !seeded {
            let seeds = seed_inputs(meta);
            for (k, v) in seeds {
                self.help_reference
                    .calc_inputs
                    .insert(format!("{id}.{k}"), v);
            }
        }
        self.help_reference.view = View::Calculator { id: id.to_string() };
        recompute_calc(&mut self.help_reference, id);
        self.help_reference.footer.clear();
    }

    fn set_calc_field(&mut self, calc_id: &str, field: &str, value: String) {
        self.help_reference
            .calc_inputs
            .insert(format!("{calc_id}.{field}"), value);
        recompute_calc(&mut self.help_reference, calc_id);
    }
}

/// Bottom dock panel for glossary and calculators.
pub(crate) fn render(app: &mut crate::App, ui: &mut egui::Ui) {
    if !app.help_reference.open {
        return;
    }
    egui::Panel::bottom("help-reference")
        .frame(crate::App::dock_frame(ui.style()))
        .resizable(true)
        .default_size(280.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let title = t!("help.reference.title");
            ui.horizontal(|ui| {
                ui.label(crate::fonts::strong(title));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .tap_button(t!("help.reference.close"))
                        .on_hover_text(t!("help.reference.close.tip"))
                        .clicked()
                    {
                        app.help_reference.open = false;
                    }
                });
            });
            if app.help_reference.view == View::Browse {
                render_browse(app, ui);
            } else {
                render_detail(app, ui);
            }
            if !app.help_reference.footer.is_empty() {
                ui.add_space(6.0);
                ui.label(crate::fonts::caption(&app.help_reference.footer).color(app.muted()));
            }
        });
}

fn render_browse(app: &mut crate::App, ui: &mut egui::Ui) {
    let prev = app.help_reference.query.clone();
    ui.label(crate::fonts::caption(t!("help.reference.search_label")).color(app.accent()));
    let row_w = ui.available_width();
    let search = ui
        .add(
            text_field(&mut app.help_reference.query)
                .id(egui::Id::new("help-reference-search"))
                .hint_text(t!("help.reference.search_hint"))
                .desired_width(row_w),
        )
        .named(&t!("help.reference.search_hint"));
    if app.help_reference.focus {
        search.request_focus();
        app.help_reference.focus = false;
    }
    if prev != app.help_reference.query {
        app.help_reference.index = 0;
    }
    app.refresh_glossary_hits();

    let stepped = ui.input(|i| {
        i.key_pressed(egui::Key::ArrowDown) as isize - i.key_pressed(egui::Key::ArrowUp) as isize
    });
    if stepped != 0 {
        app.help_reference.index = step_index(
            app.help_reference.index,
            app.help_reference.list.len(),
            stepped,
        );
        app.help_reference.scroll = true;
        if !search.has_focus() {
            search.request_focus();
        }
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.help_reference.open = false;
        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
    if enter && search.lost_focus() {
        let pick = app
            .help_reference
            .list
            .get(app.help_reference.index)
            .cloned();
        if let Some(row) = pick {
            match row {
                ListKind::Term(id) => app.open_term(&id),
                ListKind::Calculator(id) => app.open_calculator(&id),
            }
        }
    }

    if app.help_reference.query.trim().is_empty() {
        ui.add_space(4.0);
        ui.label(crate::fonts::caption(t!("help.reference.empty_query_prompt")).color(app.muted()));
    }

    egui::ScrollArea::vertical()
        .max_height(220.0)
        .show(ui, |ui| {
            let muted = app.muted();
            let list = app.help_reference.list.clone();
            let list_index = app.help_reference.index;
            let scroll = app.help_reference.scroll;
            let mut by_cat: BTreeMap<String, Vec<(String, String, String)>> = BTreeMap::new();
            for hit in &app.help_reference.hits {
                if hit["kind"].as_str() != Some("term") {
                    continue;
                }
                let cat = hit["category"].as_str().unwrap_or("").to_string();
                let id = hit["id"].as_str().unwrap_or("").to_string();
                let label = hit["term"].as_str().unwrap_or(&id).to_string();
                let short = hit["short"].as_str().unwrap_or("").to_string();
                by_cat.entry(cat).or_default().push((id, label, short));
            }
            if !by_cat.is_empty() {
                egui::CollapsingHeader::new(t!("help.reference.section.terms"))
                    .id_salt("help-reference-terms")
                    .default_open(true)
                    .show(ui, |ui| {
                        for (cat, rows) in &by_cat {
                            let heading = category_label(cat);
                            if !heading.is_empty() {
                                ui.label(crate::fonts::caption(heading).color(muted));
                            }
                            for (row_i, (id, label, short)) in rows.iter().enumerate() {
                                let row_text = t!(
                                    "help.reference.term_row",
                                    term = label.as_str(),
                                    short = short.as_str()
                                );
                                let flat =
                                    find_list_index(list.as_slice(), ListKind::Term(id.clone()));
                                let on = flat == Some(list_index);
                                let response = ui
                                    .add(egui::Button::selectable(on, row_text).wrap())
                                    .on_hover_text(t!("help.reference.term_row.tip"));
                                if scroll && on {
                                    response.scroll_to_me(Some(egui::Align::Center));
                                }
                                if response.clicked() {
                                    app.help_reference.index = flat.unwrap_or(row_i);
                                    app.open_term(id.as_str());
                                }
                                let _ = row_i;
                            }
                        }
                    });
            }
            egui::CollapsingHeader::new(t!("help.reference.section.calculators"))
                .id_salt("help-reference-calculators")
                .default_open(true)
                .show(ui, |ui| {
                    let mut by_group: BTreeMap<String, Vec<&meta::CalculatorMeta>> =
                        BTreeMap::new();
                    let q = app.help_reference.query.to_ascii_lowercase();
                    for c in meta::CALCULATORS.iter() {
                        if !q.is_empty()
                            && !c.id.contains(&q)
                            && !c.name.to_ascii_lowercase().contains(&q)
                            && !c.summary.to_ascii_lowercase().contains(&q)
                        {
                            continue;
                        }
                        by_group.entry(c.group.to_string()).or_default().push(c);
                    }
                    for (group, rows) in &by_group {
                        ui.label(crate::fonts::caption(group_label(group)).color(app.muted()));
                        for c in rows {
                            let flat = find_list_index(
                                &app.help_reference.list,
                                ListKind::Calculator(c.id.to_string()),
                            );
                            let on = flat == Some(app.help_reference.index);
                            let row_text = t!(
                                "help.reference.calc_row",
                                name = c.name,
                                summary = c.summary
                            );
                            let response = ui
                                .add(egui::Button::selectable(on, row_text).wrap())
                                .on_hover_text(t!("help.reference.calc_row.tip"));
                            if app.help_reference.scroll && on {
                                response.scroll_to_me(Some(egui::Align::Center));
                            }
                            if response.clicked() {
                                if let Some(i) = flat {
                                    app.help_reference.index = i;
                                }
                                app.open_calculator(c.id);
                            }
                        }
                    }
                });
            app.help_reference.scroll = false;
        });
}

fn find_list_index(list: &[ListKind], want: ListKind) -> Option<usize> {
    list.iter().position(|r| *r == want)
}

fn render_detail(app: &mut crate::App, ui: &mut egui::Ui) {
    if ui
        .tap_button(t!("help.reference.back"))
        .on_hover_text(t!("help.reference.back.tip"))
        .clicked()
    {
        app.help_reference.view = View::Browse;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.help_reference.view = View::Browse;
        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }
    match app.help_reference.view.clone() {
        View::Browse => {}
        View::Term { id } => render_term(app, ui, &id),
        View::Calculator { id } => render_calculator(app, ui, &id),
    }
}

fn render_term(app: &mut crate::App, ui: &mut egui::Ui, id: &str) {
    let term = app.help_reference.term.clone();
    if term.get("id").and_then(Value::as_str) != Some(id) {
        app.open_term(id);
        return;
    }
    let title = term["term"].as_str().unwrap_or(id);
    ui.label(crate::fonts::title(title));
    if let Some(short) = term["short"].as_str() {
        ui.label(short);
    }
    if let Some(long) = term["long"].as_str() {
        ui.add(egui::Label::new(long).wrap());
    }
    if let Some(syn) = term["synonyms"].as_array() {
        let words: Vec<&str> = syn.iter().filter_map(|v| v.as_str()).collect();
        if !words.is_empty() {
            ui.label(t!("help.reference.also_called", names = words.join(", ")));
        }
    }
    ui.add_space(8.0);
    ui.label(crate::fonts::caption(t!("help.reference.related_heading")).color(app.accent()));
    if let Some(related) = term["related"].as_array() {
        for rel in related {
            if let Some(rid) = rel.as_str()
                && ui
                    .tap_button(rid)
                    .on_hover_text(t!("help.reference.related.tip"))
                    .clicked()
            {
                app.open_term(rid);
            }
        }
    }
    if let Some(calc_id) = term["calculator"].as_str() {
        ui.add_space(8.0);
        if ui
            .tap_button(t!("help.reference.calculate"))
            .on_hover_text(t!("help.reference.calculate.tip"))
            .clicked()
        {
            app.open_calculator(calc_id);
        }
    }
}

fn render_calculator(app: &mut crate::App, ui: &mut egui::Ui, id: &str) {
    let Some(meta) = meta::calculator(id) else {
        ui.label(t!("help.reference.unknown_calculator", id = id));
        return;
    };
    ui.label(crate::fonts::title(meta.name));
    ui.label(meta.summary);
    ui.label(accuracy_label(meta.accuracy));
    ui.add_space(6.0);
    ui.label(crate::fonts::caption(t!("help.reference.formula_heading")).color(app.accent()));
    ui.add(egui::Label::new(meta.formula).wrap());
    ui.add_space(6.0);
    let prefix = format!("{id}.");
    for input in meta.inputs {
        let key = format!("{prefix}{}", input.name);
        let current = app
            .help_reference
            .calc_inputs
            .get(&key)
            .cloned()
            .unwrap_or_default();
        let saved = current.clone();
        let label = if input.unit.is_empty() {
            t!("help.reference.input", name = input.name)
        } else {
            t!(
                "help.reference.input_unit",
                name = input.name,
                unit = input.unit
            )
        };
        ui.horizontal(|ui| {
            ui.label(label.clone());
            let mut draft = current;
            if !input.values.is_empty() {
                let mut box_changed = false;
                egui::ComboBox::from_id_salt(format!("help-calc-{key}"))
                    .selected_text(draft.clone())
                    .show_ui(ui, |ui| {
                        for v in input.values {
                            if ui.selectable_label(draft == *v, *v).clicked() {
                                draft = (*v).to_string();
                                box_changed = true;
                            }
                        }
                    })
                    .response
                    .on_hover_text(t!("help.reference.input.tip"));
                if box_changed && draft != saved {
                    app.set_calc_field(id, input.name, draft.clone());
                }
            } else {
                let tip = match (input.min, input.max) {
                    (Some(a), Some(b)) => t!(
                        "help.reference.input_range",
                        name = input.name,
                        min = a,
                        max = b
                    ),
                    _ => t!("help.reference.input.tip"),
                };
                let field = ui
                    .add(
                        text_field(&mut draft)
                            .id(egui::Id::new(("help-calc-field", key.clone())))
                            .desired_width(120.0),
                    )
                    .named(&label)
                    .on_hover_text(tip);
                if field.changed() {
                    draft = draft.trim().to_string();
                }
            }
            if draft != saved {
                app.set_calc_field(id, input.name, draft);
            }
        });
    }
    ui.add_space(8.0);
    ui.label(crate::fonts::caption(t!("help.reference.results_heading")).color(app.accent()));
    if !app.help_reference.calc_error.is_empty() {
        ui.label(&app.help_reference.calc_error)
            .on_hover_text(t!("help.reference.result_error.tip"));
    }
    for (name, value) in &app.help_reference.calc_rows {
        let line = t!(
            "help.reference.result_line",
            name = name.as_str(),
            value = value.as_str()
        );
        ui.label(line)
            .named(&t!("help.reference.result_line.a11y", name = name.as_str()))
            .on_hover_text(t!("help.reference.result_line.tip"));
    }
    ui.add_space(6.0);
    ui.label(crate::fonts::caption(t!("help.reference.source_heading")).color(app.muted()));
    ui.add(egui::Label::new(meta.source).wrap());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::e2e::support::{frame, key, type_into};
    use pcbcraft_engine::Session;
    use pcbcraft_mcp::shared;

    fn practice_app() -> (egui::Context, crate::App) {
        let shared = shared(Session::default());
        let mut app = crate::App::create(shared, crate::Preferences::default(), None, None);
        app.refresh();
        (egui::Context::default(), app)
    }

    fn load_browse(app: &mut crate::App) {
        app.help_reference.open = true;
        app.help_reference.query.clear();
        app.refresh_glossary_hits();
    }

    fn load_search(app: &mut crate::App, query: &str) {
        app.help_reference.open = true;
        app.help_reference.query = query.to_owned();
        app.refresh_glossary_hits();
    }

    #[test]
    fn help_reference_search_narrows_terms() -> Result<(), String> {
        let mut app = practice_app().1;
        load_browse(&mut app);
        let wide_terms = app.help_reference.term_hit_count();
        let wide_rows = app.help_reference.list_row_count();
        assert!(wide_terms > 20, "browse lists many glossary terms");
        assert!(
            wide_rows > wide_terms,
            "browse keyboard rows include every calculator"
        );
        load_search(&mut app, "via");
        let narrow_terms = app.help_reference.term_hit_count();
        let narrow_rows = app.help_reference.list_row_count();
        assert!(
            narrow_terms < wide_terms,
            "via search returns fewer term hits than browse"
        );
        assert!(
            narrow_rows < wide_rows,
            "via search returns fewer keyboard rows than browse"
        );
        let ids: Vec<&str> = app
            .help_reference
            .hits
            .iter()
            .filter(|h| h["kind"].as_str() == Some("term"))
            .filter_map(|h| h["id"].as_str())
            .collect();
        assert!(ids.contains(&"via"), "via term appears in via search");
        Ok(())
    }

    #[test]
    fn help_reference_enter_opens_selected_term() -> Result<(), String> {
        let (ctx, mut app) = practice_app();
        key(&ctx, &mut app, egui::Key::F1);
        assert!(app.help_reference.open, "F1 opens the Help Reference panel");
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.help_reference.term_hit_count() > 20,
            "opening lists glossary terms before typing"
        );
        type_into(
            &ctx,
            &mut app,
            "textinput:Type to search glossary terms",
            "via",
        )?;
        assert!(
            matches!(
                app.help_reference.view,
                View::Term { ref id } if id == "via"
            ),
            "Enter opens the selected glossary row"
        );
        Ok(())
    }
}
