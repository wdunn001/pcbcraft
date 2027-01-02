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

/// Board clearance and track width limits, matching the engine `fab_mm_ok` range.
const BOARD_MM_MIN: f64 = 0.001;
const BOARD_MM_MAX: f64 = 100.0;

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

/// Sentinel `preset_index` when no fab preset is chosen yet.
const NO_FAB_PRESET: usize = FAB_PRESET_NAMES.len();

/// Draft values for the setup wizard; lives on the app shell, not in the design file.
#[derive(Clone)]
pub(super) struct State {
    pub open: bool,
    step: Step,
    width: f64,
    height: f64,
    four_layers: bool,
    /// Layer count when the wizard opened; used with an explicit layer choice to detect reduction.
    opened_four_layers: bool,
    /// Set when the user picks two or four layers in the Layers step.
    layers_user_set: bool,
    preset_index: usize,
    /// Set when the user picks a preset in the Fab preset step.
    preset_user_set: bool,
    default_clearance: f64,
    default_width: f64,
    power_clearance: f64,
    power_width: f64,
    signal_clearance: f64,
    signal_width: f64,
}

fn push_wizard_netclass(
    commands: &mut Vec<Command>,
    project: &Project,
    name: &str,
    clearance: f64,
    width: f64,
) {
    if let Some(existing) = project.net_classes.iter().find(|c| c.name == name) {
        if (existing.clearance - clearance).abs() > 1e-12 {
            commands.push(Command {
                command: "netclass.clearance".into(),
                params: json!({"class": existing.id, "clearance": clearance}),
            });
        }
        if (existing.width - width).abs() > 1e-12 {
            commands.push(Command {
                command: "netclass.set".into(),
                params: json!({"class": existing.id, "width": width}),
            });
        }
    } else {
        commands.push(Command {
            command: "netclass.add".into(),
            params: json!({
                "name": name,
                "clearance": clearance,
                "width": width,
                "nets": [],
            }),
        });
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: false,
            step: Step::BoardSize,
            width: 60.0,
            height: 40.0,
            four_layers: true,
            opened_four_layers: true,
            layers_user_set: false,
            preset_index: 0,
            preset_user_set: false,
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
    /// Opens the wizard with board size, layer count, fab preset, clearance,
    /// track width and Power or Signal class drafts copied from `project`.
    pub fn open_for_project(project: &Project) -> Self {
        let four_layers = project.copper_layer_count() > 2;
        let preset_index = project
            .board
            .rules
            .as_ref()
            .and_then(|rules| rules.preset.as_deref())
            .and_then(|name| FAB_PRESET_NAMES.iter().position(|entry| *entry == name))
            .unwrap_or(NO_FAB_PRESET);
        let mut state = Self {
            width: project.board.width,
            height: project.board.height,
            default_clearance: project.board.clearance,
            default_width: project.board.track_width,
            four_layers,
            opened_four_layers: four_layers,
            preset_index,
            preset_user_set: false,
            open: true,
            ..Self::default()
        };
        if let Some(power) = project.net_classes.iter().find(|c| c.name == "Power") {
            state.power_clearance = power.clearance;
            state.power_width = power.width;
        }
        if let Some(signal) = project.net_classes.iter().find(|c| c.name == "Signal") {
            state.signal_clearance = signal.clearance;
            state.signal_width = signal.width;
        } else {
            state.signal_width = project.board.track_width;
        }
        state
    }

    #[cfg(test)]
    pub(crate) fn is_four_layer_draft(&self) -> bool {
        self.four_layers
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

    /// Whether Finish should clear and rebuild the stack from the wizard draft.
    fn should_replace_layer_stack(&self, project: &Project) -> bool {
        if self.four_layers != self.opened_four_layers {
            return true;
        }
        if !self.layers_user_set {
            return false;
        }
        let copper = project.copper_layer_count();
        if self.four_layers {
            copper > 4
        } else {
            copper != 2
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
        if !v.is_finite() || !(BOARD_MM_MIN..=BOARD_MM_MAX).contains(&v) {
            return Err(t!("setup.wizard.err.mm_range", label = label));
        }
        Ok(())
    }

    fn validate_step(&self) -> Result<(), String> {
        match self.step {
            Step::BoardSize => self.board_size_ok(),
            Step::Layers => Ok(()),
            Step::FabPreset => Ok(()),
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

    /// Builds the Finish batch. Existing `Power` and `Signal` classes get clearance and width
    /// updates; missing ones are created. Membership and other class fields are left alone.
    fn finish_commands(&self, project: &Project) -> Result<Vec<Command>, String> {
        self.board_size_ok()?;
        Self::mm_default_ok(self.default_clearance, t!("setup.wizard.clearance"))?;
        Self::mm_default_ok(self.default_width, t!("setup.wizard.track_width"))?;
        Self::mm_default_ok(self.power_clearance, t!("setup.wizard.power_clearance"))?;
        Self::mm_default_ok(self.power_width, t!("setup.wizard.power_width"))?;
        Self::mm_default_ok(self.signal_clearance, t!("setup.wizard.signal_clearance"))?;
        Self::mm_default_ok(self.signal_width, t!("setup.wizard.signal_width"))?;

        let mut commands = vec![Command {
            command: "board.resize".into(),
            params: json!({"width": self.width, "height": self.height}),
        }];
        if self.should_replace_layer_stack(project) {
            commands.push(Command {
                command: "board.clear_layer_records".into(),
                params: json!({}),
            });
            for (name, kind, thickness) in self.stack_layers() {
                commands.push(Command {
                    command: "board.set_layer_record".into(),
                    params: json!({"name": name, "kind": kind, "thickness": thickness}),
                });
            }
        }
        if self.preset_user_set {
            let preset = self
                .preset_name()
                .ok_or_else(|| t!("setup.wizard.err.pick_preset"))?;
            commands.push(Command {
                command: "rules.preset_apply".into(),
                params: json!({"name": preset}),
            });
        }
        commands.push(Command {
            command: "board.rules.set".into(),
            params: json!({"clearance": self.default_clearance}),
        });
        commands.push(Command {
            command: "board.track_width.set".into(),
            params: json!({"track_width": self.default_width}),
        });
        push_wizard_netclass(
            &mut commands,
            project,
            "Power",
            self.power_clearance,
            self.power_width,
        );
        push_wizard_netclass(
            &mut commands,
            project,
            "Signal",
            self.signal_clearance,
            self.signal_width,
        );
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

fn size_field(ui: &mut egui::Ui, label: &str, tip: &str, value: &mut f64, project_unit: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        crate::number_entry::length_mm_drag(ui, value, project_unit, 3, |d| {
            d.speed(pcbcraft_text::length_mm_to_project(0.5, project_unit))
                .range(pcbcraft_text::length_mm_range(5.0, 1000.0, project_unit))
        })
        .named(label)
        .on_hover_text(tip);
    });
}

fn mm_field(ui: &mut egui::Ui, label: &str, tip: &str, value: &mut f64, project_unit: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        crate::number_entry::length_mm_drag(ui, value, project_unit, 3, |d| {
            d.speed(pcbcraft_text::length_mm_to_project(0.01, project_unit))
                .range(pcbcraft_text::length_mm_range(
                    BOARD_MM_MIN,
                    BOARD_MM_MAX,
                    project_unit,
                ))
        })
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
        let unit = self.project.unit.clone();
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
                            &unit,
                        );
                        size_field(
                            ui,
                            &t!("setup.wizard.height"),
                            &t!("setup.wizard.height.tip"),
                            &mut w.height,
                            &unit,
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
                                w.layers_user_set = true;
                            }
                            if ui
                                .selectable_label(w.four_layers, &four_layers)
                                .on_hover_text(t!("setup.wizard.four_layers.tip"))
                                .clicked()
                            {
                                w.four_layers = true;
                                w.layers_user_set = true;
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
                                        w.preset_user_set = true;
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
                            &unit,
                        );
                        mm_field(
                            ui,
                            &t!("setup.wizard.track_width"),
                            &t!("setup.wizard.track_width.tip"),
                            &mut w.default_width,
                            &unit,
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
                            &unit,
                        );
                        mm_field(
                            ui,
                            &t!("setup.wizard.power_width"),
                            &t!("setup.wizard.power_width.tip"),
                            &mut w.power_width,
                            &unit,
                        );
                        ui.label(t!("setup.wizard.class_signal"));
                        mm_field(
                            ui,
                            &t!("setup.wizard.signal_clearance"),
                            &t!("setup.wizard.signal_clearance.tip"),
                            &mut w.signal_clearance,
                            &unit,
                        );
                        mm_field(
                            ui,
                            &t!("setup.wizard.signal_width"),
                            &t!("setup.wizard.signal_width.tip"),
                            &mut w.signal_width,
                            &unit,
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
                                match w.finish_commands(&self.project) {
                                    Ok(commands) => {
                                        self.run_batch(commands);
                                        wizard_seen = true;
                                        w.open = false;
                                        self.width = w.width;
                                        self.height = w.height;
                                        self.track_width = w.default_width;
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

    fn run_batch(&mut self, commands: Vec<Command>) {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_engine::Session;
    use serde_json::Value;

    fn run_wizard_finish(state: &State, session: &mut Session) -> Result<(), String> {
        let commands = state.finish_commands(&session.project)?;
        session.batch(&commands, None).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn netclass_add_names(commands: &[Command]) -> Vec<String> {
        commands
            .iter()
            .filter(|c| c.command == "netclass.add")
            .filter_map(|c| c.params.get("name").and_then(Value::as_str))
            .map(str::to_owned)
            .collect()
    }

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
        assert!(
            (state.signal_width - 0.33).abs() < 1e-12,
            "signal width should match the board track width when no Signal class exists"
        );
        Ok(())
    }

    #[test]
    fn new_board_signal_width_opens_at_default_track_width() -> Result<(), String> {
        let project = Project::default();
        let state = State::open_for_project(&project);
        assert!(
            (state.signal_width - project.board.track_width).abs() < 1e-12,
            "signal width should follow the board default track width"
        );
        assert!(
            (state.signal_width - 0.35).abs() < 1e-12,
            "a new board default track width is 0.35 mm"
        );
        Ok(())
    }

    fn layer_stack_commands(commands: &[Command]) -> bool {
        commands
            .iter()
            .any(|c| c.command == "board.clear_layer_records")
    }

    fn build_six_copper_session() -> Result<Session, String> {
        let mut session = Session::default();
        session
            .execute("board.clear_layer_records", json!({}), None)
            .map_err(|e| e.to_string())?;
        for i in 1..=6u8 {
            session
                .execute(
                    "board.set_layer_record",
                    json!({"name": format!("L{i}"), "kind": "copper", "thickness": 0.035}),
                    None,
                )
                .map_err(|e| e.to_string())?;
            if i < 6 {
                session
                    .execute(
                        "board.set_layer_record",
                        json!({"name": format!("P{i}"), "kind": "prepreg", "thickness": 0.2}),
                        None,
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(session)
    }

    #[test]
    fn two_layer_board_layers_step_opens_with_two_layers_selected() -> Result<(), String> {
        let project = Project::default();
        assert_eq!(project.copper_layer_count(), 2, "a new board is two layers");
        let state = State::open_for_project(&project);
        assert!(
            !state.is_four_layer_draft(),
            "the layers step should open with two layers selected"
        );
        Ok(())
    }

    #[test]
    fn fab_preset_step_reflects_board_rules_without_user_change() -> Result<(), String> {
        let mut project = Project::default();
        project.board.rules = Some(pcbcraft_doc::FabRules {
            preset: Some("OSH Park 2L".into()),
            ..Default::default()
        });
        let state = State::open_for_project(&project);
        assert_eq!(
            state.preset_name(),
            Some("OSH Park 2L"),
            "the fab preset step should show the board preset"
        );
        let commands = state.finish_commands(&project)?;
        assert!(
            !commands.iter().any(|c| c.command == "rules.preset_apply"),
            "finish without choosing a preset should leave fabrication rules alone"
        );
        Ok(())
    }

    #[test]
    fn net_classes_step_shows_existing_power_and_signal_values() -> Result<(), String> {
        use pcbcraft_doc::NetClass;
        let mut project = Project::default();
        for (name, clearance, width) in [("Power", 0.31, 0.55), ("Signal", 0.19, 0.21)] {
            project.net_classes.push(NetClass {
                id: project.net_classes.len() as u64 + 1,
                name: name.into(),
                clearance,
                width,
                min_width: None,
                max_width: None,
                target_length: None,
                length_tolerance: None,
                max_stub: None,
                via_diameter: None,
                via_drill: None,
                pair_width: None,
                pair_gap: None,
                nets: vec![],
                profile: None,
                impedance_target: None,
                impedance_tolerance_pct: None,
                line_structure: None,
                reference_layers: vec![],
                current: None,
                temperature_rise: None,
                working_voltage: None,
                insulation: None,
                return_path_rule: None,
                backdrill: Default::default(),
                fast: Default::default(),
                max_vias: Default::default(),
                target_impedance: Default::default(),
                corner_radius: Default::default(),
                min_radius: Default::default(),
                rise_time: Default::default(),
                max_length: Default::default(),
            });
        }
        let state = State::open_for_project(&project);
        assert!(
            (state.power_clearance - 0.31).abs() < 1e-12
                && (state.power_width - 0.55).abs() < 1e-12,
            "Power class values should appear in the net classes step"
        );
        assert!(
            (state.signal_clearance - 0.19).abs() < 1e-12
                && (state.signal_width - 0.21).abs() < 1e-12,
            "Signal class values should appear in the net classes step"
        );
        Ok(())
    }

    #[test]
    fn six_layer_board_explicit_four_layers_on_finish_yields_four_layer_stack_or_refusal()
    -> Result<(), String> {
        let mut session = build_six_copper_session()?;
        assert_eq!(
            session.project.copper_layer_count(),
            6,
            "the fixture is a six copper layer board"
        );
        let mut state = State::open_for_project(&session.project);
        assert!(
            state.is_four_layer_draft(),
            "more than two copper layers opens with four selected"
        );
        state.layers_user_set = true;
        assert!(
            layer_stack_commands(&state.finish_commands(&session.project)?),
            "explicit four layers on a six layer board should schedule stack replacement"
        );
        run_wizard_finish(&state, &mut session)?;
        assert_eq!(
            session.project.copper_layer_count(),
            4,
            "finish should reduce the board to four copper layers"
        );
        Ok(())
    }

    #[test]
    fn finish_without_choosing_layer_count_keeps_existing_stack() -> Result<(), String> {
        let mut session = build_six_copper_session()?;
        let layers_before = session.project.board.layer_records.clone();
        let state = State::open_for_project(&session.project);
        assert!(
            !layer_stack_commands(&state.finish_commands(&session.project)?),
            "finish without an explicit layer choice should not replace the stack"
        );
        run_wizard_finish(&state, &mut session)?;
        assert_eq!(
            session.project.board.layer_records, layers_before,
            "the recorded stack should stay at six copper layers"
        );
        assert_eq!(session.project.copper_layer_count(), 6);
        Ok(())
    }

    #[test]
    fn two_then_four_on_six_layer_board_applies_four_layers_on_finish() -> Result<(), String> {
        let mut session = build_six_copper_session()?;
        let mut state = State::open_for_project(&session.project);
        state.four_layers = false;
        state.layers_user_set = true;
        state.four_layers = true;
        run_wizard_finish(&state, &mut session)?;
        assert_eq!(
            session.project.copper_layer_count(),
            4,
            "the final four layer choice should win after toggling two then four"
        );
        Ok(())
    }

    #[test]
    fn finish_without_changes_keeps_existing_layer_stack() -> Result<(), String> {
        let mut session = Session::default();
        session
            .execute(
                "board.set_layer_record",
                json!({"name":"Top copper","kind":"copper","thickness":0.035}),
                None,
            )
            .map_err(|e| e.to_string())?;
        session
            .execute(
                "board.set_layer_record",
                json!({"name":"Core","kind":"core","thickness":1.53}),
                None,
            )
            .map_err(|e| e.to_string())?;
        session
            .execute(
                "board.set_layer_record",
                json!({"name":"Bottom copper","kind":"copper","thickness":0.035}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let layers_before = session.project.board.layer_records.clone();
        let state = State::open_for_project(&session.project);
        assert!(
            !layer_stack_commands(&state.finish_commands(&session.project)?),
            "finish without a layer change should not replace the stack"
        );
        run_wizard_finish(&state, &mut session)?;
        assert_eq!(
            session.project.board.layer_records, layers_before,
            "the recorded stack should match what was there before finish"
        );
        Ok(())
    }

    #[test]
    fn existing_signal_class_values_seed_the_wizard_net_classes_step() -> Result<(), String> {
        use pcbcraft_doc::NetClass;
        let mut project = Project::default();
        project.board.track_width = 0.5;
        project.net_classes.push(NetClass {
            id: 1,
            name: "Signal".into(),
            clearance: 0.2,
            width: 0.18,
            min_width: None,
            max_width: None,
            target_length: None,
            length_tolerance: None,
            max_stub: None,
            via_diameter: None,
            via_drill: None,
            pair_width: None,
            pair_gap: None,
            nets: vec![],
            profile: None,
            impedance_target: None,
            impedance_tolerance_pct: None,
            line_structure: None,
            reference_layers: vec![],
            current: None,
            temperature_rise: None,
            working_voltage: None,
            insulation: None,
            return_path_rule: None,
            backdrill: Default::default(),
            fast: Default::default(),
            max_vias: Default::default(),
            target_impedance: Default::default(),
            corner_radius: Default::default(),
            min_radius: Default::default(),
            rise_time: Default::default(),
            max_length: Default::default(),
        });
        let state = State::open_for_project(&project);
        assert!(
            (state.signal_clearance - 0.2).abs() < 1e-12
                && (state.signal_width - 0.18).abs() < 1e-12,
            "an existing Signal class should seed the net classes step"
        );
        Ok(())
    }

    #[test]
    fn clearance_one_thousandth_mm_shows_unchanged_and_finishes() -> Result<(), String> {
        let mut project = Project::default();
        project.board.clearance = 0.001;
        let state = State::open_for_project(&project);
        assert!(
            (state.default_clearance - 0.001).abs() < 1e-12,
            "the wizard should keep a 0.001 mm board clearance"
        );
        state.finish_commands(&project)?;
        Ok(())
    }

    #[test]
    fn track_width_one_hundred_mm_shows_unchanged_and_finishes() -> Result<(), String> {
        let mut project = Project::default();
        project.board.track_width = 100.0;
        let state = State::open_for_project(&project);
        assert!(
            (state.default_width - 100.0).abs() < 1e-9,
            "the wizard should keep a 100 mm board track width"
        );
        state.finish_commands(&project)?;
        Ok(())
    }

    #[test]
    fn clearance_outside_engine_range_is_refused() -> Result<(), String> {
        let label = t!("setup.wizard.clearance");
        assert!(
            State::mm_default_ok(0.0005, label.clone()).is_err(),
            "clearance below 0.001 mm should be refused"
        );
        assert!(
            State::mm_default_ok(100.1, label).is_err(),
            "clearance above 100 mm should be refused"
        );
        Ok(())
    }

    #[test]
    fn track_width_outside_engine_range_is_refused() -> Result<(), String> {
        let label = t!("setup.wizard.track_width");
        assert!(
            State::mm_default_ok(0.0005, label.clone()).is_err(),
            "track width below 0.001 mm should be refused"
        );
        assert!(
            State::mm_default_ok(100.1, label).is_err(),
            "track width above 100 mm should be refused"
        );
        Ok(())
    }

    #[test]
    fn finish_commands_record_default_track_width_on_the_board() -> Result<(), String> {
        let state = State {
            default_width: 0.42,
            ..Default::default()
        };
        let project = Project::default();
        let commands = state.finish_commands(&project)?;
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

    #[test]
    fn finish_succeeds_when_power_class_already_exists() -> Result<(), String> {
        let mut session = Session::default();
        session
            .execute(
                "netclass.add",
                json!({"name":"Power","clearance":0.3,"width":0.5,"nets":[]}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let state = State::default();
        assert_eq!(
            netclass_add_names(&state.finish_commands(&session.project)?),
            vec!["Signal"],
            "only the missing Signal class is added"
        );
        run_wizard_finish(&state, &mut session)?;
        assert_eq!(session.project.net_classes.len(), 2);
        Ok(())
    }

    #[test]
    fn finish_succeeds_when_signal_class_already_exists() -> Result<(), String> {
        let mut session = Session::default();
        session
            .execute(
                "netclass.add",
                json!({"name":"Signal","clearance":0.18,"width":0.22,"nets":[]}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let state = State::default();
        assert_eq!(
            netclass_add_names(&state.finish_commands(&session.project)?),
            vec!["Power"],
            "only the missing Power class is added"
        );
        run_wizard_finish(&state, &mut session)?;
        assert_eq!(session.project.net_classes.len(), 2);
        Ok(())
    }

    #[test]
    fn finish_succeeds_when_power_and_signal_classes_already_exist() -> Result<(), String> {
        let mut session = Session::default();
        for (name, clearance, width) in [("Power", 0.3, 0.5), ("Signal", 0.18, 0.22)] {
            session
                .execute(
                    "netclass.add",
                    json!({"name":name,"clearance":clearance,"width":width,"nets":[]}),
                    None,
                )
                .map_err(|e| e.to_string())?;
        }
        let state = State::default();
        assert!(
            netclass_add_names(&state.finish_commands(&session.project)?).is_empty(),
            "no duplicate net classes are scheduled"
        );
        run_wizard_finish(&state, &mut session)?;
        assert_eq!(session.project.net_classes.len(), 2);
        Ok(())
    }

    #[test]
    fn existing_netclasses_keep_members_and_settings_the_wizard_does_not_edit() -> Result<(), String>
    {
        let mut session = Session::default();
        let vcc = session
            .execute("net.create", json!({"name":"VCC"}), None)
            .map_err(|e| e.to_string())?["result"]["id"]
            .as_u64()
            .ok_or_else(|| "missing net id".to_string())?;
        let power_id = session
            .execute(
                "netclass.add",
                json!({"name":"Power","clearance":0.3,"width":0.5,"nets":[vcc]}),
                None,
            )
            .map_err(|e| e.to_string())?["result"]["id"]
            .as_u64()
            .ok_or_else(|| "missing class id".to_string())?;
        session
            .execute(
                "netclass.set",
                json!({"class":power_id,"via_diameter":0.8}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let state = State {
            power_clearance: 0.31,
            power_width: 0.55,
            ..Default::default()
        };
        run_wizard_finish(&state, &mut session)?;
        let power = session
            .project
            .net_classes
            .iter()
            .find(|c| c.name == "Power")
            .ok_or_else(|| "Power class missing".to_string())?;
        assert_eq!(power.nets, vec![vcc], "member nets stay on the class");
        assert_eq!(
            power.via_diameter,
            Some(0.8),
            "via defaults the wizard does not touch stay put"
        );
        assert!(
            (power.clearance - 0.31).abs() < 1e-9 && (power.width - 0.55).abs() < 1e-9,
            "wizard clearance and width are applied"
        );
        Ok(())
    }

    #[test]
    fn finish_does_not_create_duplicate_power_or_signal_class() -> Result<(), String> {
        let mut session = Session::default();
        let state = State::default();
        run_wizard_finish(&state, &mut session)?;
        let names: Vec<_> = session
            .project
            .net_classes
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, vec!["Power", "Signal"]);
        run_wizard_finish(&state, &mut session)?;
        assert_eq!(session.project.net_classes.len(), 2);
        Ok(())
    }

    #[test]
    fn second_finish_applies_changes_after_wizard_runs_twice_on_one_design() -> Result<(), String> {
        let mut session = Session::default();
        let first = State {
            width: 70.0,
            height: 45.0,
            default_clearance: 0.22,
            default_width: 0.3,
            ..Default::default()
        };
        run_wizard_finish(&first, &mut session)?;
        let second = State {
            width: 85.0,
            height: 55.0,
            default_clearance: 0.28,
            default_width: 0.35,
            power_clearance: 0.27,
            power_width: 0.45,
            signal_clearance: 0.21,
            signal_width: 0.29,
            ..Default::default()
        };
        run_wizard_finish(&second, &mut session)?;
        assert!(
            (session.project.board.width - 85.0).abs() < 1e-6
                && (session.project.board.height - 55.0).abs() < 1e-6,
            "the second finish still resizes the board"
        );
        assert!(
            (session.project.board.clearance - 0.28).abs() < 1e-6
                && (session.project.board.track_width - 0.35).abs() < 1e-6,
            "the second finish still updates board defaults"
        );
        let power = session
            .project
            .net_classes
            .iter()
            .find(|c| c.name == "Power")
            .ok_or_else(|| "Power class missing".to_string())?;
        let signal = session
            .project
            .net_classes
            .iter()
            .find(|c| c.name == "Signal")
            .ok_or_else(|| "Signal class missing".to_string())?;
        assert!(
            (power.clearance - 0.27).abs() < 1e-6
                && (power.width - 0.45).abs() < 1e-6
                && (signal.clearance - 0.21).abs() < 1e-6
                && (signal.width - 0.29).abs() < 1e-6,
            "the second finish still updates class rules"
        );
        Ok(())
    }
}
