//! Fixed rows of a schematic page: Symbols, Power symbols, Drawing, Title block.
//! Selecting a row fills Properties. Menus apply actions from `layers_tree.rs`.
//!
//! # Rules
//! - Edits use `schematic.set_page_setting` or `label.place`.
//! - Visibility and locks are view state in `Preferences::hidden_layers` and `TreeView::locked`, named by `layers_tree::page_row_name`.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs
//! - `schematic.set_page_setting`
//! - crates/engine/src/lib.rs
//! - `label.place`
//! - crates/ui-egui/src/layers_tree.rs (`sheet_row_of`, `page_row_name`)
//! - crates/ui-egui/src/ui_kit/form_row.rs
//! - crates/ui-egui/src/ui_kit/section.rs
//! - crates/ui-egui/src/ui_kit/select.rs
//! - crates/ui-egui/src/ui_kit/number_field.rs
//!
//! # Do not
//! - Offer a way to delete a row; the four rows are fixed categories of a page.
//! - Keep a copy of a setting here; read it from `Project::page_settings_of`.

use super::*;
use crate::fonts::{self, Role};
use crate::theme;
use crate::ui_kit::{
    button::{Size, secondary_button},
    form_row::{FormWidth, form_row, toggle_row},
    number_field::{NumberSpec, number_field},
    section::section,
    select::select,
};

const ROW: FormWidth = FormWidth::Aside;
const SIZES: [&str; 8] = ["A7", "A6", "A5", "A4", "A3", "A2", "A1", "A0"];

