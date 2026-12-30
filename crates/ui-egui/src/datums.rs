//! Named mounting datums: canvas marks, tree rows and inspector fields. Every
//! change goes through the typed `board.datum_*` commands.

use super::*;
use crate::a11y::Named;

/// Free-text and number fields the datum controls edit before a command runs.
#[derive(Default)]
pub(crate) struct DatumUi {
    pub(crate) add_name: String,
    pub(crate) add_hole: Option<Id>,
    /// Datum the edit fields below were last loaded from.
    loaded: Option<Id>,
    pub(crate) name: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

pub(super) fn is_datum(project: &Project, id: Id) -> bool {
    project.board.datums.iter().any(|d| d.id == id)
}

impl App {
    fn hole_label(&self, id: Id) -> String {
        match self.project.board.holes.iter().find(|h| h.id == id) {
            Some(h) => t!(
                "board.datum.hole_at",
                x = format!("{:.1}", h.position.x),
                y = format!("{:.1}", h.position.y)
            ),
            None => t!("board.datum.free_point"),
        }
    }

    /// Cross-hair and name for each datum on the board drawing.
    pub(super) fn paint_datums(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        p: &Project,
    ) {
        for d in &p.board.datums {
            let at = camera.screen(p.datum_position(d), rect);
            let color = if self.selected == Some(d.id) {
                self.accent()
            } else {
                self.ink()
            };
            let stroke = Stroke::new(1.5, color);
            painter.line_segment(
                [at - egui::vec2(8.0, 0.0), at + egui::vec2(8.0, 0.0)],
                stroke,
            );
            painter.line_segment(
                [at - egui::vec2(0.0, 8.0), at + egui::vec2(0.0, 8.0)],
                stroke,
            );
            painter.circle_stroke(at, 5.0, stroke);
            painter.text(
                at + egui::vec2(8.0, -8.0),
                egui::Align2::LEFT_BOTTOM,
                &d.name,
                crate::fonts::Role::Caption.font(),
                color,
            );
        }
    }

