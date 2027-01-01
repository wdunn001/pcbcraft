//! Properties section for a selected track: the width that would meet a
//! target impedance, and the Tune length action with its before and after.
use super::*;
use crate::a11y::Named;
use pcbcraft_text::format_length_mm;

/// What the last Tune length run reported, kept for display under the button.
#[derive(Clone, Debug, Default)]
pub(crate) struct TuneReport {
    pub before: f64,
    pub after: f64,
    pub target: f64,
    pub delay_before: Option<f64>,
    pub delay_after: Option<f64>,
    pub warnings: Vec<String>,
    pub note: String,
}

/// Fields the section needs; held on the app as one value.
#[derive(Clone, Debug)]
pub(crate) struct ImpedanceUi {
    pub target_ohm: f64,
    pub tune_target: f64,
    pub tune_tolerance: f64,
    pub tune_rounded: bool,
    pub report: Option<TuneReport>,
}

impl Default for ImpedanceUi {
    fn default() -> Self {
        Self {
            target_ohm: 50.0,
            tune_target: 0.0,
            tune_tolerance: 0.1,
            tune_rounded: false,
            report: None,
        }
    }
}

impl App {
    /// Read-only engine call that leaves the status line alone.
    fn quiet_report(&self, command: &str, params: Value) -> Option<Value> {
        let s = self.session.lock().ok()?;
        s.peek(command, params).ok()
    }

