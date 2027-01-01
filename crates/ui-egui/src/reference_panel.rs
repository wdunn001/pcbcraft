//! Settings section for reference pictures: attach a PNG, place it under the
//! board, and trace its dark parts into silk, mask, a machine layer or copper.
//! The form values live in the egui context so the app struct stays small.
use super::*;
use crate::a11y::Named;
use crate::number_entry::edit_cancelled;
use pcbcraft_text::{lookup, plural_format};
use std::collections::BTreeMap;

use pcbcraft_text::Catalog;

/// Status text after tracing outlines, with the right plural for `added`.
pub fn traced_outline_message(catalog: &Catalog, added: u64, target_label_key: &str) -> String {
    let count = added.to_string();
    let target = lookup(target_label_key, &[]);
    plural_format(
        catalog,
        "settings.reference_image.traced",
        added,
        &[("count", &count), ("target", &target)],
    )
}

const TARGETS: [(&str, &str, &str); 6] = [
    (
        "board.reference_panel.target.front_silk",
        "silk_front",
        "board.reference_panel.target.front_silk.tip",
    ),
    (
        "board.reference_panel.target.back_silk",
        "silk_back",
        "board.reference_panel.target.back_silk.tip",
    ),
    (
        "board.reference_panel.target.front_mask",
        "mask_front",
        "board.reference_panel.target.front_mask.tip",
    ),
    (
        "board.reference_panel.target.back_mask",
        "mask_back",
        "board.reference_panel.target.back_mask.tip",
    ),
    (
        "board.reference_panel.target.machine_layer",
        "layer",
        "board.reference_panel.target.machine_layer.tip",
    ),
    (
        "board.reference_panel.target.copper",
        "copper",
        "board.reference_panel.target.copper.tip",
    ),
];

#[derive(Clone)]
struct Form {
    path: String,
    reference: Option<Id>,
    target: usize,
    threshold: u32,
    smooth: f64,
    net: Option<Id>,
    layer: Option<Id>,
    /// Pending opacity, scale, x and y per picture, held while being edited.
    edits: BTreeMap<Id, [f64; 4]>,
}
impl Default for Form {
    fn default() -> Self {
        Self {
            path: String::new(),
            reference: None,
            target: 0,
            threshold: 128,
            smooth: 0.05,
            net: None,
            layer: None,
            edits: BTreeMap::new(),
        }
    }
}

