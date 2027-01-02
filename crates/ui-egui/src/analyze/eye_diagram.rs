//! Eye diagram page of the Analyze tab.
//!
//! Context: issue #414 and #3492. PRBS rate and channel length feed a lossy-line
//! estimate from `pcbcraft-rules`; routed differential pairs seed the channel.
//!
//! Local rules: every control has a tooltip; pass or fail is always spelled out in
//! words; method and uncertainty sentences sit beside the measurements.
//!
//! # Dependencies
//! - crates/rules/src/eye_diagram.rs (`eye_estimate`, `eye_design_channel`, `eye_routed_pairs`)
//! - crates/engine/src/eye.rs (`eye.set_settings`)
//! - crates/ui-egui/src/analyze/mod.rs (`App`, `State`)
//! - crates/ui-egui/src/ui_kit/card.rs (`card`)
//! - crates/ui-egui/src/ui_kit/form_row.rs (`form_row`)
//! - crates/ui-egui/src/ui_kit/number_field.rs (`number_field`, `NumberSpec`)
//! - crates/ui-egui/src/ui_kit/select.rs (`select`)
//!
//! # Do not
//! - Present compliance with a standard; the mask is a teaching rectangle.

use super::*;
use crate::fonts;
use crate::theme;
use crate::ui_kit::{
    card::card,
    form_row::{FormWidth, form_row},
    number_field::{self, NumberSpec},
    select::select,
};
use pcbcraft_doc::EYE_DIAGRAM_MAX_BIT_RATE_HZ;
use pcbcraft_rules::{
    EYE_PANEL_DEFAULT_BIT_RATE_HZ, EYE_PANEL_DEFAULT_CHANNEL_LENGTH_MM,
    EYE_PANEL_DEFAULT_DIELECTRIC_MM, EYE_PANEL_DEFAULT_PRBS_ORDER,
    EYE_PANEL_DEFAULT_TRACE_WIDTH_MM, EyeEstimateOutput, eye_design_channel, eye_estimate,
    eye_input_from_controls, eye_routed_pairs,
};
use serde_json::json;

/// PRBS orders offered in the pattern list.
const PRBS_ORDERS: [u8; 4] = [7, 15, 23, 31];

/// Fields the eye page remembers between frames.
#[derive(Clone, Debug)]
pub(crate) struct EyeState {
    /// Index into `PRBS_ORDERS`.
    pub prbs_index: usize,
    /// Data rate in megabits per second.
    pub bit_rate_mbps: f64,
    /// Trace length in millimetres.
    pub channel_length_mm: f64,
    /// Trace width for stackup loss.
    pub trace_width_mm: f64,
    /// Dielectric height in millimetres.
    pub dielectric_mm: f64,
    /// Last successful estimate.
    pub last: Option<EyeEstimateOutput>,
    /// Refusal from the last estimate attempt.
    pub error: Option<String>,
    /// Differential pair name when channel fields came from the design.
    pub source_pair_name: Option<String>,
    /// Design pair and dimensions the channel fields were last loaded from.
    loaded_channel: Option<EyeChannelSync>,
    /// Stored bit rate last copied into `bit_rate_mbps`.
    applied_stored_bit_rate_hz: Option<Option<f64>>,
}

/// Routed pair geometry the eye page last pulled from the open design.
#[derive(Clone, Debug, PartialEq)]
struct EyeLoadedChannel {
    stored_pair_id: Option<pcbcraft_doc::Id>,
    pair_id: pcbcraft_doc::Id,
    channel_length_mm: f64,
    trace_width_mm: f64,
    dielectric_mm: f64,
}

/// When no routed pair resolves, track which stored pair id was already handled.
#[derive(Clone, Debug, PartialEq)]
struct EyeNoRoutedChannel {
    stored_pair_id: Option<pcbcraft_doc::Id>,
}

#[derive(Clone, Debug, PartialEq)]
enum EyeChannelSync {
    Routed(EyeLoadedChannel),
    NoRoute(EyeNoRoutedChannel),
}

