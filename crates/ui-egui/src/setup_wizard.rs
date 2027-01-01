//! Guided first-time board setup: size, stack, fab preset, defaults, and starter net classes.
use super::*;
use pcbcraft_doc::FAB_PRESET_NAMES;
use pcbcraft_engine::Command;
use pcbcraft_text::t;

type StackLayer = (&'static str, &'static str, f64);

const TWO_LAYERS: &[StackLayer] = &[
    ("Top copper", "copper", 0.035),
    ("Core", "core", 1.53),
    ("Bottom copper", "copper", 0.035),
];

const FOUR_LAYERS: &[StackLayer] = &[
    ("Top copper", "copper", 0.035),
    ("Prepreg", "prepreg", 0.2),
    ("Inner 1", "copper", 0.035),
    ("Core", "core", 0.86),
    ("Inner 2", "copper", 0.035),
    ("Prepreg 2", "prepreg", 0.2),
    ("Bottom copper", "copper", 0.035),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    BoardSize,
    Layers,
    FabPreset,
    Defaults,
    NetClasses,
    Summary,
}

/// Draft values for the setup wizard; lives on the app shell, not in the design file.
#[derive(Clone)]
pub(super) struct State {
    pub open: bool,
    step: Step,
    width: f64,
    height: f64,
    four_layers: bool,
    preset_index: usize,
    default_clearance: f64,
    default_width: f64,
    power_clearance: f64,
    power_width: f64,
    signal_clearance: f64,
    signal_width: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: false,
            step: Step::BoardSize,
            width: 60.0,
            height: 40.0,
            four_layers: true,
            preset_index: 0,
            default_clearance: 0.2,
            default_width: 0.25,
            power_clearance: 0.25,
            power_width: 0.4,
            signal_clearance: 0.2,
            signal_width: 0.25,
        }
    }
}

impl State {
    /// Opens the wizard with the board size and default copper rules from `project`.
    pub fn open_for_project(project: &Project) -> Self {
        Self {
            width: project.board.width,
            height: project.board.height,
            default_clearance: project.board.clearance,
            default_width: project.board.track_width,
            open: true,
            ..Self::default()
        }
    }

