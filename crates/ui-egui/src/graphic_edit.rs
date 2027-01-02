//! Properties and rotation for board silk and mask graphics drawn on the layout.
//!
//! Context: free board graphics could be picked and moved, but the tree named
//! them by shape kind only and Properties showed read-only rows. Board lines
//! imported without a print layer had the same gap. This file adds editable
//! words, stroke or text size, top or bottom fabrication side, and
//! ties the R shortcut to `graphic.rotate` and board silk text to `text.set`.
//! Local rules: every change is an engine command; drafts live in egui memory
//! until a field commits.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs for `graphic.set`, `graphic.rotate`, `text.set`, and `text.rotate`
//! - crates/ui-egui/src/properties.rs (calls [`App::graphic_controls`] and [`App::board_text_controls`])
//!
//! # Do not
//! - Edit schematic sheet graphics here; board fabrication sublayers only.

use super::*;
use crate::a11y::Named;
use crate::ui_kit::{
    button::{Size, secondary_button},
    form_row::{FormWidth, form_row},
    number_field::{NumberSpec, number_field},
    section::section,
    segmented::{Segment, SegmentedStyle, segmented_styled},
};
use pcbcraft_doc::{BoardText, GRAPHIC_SUBLAYERS, Graphic, Layer};

fn board_fabrication_graphic(project: &Project, id: Id) -> Option<Graphic> {
    project
        .graphics
        .iter()
        .find(|g| {
            g.id == id
                && g.layer == "board"
                && (g.sublayer.is_empty() || GRAPHIC_SUBLAYERS.contains(&g.sublayer.as_str()))
        })
        .cloned()
}

fn fabrication_kind_index(sublayer: &str) -> usize {
    if sublayer.ends_with("Mask") { 1 } else { 0 }
}

fn fabrication_sublayer(kind: usize, front: bool) -> &'static str {
    match (kind, front) {
        (0, true) => "F.SilkS",
        (0, false) => "B.SilkS",
        (1, true) => "F.Mask",
        (1, false) => "B.Mask",
        (_, true) => "F.SilkS",
        (_, false) => "B.SilkS",
    }
}

fn board_silk_text(project: &Project, id: Id) -> Option<BoardText> {
    let bottom = project.bottom_layer();
    project
        .board
        .texts
        .iter()
        .find(|t| t.id == id && (t.layer == Layer::Front || t.layer == bottom))
        .cloned()
}

fn graphic_side_index(sublayer: &str) -> usize {
    if sublayer.starts_with('B') { 1 } else { 0 }
}

fn silk_text_side_index(layer: Layer, bottom: Layer) -> usize {
    if layer == bottom { 1 } else { 0 }
}

fn flipped_sublayer(sublayer: &str, front: bool) -> Option<&'static str> {
    match sublayer {
        "F.SilkS" | "B.SilkS" => {
            if front {
                Some("F.SilkS")
            } else {
                Some("B.SilkS")
            }
        }
        "F.Mask" | "B.Mask" => {
            if front {
                Some("F.Mask")
            } else {
                Some("B.Mask")
            }
        }
        _ => None,
    }
}