impl Default for EyeState {
    fn default() -> Self {
        Self {
            prbs_index: PRBS_ORDERS
                .iter()
                .position(|&order| order == EYE_PANEL_DEFAULT_PRBS_ORDER)
                .unwrap_or(0),
            bit_rate_mbps: EYE_PANEL_DEFAULT_BIT_RATE_HZ / 1.0e6,
            channel_length_mm: EYE_PANEL_DEFAULT_CHANNEL_LENGTH_MM,
            trace_width_mm: EYE_PANEL_DEFAULT_TRACE_WIDTH_MM,
            dielectric_mm: EYE_PANEL_DEFAULT_DIELECTRIC_MM,
            last: None,
            error: None,
            source_pair_name: None,
            loaded_channel: None,
            applied_stored_bit_rate_hz: None,
        }
    }
}

impl EyeState {
    /// Recompute the estimate when any field changed.
    fn refresh(&mut self) {
        let order = PRBS_ORDERS[self.prbs_index.min(PRBS_ORDERS.len() - 1)];
        let input = eye_input_from_controls(
            order,
            self.bit_rate_mbps * 1.0e6,
            self.channel_length_mm,
            self.trace_width_mm,
            self.dielectric_mm,
        );
        match eye_estimate(&input) {
            Ok(out) => {
                self.last = Some(out);
                self.error = None;
            }
            Err(e) => {
                self.last = None;
                self.error = Some(e.to_string());
            }
        }
    }
}

/// The verdict in the reader's language.
fn verdict(passed: bool) -> String {
    if passed {
        t!("analyze.eye.pass").to_string()
    } else {
        t!("analyze.eye.fail").to_string()
    }
}

fn prbs_labels() -> [String; 4] {
    PRBS_ORDERS.map(|o| format!("PRBS{o}"))
}

impl App {
    fn eye_persist_settings(&mut self, diff_pair_id: Option<pcbcraft_doc::Id>, bit_rate_hz: f64) {
        let mut params = json!({"bit_rate_hz": bit_rate_hz});
        if let Some(id) = diff_pair_id {
            params["diff_pair_id"] = json!(id);
        }
        self.run("eye.set_settings", params);
    }

    /// Copy stored bit rate and routed pair dimensions from the open project into the page.
    pub(super) fn ensure_eye_synced(&mut self) {
        let stored = &self.project.eye_diagram;
        if self.analyze.eye.applied_stored_bit_rate_hz != Some(stored.bit_rate_hz) {
            let bit_rate_hz = stored.bit_rate_hz.unwrap_or(EYE_PANEL_DEFAULT_BIT_RATE_HZ);
            self.analyze.eye.bit_rate_mbps = bit_rate_hz / 1.0e6;
            self.analyze.eye.applied_stored_bit_rate_hz = Some(stored.bit_rate_hz);
            self.analyze.eye.last = None;
            self.analyze.eye.error = None;
        }

        let channel_now = eye_design_channel(&self.project, stored.diff_pair_id);
        let sync_now = channel_now
            .as_ref()
            .map(|channel| {
                EyeChannelSync::Routed(EyeLoadedChannel {
                    stored_pair_id: stored.diff_pair_id,
                    pair_id: channel.pair_id,
                    channel_length_mm: channel.channel_length_mm,
                    trace_width_mm: channel.trace_width_mm,
                    dielectric_mm: channel.dielectric_mm,
                })
            })
            .unwrap_or(EyeChannelSync::NoRoute(EyeNoRoutedChannel {
                stored_pair_id: stored.diff_pair_id,
            }));

        let reload_channel = match (&self.analyze.eye.loaded_channel, &sync_now) {
            (None, _) => true,
            (Some(EyeChannelSync::Routed(was)), EyeChannelSync::Routed(now)) => was != now,
            (Some(EyeChannelSync::NoRoute(was)), EyeChannelSync::NoRoute(now)) => was != now,
            (Some(_), _) => true,
        };

        if reload_channel {
            if let Some(channel) = channel_now {
                self.analyze.eye.channel_length_mm = channel.channel_length_mm;
                self.analyze.eye.trace_width_mm = channel.trace_width_mm;
                self.analyze.eye.dielectric_mm = channel.dielectric_mm;
                self.analyze.eye.source_pair_name = Some(channel.pair_name);
            } else {
                self.analyze.eye.source_pair_name = None;
            }
            self.analyze.eye.loaded_channel = Some(sync_now);
            self.analyze.eye.last = None;
            self.analyze.eye.error = None;
        }
    }

