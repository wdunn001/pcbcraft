//! Via span controls: the start and end layer pickers in the properties
//! panel and the board-level list of spans a via may use.

use super::*;
use crate::a11y::Named;
use pcbcraft_doc::Layer;

/// Read-only facts about a via's span, for the properties rows.
pub(crate) fn via_span_rows(project: &Project, via: &pcbcraft_doc::Via) -> Vec<(String, String)> {
    let (upper, lower) = project.via_span(via);
    vec![
        (
            t!("board.via_span.span_label"),
            t!(
                "board.via_span.layers_range",
                from = project.layer_name(upper),
                to = project.layer_name(lower)
            ),
        ),
        (
            t!("board.via_span.kind_label"),
            project.via_kind(via).label().to_string(),
        ),
    ]
}

/// Plain sentence for the board tree line of a via.
pub(crate) fn via_tree_span(project: &Project, via: &pcbcraft_doc::Via) -> String {
    let (upper, lower) = project.via_span(via);
    t!(
        "board.via_span.tree_line",
        from = project.layer_name(upper),
        to = project.layer_name(lower),
        kind = project.via_kind(via).label()
    )
}

impl App {
    /// Start and end pickers for the selected via, limited to allowed spans.
    pub(crate) fn via_span_controls(&mut self, ui: &mut egui::Ui, id: Id) {
        let Some(via) = self.project.board.vias.iter().find(|v| v.id == id).cloned() else {
            return;
        };
        let allowed = self.project.allowed_via_spans();
        let (cur_from, cur_to) = self.project.via_span(&via);
        let name = |l: Layer| self.project.layer_name(l);
        let mut starts: Vec<Layer> = vec![];
        for (a, _) in &allowed {
            if !starts.contains(a) {
                starts.push(*a);
            }
        }
        let ends: Vec<Layer> = allowed
            .iter()
            .filter(|(a, _)| *a == cur_from)
            .map(|(_, b)| *b)
            .collect();
        let mut pick: Option<(Layer, Layer)> = None;
        ui.add_space(8.0);
        ui.label(
            crate::fonts::section_caption(t!("board.via_span.copper_span_section"))
                .color(self.muted()),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(t!("board.via_span.start_layer"));
            egui::ComboBox::from_id_salt(("via_span_start", id))
                .selected_text(name(cur_from))
                .show_ui(ui, |ui| {
                    for s in &starts {
                        if ui.selectable_label(*s == cur_from, name(*s)).clicked() && *s != cur_from
                        {
                            let end = allowed
                                .iter()
                                .find(|(a, b)| a == s && *b == cur_to)
                                .or_else(|| allowed.iter().find(|(a, _)| a == s))
                                .map(|(_, b)| *b);
                            if let Some(end) = end {
                                pick = Some((*s, end));
                            }
                        }
                    }
                })
                .response
                .named(&t!("a11y.start_layer"))
                .on_hover_text(t!("board.via_span.start_layer.tip"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("board.via_span.end_layer"));
            egui::ComboBox::from_id_salt(("via_span_end", id))
                .selected_text(name(cur_to))
                .show_ui(ui, |ui| {
                    for e in &ends {
                        if ui.selectable_label(*e == cur_to, name(*e)).clicked() && *e != cur_to {
                            pick = Some((cur_from, *e));
                        }
                    }
                })
                .response
                .named(&t!("a11y.end_layer"))
                .on_hover_text(t!("board.via_span.end_layer.tip"));
        });
        ui.add_space(4.0);
        if let Some(note) = pcbcraft_rules::via_aspect_warning(&self.project, &via) {
            ui.label(crate::fonts::caption(note).color(Color32::from_rgb(220, 160, 40)))
                .on_hover_text(t!("board.via_span.aspect_warning.tip"));
        }
        ui.add_space(6.0);
        if let Some((a, b)) = pick {
            self.run(
                "via.set_span",
                json!({"id": id, "from_layer": name(a), "to_layer": name(b)}),
            );
        }
    }

