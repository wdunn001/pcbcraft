//! The Net classes page of the Analyze tab: the design's net classes.
//!
//! Context: issue #1421 and issue #662. The rows are `Project::net_classes`. Add and Remove
//! here use the same engine commands as Project settings, one undo step each. Clearance, width,
//! members and other fields are edited on the Net classes tab in Project settings.
//!
//! Local rules: a value a class does not set is shown as not set, never as a default of our own.
//! After a remove, when the class held nets, the card says they follow the project rules again.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`NetClass`)
//! - crates/engine/src/lib.rs for `netclass.add`
//! - crates/engine/src/lib.rs for `netclass.remove`
//! - crates/ui-egui/src/project_settings/mod.rs (`open_project_settings`, `TAB_CLASSES`)
//! - crates/ui-egui/src/ui_kit/rows.rs (`table_head`, `table_row`)
//! - crates/ui-egui/src/ui_kit/card.rs (`card_flush`)
//!
//! # Do not
//! - Edit clearance, width or members here; send the person to Project settings.
use super::*;
use crate::ui_kit::{
    card::card_flush,
    empty_state::empty_state,
    form_row::{FormWidth, form_row},
    icons,
    rows::{table_head, table_row},
};
use pcbcraft_doc::Id;
use serde_json::json;

/// Column weights of the table including the remove cell.
const WEIGHTS: [f32; 7] = [2.2, 1.2, 1.2, 1.2, 1.8, 0.8, 1.4];

/// The smallest `Class {n}` index that is not already a class name.
fn next_default_net_class_index(project: &pcbcraft_doc::Project) -> u64 {
    for n in 1..=64 {
        let name = t!("settings.project.classes.default_name", n = n);
        if !project.net_classes.iter().any(|c| c.name == name) {
            return n;
        }
    }
    64
}

/// A millimetre value for a cell, or the not-set words.
fn mm(value: Option<f64>) -> String {
    match value {
        Some(v) => t!("analyze.value.mm", value = format!("{v:.2}")),
        None => t!("analyze.not_set"),
    }
}