    fn preset_name(&self) -> Option<&'static str> {
        FAB_PRESET_NAMES.get(self.preset_index).copied()
    }

    fn stack_layers(&self) -> &'static [StackLayer] {
        if self.four_layers {
            FOUR_LAYERS
        } else {
            TWO_LAYERS
        }
    }

    fn board_size_ok(&self) -> Result<(), String> {
        if !self.width.is_finite() || !(5.0..=1000.0).contains(&self.width) {
            return Err(t!("setup.wizard.err.board_width"));
        }
        if !self.height.is_finite() || !(5.0..=1000.0).contains(&self.height) {
            return Err(t!("setup.wizard.err.board_height"));
        }
        Ok(())
    }

    fn mm_default_ok(v: f64, label: String) -> Result<(), String> {
        if !v.is_finite() || !(0.01..=10.0).contains(&v) {
            return Err(t!("setup.wizard.err.mm_range", label = label));
        }
        Ok(())
    }

    fn validate_step(&self) -> Result<(), String> {
        match self.step {
            Step::BoardSize => self.board_size_ok(),
            Step::Layers => Ok(()),
            Step::FabPreset => {
                if self.preset_name().is_none() {
                    return Err(t!("setup.wizard.err.pick_preset"));
                }
                Ok(())
            }
            Step::Defaults => {
                Self::mm_default_ok(self.default_clearance, t!("setup.wizard.clearance"))?;
                Self::mm_default_ok(self.default_width, t!("setup.wizard.track_width"))?;
                Ok(())
            }
            Step::NetClasses => {
                Self::mm_default_ok(self.power_clearance, t!("setup.wizard.power_clearance"))?;
                Self::mm_default_ok(self.power_width, t!("setup.wizard.power_width"))?;
                Self::mm_default_ok(self.signal_clearance, t!("setup.wizard.signal_clearance"))?;
                Self::mm_default_ok(self.signal_width, t!("setup.wizard.signal_width"))?;
                Ok(())
            }
            Step::Summary => Ok(()),
        }
    }

    fn finish_commands(&self) -> Result<Vec<Command>, String> {
        self.board_size_ok()?;
        let preset = self
            .preset_name()
            .ok_or_else(|| t!("setup.wizard.err.pick_preset"))?;
        Self::mm_default_ok(self.default_clearance, t!("setup.wizard.clearance"))?;
        Self::mm_default_ok(self.default_width, t!("setup.wizard.track_width"))?;
        Self::mm_default_ok(self.power_clearance, t!("setup.wizard.power_clearance"))?;
        Self::mm_default_ok(self.power_width, t!("setup.wizard.power_width"))?;
        Self::mm_default_ok(self.signal_clearance, t!("setup.wizard.signal_clearance"))?;
        Self::mm_default_ok(self.signal_width, t!("setup.wizard.signal_width"))?;

        let mut commands = vec![
            Command {
                command: "board.resize".into(),
                params: json!({"width": self.width, "height": self.height}),
            },
            Command {
                command: "board.clear_layer_records".into(),
                params: json!({}),
            },
        ];
        for (name, kind, thickness) in self.stack_layers() {
            commands.push(Command {
                command: "board.set_layer_record".into(),
                params: json!({"name": name, "kind": kind, "thickness": thickness}),
            });
        }
        commands.push(Command {
            command: "rules.preset_apply".into(),
            params: json!({"name": preset}),
        });
        commands.push(Command {
            command: "board.rules.set".into(),
            params: json!({"clearance": self.default_clearance}),
        });
        commands.push(Command {
            command: "board.track_width.set".into(),
            params: json!({"track_width": self.default_width}),
        });
        commands.push(Command {
            command: "netclass.add".into(),
            params: json!({
                "name": "Power",
                "clearance": self.power_clearance,
                "width": self.power_width,
                "nets": [],
            }),
        });
        commands.push(Command {
            command: "netclass.add".into(),
            params: json!({
                "name": "Signal",
                "clearance": self.signal_clearance,
                "width": self.signal_width,
                "nets": [],
            }),
        });
        Ok(commands)
    }

    fn advance(&mut self) -> Result<(), String> {
        self.validate_step()?;
        self.step = match self.step {
            Step::BoardSize => Step::Layers,
            Step::Layers => Step::FabPreset,
            Step::FabPreset => Step::Defaults,
            Step::Defaults => Step::NetClasses,
            Step::NetClasses => Step::Summary,
            Step::Summary => Step::Summary,
        };
        Ok(())
    }

    fn retreat(&mut self) {
        self.step = match self.step {
            Step::BoardSize => Step::BoardSize,
            Step::Layers => Step::BoardSize,
            Step::FabPreset => Step::Layers,
            Step::Defaults => Step::FabPreset,
            Step::NetClasses => Step::Defaults,
            Step::Summary => Step::NetClasses,
        };
    }
}

fn size_field(ui: &mut egui::Ui, label: &str, tip: &str, value: &mut f64) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(value)
                .speed(0.5)
                .range(5.0..=1000.0)
                .suffix(" mm"),
        )
        .named(label)
        .on_hover_text(tip);
    });
}

fn mm_field(ui: &mut egui::Ui, label: &str, tip: &str, value: &mut f64) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(value)
                .speed(0.01)
                .range(0.01..=10.0)
                .suffix(" mm"),
        )
        .named(label)
        .on_hover_text(tip);
    });
}

