//! Properties of a selected board label: its words, size, angle and face.
//!
//! # Rules
//! - Words are sent when the field is left; the other controls send on change.
//! - The face is named by its silkscreen, never by the copper layer under it.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs (`text.set`, `object.delete`)
//! - crates/ui-egui/src/ui_kit/number_field.rs
//! - crates/ui-egui/src/ui_kit/segmented.rs
//!
//! # Do not
//! - Run commands while the words are still being typed.
use super::*;
use crate::ui_kit::form_row::{FormWidth, form_row};
use crate::ui_kit::number_field::{NumberSpec, number_field};
use crate::ui_kit::segmented::{Segment, SegmentedStyle, segmented_styled};

impl App {
    /// The editors of board label `id`.
    pub(crate) fn board_text_controls(&mut self, ui: &mut egui::Ui, id: Id) {
        let Some(label) = self
            .project
            .board
            .texts
            .iter()
            .find(|t| t.id == id)
            .cloned()
        else {
            return;
        };
        let mut change = serde_json::Map::new();
        let draft = egui::Id::new(("board-text-draft", id));
        let mut words: String = ui
            .data(|d| d.get_temp(draft))
            .unwrap_or_else(|| label.text.clone());
        let name = t!("props.board_text.words");
        form_row(ui, FormWidth::Aside, &name, None, None, |ui| {
            let field = ui
                .add(crate::targets::text_field(&mut words).desired_width(160.0))
                .on_hover_text(t!("props.board_text.words.tip"))
                .named(&name);
            if field.changed() {
                ui.data_mut(|d| d.insert_temp(draft, words.clone()));
            }
            if field.lost_focus() {
                ui.data_mut(|d| d.remove::<String>(draft));
                if words != label.text && !words.trim().is_empty() {
                    change.insert("text".into(), json!(words));
                }
            }
        });
        let numbers = [
            (
                "size",
                t!("props.board_text.size"),
                t!("props.board_text.size.tip"),
                label.size,
                NumberSpec {
                    unit: "mm",
                    min: 0.1,
                    max: 50.0,
                    step: 0.1,
                    width: 110.0,
                    ..NumberSpec::default()
                },
            ),
            (
                "rotation",
                t!("props.board_text.angle"),
                t!("props.board_text.angle.tip"),
                label.rotation,
                NumberSpec {
                    unit: "deg",
                    min: -360.0,
                    max: 360.0,
                    step: 15.0,
                    width: 110.0,
                    ..NumberSpec::default()
                },
            ),
        ];
        for (key, name, tip, current, spec) in numbers {
            let mut value = current;
            form_row(ui, FormWidth::Aside, &name, None, None, |ui| {
                if number_field(ui, (key, id), &mut value, &spec, &name, &tip).changed()
                    && value != current
                {
                    change.insert(key.into(), json!(value));
                }
            });
        }
        let top = t!("props.board_text.top");
        let bottom = t!("props.board_text.bottom");
        let sides = [Segment::text(&top, &top), Segment::text(&bottom, &bottom)];
        let was = usize::from(label.layer != pcbcraft_doc::Layer::Front);
        let mut side = was;
        let name = t!("props.board_text.side");
        form_row(ui, FormWidth::Aside, &name, None, None, |ui| {
            segmented_styled(
                ui,
                ("board-text-side", id),
                &mut side,
                &sides,
                SegmentedStyle {
                    group_name: Some("Silkscreen side"),
                    ..SegmentedStyle::default()
                },
            );
        });
        if side != was {
            let layer = if side == 0 {
                pcbcraft_doc::Layer::Front
            } else {
                self.project.bottom_layer()
            };
            change.insert("layer".into(), json!(self.project.layer_name(layer)));
        }
        if !change.is_empty() {
            change.insert("id".into(), json!(id));
            self.run("text.set", serde_json::Value::Object(change));
        }
        ui.add_space(crate::theme::SPACE[1]);
        if ui
            .button(t!("board.inspector.delete"))
            .on_hover_text(t!("board.inspector.delete.tip"))
            .clicked()
        {
            self.delete_selection();
        }
    }
}

#[cfg(test)]
mod tests;