impl App {
    /// The objects the fixed row `row` of page `page` stands for.
    ///
    /// # Rules
    /// - Symbols are the parts on the page, power symbols the power symbols placed
    ///   for it, drawing the schematic graphics (they live on the Main page).
    /// - The title block is not an object, so it has none; it is a section of the page Properties.
    pub(crate) fn sheet_row_ids(&self, page: Id, row: &str) -> Vec<Id> {
        let p = &self.project;
        match row {
            "symbols" => p
                .components
                .iter()
                .filter(|c| c.sheet == page)
                .map(|c| c.id)
                .collect(),
            "power" => p
                .labels
                .iter()
                .filter(|l| l.kind == "power" && p.schematic_label_page(l) == page)
                .map(|l| l.id)
                .collect(),
            "labels" => p
                .labels
                .iter()
                .filter(|l| {
                    ["label", "global", "hierarchical"].contains(&l.kind.as_str())
                        && p.schematic_label_page(l) == page
                })
                .map(|l| l.id)
                .collect(),
            "buses" => p
                .labels
                .iter()
                .filter(|l| l.kind == "bus" && p.schematic_label_page(l) == page)
                .map(|l| l.id)
                .collect(),
            "drawing" if page == 0 => p
                .graphics
                .iter()
                .filter(|g| g.layer == "schematic")
                .map(|g| g.id)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Show page `page` and open its fixed row `row` in Properties.
    ///
    /// # Do not
    /// - Call `show_page`; it would replace the row with the page card.
    pub(crate) fn select_sheet_row(&mut self, page: Id, row: &str) {
        self.active_page = page;
        self.select(None);
        self.tree.selected_key = Some(format!("{}/layer:{row}", Self::page_row_key(page)));
    }

    /// Select every object of a fixed row, unless its lock keeps the drawing from it.
    pub(crate) fn select_all_in_row(&mut self, page: Id, row: &str) {
        if self
            .tree
            .locked
            .contains(&layers_tree::page_row_name(page, row))
        {
            self.message = t!("tree.menu.select_all.locked");
            return;
        }
        let ids = self.sheet_row_ids(page, row);
        self.active_page = page;
        self.set_selection(ids);
        self.tree.selected_key = None;
    }

    /// Show or hide a fixed row on the canvas of its page.
    pub(crate) fn set_page_row_shown(&mut self, page: Id, row: &str, on: bool) {
        let name = layers_tree::page_row_name(page, row);
        let hidden = &mut self.preferences.hidden_layers;
        hidden.retain(|h| *h != name);
        if !on {
            hidden.push(name);
        }
    }

    /// Store one page setting through `schematic.set_page_setting`.
    ///
    /// # Rules
    /// - An unchanged value is a no-op, not an error in the status line.
    pub(crate) fn set_page_setting(&mut self, page: Id, field: &str, value: &str) -> bool {
        let p = self.project.page_settings_of(page);
        let same = match field {
            "revision" => p.revision == value,
            "date" => p.date == value,
            "size" => p.size == value,
            "company" => p.company == value,
            "drawn_by" => p.drawn_by == value,
            "line_color" => p.line_color == value,
            "title_shown" => p.title_hidden == (value == "false"),
            _ => false,
        };
        if same {
            return false;
        }
        self.tool_call(
            "schematic.set_page_setting",
            json!({"sheet": page, "field": field, "value": value}),
        )
    }

    /// Place a power symbol on `page`, tied to the net the Properties picker holds
    /// (the first net that page carries when none was picked).
    pub(crate) fn add_power_port(&mut self, page: Id) {
        let nets = self.power_port_nets(page);
        let Some(&net) = nets
            .get(self.power_port_pick(page).min(nets.len().saturating_sub(1)))
            .map(|(id, _)| id)
        else {
            self.message = t!("props.sheet.power.no_nets");
            return;
        };
        let existing = self.sheet_row_ids(page, "power").len() as f64;
        let c = self.schematic.center;
        let at = Point::new(
            (c.x / 1.27).round() * 1.27 + existing * 5.08,
            (c.y / 1.27).round() * 1.27,
        );
        self.tool_call(
            "label.place",
            json!({"kind": "power", "net": net, "position": {"x": at.x, "y": at.y}, "sheet": page}),
        );
    }

    /// The nets a power symbol on `page` can tie to, by name: the nets the page's
    /// parts connect to, or every net on the Main page.
    fn power_port_nets(&self, page: Id) -> Vec<(Id, String)> {
        let mut nets: Vec<(Id, String)> = self
            .project
            .nets
            .iter()
            .filter(|n| page == 0 || self.project.net_pages(n.id).contains(&page))
            .map(|n| (n.id, n.name.clone()))
            .collect();
        nets.sort_by(|a, b| a.1.cmp(&b.1));
        nets
    }

    fn power_port_pick(&self, page: Id) -> usize {
        let nets = self.power_port_nets(page);
        let remembered = self
            .power_pick
            .get(&page)
            .and_then(|id| nets.iter().position(|(n, _)| n == id));
        remembered
            .or_else(|| {
                nets.iter()
                    .position(|(_, name)| name.eq_ignore_ascii_case("gnd"))
            })
            .unwrap_or(0)
    }

    /// Properties of a fixed page row.
    ///
    /// # Rules
    /// - Power symbols: the page Properties, since the symbols are children of the row. Drawing: count,
    ///   defaults for new graphics, Select all. Symbols: count and Select all.
    /// - Text fields commit when they lose focus; Escape cancels.
    ///
    /// # Dependencies
    /// - `crates/ui-egui/src/layers_tree.rs` `tree_row_properties` routes here from the row's key.
    pub(crate) fn sheet_row_properties(&mut self, ui: &mut egui::Ui, page: Id, row: &str) {
        if matches!(row, "power" | "labels" | "buses") {
            // These groups list their items in the tree; selecting one shows the page.
            self.page_properties(ui, page, false);
            return;
        }
        let name = self.page_name(page);
        let (caption, title, tip) = match row {
            "drawing" => (
                t!("props.sheet.drawing.caption"),
                t!("props.sheet.drawing.section"),
                t!("props.sheet.drawing.section.tip"),
            ),
            _ => (
                t!("props.sheet.symbols.caption"),
                t!("props.sheet.symbols.section"),
                t!("props.sheet.symbols.section.tip"),
            ),
        };
        self.properties_header(ui, &name, &caption);
        let row = row.to_owned();
        section(
            ui,
            ("sheet-row", page, row.clone()),
            &title,
            &tip,
            |ui| match row.as_str() {
                "drawing" => self.drawing_fields(ui, page),
                _ => self.symbol_fields(ui, page),
            },
        );
    }

    /// One editable text field of the title block. The box always holds the text the sheet
    /// paints for it, taken from `canvas::sheet::sheet_for`, the one place that decides it.
    ///
    /// # Rules
    /// - While the box has focus the typed text is kept in a draft; when it loses focus the
    ///   draft is stored as the page value, unless it equals what the sheet shows.
    /// - Without focus there is no draft, so an undo, a rename elsewhere or an emptied box
    ///   shows the resolved value on the next frame.
    /// - Title edits the page name through `rename_page`; an empty title is ignored.
    fn page_text_field(
        &mut self,
        ui: &mut egui::Ui,
        page: Id,
        field: &str,
        label: String,
        tip: String,
    ) {
        let sheet = crate::canvas::sheet::sheet_for(&self.project, page);
        let current = match field {
            "title" => sheet.title,
            "revision" => sheet.revision,
            "date" => sheet.date,
            "company" => sheet.company,
            "drawn_by" => sheet.drawn_by,
            _ => String::new(),
        };
        let draft_id = egui::Id::new(("page-setting-draft", page, field));
        let mut commit: Option<String> = None;
        form_row(ui, ROW, &label, None, None, |ui| {
            let mut text: String = ui
                .data(|d| d.get_temp(draft_id))
                .unwrap_or_else(|| current.clone());
            let response = ui
                .add(
                    crate::targets::text_field(&mut text)
                        .id(draft_id.with("field"))
                        .desired_width(f32::INFINITY),
                )
                .on_hover_text(&tip);
            crate::a11y::Named::named(response.clone(), &label);
            if response.lost_focus() {
                ui.data_mut(|d| d.remove::<String>(draft_id));
                if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    commit = Some(text);
                }
            } else if response.has_focus() {
                ui.data_mut(|d| d.insert_temp(draft_id, text));
            } else {
                ui.data_mut(|d| d.remove::<String>(draft_id));
            }
        });
        if let Some(text) = commit {
            let text = text.trim();
            if text == current {
                return;
            }
            if field == "title" {
                self.rename_page(page, text);
            } else {
                self.set_page_setting(page, field, text);
            }
        }
    }

    /// The title block section of the page Properties: the fields the sheet prints and
    /// Show title block.
    pub(crate) fn title_block_fields(&mut self, ui: &mut egui::Ui, page: Id) {
        for (field, label, tip) in [
            (
                "title",
                t!("props.sheet.field.title"),
                t!("props.sheet.field.title.tip"),
            ),
            (
                "revision",
                t!("props.sheet.field.revision"),
                t!("props.sheet.field.revision.tip"),
            ),
            (
                "date",
                t!("props.sheet.field.date"),
                t!("props.sheet.field.date.tip"),
            ),
        ] {
            self.page_text_field(ui, page, field, label, tip);
        }
        let current = self.project.page_settings_of(page).size;
        let resolved = crate::canvas::sheet::sheet_for(&self.project, page).size;
        let auto = t!("props.sheet.size.auto", size = resolved);
        let mut options: Vec<&str> = vec![auto.as_str()];
        options.extend(SIZES);
        let mut index = SIZES
            .iter()
            .position(|s| *s == current)
            .map_or(0, |i| i + 1);
        let before = index;
        form_row(ui, ROW, &t!("props.sheet.field.size"), None, None, |ui| {
            select(
                ui,
                ("sheet-size", page),
                &mut index,
                &options,
                &t!("props.sheet.field.size"),
                &t!("props.sheet.field.size.tip"),
                120.0,
            );
        });
        if index != before {
            let value = if index == 0 { "" } else { SIZES[index - 1] };
            self.set_page_setting(page, "size", value);
        }
        for (field, label, tip) in [
            (
                "company",
                t!("props.sheet.field.company"),
                t!("props.sheet.field.company.tip"),
            ),
            (
                "drawn_by",
                t!("props.sheet.field.drawn_by"),
                t!("props.sheet.field.drawn_by.tip"),
            ),
        ] {
            self.page_text_field(ui, page, field, label, tip);
        }
        let mut shown = !self.project.page_settings_of(page).title_hidden;
        let before = shown;
        toggle_row(
            ui,
            ROW,
            &t!("props.sheet.show"),
            &t!("props.sheet.show.tip"),
            &mut shown,
        );
        if shown != before {
            self.set_page_setting(page, "title_shown", if shown { "true" } else { "false" });
        }
    }

    /// The count line every fixed row shares. Picking the objects is done in the tree rows.
    fn count_line(&mut self, ui: &mut egui::Ui, page: Id, row: &str) {
        let n = self.sheet_row_ids(page, row).len();
        form_row(ui, ROW, &t!("props.sheet.count"), None, None, |ui| {
            let ink = theme::tokens(ui.ctx()).text;
            ui.label(fonts::text(Role::Mono, n.to_string()).color(ink))
                .on_hover_text(t!("props.sheet.count.tip"));
        });
        let locked = self
            .tree
            .locked
            .contains(&layers_tree::page_row_name(page, row));
        if locked {
            ui.label(fonts::caption(t!("props.sheet.locked")));
        }
    }

    fn symbol_fields(&mut self, ui: &mut egui::Ui, page: Id) {
        self.count_line(ui, page, "symbols");
    }

    /// Stroke width and text size while a schematic drawing tool is armed.
    pub(crate) fn sheet_draw_tool_options(&mut self, ui: &mut egui::Ui) {
        let page = self.active_page;
        ui.label(fonts::caption(t!("props.sheet.drawing.defaults")));
        let settings = self.project.page_settings_of(page);
        let text = matches!(self.tool, Tool::SheetText);
        let mut value = if text {
            settings.text_size
        } else {
            settings.line_width
        };
        let spec = if text {
            NumberSpec {
                unit: "mm",
                step: 0.1,
                min: 0.5,
                max: 50.0,
                places: 2,
                width: 110.0,
            }
        } else {
            NumberSpec {
                unit: "mm",
                step: 0.05,
                min: 0.05,
                max: 10.0,
                places: 2,
                width: 110.0,
            }
        };
        let (label, tip, field) = if text {
            (
                t!("library.graphic.text_size"),
                t!("props.sheet.drawing.text_size.tip"),
                "text_size",
            )
        } else {
            (
                t!("props.sheet.drawing.width"),
                t!("props.sheet.drawing.width.tip"),
                "line_width",
            )
        };
        let changed = form_row(ui, ROW, &label, None, None, |ui| {
            number_field(
                ui,
                ("tool-draw-size", page, field),
                &mut value,
                &spec,
                &label,
                &tip,
            )
            .changed()
        });
        if changed {
            self.set_page_setting(page, field, &format!("{value}"));
        }
    }

    fn drawing_fields(&mut self, ui: &mut egui::Ui, page: Id) {
        self.count_line(ui, page, "drawing");
        ui.add_space(theme::SPACE[1]);
        ui.label(fonts::caption(t!("props.sheet.drawing.defaults")));
        let settings = self.project.page_settings_of(page);
        let mut width = settings.line_width;
        let spec = NumberSpec {
            unit: "mm",
            step: 0.05,
            min: 0.05,
            max: 10.0,
            places: 2,
            width: 110.0,
        };
        let changed = form_row(
            ui,
            ROW,
            &t!("props.sheet.drawing.width"),
            None,
            None,
            |ui| {
                number_field(
                    ui,
                    ("page-line-width", page),
                    &mut width,
                    &spec,
                    &t!("props.sheet.drawing.width"),
                    &t!("props.sheet.drawing.width.tip"),
                )
                .changed()
            },
        );
        if changed {
            self.set_page_setting(page, "line_width", &format!("{width}"));
        }
        let mut text_size = settings.text_size;
        let text_spec = NumberSpec {
            unit: "mm",
            step: 0.1,
            min: 0.5,
            max: 50.0,
            places: 2,
            width: 110.0,
        };
        let text_changed = form_row(
            ui,
            ROW,
            &t!("library.graphic.text_size"),
            None,
            None,
            |ui| {
                number_field(
                    ui,
                    ("page-text-size", page),
                    &mut text_size,
                    &text_spec,
                    &t!("library.graphic.text_size"),
                    &t!("props.sheet.drawing.text_size.tip"),
                )
                .changed()
            },
        );
        if text_changed {
            self.set_page_setting(page, "text_size", &format!("{text_size}"));
        }
        let draft_id = egui::Id::new(("page-line-colour", page));
        let mut commit: Option<String> = None;
        let mut reset = false;
        form_row(
            ui,
            ROW,
            &t!("props.sheet.drawing.colour"),
            None,
            None,
            |ui| {
                let mut text: String = ui
                    .data(|d| d.get_temp(draft_id))
                    .unwrap_or_else(|| settings.line_color.clone());
                let response = ui
                    .add(
                        crate::targets::text_field(&mut text)
                            .id(draft_id.with("field"))
                            .hint_text(t!("props.sheet.drawing.colour.hint"))
                            .desired_width(88.0),
                    )
                    .on_hover_text(t!("props.sheet.drawing.colour.tip"));
                crate::a11y::Named::named(response.clone(), &t!("props.sheet.drawing.colour"));
                if response.lost_focus() {
                    ui.data_mut(|d| d.remove::<String>(draft_id));
                    if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        commit = Some(text);
                    }
                } else {
                    ui.data_mut(|d| d.insert_temp(draft_id, text));
                }
                reset = secondary_button(
                    ui,
                    None,
                    &t!("props.sheet.drawing.colour.reset"),
                    &t!("props.sheet.drawing.colour.reset.tip"),
                    Size::Normal,
                    !settings.line_color.is_empty(),
                )
                .clicked();
            },
        );
        if reset {
            ui.data_mut(|d| d.remove::<String>(draft_id));
            self.set_page_setting(page, "line_color", "");
        } else if let Some(text) = commit {
            self.set_page_setting(page, "line_color", text.trim());
        }
    }
}