impl App {
    pub(super) fn setup_wizard_window(&mut self, ctx: &egui::Context) {
        if !self.setup_wizard.open {
            return;
        }
        let mut open = true;
        let mut w = self.setup_wizard.clone();
        egui::Window::new(t!("setup.wizard.title"))
            .open(&mut open)
            .collapsible(false)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.label(t!("setup.wizard.intro"));
                ui.add_space(6.0);
                match w.step {
                    Step::BoardSize => {
                        ui.label(crate::fonts::title(t!("setup.wizard.step.board_size")));
                        size_field(
                            ui,
                            &t!("setup.wizard.width"),
                            &t!("setup.wizard.width.tip"),
                            &mut w.width,
                        );
                        size_field(
                            ui,
                            &t!("setup.wizard.height"),
                            &t!("setup.wizard.height.tip"),
                            &mut w.height,
                        );
                    }
                    Step::Layers => {
                        ui.label(crate::fonts::title(t!("setup.wizard.step.layers")));
                        ui.label(t!("setup.wizard.stack_hint"));
                        let two_layers = t!("setup.wizard.two_layers");
                        let four_layers = t!("setup.wizard.four_layers");
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(!w.four_layers, &two_layers)
                                .on_hover_text(t!("setup.wizard.two_layers.tip"))
                                .clicked()
                            {
                                w.four_layers = false;
                            }
                            if ui
                                .selectable_label(w.four_layers, &four_layers)
                                .on_hover_text(t!("setup.wizard.four_layers.tip"))
                                .clicked()
                            {
                                w.four_layers = true;
                            }
                        });
                    }
                    Step::FabPreset => {
                        ui.label(crate::fonts::title(t!("setup.wizard.step.fab_preset")));
                        ui.label(t!("setup.wizard.preset_hint"));
                        let selected = w
                            .preset_name()
                            .map(str::to_owned)
                            .unwrap_or_else(|| t!("setup.wizard.preset.choose"));
                        let fab_preset = t!("setup.wizard.step.fab_preset");
                        egui::ComboBox::from_id_salt("setup-wizard-preset")
                            .selected_text(selected)
                            .show_ui(ui, |ui| {
                                for (i, name) in FAB_PRESET_NAMES.iter().enumerate() {
                                    if ui
                                        .selectable_value(&mut w.preset_index, i, *name)
                                        .on_hover_text(t!("setup.wizard.preset.tip"))
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            })
                            .response
                            .named(&fab_preset)
                            .on_hover_text(t!("setup.wizard.preset.pick.tip"));
                    }
                    Step::Defaults => {
                        ui.label(crate::fonts::title(t!("setup.wizard.step.defaults")));
                        mm_field(
                            ui,
                            &t!("setup.wizard.clearance"),
                            &t!("setup.wizard.clearance.tip"),
                            &mut w.default_clearance,
                        );
                        mm_field(
                            ui,
                            &t!("setup.wizard.track_width"),
                            &t!("setup.wizard.track_width.tip"),
                            &mut w.default_width,
                        );
                    }
                    Step::NetClasses => {
                        ui.label(crate::fonts::title(t!("setup.wizard.step.net_classes")));
                        ui.label(t!("setup.wizard.classes_hint"));
                        ui.label(t!("setup.wizard.class_power"));
                        mm_field(
                            ui,
                            &t!("setup.wizard.power_clearance"),
                            &t!("setup.wizard.power_clearance.tip"),
                            &mut w.power_clearance,
                        );
                        mm_field(
                            ui,
                            &t!("setup.wizard.power_width"),
                            &t!("setup.wizard.power_width.tip"),
                            &mut w.power_width,
                        );
                        ui.label(t!("setup.wizard.class_signal"));
                        mm_field(
                            ui,
                            &t!("setup.wizard.signal_clearance"),
                            &t!("setup.wizard.signal_clearance.tip"),
                            &mut w.signal_clearance,
                        );
                        mm_field(
                            ui,
                            &t!("setup.wizard.signal_width"),
                            &t!("setup.wizard.signal_width.tip"),
                            &mut w.signal_width,
                        );
                    }
                    Step::Summary => {
                        ui.label(crate::fonts::title(t!("setup.wizard.step.summary")));
                        let layers = if w.four_layers {
                            t!("setup.wizard.summary.layers_four")
                        } else {
                            t!("setup.wizard.summary.layers_two")
                        };
                        ui.label(t!(
                            "setup.wizard.summary.board",
                            width = format!("{:.1}", w.width),
                            height = format!("{:.1}", w.height),
                            layers = layers,
                        ));
                        if let Some(preset) = w.preset_name() {
                            ui.label(t!("setup.wizard.summary.preset", name = preset));
                        }
                        ui.label(t!(
                            "setup.wizard.summary.defaults",
                            clearance = format!("{:.3}", w.default_clearance),
                            width = format!("{:.3}", w.default_width),
                        ));
                        ui.label(t!(
                            "setup.wizard.summary.classes",
                            pc = format!("{:.3}", w.power_clearance),
                            pw = format!("{:.3}", w.power_width),
                            sc = format!("{:.3}", w.signal_clearance),
                            sw = format!("{:.3}", w.signal_width),
                        ));
                    }
                }
                if let Err(msg) = w.validate_step() {
                    ui.colored_label(egui::Color32::LIGHT_RED, msg);
                }
                ui.add_space(8.0);
                let mut wizard_seen = false;
                ui.horizontal(|ui| {
                    if ui
                        .button(t!("setup.wizard.skip"))
                        .on_hover_text(t!("setup.wizard.skip.tip"))
                        .clicked()
                    {
                        w.open = false;
                        wizard_seen = true;
                    }
                    if w.step != Step::BoardSize
                        && ui
                            .button(t!("setup.wizard.back"))
                            .on_hover_text(t!("setup.wizard.back.tip"))
                            .clicked()
                    {
                        w.retreat();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if w.step == Step::Summary {
                            if ui
                                .button(t!("setup.wizard.finish"))
                                .on_hover_text(t!("setup.wizard.finish.tip"))
                                .clicked()
                            {
                                match w.finish_commands() {
                                    Ok(commands) => {
                                        if self.run_batch(commands) {
                                            wizard_seen = true;
                                            w.open = false;
                                            self.width = w.width;
                                            self.height = w.height;
                                            self.track_width = w.default_width;
                                        }
                                    }
                                    Err(e) => self.message = e,
                                }
                            }
                        } else if ui
                            .button(t!("setup.wizard.next"))
                            .on_hover_text(t!("setup.wizard.next.tip"))
                            .clicked()
                            && let Err(e) = w.advance()
                        {
                            self.message = e;
                        }
                    });
                });
                if wizard_seen {
                    self.preferences.setup_wizard_seen = true;
                }
            });
        let still_open = w.open;
        self.setup_wizard = w;
        self.setup_wizard.open = open && still_open;
    }

    pub(super) fn open_setup_wizard(&mut self) {
        self.setup_wizard = State::open_for_project(&self.project);
    }

    /// Run the wizard finish commands as one undo step.
    ///
    /// # Rules
    /// - False when the batch is refused; the wizard must stay open and skip toolbar updates.
    fn run_batch(&mut self, commands: Vec<Command>) -> bool {
        let args = json!({
            "commands": commands,
            "expected_revision": self.revision,
        });
        let result = pcbcraft_mcp::call_tool(&self.session, "batch", &args);
        let success = result.get("isError").and_then(Value::as_bool) != Some(true);
        self.message = if success {
            t!("setup.wizard.applied")
        } else {
            result
                .pointer("/content/0/text")
                .and_then(Value::as_str)
                .map_or_else(|| t!("setup.wizard.failed"), refusal_text)
        };
        self.refresh();
        success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn open_for_project_reads_board_clearance_and_track_width() -> Result<(), String> {
        let mut project = Project::default();
        project.board.clearance = 0.17;
        project.board.track_width = 0.33;
        let state = State::open_for_project(&project);
        assert!(
            (state.default_clearance - 0.17).abs() < 1e-12,
            "the wizard should show the board clearance"
        );
        assert!(
            (state.default_width - 0.33).abs() < 1e-12,
            "the wizard should show the board track width"
        );
        Ok(())
    }

    #[test]
    fn finish_commands_record_default_track_width_on_the_board() -> Result<(), String> {
        let state = State {
            default_width: 0.42,
            ..Default::default()
        };
        let commands = state.finish_commands()?;
        let sends_track_width = commands.iter().any(|c| {
            c.command == "board.track_width.set"
                && c.params
                    .get("track_width")
                    .and_then(Value::as_f64)
                    .is_some_and(|v| (v - 0.42).abs() < 1e-9)
        });
        assert!(
            sends_track_width,
            "the wizard finish batch should set board track width"
        );
        Ok(())
    }
}