    /// Board-level list of spans a via may use, with add and remove.
    pub(crate) fn via_spans_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(
            crate::fonts::section_caption(t!("board.via_span.spans_section")).color(self.muted()),
        );
        ui.add_space(4.0);
        let allowed = self.project.allowed_via_spans();
        let extra = self.project.board.via_spans.clone();
        let mut remove: Option<(Layer, Layer)> = None;
        for (a, b) in &allowed {
            let custom = extra.contains(&(a.index(), b.index()));
            ui.horizontal(|ui| {
                ui.label(t!(
                    "board.via_span.layers_range",
                    from = self.project.layer_name(*a),
                    to = self.project.layer_name(*b)
                ));
                if custom
                    && ui
                        .tap_button(t!("board.via_span.remove"))
                        .on_hover_text(t!("board.via_span.remove.tip"))
                        .clicked()
                {
                    remove = Some((*a, *b));
                }
            });
        }
        let layers = self.project.copper_layers();
        if layers.len() > 2 {
            let key = egui::Id::new("via_span_add");
            let (mut x, mut y): (usize, usize) = ui
                .data(|d| d.get_temp(key))
                .unwrap_or((0, layers.len().saturating_sub(1)));
            x = x.min(layers.len() - 1);
            y = y.min(layers.len() - 1);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("via_span_add_from")
                    .selected_text(self.project.layer_name(layers[x]))
                    .show_ui(ui, |ui| {
                        for (i, l) in layers.iter().enumerate() {
                            ui.selectable_value(&mut x, i, self.project.layer_name(*l));
                        }
                    })
                    .response
                    .named(&t!("a11y.new_span_start_layer"))
                    .on_hover_text(t!("board.via_span.add_from.tip"));
                ui.label(t!("board.via_span.to"));
                egui::ComboBox::from_id_salt("via_span_add_to")
                    .selected_text(self.project.layer_name(layers[y]))
                    .show_ui(ui, |ui| {
                        for (i, l) in layers.iter().enumerate() {
                            ui.selectable_value(&mut y, i, self.project.layer_name(*l));
                        }
                    })
                    .response
                    .named(&t!("a11y.new_span_end_layer"))
                    .on_hover_text(t!("board.via_span.add_to.tip"));
            });
            ui.data_mut(|d| d.insert_temp(key, (x, y)));
            if ui
                .button(t!("board.via_span.allow_span"))
                .on_hover_text(t!("board.via_span.allow_span.tip"))
                .clicked()
            {
                self.run(
                    "via.allow_span",
                    json!({
                        "from_layer": self.project.layer_name(layers[x]),
                        "to_layer": self.project.layer_name(layers[y]),
                        "allow": true
                    }),
                );
            }
        }
        if let Some((a, b)) = remove {
            self.run(
                "via.allow_span",
                json!({
                    "from_layer": self.project.layer_name(a),
                    "to_layer": self.project.layer_name(b),
                    "allow": false
                }),
            );
        }
        ui.add_space(8.0);
    }
}

#[cfg(test)]
mod tooltip_copy_tests {
    fn via_start_layer_tip() -> String {
        pcbcraft_text::lookup("board.via_span.start_layer.tip", &[])
    }

    #[test]
    fn via_start_layer_tip_explains_micro_via_in_plain_words() -> Result<(), String> {
        let tip = via_start_layer_tip();
        if !tip.contains("upper copper layer") {
            return Err("via start-layer tip should name copper".to_string());
        }
        if tip.contains("laser-drilled blind") {
            return Err(
                "via start-layer tip should not call micro a laser-drilled blind".to_string(),
            );
        }
        if !tip.contains("Through joins both outer layers") {
            return Err("via start-layer tip should explain through spans".to_string());
        }
        if !tip.contains("blind reaches one") {
            return Err("via start-layer tip should explain blind spans".to_string());
        }
        if !tip.contains("buried reaches neither") {
            return Err("via start-layer tip should explain buried spans".to_string());
        }
        Ok(())
    }

    #[test]
    fn english_micro_via_tooltip_states_0_25_mm_depth_limit() -> Result<(), String> {
        let tip = via_start_layer_tip();
        if !tip.contains("0.25") || !tip.contains("mm") {
            return Err(
                "via start-layer tip should state micro vias are at most 0.25 mm deep".to_string(),
            );
        }
        if !tip.contains("at most 0.25 mm deep") {
            return Err("via start-layer tip should say micro is at most 0.25 mm deep".to_string());
        }
        Ok(())
    }

    #[test]
    fn english_micro_via_tooltip_still_states_depth_not_wider_than_hole() -> Result<(), String> {
        let tip = via_start_layer_tip();
        if !tip.contains("no deeper than its hole is wide") {
            return Err(
                "via start-layer tip should say micro depth is no more than the hole width"
                    .to_string(),
            );
        }
        Ok(())
    }
}