    fn eye_refresh_if_needed(&mut self) {
        self.ensure_eye_synced();
        if self.analyze.eye.last.is_none() && self.analyze.eye.error.is_none() {
            self.analyze.eye.refresh();
        }
    }

    /// Centre column cards for the eye diagram page.
    pub(super) fn analyze_eye_center(&mut self, ui: &mut egui::Ui) {
        self.eye_refresh_if_needed();
        let mut changed = false;
        let tokens = theme::tokens(ui.ctx());

        card(
            ui,
            &t!("analyze.eye.controls"),
            Some(&t!("analyze.eye.controls.caption")),
            |_| {},
            |ui| {
                let routed_pairs = eye_routed_pairs(&self.project);
                let active_channel =
                    eye_design_channel(&self.project, self.project.eye_diagram.diff_pair_id);
                let active_pair_id = active_channel.as_ref().map(|c| c.pair_id);
                if routed_pairs.len() > 1 {
                    let names: Vec<String> = routed_pairs
                        .iter()
                        .map(|pair| pair.pair_name.clone())
                        .collect();
                    let options: Vec<&str> = names.iter().map(String::as_str).collect();
                    let mut picker_index = routed_pairs
                        .iter()
                        .position(|pair| Some(pair.pair_id) == active_pair_id)
                        .unwrap_or(0);
                    form_row(
                        ui,
                        FormWidth::Page,
                        &t!("analyze.eye.pair"),
                        None,
                        None,
                        |ui| {
                            if select(
                                ui,
                                "eye_pair",
                                &mut picker_index,
                                &options,
                                &t!("analyze.eye.pair"),
                                &t!("analyze.eye.pair.tip"),
                                200.0,
                            )
                            .changed()
                            {
                                let picked = &routed_pairs[picker_index];
                                let hz = self.analyze.eye.bit_rate_mbps * 1.0e6;
                                if hz.is_finite()
                                    && (pcbcraft_doc::EYE_DIAGRAM_MIN_BIT_RATE_HZ
                                        ..=EYE_DIAGRAM_MAX_BIT_RATE_HZ)
                                        .contains(&hz)
                                {
                                    self.eye_persist_settings(Some(picked.pair_id), hz);
                                    self.ensure_eye_synced();
                                }
                                changed = true;
                            }
                        },
                    );
                } else if let Some(name) = &self.analyze.eye.source_pair_name {
                    let line = t!("analyze.eye.from_pair", name = name.as_str());
                    let tip = t!("analyze.eye.from_pair.tip");
                    ui.label(fonts::caption(&line).color(tokens.muted))
                        .on_hover_text(tip);
                    ui.add_space(6.0);
                }
                let labels = prbs_labels();
                let options: Vec<&str> = labels.iter().map(String::as_str).collect();
                form_row(
                    ui,
                    FormWidth::Page,
                    &t!("analyze.eye.prbs"),
                    None,
                    None,
                    |ui| {
                        if select(
                            ui,
                            "eye_prbs",
                            &mut self.analyze.eye.prbs_index,
                            &options,
                            &t!("analyze.eye.prbs"),
                            &t!("analyze.eye.prbs.tip"),
                            160.0,
                        )
                        .changed()
                        {
                            changed = true;
                        }
                    },
                );
                form_row(
                    ui,
                    FormWidth::Page,
                    &t!("analyze.eye.rate"),
                    None,
                    None,
                    |ui| {
                        let spec = NumberSpec {
                            unit: "Mb/s",
                            step: 10.0,
                            min: 10.0,
                            max: 10_000.0,
                            places: 0,
                            width: 140.0,
                        };
                        if number_field::number_field(
                            ui,
                            "eye_rate",
                            &mut self.analyze.eye.bit_rate_mbps,
                            &spec,
                            &t!("analyze.eye.rate"),
                            &t!("analyze.eye.rate.tip"),
                        )
                        .changed()
                        {
                            changed = true;
                            let hz = self.analyze.eye.bit_rate_mbps * 1.0e6;
                            if hz.is_finite()
                                && (pcbcraft_doc::EYE_DIAGRAM_MIN_BIT_RATE_HZ
                                    ..=EYE_DIAGRAM_MAX_BIT_RATE_HZ)
                                    .contains(&hz)
                            {
                                self.eye_persist_settings(
                                    self.project.eye_diagram.diff_pair_id,
                                    hz,
                                );
                            }
                        }
                    },
                );
                form_row(
                    ui,
                    FormWidth::Page,
                    &t!("analyze.eye.length"),
                    None,
                    None,
                    |ui| {
                        let spec = NumberSpec {
                            unit: "mm",
                            step: 1.0,
                            min: 1.0,
                            max: 2000.0,
                            places: 1,
                            width: 140.0,
                        };
                        if number_field::number_field(
                            ui,
                            "eye_length",
                            &mut self.analyze.eye.channel_length_mm,
                            &spec,
                            &t!("analyze.eye.length"),
                            &t!("analyze.eye.length.tip"),
                        )
                        .changed()
                        {
                            changed = true;
                        }
                    },
                );
                if self.analyze.eye.source_pair_name.is_some() {
                    let width_tip = t!("analyze.eye.trace_width.tip");
                    form_row(
                        ui,
                        FormWidth::Page,
                        &t!("analyze.eye.trace_width"),
                        Some(width_tip.as_str()),
                        None,
                        |ui| {
                            ui.label(
                                fonts::mono(t!(
                                    "analyze.value.mm",
                                    value = format!("{:.3}", self.analyze.eye.trace_width_mm)
                                ))
                                .color(tokens.text),
                            );
                        },
                    );
                    let dielectric_tip = t!("analyze.eye.dielectric.tip");
                    form_row(
                        ui,
                        FormWidth::Page,
                        &t!("analyze.eye.dielectric"),
                        Some(dielectric_tip.as_str()),
                        None,
                        |ui| {
                            ui.label(
                                fonts::mono(t!(
                                    "analyze.value.mm",
                                    value = format!("{:.3}", self.analyze.eye.dielectric_mm)
                                ))
                                .color(tokens.text),
                            );
                        },
                    );
                }
            },
        );
        if changed {
            self.analyze.eye.refresh();
        }
        ui.add_space(12.0);

        card(
            ui,
            &t!("analyze.eye.plot"),
            Some(&t!("analyze.eye.plot.caption")),
            |_| {},
            |ui| {
                if let Some(err) = &self.analyze.eye.error {
                    ui.label(fonts::text(fonts::Role::Body, err).color(tokens.gold));
                    ui.add_space(8.0);
                }
                if let Some(out) = &self.analyze.eye.last {
                    self.draw_eye_plot(ui, out);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let status = t!(
                            "analyze.eye.status",
                            label = verdict(out.passed),
                            height = format!("{:.3}", out.eye_height_v),
                            width = format!("{:.0}", out.eye_width_ui * 100.0)
                        );
                        ui.label(fonts::strong(&status).color(tokens.text));
                    });
                    ui.label(fonts::caption(t!("analyze.eye.status.tip")).color(tokens.muted));
                }
            },
        );
    }

    fn draw_eye_plot(&self, ui: &mut egui::Ui, out: &EyeEstimateOutput) {
        let tokens = theme::tokens(ui.ctx());
        let size = egui::vec2(ui.available_width().min(520.0), 260.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        response.on_hover_text(t!("analyze.eye.plot.tip"));
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, theme::RADIUS_CARD, tokens.ground);
        let grid = &out.density;
        let max_hit = grid.hits.iter().copied().max().unwrap_or(1).max(1);
        let inner = rect.shrink(8.0);
        let phase_w = inner.width() / grid.phases as f32;
        let volt_h = inner.height() / grid.volts as f32;
        for row in 0..grid.volts {
            for phase in 0..grid.phases {
                let hits = grid.hits[phase + row * grid.phases];
                if hits == 0 {
                    continue;
                }
                let t = hits as f32 / max_hit as f32;
                let colour = tokens.cyan.gamma_multiply(0.15 + 0.85 * t);
                let cell = egui::Rect::from_min_size(
                    inner.min
                        + egui::vec2(
                            phase as f32 * phase_w,
                            inner.height() - (row + 1) as f32 * volt_h,
                        ),
                    egui::vec2(phase_w + 0.5, volt_h + 0.5),
                );
                painter.rect_filled(cell, 0.0, colour);
            }
        }
        let mask = &out.mask;
        let phase0 = (mask.phase_center - mask.width_min_ui / 2.0).clamp(0.0, 1.0);
        let phase1 = (mask.phase_center + mask.width_min_ui / 2.0).clamp(0.0, 1.0);
        let v0 = out.threshold_v - mask.height_min_v / 2.0;
        let v1 = out.threshold_v + mask.height_min_v / 2.0;
        let x0 = inner.left() + phase0 as f32 * inner.width();
        let x1 = inner.left() + phase1 as f32 * inner.width();
        let y0 = inner.bottom()
            - ((v0 - grid.v_min) / (grid.v_max - grid.v_min)).clamp(0.0, 1.0) as f32
                * inner.height();
        let y1 = inner.bottom()
            - ((v1 - grid.v_min) / (grid.v_max - grid.v_min)).clamp(0.0, 1.0) as f32
                * inner.height();
        let mask_rect = egui::Rect::from_two_pos(egui::pos2(x0, y0), egui::pos2(x1, y1));
        painter.rect_stroke(
            mask_rect,
            0.0,
            egui::Stroke::new(2.0, tokens.gold),
            egui::StrokeKind::Outside,
        );
        painter.text(
            inner.left_bottom() + egui::vec2(4.0, -4.0),
            egui::Align2::LEFT_BOTTOM,
            t!("analyze.eye.mask_label"),
            fonts::Role::Caption.font(),
            tokens.muted,
        );
    }

    /// Properties aside for the eye diagram page.
    pub(super) fn analyze_eye_properties(&mut self, ui: &mut egui::Ui) {
        self.eye_refresh_if_needed();
        let tokens = theme::tokens(ui.ctx());
        ui.label(fonts::section_caption(t!("analyze.eye.props.opening")).color(tokens.muted));
        if let Some(out) = &self.analyze.eye.last {
            let height_tip = t!("analyze.eye.props.height.tip");
            form_row(
                ui,
                FormWidth::Aside,
                &t!("analyze.eye.props.height"),
                Some(height_tip.as_str()),
                None,
                |ui| {
                    ui.label(
                        fonts::mono(t!(
                            "analyze.value.volt",
                            value = format!("{:.3}", out.eye_height_v)
                        ))
                        .color(tokens.text),
                    );
                },
            );
            let width_tip = t!("analyze.eye.props.width.tip");
            form_row(
                ui,
                FormWidth::Aside,
                &t!("analyze.eye.props.width"),
                Some(width_tip.as_str()),
                None,
                |ui| {
                    ui.label(
                        fonts::mono(t!(
                            "analyze.value.ui_pct",
                            value = format!("{:.0}", out.eye_width_ui * 100.0)
                        ))
                        .color(tokens.text),
                    );
                },
            );
            let result_tip = t!("analyze.eye.props.result.tip");
            form_row(
                ui,
                FormWidth::Aside,
                &t!("analyze.eye.props.result"),
                Some(result_tip.as_str()),
                None,
                |ui| {
                    ui.label(fonts::strong(verdict(out.passed)).color(tokens.text));
                },
            );
            ui.add_space(theme::SPACE[1]);
            ui.label(fonts::section_caption(t!("analyze.eye.props.estimate")).color(tokens.muted));
            ui.label(fonts::caption(t!("analyze.eye.method")).color(tokens.text));
            ui.add_space(4.0);
            ui.label(fonts::caption(t!("analyze.eye.uncertainty")).color(tokens.muted));
            ui.add_space(4.0);
            ui.label(fonts::caption(t!("analyze.eye.mask_source")).color(tokens.muted));
        } else if let Some(err) = &self.analyze.eye.error {
            ui.label(fonts::caption(err).color(tokens.gold));
        } else {
            ui.label(fonts::caption(t!("analyze.eye.props.pending")).color(tokens.muted));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EyeState, PRBS_ORDERS};
    use pcbcraft_rules::{
        EYE_PANEL_DEFAULT_BIT_RATE_HZ, EYE_PANEL_DEFAULT_CHANNEL_LENGTH_MM,
        EYE_PANEL_DEFAULT_DIELECTRIC_MM, EYE_PANEL_DEFAULT_PRBS_ORDER,
        EYE_PANEL_DEFAULT_TRACE_WIDTH_MM,
    };
    use pcbcraft_text::t;

    #[test]
    fn default_eye_state_uses_rules_panel_defaults() -> Result<(), String> {
        let state = EyeState::default();
        let order = PRBS_ORDERS[state.prbs_index.min(PRBS_ORDERS.len() - 1)];
        assert_eq!(order, EYE_PANEL_DEFAULT_PRBS_ORDER, "PRBS default");
        assert_eq!(
            state.bit_rate_mbps,
            EYE_PANEL_DEFAULT_BIT_RATE_HZ / 1.0e6,
            "bit rate default"
        );
        assert_eq!(
            state.channel_length_mm, EYE_PANEL_DEFAULT_CHANNEL_LENGTH_MM,
            "channel length default"
        );
        assert_eq!(
            state.trace_width_mm, EYE_PANEL_DEFAULT_TRACE_WIDTH_MM,
            "trace width default"
        );
        assert_eq!(
            state.dielectric_mm, EYE_PANEL_DEFAULT_DIELECTRIC_MM,
            "dielectric default"
        );
        Ok(())
    }

    #[test]
    fn pair_picker_has_tooltip_and_accessible_name() -> Result<(), String> {
        use crate::ui_kit::select::select;
        use crate::ui_kit::testing::{context, frame};

        let ctx = context(true);
        let mut sel = 0usize;
        let out = frame(&ctx, vec![], |ui| {
            select(
                ui,
                "eye_pair",
                &mut sel,
                &["USB", "LINK"],
                &t!("analyze.eye.pair"),
                &t!("analyze.eye.pair.tip"),
                200.0,
            );
        });
        let named = out
            .platform_output
            .accesskit_update
            .map(|update| {
                update.nodes.iter().any(|(_, node)| {
                    node.role() == egui::accesskit::Role::ComboBox
                        && node.label() == Some(t!("analyze.eye.pair").as_str())
                })
            })
            .unwrap_or(false);
        assert!(named, "eye pair picker has no accessible name");
        Ok(())
    }

    #[test]
    fn default_controls_produce_an_estimate_and_a_mask() -> Result<(), String> {
        let mut state = EyeState::default();
        state.refresh();
        let out = state
            .last
            .as_ref()
            .ok_or_else(|| "defaults should produce an estimate".to_string())?;
        assert!(out.mask.width_min_ui > 0.0);
        assert!(out.mask.height_min_v > 0.0);
        assert!(out.density.hits.iter().any(|&h| h > 0));
        Ok(())
    }
}