impl App {
    /// Properties for silk words placed with the drawing tool (`text.place`).
    ///
    /// # Rules
    /// - Text commits on Enter or when the field loses focus as `text.set`.
    /// - Size commits on change as `text.set`.
    /// - Side is one `text.set` per pick on the top or bottom control.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs for `text.set` and `text.rotate`
    ///
    /// # Do not
    /// - Run a command while typing; only on commit.
    pub(crate) fn board_text_controls(&mut self, ui: &mut egui::Ui, id: Id) {
        let Some(text) = board_silk_text(&self.project, id) else {
            return;
        };
        let bottom = self.project.bottom_layer();
        let mut size = text.size;
        let mut size_changed = false;
        let mut side_pick = silk_text_side_index(text.layer, bottom);
        let text_key = egui::Id::new(("board-text-draft", id));
        let mut text_commit: Option<String> = None;
        section(
            ui,
            "board-text",
            &t!("props.graphic"),
            &t!("props.graphic.tip"),
            |ui| {
                let mut words: String = ui
                    .data(|d| d.get_temp(text_key))
                    .unwrap_or_else(|| text.text.clone());
                form_row(ui, FormWidth::Aside, &t!("props.value"), None, None, |ui| {
                    let r = ui
                        .add(crate::targets::text_field(&mut words).desired_width(140.0))
                        .on_hover_text(t!("props.graphic.text.tip"))
                        .named(&t!("props.value"));
                    if r.changed() {
                        ui.data_mut(|d| d.insert_temp(text_key, words.clone()));
                    }
                    if r.lost_focus() {
                        ui.data_mut(|d| d.remove::<String>(text_key));
                        text_commit = Some(words.trim().to_owned());
                    } else if !r.has_focus() && !r.changed() {
                        ui.data_mut(|d| d.remove::<String>(text_key));
                    }
                });
                let spec = NumberSpec {
                    width: 110.0,
                    min: 0.1,
                    max: 50.0,
                    ..NumberSpec::default()
                };
                size_changed = form_row(
                    ui,
                    FormWidth::Aside,
                    &t!("library.graphic.text_size"),
                    None,
                    None,
                    |ui| {
                        number_field(
                            ui,
                            "prop-board-text-size",
                            &mut size,
                            &spec,
                            &t!("library.graphic.text_size"),
                            &t!("props.graphic.text_size.tip"),
                        )
                        .changed()
                    },
                );
                let side_label = t!("props.side");
                let (top_tip, bottom_tip) = (t!("props.side_top.tip"), t!("props.side_bottom.tip"));
                // Short names: the full layer names do not fit the control column of the aside.
                let (top_label, bottom_label) =
                    (t!("workspace.side_top"), t!("workspace.side_bottom"));
                let items = [
                    Segment::text(&top_label, &top_tip),
                    Segment::text(&bottom_label, &bottom_tip),
                ];
                form_row(ui, FormWidth::Aside, &side_label, None, None, |ui| {
                    segmented_styled(
                        ui,
                        "board-text-side",
                        &mut side_pick,
                        &items,
                        SegmentedStyle {
                            group_name: Some(&side_label),
                            ..Default::default()
                        },
                    );
                });
                ui.horizontal(|ui| {
                    if secondary_button(
                        ui,
                        None,
                        &t!("board.inspector.rotate_90_r"),
                        &command_tip("text.rotate"),
                        Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        self.rotate_graphic(id);
                    }
                });
            },
        );
        if let Some(words) = text_commit
            && !words.is_empty()
            && words != text.text
        {
            self.run("text.set", json!({"id": id, "text": words}));
        }
        if size_changed && size.is_finite() && (size - text.size).abs() > 1e-9 {
            self.run("text.set", json!({"id": id, "size": size}));
        }
        let want_front = side_pick == 0;
        let want_layer = if want_front { Layer::Front } else { bottom };
        if want_layer != text.layer {
            self.run(
                "text.set",
                json!({
                    "id": id,
                    "layer": self.project.layer_name(want_layer),
                }),
            );
        }
    }