impl App {
    /// The table of classes with add and remove, or an empty state when there are none.
    pub(super) fn analyze_classes_center(&mut self, ui: &mut egui::Ui) {
        if self
            .analyze
            .class_notice_revision
            .is_some_and(|at| at != self.revision)
        {
            self.analyze.class_notice = None;
            self.analyze.class_notice_revision = None;
        }
        let tokens = theme::tokens(ui.ctx());
        let classes = self.project.net_classes.clone();
        self.analyze.class = self.analyze.class.min(classes.len().saturating_sub(1));
        let caption = t!("analyze.classes.caption");
        let can_add = self.project.net_classes.len() < 64;
        let mut open = false;
        let mut add = false;
        let mut remove: Option<Id> = None;
        let mut remove_nets = 0usize;
        card_flush(
            ui,
            &t!("analyze.entry.net_classes"),
            Some(&caption),
            |ui| {
                add = secondary_button(
                    ui,
                    Some(icons::PLUS),
                    &t!("analyze.classes.new"),
                    &t!("analyze.classes.new.tip"),
                    Size::Small,
                    can_add,
                )
                .clicked();
            },
            |ui| {
                if let Some(note) = self.analyze.class_notice.clone() {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(fonts::text(fonts::Role::Body, note).color(tokens.gold));
                    });
                    ui.add_space(4.0);
                }
                if classes.is_empty() {
                    ui.add_space(16.0);
                    open |= empty_state(
                        ui,
                        crate::ui_kit::icons::LAYERS,
                        &t!("analyze.classes.empty"),
                        &t!("analyze.classes.empty.message"),
                        &t!("analyze.classes.edit"),
                        &t!("analyze.classes.edit.tip"),
                    )
                    .clicked();
                    ui.add_space(16.0);
                    return;
                }
                let heads = [
                    t!("analyze.classes.col_class"),
                    t!("analyze.classes.col_width"),
                    t!("analyze.classes.col_clearance"),
                    t!("analyze.classes.col_via"),
                    t!("analyze.classes.col_impedance"),
                    t!("analyze.classes.col_nets"),
                    String::new(),
                ];
                let names: Vec<&str> = heads.iter().map(String::as_str).collect();
                table_head(ui, &WEIGHTS, &names);
                for (index, class) in classes.iter().enumerate() {
                    let tip = t!("analyze.classes.row.tip");
                    let class_id = class.id;
                    let class_net_count = class.nets.len();
                    let remove_label = t!("analyze.classes.remove_row", name = class.name.clone());
                    let remove_tip =
                        t!("analyze.classes.remove_row.tip", name = class.name.clone());
                    let response = table_row(
                        ui,
                        index == self.analyze.class,
                        &class.name,
                        &tip,
                        &WEIGHTS,
                        |ui, column| {
                            if column == 6 {
                                if ghost_button(
                                    ui,
                                    None,
                                    &remove_label,
                                    &remove_tip,
                                    Size::Small,
                                    true,
                                )
                                .clicked()
                                {
                                    remove = Some(class_id);
                                    remove_nets = class_net_count;
                                }
                                return;
                            }
                            let text = match column {
                                0 => fonts::strong(&class.name),
                                1 => fonts::mono(mm(Some(class.width))),
                                2 => fonts::mono(mm(Some(class.clearance))),
                                3 => fonts::mono(mm(class.via_drill)),
                                4 => fonts::mono(match class.impedance_target {
                                    Some(z) => t!("analyze.value.ohm", value = format!("{z:.0}")),
                                    None => t!("analyze.not_set"),
                                }),
                                _ => fonts::mono(class.nets.len().to_string()),
                            };
                            ui.add(egui::Label::new(text.color(tokens.text)).selectable(false));
                        },
                    );
                    if response.clicked() {
                        self.analyze.class = index;
                    }
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    open |= secondary_button(
                        ui,
                        Some(crate::ui_kit::icons::GEAR),
                        &t!("analyze.classes.edit"),
                        &t!("analyze.classes.edit.tip"),
                        Size::Normal,
                        true,
                    )
                    .clicked();
                });
                ui.add_space(12.0);
            },
        );
        if add {
            self.analyze.class_notice = None;
            self.analyze.class_notice_revision = None;
            let name = t!(
                "settings.project.classes.default_name",
                n = next_default_net_class_index(&self.project)
            );
            let clearance = self.project.board.clearance;
            self.run(
                "netclass.add",
                json!({"name": name, "clearance": clearance, "width": 0.25}),
            );
        }
        if let Some(id) = remove {
            self.analyze.class_notice = None;
            self.analyze.class_notice_revision = None;
            self.run("netclass.remove", json!({"class": id}));
            if remove_nets > 0 {
                self.analyze.class_notice = Some(t!("analyze.classes.nets_fallback"));
                self.analyze.class_notice_revision = Some(self.revision);
            }
        }
        if open {
            self.open_project_settings(project_settings::TAB_CLASSES);
        }
    }

    /// Properties of the picked class: name, nets, geometry and signal integrity values.
    pub(super) fn analyze_classes_properties(&mut self, ui: &mut egui::Ui) {
        let tokens = theme::tokens(ui.ctx());
        let Some(class) = self.project.net_classes.get(self.analyze.class).cloned() else {
            ui.label(
                fonts::text(fonts::Role::Body, t!("analyze.classes.props_empty"))
                    .color(tokens.muted),
            );
            return;
        };
        let nets: Vec<String> = class
            .nets
            .iter()
            .map(|id| self.project.net_name(*id).to_owned())
            .collect();
        let nets = if nets.is_empty() {
            t!("analyze.not_set")
        } else {
            nets.join(", ")
        };
        let sections: [(String, Vec<(String, String)>); 3] = [
            (
                t!("analyze.classes.props_class"),
                vec![
                    (t!("analyze.classes.props_name"), class.name.clone()),
                    (t!("analyze.classes.props_nets"), nets),
                ],
            ),
            (
                t!("analyze.classes.props_geometry"),
                vec![
                    (t!("analyze.classes.props_width"), mm(Some(class.width))),
                    (
                        t!("analyze.classes.props_clearance"),
                        mm(Some(class.clearance)),
                    ),
                    (t!("analyze.classes.props_via_drill"), mm(class.via_drill)),
                ],
            ),
            (
                t!("analyze.classes.props_si"),
                vec![
                    (
                        t!("analyze.classes.props_impedance"),
                        class.impedance_target.map_or_else(
                            || t!("analyze.not_set"),
                            |z| t!("analyze.value.ohm", value = format!("{z:.0}")),
                        ),
                    ),
                    (
                        t!("analyze.classes.props_tolerance"),
                        class.impedance_tolerance_pct.map_or_else(
                            || t!("analyze.not_set"),
                            |p| t!("analyze.value.percent", value = format!("{p:.0}")),
                        ),
                    ),
                    (
                        t!("analyze.classes.props_rise"),
                        class.rise_time.map_or_else(
                            || t!("analyze.not_set"),
                            |s| t!("analyze.value.ns", value = format!("{:.2}", s * 1e9)),
                        ),
                    ),
                ],
            ),
        ];
        for (title, rows) in sections {
            ui.label(fonts::section_caption(title).color(tokens.muted));
            for (label, value) in rows {
                form_row(ui, FormWidth::Aside, &label, None, None, |ui| {
                    ui.label(fonts::text(fonts::Role::Body, &value).color(tokens.text));
                });
            }
        }
    }
}