    pub(crate) fn impedance_section(&mut self, ui: &mut egui::Ui, track: Id, net: Id) {
        let unit = self.project.unit.clone();
        let ohm = format!(" {}", t!("unit.ohm"));
        ui.add_space(12.0);
        ui.label(crate::fonts::section_caption(t!("board.impedance.section")).color(self.muted()));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(t!("board.impedance.target"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.impedance_ui.target_ohm)
                    .range(1.0..=1000.0)
                    .speed(0.5)
                    .suffix(ohm.clone()),
                2,
            ))
            .named(&t!("settings.project.classes.impedance_target"))
            .on_hover_text(t!("board.impedance.target.tip"));
        });
        let target = self.impedance_ui.target_ohm;
        let row = self
            .quiet_report("net.impedance", json!({"net": net, "target": target}))
            .and_then(|v| v.get("rows").and_then(|r| r.get(0)).cloned());
        match row {
            Some(r) if r.get("impedance_ohm").is_some() => {
                let num = |k: &str| r.get(k).and_then(Value::as_f64);
                let width = num("width").unwrap_or(0.0);
                let ohms = num("impedance_ohm").unwrap_or(0.0);
                ui.label(t!(
                    "board.impedance.now_reading",
                    ohms = format!("{ohms:.1}"),
                    width = format_length_mm(width, unit.as_str())
                ))
                .on_hover_text(t!("board.impedance.now_reading.tip"));
                match num("recommended_width") {
                    Some(w) => {
                        ui.label(crate::fonts::strong(t!(
                            "board.impedance.suggested_width",
                            width = format_length_mm(w, unit.as_str())
                        )))
                        .on_hover_text(t!("board.impedance.suggested_width.tip"));
                        let (lo, hi) = (target * 0.9, target * 1.1);
                        ui.label(
                            crate::fonts::caption(t!(
                                "board.impedance.fab_band",
                                lo = format!("{lo:.0}"),
                                hi = format!("{hi:.0}")
                            ))
                            .color(self.muted()),
                        );
                        if ui
                            .button(t!("board.impedance.use_suggested_width"))
                            .on_hover_text(t!("board.impedance.use_suggested_width.tip"))
                            .clicked()
                        {
                            self.track_width = w;
                        }
                    }
                    None => {
                        ui.label(
                            r.get("advice")
                                .and_then(Value::as_str)
                                .map(String::from)
                                .unwrap_or_else(|| t!("board.impedance.no_width_reaches")),
                        );
                    }
                }
                let inputs = t!(
                    "board.impedance.inputs_line",
                    thickness = format_length_mm(self.project.board.thickness, unit.as_str()),
                    er = format!("{:.2}", self.project.board.er),
                    copper = format_length_mm(num("copper_mm").unwrap_or(0.0), unit.as_str()),
                    copper_source = r
                        .get("copper_source")
                        .and_then(Value::as_str)
                        .unwrap_or("default"),
                    eeff = format!("{:.2}", num("eeff").unwrap_or(0.0))
                );
                ui.label(crate::fonts::caption(inputs).color(self.muted()))
                    .on_hover_text(t!("board.impedance.inputs_line.tip"));
                if let Some(note) = r.get("validity").and_then(Value::as_str) {
                    ui.label(crate::fonts::caption(note).color(self.muted()));
                }
            }
            _ => {
                ui.label(t!("board.impedance.no_estimate"));
            }
        }
        self.tune_section(ui, track, net);
    }

    fn net_length(&self, net: Id) -> f64 {
        self.project
            .board
            .tracks
            .iter()
            .filter(|t| t.net == net)
            .map(track_length)
            .sum()
    }

    pub(crate) fn tune_section(&mut self, ui: &mut egui::Ui, track: Id, net: Id) {
        let unit = self.project.unit.clone();
        ui.add_space(12.0);
        ui.label(
            crate::fonts::section_caption(t!("board.impedance.tune_section")).color(self.muted()),
        );
        ui.add_space(4.0);
        let now = self.net_length(net);
        if self.impedance_ui.tune_target <= 0.0 {
            self.impedance_ui.tune_target = (now + 5.0).clamp(0.1, 10000.0);
        }
        ui.label(t!(
            "board.impedance.connection_length",
            length = format_length_mm(now, &unit)
        ))
        .on_hover_text(t!("board.impedance.connection_length.tip"));
        ui.horizontal(|ui| {
            ui.label(t!("board.impedance.tune_target"));
            crate::number_entry::length_mm_drag(
                ui,
                &mut self.impedance_ui.tune_target,
                &unit,
                3,
                |d| {
                    d.range(pcbcraft_text::length_mm_range(0.1, 10000.0, &unit))
                        .speed(pcbcraft_text::length_mm_to_project(0.1, &unit))
                },
            )
            .named(&t!("a11y.tuning_target"))
            .on_hover_text(t!("board.impedance.tune_target.tip"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("board.impedance.allowed_miss"));
            crate::number_entry::length_mm_drag(
                ui,
                &mut self.impedance_ui.tune_tolerance,
                &unit,
                3,
                |d| {
                    d.range(pcbcraft_text::length_mm_range(0.01, 10.0, &unit))
                        .speed(pcbcraft_text::length_mm_to_project(0.01, &unit))
                },
            )
            .named(&t!("a11y.allowed_miss"))
            .on_hover_text(t!("board.impedance.allowed_miss.tip"));
        });
        ui.checkbox(
            &mut self.impedance_ui.tune_rounded,
            t!("board.impedance.rounded_bends"),
        )
        .on_hover_text(t!("board.impedance.rounded_bends.tip"));
        if ui
            .button(t!("board.impedance.tune_length"))
            .on_hover_text(t!("board.impedance.tune_length.tip"))
            .clicked()
        {
            let params = json!({
                "track": track,
                "target": self.impedance_ui.tune_target,
                "tolerance": self.impedance_ui.tune_tolerance,
                "style": if self.impedance_ui.tune_rounded { "rounded" } else { "trombone" },
            });
            let outcome = self
                .session
                .lock()
                .map_err(|_| "Session unavailable".to_string())
                .and_then(|mut s| {
                    s.execute("track.tune_length", params, Some(self.revision))
                        .map_err(|e| e.to_string())
                });
            match outcome {
                Ok(v) => {
                    let r = v.pointer("/result").cloned().unwrap_or(Value::Null);
                    let f = |k: &str| r.get(k).and_then(Value::as_f64);
                    self.impedance_ui.report = Some(TuneReport {
                        before: f("before").unwrap_or(0.0),
                        after: f("after").unwrap_or(0.0),
                        target: f("target").unwrap_or(0.0),
                        delay_before: f("delay_ps_before"),
                        delay_after: f("delay_ps_after"),
                        warnings: r
                            .get("warnings")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .map(String::from)
                                    .collect()
                            })
                            .unwrap_or_default(),
                        note: t!("board.impedance.via_barrels_note"),
                    });
                    self.message = t!(
                        "dialogs.run.command_committed",
                        command = "track.tune_length"
                    );
                    if let Some(first) = r.get("ids").and_then(|i| i.get(0)).and_then(Value::as_u64)
                    {
                        self.selected = Some(first);
                    }
                }
                Err(e) => {
                    self.impedance_ui.report = None;
                    self.message = e;
                }
            }
            self.refresh();
        }
        if let Some(rep) = self.impedance_ui.report.clone() {
            ui.add_space(4.0);
            ui.label(t!(
                "board.impedance.tune_result",
                before = format_length_mm(rep.before, &unit),
                after = format_length_mm(rep.after, &unit),
                target = format_length_mm(rep.target, &unit)
            ));
            if let (Some(a), Some(b)) = (rep.delay_before, rep.delay_after) {
                ui.label(
                    crate::fonts::caption(t!(
                        "board.impedance.delay_range",
                        before = format!("{a:.1}"),
                        after = format!("{b:.1}")
                    ))
                    .color(self.muted()),
                );
            }
            for w in &rep.warnings {
                ui.label(crate::fonts::caption(w).color(self.muted()));
            }
            ui.label(crate::fonts::caption(&rep.note).color(self.muted()));
        }
    }
}