    /// Properties for a selected board silk or mask graphic.
    ///
    /// # Rules
    /// - Text commits on Enter or when the field loses focus as `graphic.set`.
    /// - Width or text size commits on change as `graphic.set`.
    /// - Side is one `graphic.set` per pick on the top or bottom control.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs for `graphic.set`
    ///
    /// # Do not
    /// - Run a command while typing; only on commit.
    pub(crate) fn graphic_controls(&mut self, ui: &mut egui::Ui, id: Id) {
        let Some(graphic) = board_fabrication_graphic(&self.project, id) else {
            return;
        };
        let is_text = graphic.shape == "text";
        let is_circle = graphic.shape == "circle";
        let width_label = if is_text {
            t!("library.graphic.text_size")
        } else if is_circle {
            t!("library.graphic.radius")
        } else {
            t!("library.graphic.stroke")
        };
        let width_tip = if is_text {
            t!("props.graphic.text_size.tip")
        } else if is_circle {
            t!("props.graphic.radius.tip")
        } else {
            t!("props.graphic.width.tip")
        };
        let empty_sublayer = graphic.sublayer.is_empty();
        let mut width = graphic.width;
        let mut width_changed = false;
        let mut kind_pick = fabrication_kind_index(&graphic.sublayer);
        let mut kind_changed = false;
        let mut side_pick = graphic_side_index(&graphic.sublayer);
        let mut side_changed = false;
        let text_key = egui::Id::new(("graphic-text-draft", id));
        let mut text_commit: Option<String> = None;
        section(
            ui,
            "board-graphic",
            &t!("props.graphic"),
            &t!("props.graphic.tip"),
            |ui| {
                if is_text {
                    let mut text: String = ui
                        .data(|d| d.get_temp(text_key))
                        .unwrap_or_else(|| graphic.text.clone());
                    form_row(ui, FormWidth::Aside, &t!("props.value"), None, None, |ui| {
                        let r = ui
                            .add(crate::targets::text_field(&mut text).desired_width(140.0))
                            .on_hover_text(t!("props.graphic.text.tip"))
                            .named(&t!("props.value"));
                        if r.changed() {
                            ui.data_mut(|d| d.insert_temp(text_key, text.clone()));
                        }
                        if r.lost_focus() {
                            ui.data_mut(|d| d.remove::<String>(text_key));
                            text_commit = Some(text.trim().to_owned());
                        } else if !r.has_focus() && !r.changed() {
                            ui.data_mut(|d| d.remove::<String>(text_key));
                        }
                    });
                }
                let spec = NumberSpec {
                    width: 110.0,
                    min: 0.01,
                    max: 1000.0,
                    ..NumberSpec::default()
                };
                if empty_sublayer {
                    let fab_label = t!("props.graphic.fabrication");
                    let silk_label = t!("props.graphic.fabrication_silk");
                    let mask_label = t!("props.graphic.fabrication_mask");
                    let (silk_tip, mask_tip) = (
                        t!("props.graphic.fabrication_silk.tip"),
                        t!("props.graphic.fabrication_mask.tip"),
                    );
                    let items = [
                        Segment::text(&silk_label, &silk_tip),
                        Segment::text(&mask_label, &mask_tip),
                    ];
                    kind_changed = form_row(ui, FormWidth::Aside, &fab_label, None, None, |ui| {
                        segmented_styled(
                            ui,
                            "graphic-fabrication",
                            &mut kind_pick,
                            &items,
                            SegmentedStyle {
                                group_name: Some(&fab_label),
                                ..Default::default()
                            },
                        )
                        .changed()
                    });
                }
                width_changed = form_row(ui, FormWidth::Aside, &width_label, None, None, |ui| {
                    number_field(
                        ui,
                        "prop-graphic-width",
                        &mut width,
                        &spec,
                        &width_label,
                        &width_tip,
                    )
                    .changed()
                });
                let side_label = t!("props.side");
                let (top_tip, bottom_tip) = (t!("props.side_top.tip"), t!("props.side_bottom.tip"));
                // Short names: the full layer name is in the General rows above.
                let (top_label, bottom_label) =
                    (t!("workspace.side_top"), t!("workspace.side_bottom"));
                let items = [
                    Segment::text(&top_label, &top_tip),
                    Segment::text(&bottom_label, &bottom_tip),
                ];
                side_changed = form_row(ui, FormWidth::Aside, &side_label, None, None, |ui| {
                    segmented_styled(
                        ui,
                        "graphic-side",
                        &mut side_pick,
                        &items,
                        SegmentedStyle {
                            group_name: Some(&side_label),
                            ..Default::default()
                        },
                    )
                    .changed()
                });
                ui.horizontal(|ui| {
                    if secondary_button(
                        ui,
                        None,
                        &t!("board.inspector.rotate_90_r"),
                        &command_tip("graphic.rotate"),
                        Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        self.rotate_graphic(id);
                    }
                });
            },
        );
        if let Some(text) = text_commit
            && !text.is_empty()
            && text != graphic.text
        {
            self.run("graphic.set", json!({"id": id, "text": text}));
        }
        if width_changed && width.is_finite() && width > 0.0 && (width - graphic.width).abs() > 1e-9
        {
            self.run("graphic.set", json!({"id": id, "width": width}));
        }
        let want_front = side_pick == 0;
        if empty_sublayer && (kind_changed || side_changed) {
            let next = fabrication_sublayer(kind_pick, want_front);
            self.run("graphic.set", json!({"id": id, "sublayer": next}));
        } else if let Some(next) = flipped_sublayer(&graphic.sublayer, want_front)
            && next != graphic.sublayer.as_str()
        {
            self.run("graphic.set", json!({"id": id, "sublayer": next}));
        }
    }

    /// Turn one selected graphic or board silk text ninety degrees when R does not apply to a part.
    pub(crate) fn rotate_graphic(&mut self, id: Id) {
        if let Some(t) = board_silk_text(&self.project, id) {
            self.run(
                "text.rotate",
                json!({"id": id, "degrees": t.rotation + 90.0}),
            );
            return;
        }
        if board_fabrication_graphic(&self.project, id).is_some()
            || self
                .project
                .graphics
                .iter()
                .any(|g| g.id == id && g.layer == "schematic")
        {
            self.run("graphic.rotate", json!({"id": id, "degrees": 90.0}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_geom::Point;

    fn board_line(id: Id, sublayer: &str) -> Graphic {
        Graphic {
            id,
            layer: "board".into(),
            shape: "line".into(),
            points: vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)],
            width: 0.15,
            text: String::new(),
            rotation: 0.0,
            sublayer: sublayer.into(),
            color: String::new(),
        }
    }

    #[test]
    fn selecting_board_drawing_with_empty_sublayer_shows_word_or_stroke_controls() {
        let mut project = Project::default();
        project.graphics.push(board_line(1, ""));
        assert!(
            board_fabrication_graphic(&project, 1).is_some(),
            "an empty sublayer board line is editable"
        );
        project.graphics.push(board_line(2, "F.SilkS"));
        assert!(board_fabrication_graphic(&project, 2).is_some());
        project.graphics.push(board_line(3, "F.Cu"));
        assert!(
            board_fabrication_graphic(&project, 3).is_none(),
            "a copper sublayer is not a fabrication graphic"
        );
    }

    #[test]
    fn empty_sublayer_drawing_can_move_to_silk_or_mask_or_panel_explains_why_not() {
        assert_eq!(fabrication_sublayer(0, true), "F.SilkS");
        assert_eq!(fabrication_sublayer(0, false), "B.SilkS");
        assert_eq!(fabrication_sublayer(1, true), "F.Mask");
        assert_eq!(fabrication_sublayer(1, false), "B.Mask");
        assert!(flipped_sublayer("", true).is_none());
    }
}