    /// The DATUMS group of the board tree: an add row and one row per datum.
    pub(super) fn datums_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(crate::fonts::section_caption(t!("board.datum.section")).color(self.muted()))
            .on_hover_text(t!("board.datum.section.tip"));
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        crate::targets::text_field(&mut self.datum_ui.add_name)
                            .hint_text(t!("board.datum.name_hint"))
                            .desired_width(90.0),
                    )
                    .named(&t!("a11y.datum_name"))
                    .on_hover_text(t!("board.datum.add_name.tip"));
                    let selected = self
                        .datum_ui
                        .add_hole
                        .map_or_else(|| t!("board.datum.free_point"), |h| self.hole_label(h));
                    egui::ComboBox::from_id_salt("datum-add-hole")
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.datum_ui.add_hole,
                                None,
                                t!("board.datum.free_point"),
                            )
                            .on_hover_text(t!("board.datum.free_point_add.tip"));
                            for h in self.project.board.holes.clone() {
                                let label = t!(
                                    "board.datum.hole_at",
                                    x = format!("{:.1}", h.position.x),
                                    y = format!("{:.1}", h.position.y)
                                );
                                ui.selectable_value(
                                    &mut self.datum_ui.add_hole,
                                    Some(h.id),
                                    label,
                                )
                                .on_hover_text(t!("board.datum.hole_follow.tip"));
                            }
                        })
                        .response.named(&t!("a11y.add_datum_at"))
                        .on_hover_text(t!("board.datum.add_at.tip"));
                    if ui
                        .button(t!("board.datum.add"))
                        .on_hover_text(t!("board.datum.add.tip"))
                        .clicked()
                    {
                        let name = self.datum_ui.add_name.trim().to_owned();
                        let params = match self.datum_ui.add_hole {
                            Some(hole) => json!({"name": name, "hole": hole}),
                            None => {
                                let b = &self.project.board;
                                json!({"name": name, "position": {"x": b.width / 2.0, "y": b.height / 2.0}})
                            }
                        };
                        self.run("board.datum_add", params);
                        if self.message.ends_with("committed") {
                            self.datum_ui.add_name.clear();
                        }
                    }
                });
                if self.project.board.datums.is_empty() {
                    ui.label(
                        crate::fonts::caption(t!("board.datum.empty")).color(self.muted()),
                    );
                }
                for d in self.project.board.datums.clone() {
                    let pos = self.project.datum_position(&d);
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(
                                self.selected == Some(d.id),
                                format!("{} · {:.1}, {:.1}", d.name, pos.x, pos.y),
                            )
                            .on_hover_text(t!("board.datum.row_select.tip"))
                            .clicked()
                        {
                            self.select(Some(d.id));
                        }
                        if ui
                            .tap_button("\u{d7}")
                            .on_hover_text(t!("board.datum.row_remove.tip"))
                            .clicked()
                        {
                            self.run("board.datum_remove", json!({"id": d.id}));
                        }
                    });
                }
            });
    }

    /// Properties for a selected datum: name, position and hole to follow.
    pub(super) fn datum_inspector(&mut self, ui: &mut egui::Ui, id: Id) {
        let Some(d) = self
            .project
            .board
            .datums
            .iter()
            .find(|d| d.id == id)
            .cloned()
        else {
            return;
        };
        let pos = self.project.datum_position(&d);
        if self.datum_ui.loaded != Some(id) {
            self.datum_ui.loaded = Some(id);
            self.datum_ui.name = d.name.clone();
            self.datum_ui.x = pos.x;
            self.datum_ui.y = pos.y;
        }
        ui.label(crate::fonts::title(&d.name));
        ui.label(
            crate::fonts::caption(t!("board.datum.stable_id", id = id.to_string()))
                .color(self.muted()),
        );
        ui.add_space(8.0);
        ui.label(t!("board.datum.name"));
        ui.add(crate::targets::text_field(&mut self.datum_ui.name))
            .named(&t!("a11y.datum_name"))
            .on_hover_text(t!("board.datum.name_files.tip"));
        if ui
            .button(t!("board.datum.rename"))
            .on_hover_text(t!("board.datum.rename.tip"))
            .clicked()
        {
            let name = self.datum_ui.name.trim().to_owned();
            self.run("board.datum_rename", json!({"id": id, "name": name}));
        }
        ui.add_space(8.0);
        ui.label(t!("board.datum.position_heading"));
        ui.horizontal(|ui| {
            ui.label(t!("board.datum.x"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.datum_ui.x).speed(0.1),
                3,
            ))
            .named(&t!("a11y.datum_x"))
            .on_hover_text(t!("board.datum.x.tip"));
            ui.label(t!("board.datum.y"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.datum_ui.y).speed(0.1),
                3,
            ))
            .named(&t!("a11y.datum_y"))
            .on_hover_text(t!("board.datum.y.tip"));
        });
        if ui
            .button(t!("board.datum.move"))
            .on_hover_text(t!("board.datum.move.tip"))
            .clicked()
        {
            let (x, y) = (self.datum_ui.x, self.datum_ui.y);
            self.run(
                "board.datum_move",
                json!({"id": id, "position": {"x": x, "y": y}}),
            );
        }
        ui.add_space(8.0);
        ui.label(t!("board.datum.follow_hole"));
        let mut pick = d.hole;
        egui::ComboBox::from_id_salt("datum-follow-hole")
            .selected_text(
                d.hole
                    .map_or_else(|| t!("board.datum.free_point"), |h| self.hole_label(h)),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, None, t!("board.datum.free_point"))
                    .on_hover_text(t!("board.datum.free_point_inspector.tip"));
                for h in self.project.board.holes.clone() {
                    let label = t!(
                        "board.datum.hole_at",
                        x = format!("{:.1}", h.position.x),
                        y = format!("{:.1}", h.position.y)
                    );
                    ui.selectable_value(&mut pick, Some(h.id), label)
                        .on_hover_text(t!("board.datum.hole_inspector.tip"));
                }
            })
            .response
            .named(&t!("a11y.follow_hole"))
            .on_hover_text(t!("board.datum.follow_hole.tip"));
        if pick != d.hole {
            match pick {
                Some(hole) => {
                    self.run("board.datum_remove", json!({"id": id}));
                    self.run("board.datum_add", json!({"name": d.name, "hole": hole}));
                }
                None => self.run(
                    "board.datum_move",
                    json!({"id": id, "position": {"x": pos.x, "y": pos.y}}),
                ),
            }
            self.datum_ui.loaded = None;
        }
        ui.add_space(10.0);
        if ui
            .button(t!("board.datum.remove"))
            .on_hover_text(t!("board.datum.remove.tip"))
            .clicked()
        {
            self.run("board.datum_remove", json!({"id": id}));
            self.select(None);
        }
        ui.separator();
    }
}