impl App {
    pub(crate) fn reference_image_section(&mut self, ui: &mut egui::Ui) {
        let unit = self.project.unit.clone();
        let per_px = pcbcraft_text::length_per_px_suffix(&unit);
        let key = egui::Id::new("reference-image-form");
        let mut form: Form = ui.data_mut(|d| d.get_temp(key)).unwrap_or_default();
        ui.label(
            crate::fonts::section_caption(t!("board.reference_panel.section")).color(self.muted()),
        );
        field_help(ui, "board.reference_panel.help", self.muted());
        ui.add_space(4.0);
        ui.add(
            crate::targets::text_field(&mut form.path)
                .hint_text(t!("board.reference_panel.path_hint"))
                .desired_width(180.0),
        )
        .named(&t!("a11y.png_file_path"))
        .on_hover_text(t!("board.reference_panel.path.tip"));
        if ui
            .button(t!("board.reference_panel.attach"))
            .on_hover_text(t!("board.reference_panel.attach.tip"))
            .clicked()
        {
            let path = form.path.trim().to_string();
            let name = std::path::Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.run("file.attach_binary", json!({"name": name, "path": path}));
            if self
                .project
                .files
                .iter()
                .any(|f| f.name == name && f.is_binary())
            {
                self.run(
                    "reference_image.add",
                    json!({"file": name, "view": "pcb", "x": 0.0, "y": 0.0}),
                );
                form.reference = self.project.reference_images.last().map(|r| r.id);
            }
        }
        let pictures = self.project.reference_images.clone();
        if form
            .reference
            .is_none_or(|id| !pictures.iter().any(|r| r.id == id))
        {
            form.reference = pictures.first().map(|r| r.id);
        }
        for r in &pictures {
            ui.add_space(6.0);
            ui.label(t!(
                "board.reference_panel.file_line",
                file = r.file.as_str(),
                view = if r.view == "pcb" {
                    t!("board.reference_panel.view_board")
                } else {
                    t!("board.reference_panel.view_sheet")
                }
            ));
            let saved = [r.opacity, r.scale, r.x, r.y];
            let mut edit = form.edits.remove(&r.id).unwrap_or(saved);
            let mut commit = false;
            let mut cancelled = false;
            ui.horizontal(|ui| {
                ui.label(t!("board.reference_panel.opacity"));
                let resp = ui
                    .add(
                        egui::DragValue::new(&mut edit[0])
                            .range(0.0..=1.0)
                            .speed(0.01),
                    )
                    .named(&t!("a11y.picture_opacity"))
                    .on_hover_text(t!("board.reference_panel.opacity.tip"));
                commit |= resp.drag_stopped() || resp.lost_focus();
                cancelled |= edit_cancelled(ui, &resp);
                ui.label(t!("board.reference_panel.size"));
                let mut scale_display = pcbcraft_text::length_mm_to_project(edit[1], &unit);
                let resp = ui
                    .add(crate::number_entry::localized_active(
                        egui::DragValue::new(&mut scale_display)
                            .range(pcbcraft_text::length_mm_range(0.001, 100.0, &unit))
                            .speed(pcbcraft_text::length_mm_to_project(0.005, &unit))
                            .suffix(per_px.clone()),
                        3,
                    ))
                    .named(&t!("a11y.picture_size"))
                    .on_hover_text(t!("board.reference_panel.size.tip"));
                if resp.changed() {
                    edit[1] = pcbcraft_text::length_project_to_mm(scale_display, &unit);
                }
                commit |= resp.drag_stopped() || resp.lost_focus();
                cancelled |= edit_cancelled(ui, &resp);
            });
            ui.horizontal(|ui| {
                ui.label(t!("board.reference_panel.top_left"));
                for (slot, tip_key) in [
                    (2, "board.reference_panel.left_edge.tip"),
                    (3, "board.reference_panel.top_edge.tip"),
                ] {
                    let name_key = if slot == 2 {
                        "board.reference_panel.left_edge"
                    } else {
                        "board.reference_panel.top_edge"
                    };
                    let resp =
                        crate::number_entry::length_mm_drag(ui, &mut edit[slot], &unit, 3, |d| {
                            d.speed(pcbcraft_text::length_mm_to_project(0.1, &unit))
                        })
                        .named(&lookup(name_key, &[]))
                        .on_hover_text(lookup(tip_key, &[]));
                    commit |= resp.drag_stopped() || resp.lost_focus();
                    cancelled |= edit_cancelled(ui, &resp);
                }
            });
            // A cancelled edit keeps nothing: the next frame shows the saved numbers.
            if !cancelled && edit != saved {
                if commit {
                    let [opacity, scale, x, y] = edit;
                    self.run(
                        "reference_image.set",
                        json!({"id": r.id, "opacity": opacity, "scale": scale, "x": x, "y": y}),
                    );
                } else {
                    form.edits.insert(r.id, edit);
                }
            }
            ui.horizontal(|ui| {
                let (show_label, show_tip) = if r.visible {
                    (
                        t!("board.reference_panel.hide"),
                        t!("board.reference_panel.hide.tip"),
                    )
                } else {
                    (
                        t!("board.reference_panel.show"),
                        t!("board.reference_panel.show.tip"),
                    )
                };
                if ui.button(show_label).on_hover_text(show_tip).clicked() {
                    self.run(
                        "reference_image.set",
                        json!({"id": r.id, "visible": !r.visible}),
                    );
                }
                if ui
                    .button(t!("board.reference_panel.remove_picture"))
                    .on_hover_text(t!("board.reference_panel.remove_picture.tip"))
                    .clicked()
                {
                    form.edits.remove(&r.id);
                    self.run("reference_image.remove", json!({"id": r.id}));
                }
            });
        }
        if let Some(reference) = form.reference {
            ui.add_space(8.0);
            ui.label(
                crate::fonts::section_caption(t!("board.reference_panel.trace_section"))
                    .color(self.muted()),
            );
            field_help(ui, "board.reference_panel.trace_help", self.muted());
            if pictures.len() > 1 {
                egui::ComboBox::from_label(t!("board.reference_panel.picture"))
                    .selected_text(
                        pictures
                            .iter()
                            .find(|r| r.id == reference)
                            .map_or("", |r| r.file.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for r in &pictures {
                            ui.selectable_value(&mut form.reference, Some(r.id), &r.file);
                        }
                    })
                    .response
                    .on_hover_text(t!("board.reference_panel.picture.tip"));
            }
            egui::ComboBox::from_label(t!("board.reference_panel.target"))
                .selected_text(lookup(TARGETS[form.target].0, &[]))
                .show_ui(ui, |ui| {
                    for (i, (label_key, _, tip_key)) in TARGETS.iter().enumerate() {
                        ui.selectable_value(&mut form.target, i, lookup(label_key, &[]))
                            .on_hover_text(lookup(tip_key, &[]));
                    }
                })
                .response
                .on_hover_text(t!("board.reference_panel.target.combo.tip"));
            match TARGETS[form.target].1 {
                "layer" => {
                    let layers: Vec<(Id, String)> = self
                        .project
                        .board
                        .user_layers
                        .iter()
                        .map(|l| (l.id, l.name.clone()))
                        .collect();
                    if form
                        .layer
                        .is_none_or(|id| !layers.iter().any(|(l, _)| *l == id))
                    {
                        form.layer = layers.first().map(|(l, _)| *l);
                    }
                    if layers.is_empty() {
                        field_help(ui, "board.reference_panel.add_layer_first", self.muted());
                    }
                    egui::ComboBox::from_label(t!("board.reference_panel.layer"))
                        .selected_text(
                            layers
                                .iter()
                                .find(|(l, _)| Some(*l) == form.layer)
                                .map_or("", |(_, n)| n.as_str()),
                        )
                        .show_ui(ui, |ui| {
                            for (id, name) in &layers {
                                ui.selectable_value(&mut form.layer, Some(*id), name);
                            }
                        })
                        .response
                        .on_hover_text(t!("board.reference_panel.layer.tip"));
                }
                "copper" => {
                    let nets: Vec<(Id, String)> = self
                        .project
                        .nets
                        .iter()
                        .map(|n| (n.id, n.name.clone()))
                        .collect();
                    if form
                        .net
                        .is_none_or(|id| !nets.iter().any(|(n, _)| *n == id))
                    {
                        form.net = nets.first().map(|(n, _)| *n);
                    }
                    if nets.is_empty() {
                        field_help(ui, "board.reference_panel.make_net_first", self.muted());
                    }
                    egui::ComboBox::from_label(t!("board.reference_panel.net"))
                        .selected_text(
                            nets.iter()
                                .find(|(n, _)| Some(*n) == form.net)
                                .map_or("", |(_, name)| name.as_str()),
                        )
                        .show_ui(ui, |ui| {
                            for (id, name) in &nets {
                                ui.selectable_value(&mut form.net, Some(*id), name);
                            }
                        })
                        .response
                        .on_hover_text(t!("board.reference_panel.net.tip"));
                }
                _ => {}
            }
            ui.horizontal(|ui| {
                ui.label(t!("board.reference_panel.threshold"));
                ui.add(egui::DragValue::new(&mut form.threshold).range(0..=255))
                    .named(&t!("a11y.threshold"))
                    .on_hover_text(t!("board.reference_panel.threshold.tip"));
                ui.label(t!("board.reference_panel.smoothing"));
                crate::number_entry::length_mm_drag(ui, &mut form.smooth, &unit, 3, |d| {
                    d.range(pcbcraft_text::length_mm_range(0.0, 10.0, &unit))
                        .speed(pcbcraft_text::length_mm_to_project(0.01, &unit))
                })
                .named(&t!("a11y.smoothing"))
                .on_hover_text(t!("board.reference_panel.smoothing.tip"));
            });
            if ui
                .button(t!("board.reference_panel.trace"))
                .on_hover_text(t!("board.reference_panel.trace.tip"))
                .clicked()
            {
                let target = TARGETS[form.target];
                let mut params = json!({
                    "reference": reference,
                    "target": target.1,
                    "threshold": form.threshold,
                    "smooth": form.smooth,
                });
                if let Some(layer) = form.layer.filter(|_| target.1 == "layer") {
                    params["layer"] = json!(layer);
                }
                if let Some(net) = form.net.filter(|_| target.1 == "copper") {
                    params["net"] = json!(net);
                }
                let result = self.run_and_keep("image.trace", params);
                self.refresh();
                if let Some(added) = result.get("added").and_then(Value::as_u64) {
                    self.message = traced_outline_message(&self.catalog, added, target.0);
                }
            }
        }
        ui.data_mut(|d| d.insert_temp(key, form));
    }
}
