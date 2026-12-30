//! Align, distribute and array placement. Canvas align rows, the array dialog and
//! call the typed `align.distribute`, `footprint.array` and
//! `components.reannotate` engine commands; nothing here moves an object by
//! itself, so every action is one undo step (numbering is a second step).
//!
//! Local rules: Align and Distribute need two or more selected objects; the
//! array dialog works on the Layout tab only, because the engine has no
//! schematic array.

use super::*;
use crate::canvas::context::CanvasAct;
use crate::ui_kit::menu::{Entry, Item};
use pcbcraft_text::lookup;

/// The most rows or columns the engine accepts in one array.
pub(super) const ARRAY_MAX: u32 = 64;
/// Largest pitch, in mm, the engine accepts.
pub(super) const PITCH_MAX: f64 = 10_000.0;

/// The eight modes of `align.distribute`: menu label key, engine mode, tooltip key.
const MODES: [(&str, &str, &str); 8] = [
    (
        "layout.arrange.align_left",
        "left",
        "layout.arrange.align_left.tip",
    ),
    (
        "layout.arrange.align_centres",
        "center_x",
        "layout.arrange.align_centres.tip",
    ),
    (
        "layout.arrange.align_right",
        "right",
        "layout.arrange.align_right.tip",
    ),
    (
        "layout.arrange.align_top",
        "top",
        "layout.arrange.align_top.tip",
    ),
    (
        "layout.arrange.align_middles",
        "center_y",
        "layout.arrange.align_middles.tip",
    ),
    (
        "layout.arrange.align_bottom",
        "bottom",
        "layout.arrange.align_bottom.tip",
    ),
    (
        "layout.arrange.distribute_horizontally",
        "distribute_x",
        "layout.arrange.distribute_horizontally.tip",
    ),
    (
        "layout.arrange.distribute_vertically",
        "distribute_y",
        "layout.arrange.distribute_vertically.tip",
    ),
];

/// What the array dialog remembers while it is open.
pub(super) struct ArrangeState {
    pub open: bool,
    pub rows: u32,
    pub columns: u32,
    pub pitch_x: f64,
    pub pitch_y: f64,
    pub renumber: bool,
}

impl Default for ArrangeState {
    fn default() -> Self {
        Self {
            open: false,
            rows: 1,
            columns: 4,
            pitch_x: 5.0,
            pitch_y: 5.0,
            renumber: false,
        }
    }
}

impl App {
    /// The footprint an array would copy: the primary selection, or the
    /// footprint of the selected part.
    pub(super) fn array_source(&self) -> Option<Id> {
        let id = self.selected?;
        if self.project.footprint(id).is_some() {
            return Some(id);
        }
        self.project
            .board
            .footprints
            .iter()
            .find(|f| f.component == id)
            .map(|f| f.id)
    }

    /// Rows for the canvas menu when two or more objects are selected.
    pub(super) fn align_context_rows() -> Vec<Entry<CanvasAct>> {
        MODES
            .into_iter()
            .map(|(label_key, mode, tip_key)| {
                Item::new(
                    CanvasAct::Align(mode),
                    lookup(label_key, &[]),
                    lookup(tip_key, &[]),
                )
                .into()
            })
            .collect()
    }

    /// Run one align or distribute mode on the selection.
    ///
    /// # Rules
    /// Needs two selected objects; the engine commits it as one undo step.
    /// # Dependencies
    /// `align.distribute` in ../../engine/src/lib.rs.
    /// # Do not
    /// Move objects here; the engine owns the geometry.
    pub(super) fn align_selection(&mut self, mode: &str) {
        let ids = self.selection();
        if ids.len() < 2 {
            self.message = t!("layout.arrange.select_two_objects_first");
            return;
        }
        self.run("align.distribute", json!({"ids": ids, "mode": mode}));
    }

    /// Open the array dialog with a pitch just wider than the part.
    pub(super) fn open_array_dialog(&mut self) {
        let Some(source) = self.array_source() else {
            self.message = t!("layout.arrange.select_part_on_board_first");
            return;
        };
        if let Some((lo, hi)) = self.bounds_of(source) {
            self.edit.arrange.pitch_x = ((hi.x - lo.x) + 1.0).clamp(0.1, PITCH_MAX);
            self.edit.arrange.pitch_y = ((hi.y - lo.y) + 1.0).clamp(0.1, PITCH_MAX);
        }
        self.edit.arrange.open = true;
    }

