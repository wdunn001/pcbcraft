//! Rules on the Analyze tab: the Rule sets page, and the board areas of the Net classes page.
//!
//! Context: issue #1089. Rules are edited under Analyze, not on a page of their own. Rule sets
//! holds the fabrication preset and limits, the interface profiles with their preview, strictness,
//! checks the person writes, spacing between two nets, differential pairs and teardrops. Properties
//! reads back the minimums in force.
//!
//! Local rules: every change is an engine command through `App::run` (`rules.*`, `board.*`,
//! `checks.*`, `teardrop.*`), never a direct project edit.
//!
//! # Dependencies
//! - crates/ui-egui/src/rules_fab.rs (`fab_rules_section`)
//! - crates/ui-egui/src/rule_profiles.rs (`rule_profiles_ui`, `profile_mark`)
//! - crates/ui-egui/src/pour_panel.rs (`keepout_checkbox`)
//! - crates/rules/src/lib.rs
//!
//! # Do not
//! - Edit a net class here; the Net classes page owns that.
use super::*;

impl App {
    /// The Rule sets page: every rule that is not a net class or a board area.
    pub(super) fn analyze_rule_sets_center(&mut self, ui: &mut egui::Ui) {
        ui.label(
            crate::fonts::caption(t!("rules.rules_tab.design_rules_travel_with_the"))
                .color(self.muted()),
        );
        self.fab_rules_section(ui);
        self.rule_profiles_ui(ui);
        ui.add_space(12.0);
        ui.label(
            crate::fonts::section_caption(t!("rules.rules_tab.checks_you_write"))
                .color(self.muted()),
        );
        ui.label(
            crate::fonts::caption(t!("rules.rules_tab.rules_only_you_know_about"))
                .color(self.muted()),
        );
        for c in self.project.custom_checks.clone() {
            ui.horizontal(|ui| {
                ui.label(crate::fonts::caption(t!(
                    "rules.rules_tab.name_v1_v2",
                    name = c.name,
                    v1 = custom_measure_line(&c.measure, c.limit),
                    v2 = if c.severity == "error" {
                        "must fix"
                    } else {
                        "a nudge"
                    }
                )))
                .on_hover_text(t!("rules.rules_tab.name_v1_v2.tip"));
                if ui
                    .tap_button(t!("rules.rules_tab.remove_this_check"))
                    .on_hover_text(t!("rules.rules_tab.remove_this_check.tip"))
                    .clicked()
                {
                    self.run("checks.custom_remove", json!({"id": c.id}));
                }
            });
        }
        if self.project.custom_checks.len() < 32 {
            ui.horizontal(|ui| {
                let response = ui
                    .add(
                        crate::targets::text_field(&mut self.custom_name)
                            .hint_text(t!("rules.rules_tab.what_this_check_means_in"))
                            .desired_width(150.0),
                    )
                    .named(&t!("rules.rules_tab.what_this_check_means_in"));
                response.on_hover_text(t!("rules.rules_tab.the_name_this_check_reports.tip"));
                egui::ComboBox::from_id_salt("custom-measure")
                    .selected_text(pcbcraft_text::lookup(
                        CUSTOM_MEASURES[self.custom_measure.min(4)].0,
                        &[],
                    ))
                    .show_ui(ui, |ui| {
                        for (i, (label, _)) in CUSTOM_MEASURES.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.custom_measure,
                                i,
                                pcbcraft_text::lookup(label, &[]),
                            );
                        }
                    })
                    .response
                    .named(&t!("a11y.custom_check_measure"))
                    .on_hover_text(t!("rules.rules_tab.the_one_thing_this_check.tip"));
                let unit = if CUSTOM_MEASURES[self.custom_measure.min(4)]
                    .1
                    .contains("count")
                {
                    ""
                } else {
                    " mm"
                };
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.custom_limit)
                        .range(0.01..=100000.0)
                        .speed(0.05)
                        .suffix(unit),
                    3,
                ))
                .named(&t!("a11y.custom_check_limit"))
                .on_hover_text(t!("rules.rules_tab.the_limit_millimetres_for_wire.tip"));
                if ui
                    .selectable_label(self.custom_loud, t!("rules.rules_tab.must_fix"))
                    .on_hover_text(t!("rules.rules_tab.must_fix.tip"))
                    .clicked()
                {
                    self.custom_loud = true;
                }
                if ui
                    .selectable_label(!self.custom_loud, t!("rules.rules_tab.a_nudge"))
                    .on_hover_text(t!("rules.rules_tab.a_nudge.tip"))
                    .clicked()
                {
                    self.custom_loud = false;
                }
            });
            if ui
                .button(t!("rules.rules_tab.add_this_check"))
                .on_hover_text(t!("rules.rules_tab.add_this_check.tip"))
                .clicked()
                && !self.custom_name.trim().is_empty()
            {
                let measure = CUSTOM_MEASURES[self.custom_measure.min(4)].1;
                self.run(
                    "checks.custom_add",
                    json!({
                        "name": self.custom_name,
                        "measure": measure,
                        "limit": self.custom_limit,
                        "severity": if self.custom_loud { "error" } else { "warning" },
                    }),
                );
                self.custom_name.clear();
            }
        }
        ui.add_space(12.0);
        ui.label(
            crate::fonts::section_caption(t!("rules.rules_tab.how_strict_to_be"))
                .color(self.muted()),
        );
        ui.label(
            crate::fonts::caption(t!("rules.rules_tab.choose_what_each_automatic_check"))
                .color(self.muted()),
        );
        for code in [
            "unassigned_pin",
            "single_pin_net",
            "clearance",
            "copper_short",
            "board_edge",
            "track_width",
            "track_length",
            "unrouted",
            "missing_footprint",
        ] {
            let current = self.project.rule_severity(code, "warning");
            let nice = code.replace('_', " ");
            ui.horizontal(|ui| {
                ui.label(crate::fonts::strong(&nice));
                for level in ["error", "warning", "off"] {
                    let tip = match level {
                        "error" => {
                            t!("rules.rules_tab.treat_this_as_a_real")
                        }
                        "warning" => t!("rules.rules_tab.mention_it_but_do_not"),
                        _ => t!("rules.rules_tab.stop_reporting_this_check_at"),
                    };
                    if ui
                        .selectable_label(current == level, level)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        self.run("rules.severity", json!({"code": code, "severity": level}));
                    }
                }
                if ui
                    .tap_button(t!("rules.rules_tab.auto"))
                    .on_hover_text(t!("rules.rules_tab.auto.tip"))
                    .clicked()
                {
                    self.run("rules.severity", json!({"code": code, "severity": null}));
                }
            });
        }
        ui.add_space(10.0);
        ui.label(
            crate::fonts::section_caption(t!("rules.rules_tab.pair_clearances"))
                .color(self.muted()),
        );
        ui.label(
            crate::fonts::caption(t!("rules.rules_tab.extra_room_between_two_connections"))
                .color(self.muted()),
        );
        let nets: Vec<(Id, String)> = self
            .project
            .nets
            .iter()
            .take(64)
            .map(|n| (n.id, self.project.net_name(n.id).to_owned()))
            .collect();
        let name_of = |wanted: Id| {
            nets.iter()
                .find(|(id, _)| *id == wanted)
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| t!("rules.rules_tab.net_wanted", wanted = wanted))
        };
        if nets.len() >= 2 {
            if !nets.iter().any(|(id, _)| *id == self.pair_a) {
                self.pair_a = nets[0].0;
            }
            if !nets.iter().any(|(id, _)| *id == self.pair_b) || self.pair_b == self.pair_a {
                self.pair_b = nets
                    .iter()
                    .map(|(id, _)| *id)
                    .find(|id| *id != self.pair_a)
                    .unwrap_or(self.pair_b);
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("pair_a")
                    .selected_text(name_of(self.pair_a))
                    .show_ui(ui, |ui| {
                        for (id, name) in &nets {
                            ui.selectable_value(&mut self.pair_a, *id, name)
                                .on_hover_text(t!("rules.rules_tab.pick_the_first_net_of.tip"));
                        }
                    })
                    .response
                    .named(&t!("a11y.first_net_of_the_pair"))
                    .on_hover_text(t!("rules.rules_tab.pair_first_net.tip"));
                ui.label(t!("rules.rules_tab.away_from"));
                egui::ComboBox::from_id_salt("pair_b")
                    .selected_text(name_of(self.pair_b))
                    .show_ui(ui, |ui| {
                        for (id, name) in &nets {
                            ui.selectable_value(&mut self.pair_b, *id, name)
                                .on_hover_text(t!("rules.rules_tab.pick_the_second_net_of.tip"));
                        }
                    })
                    .response
                    .named(&t!("a11y.second_net_of_the_pair"))
                    .on_hover_text(t!("rules.rules_tab.choose_the_second_connection_of.tip"));
            });
            ui.horizontal(|ui| {
                ui.label(t!("rules.rules_tab.keep_apart_by"));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.pair_clearance)
                        .range(0.05..=25.0)
                        .speed(0.05)
                        .suffix(format!(" {}", t!("unit.mm"))),
                    3,
                ))
                .on_hover_text(t!("unit.mm12.tip"))
                .named(&t!("rules.rules_tab.keep_apart_by"));
            });
            if ui
                .button(t!("rules.rules_tab.set_spacing"))
                .on_hover_text(t!("rules.rules_tab.set_spacing.tip"))
                .clicked()
            {
                self.run(
                    "board.set_pair_rule",
                    json!({"net_a": self.pair_a, "net_b": self.pair_b, "clearance": self.pair_clearance}),
                );
            }
        }
        let pairs: Vec<(Id, Id, f64)> = self
            .project
            .board
            .pair_rules
            .iter()
            .map(|r| (r.a, r.b, r.clearance))
            .collect();
        if !pairs.is_empty() {
            ui.label(
                crate::fonts::caption(t!("rules.rules_tab.spacing_rules_you_have_set"))
                    .color(self.muted()),
            );
            for (a, b, clearance) in pairs {
                ui.horizontal(|ui| {
                    ui.label(t!(
                        "rules.rules_tab.v0_away_from_v1_clearance",
                        v0 = name_of(a),
                        v1 = name_of(b),
                        clearance = clearance
                    ));
                    ui.label(
                        crate::fonts::caption(t!("rules.fab.origin.pair")).color(self.muted()),
                    );
                    if ui
                        .tap_button(t!("rules.rules_tab.clear"))
                        .on_hover_text(t!("rules.rules_tab.clear.tip"))
                        .clicked()
                    {
                        self.run("board.remove_pair_rule", json!({"net_a": a, "net_b": b}));
                    }
                });
            }
        }
        ui.add_space(10.0);
        ui.label(
            crate::fonts::section_caption(t!("rules.rules_tab.differential_pairs"))
                .color(self.muted()),
        );
        ui.label(
            crate::fonts::caption(t!("rules.rules_tab.two_connections_that_should_run"))
                .color(self.muted()),
        );
        if nets.len() >= 2 {
            if !nets.iter().any(|(id, _)| *id == self.dp_p) {
                self.dp_p = nets[0].0;
            }
            if !nets.iter().any(|(id, _)| *id == self.dp_n) || self.dp_n == self.dp_p {
                self.dp_n = nets
                    .iter()
                    .map(|(id, _)| *id)
                    .find(|id| *id != self.dp_p)
                    .unwrap_or(self.dp_n);
            }
            ui.horizontal(|ui| {
                ui.label(t!("rules.rules_tab.name"));
                ui.add(
                    crate::targets::text_field(&mut self.dp_name)
                        .hint_text(t!("rules.rules_tab.usb"))
                        .desired_width(90.0),
                )
                .named(&t!("rules.rules_tab.usb"))
                .on_hover_text(t!("rules.rules_tab.usb.tip"));
            });
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("dp_p")
                    .selected_text(name_of(self.dp_p))
                    .show_ui(ui, |ui| {
                        for (id, name) in &nets {
                            ui.selectable_value(&mut self.dp_p, *id, name)
                                .on_hover_text(t!("rules.rules_tab.pick_the_net_that_carries.tip"));
                        }
                    })
                    .response
                    .named(&t!("a11y.positive_net"))
                    .on_hover_text(t!("rules.rules_tab.pair_positive_net.tip"));
                ui.label(t!("rules.rules_tab.text3"));
                egui::ComboBox::from_id_salt("dp_n")
                    .selected_text(name_of(self.dp_n))
                    .show_ui(ui, |ui| {
                        for (id, name) in &nets {
                            ui.selectable_value(&mut self.dp_n, *id, name)
                                .on_hover_text(t!(
                                    "rules.rules_tab.pick_the_net_that_carries2.tip"
                                ));
                        }
                    })
                    .response
                    .named(&t!("a11y.negative_net"))
                    .on_hover_text(t!("rules.rules_tab.choose_the_connection_that_carries.tip"));
            });
            ui.horizontal(|ui| {
                ui.label(t!("rules.rules_tab.run_together_with_a_gap"));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.dp_gap)
                        .range(0.02..=10.0)
                        .speed(0.02)
                        .suffix(format!(" {}", t!("unit.mm"))),
                    3,
                ))
                .named(&t!("a11y.run_together_gap"))
                .on_hover_text(t!("unit.mm13.tip"));
            });
            if ui
                .button(t!("rules.rules_tab.declare_pair"))
                .on_hover_text(t!("rules.rules_tab.declare_pair.tip"))
                .clicked()
            {
                self.run(
                    "board.set_diffpair",
                    json!({"name": self.dp_name, "net_p": self.dp_p, "net_n": self.dp_n, "gap": self.dp_gap}),
                );
            }
        }
        let pairs = self.project.board.diff_pairs.clone();
        if !pairs.is_empty() {
            ui.label(
                crate::fonts::caption(t!("rules.rules_tab.pairs_you_have_declared"))
                    .color(self.muted()),
            );
            for pair in pairs {
                let (id, name, p, n, gap) = (pair.id, pair.name, pair.net_p, pair.net_n, pair.gap);
                ui.horizontal_wrapped(|ui| {
                    ui.label(t!(
                        "rules.rules_tab.name_v0_v1_gap_gap",
                        name = name,
                        v0 = name_of(p),
                        v1 = name_of(n),
                        gap = gap
                    ));
                    self.profile_mark(ui, pair.profile.as_deref());
                    if ui
                        .tap_button(t!("rules.rules_tab.remove"))
                        .on_hover_text(t!("rules.rules_tab.remove2.tip"))
                        .clicked()
                    {
                        self.run("board.remove_diffpair", json!({"id": id}));
                    }
                });
            }
        }
        ui.add_space(8.0);
        ui.label(
            crate::fonts::section_caption(t!("rules.rules_tab.teardrops")).color(self.muted()),
        );
        ui.label(
            crate::fonts::caption(t!("rules.rules_tab.stem_shaped_copper_where_wires"))
                .color(self.muted()),
        );
        ui.horizontal_wrapped(|ui| {
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.teardrop_depth)
                    .range(0.05..=5.0)
                    .speed(0.05)
                    .suffix(format!(" {}", t!("rules.rules_tab.mm_deep"))),
                3,
            ))
            .named(&t!("a11y.teardrop_depth"))
            .on_hover_text(t!("rules.rules_tab.mm_deep.tip"));
            if ui
                .button(t!("rules.rules_tab.harden_junctions"))
                .on_hover_text(t!("rules.rules_tab.harden_junctions.tip"))
                .clicked()
            {
                self.run("teardrop.add", json!({"depth": self.teardrop_depth}));
            }
            if ui
                .tap_button(t!("rules.rules_tab.remove_teardrops"))
                .on_hover_text(t!("rules.rules_tab.remove_teardrops.tip"))
                .clicked()
            {
                self.run("teardrop.remove", json!({}));
            }
        });
    }

    /// Properties of Rule sets: the fabrication minimums in force.
    pub(super) fn analyze_rule_sets_properties(&mut self, ui: &mut egui::Ui) {
        if self.project.board.rules.is_none() {
            ui.label(crate::fonts::caption(t!("analyze.rules.props_none")).color(self.muted()));
            return;
        }
        if let Some(rules) = self.project.board.rules.as_ref() {
            ui.label(
                crate::fonts::section_caption(t!("rules.fab.minimums.heading")).color(self.muted()),
            );
            if let Some(name) = rules.preset.as_deref() {
                ui.label(t!("analyze.rules.props_preset", name = name))
                    .on_hover_text(t!("rules.fab.minimums.preset.tip"));
            }
            if let Some(v) = rules.min_track {
                ui.label(t!("analyze.rules.props_track", value = format!("{v:.3}")))
                    .on_hover_text(t!("rules.fab.minimums.track.tip"));
            }
            if let Some(v) = rules.min_space {
                ui.label(t!("analyze.rules.props_space", value = format!("{v:.3}")))
                    .on_hover_text(t!("rules.fab.minimums.space.tip"));
            }
            if let Some(v) = rules.min_drill {
                ui.label(t!("analyze.rules.props_drill", value = format!("{v:.3}")))
                    .on_hover_text(t!("rules.fab.minimums.drill.tip"));
            }
        }
    }

    /// Stricter areas and keepouts of the board, below the class gaps.
    pub(super) fn board_areas_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.label(
            crate::fonts::section_caption(t!("rules.rules_tab.board_areas")).color(self.muted()),
        );
        ui.label(
            crate::fonts::caption(t!("rules.rules_tab.a_corner_of_the_board")).color(self.muted()),
        );
        ui.horizontal(|ui| {
            ui.label(t!("rules.rules_tab.corner"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.area_x)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.area_corner_x"))
            .on_hover_text(t!("rules.rules_tab.where_the_left_edge_of.tip"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.area_y)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.area_corner_y"))
            .on_hover_text(t!("rules.rules_tab.area_corner_y.tip"));
            ui.label(t!("rules.rules_tab.size"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.area_w)
                    .speed(0.5)
                    .range(1.0..=500.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.area_width"))
            .on_hover_text(t!("rules.rules_tab.how_wide_the_stricter_area.tip"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.area_h)
                    .speed(0.5)
                    .range(1.0..=500.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.area_height"))
            .on_hover_text(t!("rules.rules_tab.how_tall_the_stricter_area.tip"));
        });
        let keepout = self.keepout_checkbox(ui);
        if !keepout {
            ui.horizontal(|ui| {
                ui.label(t!("rules.rules_tab.copper_stays_apart_by_at"));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.area_gap)
                        .range(0.05..=25.0)
                        .speed(0.05)
                        .suffix(format!(" {}", t!("unit.mm"))),
                    3,
                ))
                .on_hover_text(t!("unit.mm14.tip"))
                .named(&t!("a11y.copper_stays_apart_by"));
            });
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut self.area_limited,
                    t!("rules.rules_tab.parts_here_stand_no_taller"),
                )
                .on_hover_text(t!("rules.rules_tab.parts_here_stand_no_taller.tip"));
                if self.area_limited {
                    ui.add(crate::number_entry::localized_active(
                        egui::DragValue::new(&mut self.area_height)
                            .range(0.1..=100.0)
                            .speed(0.5)
                            .suffix(format!(" {}", t!("unit.mm"))),
                        3,
                    ))
                    .named(&t!("a11y.tallest_part_allowed"));
                }
            });
        }
        if ui
            .button(t!("rules.rules_tab.add_area"))
            .on_hover_text(t!("rules.rules_tab.add_area.tip"))
            .clicked()
        {
            let mut args = json!({
                "clearance": self.area_gap,
                "x": self.area_x,
                "y": self.area_y,
                "width": self.area_w,
                "height": self.area_h,
            });
            if keepout {
                args["keepout"] = json!(true);
                if self.pours.keepout_layer_only {
                    args["layer"] = self.route_layer_param();
                }
            } else if self.area_limited {
                args["max_height"] = json!(self.area_height);
            }
            self.run("rules.area_add", args);
        }
        let areas: Vec<(Id, String, f64, Option<f64>, bool)> = self
            .project
            .board
            .rule_areas
            .iter()
            .map(|a| {
                (
                    a.id,
                    a.name.clone().unwrap_or_else(|| {
                        t!(
                            "rules.rules_tab.area_at_round_round2",
                            round = a.region.x.round(),
                            round2 = a.region.y.round()
                        )
                    }),
                    a.clearance,
                    a.max_height,
                    a.keepout.is_some(),
                )
            })
            .collect();
        if !areas.is_empty() {
            ui.label(
                crate::fonts::caption(t!("rules.rules_tab.stricter_areas_on_the_board"))
                    .color(self.muted()),
            );
            for (id, name, clearance, max_height, is_keepout) in areas {
                ui.horizontal(|ui| {
                    if is_keepout {
                        ui.label(t!("rules.rules_tab.keepout_label"));
                    }
                    ui.label(t!(
                        "rules.rules_tab.name_gap_clearance_mm_v0",
                        name = name,
                        clearance = clearance,
                        v0 = max_height.map_or(String::new(), |h| format!(" · up to {h} mm tall"))
                    ));
                    ui.label(
                        crate::fonts::caption(t!("rules.fab.origin.area")).color(self.muted()),
                    );
                    if ui
                        .tap_button(t!("rules.rules_tab.erase_area"))
                        .on_hover_text(t!("rules.rules_tab.erase_area.tip"))
                        .clicked()
                    {
                        self.run("rules.area_remove", json!({"id": id}));
                    }
                });
            }
        }
    }
}