    /// Run the array (and the optional renumbering) from the dialog values.
    ///
    /// # Rules
    /// Bounds are the engine's; a refusal shows its reason in the message.
    /// Renumbering is a second command, so it is a second undo step.
    /// # Dependencies
    /// `footprint.array`, `components.reannotate` in ../../engine/src/lib.rs.
    pub(super) fn run_array(&mut self) {
        let Some(source) = self.array_source() else {
            self.message = t!("layout.arrange.select_part_on_board_first");
            return;
        };
        let a = &self.edit.arrange;
        let params = json!({
            "footprint": source, "columns": a.columns, "rows": a.rows,
            "dx": a.pitch_x, "dy": a.pitch_y,
        });
        let renumber = a.renumber;
        let letters: String = self
            .array_reference(source)
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect();
        let before = self.project.components.len();
        self.run("footprint.array", params);
        if self.project.components.len() == before {
            return; // refused: the message holds the engine reason
        }
        self.edit.arrange.open = false;
        if renumber && !letters.is_empty() {
            self.run(
                "components.reannotate",
                json!({"prefix": letters, "start": 1}),
            );
        }
    }

    fn array_reference(&self, footprint: Id) -> String {
        self.project
            .footprint(footprint)
            .and_then(|f| self.project.component(f.component))
            .map(|c| c.reference.clone())
            .unwrap_or_default()
    }

    /// The array dialog window.
    pub(super) fn array_window(&mut self, ctx: &egui::Context) {
        self.round_corners_window(ctx);
        self.rectangle_window(ctx);
        if !self.edit.arrange.open {
            return;
        }
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        egui::Window::new(t!("layout.arrange.array_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                let a = &mut self.edit.arrange;
                egui::Grid::new("array-grid")
                    .spacing([16.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(t!("layout.arrange.rows"));
                        ui.add(egui::DragValue::new(&mut a.rows).range(1..=ARRAY_MAX))
                            .on_hover_text(t!("layout.arrange.rows.tip"));
                        ui.end_row();
                        ui.label(t!("layout.arrange.columns"));
                        ui.add(egui::DragValue::new(&mut a.columns).range(1..=ARRAY_MAX))
                            .on_hover_text(t!("layout.arrange.columns.tip"));
                        ui.end_row();
                        ui.label(t!("layout.arrange.pitch_across"));
                        ui.add(
                            egui::DragValue::new(&mut a.pitch_x)
                                .range(0.1..=PITCH_MAX)
                                .speed(0.1),
                        )
                        .on_hover_text(t!("layout.arrange.pitch_across.tip"));
                        ui.end_row();
                        ui.label(t!("layout.arrange.pitch_down"));
                        ui.add(
                            egui::DragValue::new(&mut a.pitch_y)
                                .range(0.1..=PITCH_MAX)
                                .speed(0.1),
                        )
                        .on_hover_text(t!("layout.arrange.pitch_down.tip"));
                        ui.end_row();
                    });
                ui.add_space(6.0);
                ui.checkbox(&mut a.renumber, t!("layout.arrange.renumber_references"))
                    .on_hover_text(t!("layout.arrange.renumber_references.tip"));
                ui.add_space(6.0);
                ui.label(t!(
                    "layout.arrange.copies_summary",
                    count = (a.rows * a.columns).saturating_sub(1)
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            a.rows * a.columns >= 2,
                            egui::Button::new(t!("layout.arrange.make_array")),
                        )
                        .on_hover_text(t!("layout.arrange.make_array.tip"))
                        .on_disabled_hover_text(t!("layout.arrange.make_array_disabled.tip"))
                        .clicked()
                    {
                        go = true;
                    }
                    if ui
                        .button(t!("layout.arrange.cancel"))
                        .on_hover_text(t!("layout.arrange.cancel.tip"))
                        .clicked()
                    {
                        cancel = true;
                    }
                });
                ui.add_space(6.0);
            });
        if go {
            self.run_array();
        }
        if !open || cancel {
            self.edit.arrange.open = false;
        }
    }
}
