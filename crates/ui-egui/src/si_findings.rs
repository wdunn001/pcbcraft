//! Signal integrity findings in the bottom sheet: group filter, Properties
//! sections and canvas overlays for return-path and parallel-run marks.
//!
//! Context: issue #408. Small hooks from `bottom_sheet.rs`, `lib.rs`
//! and `canvas.rs`; finding rows still come from `finding_set.rs`.
//!
//! # Rules
//! - Group filter uses `pcbcraft_rules::is_signal_integrity`; severity filter is unchanged.
//! - Selecting a row highlights its net and selects the object it names; a row
//!   naming only the net selects a track of it.
//! - The impedance status comes from `pcbcraft_rules`, never a second model.
//! - Overlays draw only while `si_focus` matches the focused finding; before
//!   Properties or canvas paint, `sync_si_focus_from_findings` refreshes message
//!   and markers from the live finding list when the same `code`, `objects` and
//!   message kind still appear. A resolved or muted finding keeps Properties open
//!   with stale markers cleared.
//!
//! # Dependencies
//! - crates/rules/src/finding_markers.rs
//! - crates/rules/src/si_codes.rs
//! - crates/ui-egui/src/finding_set.rs (`Row`)
//! - crates/rules/src/impedance_reading.rs
//! - crates/engine command `impedance.apply_width`
//! - crates/ui-egui/src/impedance_panel.rs (tune length)
//!
//! # Do not
//! - Add a top-level tab or a checks page outside the bottom sheet.

use super::bottom_sheet::SeverityFilter;
use super::finding_set::Row;
use super::*;
use crate::ui_kit::section::section;
use pcbcraft_geom::Point;
use pcbcraft_rules::is_signal_integrity;

/// Widest width `impedance.apply_width` will assign, matching the engine command.
const APPLY_WIDTH_MAX_MM: f64 = 100.0;

/// Stable match key for a finding message: strip board coordinates and numbers
/// that change when geometry or measurements update.
fn si_finding_match_kind(message: &str) -> String {
    let stem = message.split(" near (").next().unwrap_or(message);
    let mut out = String::with_capacity(stem.len());
    let mut chars = stem.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            while chars
                .peek()
                .is_some_and(|p| p.is_ascii_digit() || *p == '.')
            {
                chars.next();
            }
            out.push('#');
        } else {
            out.push(c);
        }
    }
    out
}

/// Which findings the Findings tab lists by check family.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum FindingsGroup {
    #[default]
    All,
    SignalIntegrity,
}

impl FindingsGroup {
    pub(crate) fn allows(self, code: &str) -> bool {
        match self {
            Self::All => true,
            Self::SignalIntegrity => is_signal_integrity(code),
        }
    }
}

/// The finding row the sheet last sent to the board and Properties.
#[derive(Clone, Debug)]
pub(crate) struct SiFocus {
    pub code: String,
    pub net: Id,
    pub object: Id,
    pub objects: Vec<Id>,
    /// Distinguishes several findings with the same `code` and `objects`.
    pub kind: String,
    pub message: String,
    pub markers: pcbcraft_rules::FindingMarkers,
}

impl App {
    /// Refreshes the focused finding's message and overlay markers from checks.
    pub(crate) fn sync_si_focus_from_findings(&mut self) {
        let Some(focus) = self.si_focus.as_ref() else {
            return;
        };
        let key = focus.code.clone();
        let objects = focus.objects.clone();
        let kind = focus.kind.clone();
        let rows: Vec<Row> = self
            .findings()
            .visible(SeverityFilter::All)
            .filter(|r| r.code == key && r.objects == objects)
            .cloned()
            .collect();
        let live = match rows.len() {
            0 => None,
            1 => rows.into_iter().next(),
            _ => rows
                .into_iter()
                .find(|r| si_finding_match_kind(&r.message) == kind),
        };
        if let Some(row) = live {
            if let Some(f) = self.si_focus.as_mut() {
                f.message = row.message;
                f.markers = row.markers;
            }
        } else if let Some(f) = self.si_focus.as_mut() {
            f.markers = pcbcraft_rules::FindingMarkers::default();
        }
    }

    pub(crate) fn si_group_label(g: FindingsGroup) -> String {
        match g {
            FindingsGroup::All => t!("sheet.group_all"),
            FindingsGroup::SignalIntegrity => t!("sheet.group_si"),
        }
    }

    pub(crate) fn net_for_finding_object(&self, object: Id) -> Option<Id> {
        if self.project.nets.iter().any(|n| n.id == object) {
            return Some(object);
        }
        self.project
            .board
            .tracks
            .iter()
            .find(|t| t.id == object)
            .map(|t| t.net)
            .or_else(|| {
                self.project
                    .board
                    .vias
                    .iter()
                    .find(|v| v.id == object)
                    .map(|v| v.net)
            })
    }

    /// Focuses a signal-integrity finding on the board and in Properties.
    ///
    /// Returns false, changing nothing, when there is no net to focus (a zone,
    /// or a net with no track), so the caller can show the finding plainly.
    pub(crate) fn focus_signal_integrity_finding(&mut self, row: &Row) -> bool {
        let Some(&object) = row.objects.first() else {
            return false;
        };
        let Some(net) = self.net_for_finding_object(object) else {
            return false;
        };
        let pick = if object == net {
            let Some(track) = self.project.board.tracks.iter().find(|t| t.net == net) else {
                return false;
            };
            track.id
        } else {
            object
        };
        self.highlight_net = Some(net);
        self.si_focus_path = self.path.clone();
        self.si_focus = Some(SiFocus {
            code: row.code.clone(),
            net,
            object,
            objects: row.objects.clone(),
            kind: si_finding_match_kind(&row.message),
            message: row.message.clone(),
            markers: row.markers.clone(),
        });
        self.change_tab(Tab::Pcb);
        self.si_focus_guard = true;
        self.select(Some(pick));
        self.si_focus_guard = false;
        true
    }

    /// The finding's sections at the head of Properties, for the selected
    /// track of its net or the via it named.
    pub(crate) fn si_focus_properties(&mut self, ui: &mut egui::Ui, id: Id) {
        self.sync_si_focus_from_findings();
        let Some(focus) = self.si_focus.as_ref() else {
            return;
        };
        let (net, object) = (focus.net, focus.object);
        if self
            .project
            .board
            .tracks
            .iter()
            .any(|t| t.id == id && t.net == net)
        {
            self.si_sections(ui, Some(id), net);
            return;
        }
        let Some(via) = self
            .project
            .board
            .vias
            .iter()
            .find(|v| v.id == id && id == object)
        else {
            return;
        };
        let at = via.position;
        let near = |p: Point| p.distance(at) < 1e-4;
        let mut on_net = self.project.board.tracks.iter().filter(|t| t.net == net);
        let track = on_net
            .clone()
            .find(|t| near(t.start) || near(t.end))
            .or_else(|| on_net.next())
            .map(|t| t.id);
        self.si_sections(ui, track, net);
    }

    /// Net, Impedance and This track sections after a finding is shown.
    fn si_sections(&mut self, ui: &mut egui::Ui, track: Option<Id>, net: Id) {
        let Some(net_rec) = self.project.nets.iter().find(|n| n.id == net).cloned() else {
            return;
        };
        section(
            ui,
            "si-net",
            &t!("si.section.net"),
            &t!("si.section.net.tip"),
            |ui| {
                ui.label(&net_rec.name)
                    .on_hover_text(t!("si.section.net_name.tip"));
                let structure = self
                    .project
                    .net_effective_line_structure(&net_rec)
                    .unwrap_or("—");
                ui.label(t!("si.section.structure", value = structure))
                    .on_hover_text(t!("si.section.structure.tip"));
                let refs = self.project.net_effective_reference_layers(&net_rec);
                let ref_text = if refs.is_empty() {
                    "—".to_string()
                } else {
                    refs.join(", ")
                };
                ui.label(t!("si.section.reference", value = ref_text))
                    .on_hover_text(t!("si.section.reference.tip"));
            },
        );
        section(
            ui,
            "si-impedance",
            &t!("si.section.impedance"),
            &t!("si.section.impedance.tip"),
            |ui| {
                self.si_impedance_fields(ui, track, net);
                self.si_skipped_apply_width_list(ui, net);
            },
        );
        section(
            ui,
            "si-track",
            &t!("si.section.track"),
            &t!("si.section.track.tip"),
            |ui| {
                if let Some(rec) =
                    track.and_then(|id| self.project.board.tracks.iter().find(|t| t.id == id))
                {
                    ui.label(t!(
                        "si.section.track_width",
                        width = format!("{:.3}", rec.width)
                    ))
                    .on_hover_text(t!("si.section.track_width.tip"));
                }
                self.si_mute_button(ui);
            },
        );
    }

    fn si_impedance_fields(&mut self, ui: &mut egui::Ui, track: Option<Id>, net: Id) {
        let pair_check = self
            .si_focus
            .as_ref()
            .is_some_and(|f| f.code == "diffpair_impedance");
        let reading = if pair_check {
            pcbcraft_rules::diffpair_impedance_reading(&self.project, net)
        } else {
            track.and_then(|id| pcbcraft_rules::impedance_reading(&self.project, id))
        };
        let Some(reading) = reading else {
            ui.label(t!("si.section.no_estimate"));
            return;
        };
        if let Some((goal, tolerance)) = reading.target {
            ui.label(t!("si.section.target", value = format!("{goal:.1}")))
                .on_hover_text(t!("si.section.target.tip"));
            ui.label(t!(
                "si.section.tolerance",
                value = format!("{tolerance:.0}")
            ))
            .on_hover_text(t!("si.section.tolerance.tip"));
        }
        ui.label(t!(
            "si.section.computed",
            value = format!("{:.1}", reading.ohms)
        ))
        .on_hover_text(t!("si.section.computed.tip"));
        ui.label(t!(
            "si.section.at_width",
            value = format!("{:.3}", reading.width)
        ))
        .on_hover_text(t!("si.section.at_width.tip"));
        ui.label(t!(
            "si.section.method",
            value = reading.method,
            uncertainty = format!("{:.0}", reading.uncertainty_pct)
        ))
        .on_hover_text(t!("si.section.method.tip"));
        if let Some(note) = &reading.validity {
            ui.label(crate::fonts::text(crate::fonts::Role::Caption, note).color(self.muted()));
        }
        let Some(outside) = reading.outside() else {
            return;
        };
        let tokens = theme::tokens(ui.ctx());
        let (status, colour) = if outside {
            (t!("si.status.outside"), tokens.red)
        } else {
            (t!("si.status.within"), tokens.mask)
        };
        ui.label(egui::RichText::new(status).color(colour))
            .on_hover_text(t!("si.status.tip"));
        // A width cannot fix a pair, and the command needs a target on the net.
        let in_pair = self
            .project
            .board
            .diff_pairs
            .iter()
            .any(|d| d.net_p == net || d.net_n == net);
        if in_pair || self.project.impedance_target_for_net(net).is_none() {
            return;
        }
        let Some(width) = track.and_then(|id| pcbcraft_rules::suggested_width(&self.project, id))
        else {
            ui.label(t!("si.section.no_width"));
            return;
        };
        if ui
            .button(t!("si.fix_width", width = format!("{width:.2}")))
            .on_hover_text(t!("si.fix_width.tip"))
            .clicked()
        {
            self.run("impedance.apply_width", json!({"net": net}));
        }
    }

    fn si_skipped_apply_width_list(&self, ui: &mut egui::Ui, net: Id) {
        if self.project.impedance_target_for_net(net).is_none() {
            return;
        }
        for (track_id, reason) in self.si_skipped_apply_width_tracks(net) {
            ui.label(crate::fonts::text(
                crate::fonts::Role::Caption,
                t!("si.section.skipped_track", id = track_id, reason = reason),
            ))
            .on_hover_text(t!("si.section.skipped_track.tip"));
        }
    }

    fn si_skipped_apply_width_tracks(&self, net: Id) -> Vec<(Id, String)> {
        let reason = t!("si.section.skipped_track.reason");
        self.project
            .board
            .tracks
            .iter()
            .filter(|t| t.net == net)
            .filter_map(
                |t| match pcbcraft_rules::suggested_width(&self.project, t.id) {
                    Some(w) if w > 0.0 && w <= APPLY_WIDTH_MAX_MM => None,
                    _ => Some((t.id, reason.to_string())),
                },
            )
            .collect()
    }

    /// Canvas marks for the focused signal-integrity finding.
    pub(crate) fn paint_si_finding_overlay(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        camera: super::Camera,
    ) {
        let Some(focus) = &self.si_focus else {
            return;
        };
        if self.tab != Tab::Pcb {
            return;
        }
        let accent = self.accent();
        let warn = theme::tokens(painter.ctx()).gold;
        let stroke = egui::Stroke::new(2.0, accent);
        match focus.code.as_str() {
            "return_path" => {
                self.paint_return_path_overlay(painter, rect, camera, focus, stroke, warn)
            }
            "parallel_crosstalk" => {
                self.paint_parallel_run_overlay(painter, rect, camera, focus, stroke)
            }
            _ => {}
        }
    }

    fn paint_return_path_overlay(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        camera: super::Camera,
        focus: &SiFocus,
        stroke: egui::Stroke,
        warn: egui::Color32,
    ) {
        if let Some([x, y]) = focus.markers.gap_mm {
            let at = Point::new(x, y);
            let p = camera.screen(at, rect);
            let size = 6.0;
            painter.line_segment(
                [p + egui::vec2(-size, -size), p + egui::vec2(size, size)],
                stroke,
            );
            painter.line_segment(
                [p + egui::vec2(-size, size), p + egui::vec2(size, -size)],
                stroke,
            );
            painter.text(
                p + egui::vec2(8.0, -8.0),
                egui::Align2::LEFT_BOTTOM,
                t!("si.overlay.gap_label"),
                crate::fonts::Role::Caption.font(),
                warn,
            );
        }
        if let Some(via) = self
            .project
            .board
            .vias
            .iter()
            .find(|v| v.id == focus.object)
        {
            let centre = camera.screen(via.position, rect);
            painter.circle_stroke(centre, 5.0, stroke);
            if let Some([x, y]) = focus.markers.stitch_mm {
                let stitch = camera.screen(Point::new(x, y), rect);
                painter.circle_stroke(stitch, 4.0, egui::Stroke::new(1.5, warn));
                painter.text(
                    stitch + egui::vec2(6.0, -4.0),
                    egui::Align2::LEFT_BOTTOM,
                    t!("si.overlay.stitch_label"),
                    crate::fonts::Role::Caption.font(),
                    warn,
                );
            }
        }
    }

    fn paint_parallel_run_overlay(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        camera: super::Camera,
        focus: &SiFocus,
        stroke: egui::Stroke,
    ) {
        let Some([[ax, ay], [bx, by]]) = focus.markers.parallel_mm else {
            return;
        };
        let sa = camera.screen(Point::new(ax, ay), rect);
        let sb = camera.screen(Point::new(bx, by), rect);
        // Across the run as drawn, so turned and mirrored views keep the bracket.
        let along = sb - sa;
        if along.length() < 1e-3 {
            return;
        }
        let perp = along.normalized().rot90() * 4.0;
        painter.line_segment([sa + perp, sb + perp], stroke);
        painter.line_segment([sa - perp, sa + perp], stroke);
        painter.line_segment([sb - perp, sb + perp], stroke);
    }

    /// Mute control in Properties for the focused finding.
    pub(crate) fn si_mute_button(&mut self, ui: &mut egui::Ui) {
        let Some(row) = self.si_focus_row() else {
            return;
        };
        if ui
            .button(t!("sheet.mute"))
            .on_hover_text(t!("sheet.mute.tip"))
            .clicked()
        {
            self.mute_area(&row);
            self.si_focus = None;
        }
    }

    fn si_focus_row(&self) -> Option<Row> {
        let f = self.si_focus.as_ref()?;
        Some(Row {
            key: "drc",
            code: f.code.clone(),
            message: f.message.clone(),
            objects: f.objects.clone(),
            loudness: super::finding_set::Loudness::Warning,
            footprint: None,
            hint: String::new(),
            markers: f.markers.clone(),
        })
    }

    /// One line listing the signal-integrity finding families when that group is on.
    pub(crate) fn si_group_kinds_line(&self, ui: &mut egui::Ui) {
        if self.sheet.group != FindingsGroup::SignalIntegrity {
            return;
        }
        ui.label(
            egui::RichText::new(t!("si.group.kinds_line"))
                .font(crate::fonts::Role::Caption.font())
                .color(self.muted()),
        )
        .on_hover_text(t!("si.group.kinds_line.tip"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_rules::FindingMarkers;

    fn row(objects: Vec<Id>) -> Row {
        Row {
            key: "drc",
            code: "return_path".into(),
            message: String::new(),
            objects,
            loudness: crate::finding_set::Loudness::Warning,
            footprint: None,
            hint: String::new(),
            markers: Default::default(),
        }
    }

    /// Show selects what the finding names, whatever kind of object it is.
    #[test]
    fn show_selects_the_named_via_or_zone() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.refresh();
        app.run("project.set_auto_sync", json!({"auto_sync": false}));
        for (reference, x) in [("R1", 40.0), ("R2", 50.0)] {
            app.run(
                "component.add",
                json!({"kind":"resistor","reference":reference,"value":"1k","position":{"x":x,"y":40.0}}),
            );
        }
        app.run(
            "wire.connect",
            json!({"from":{"component":1,"pin":"1"},"to":{"component":2,"pin":"1"}}),
        );
        app.refresh();
        let net = app.project.nets.first().ok_or("the wire makes a net")?.id;
        app.run(
            "track.add",
            json!({"net":net,"start":{"x":10.0,"y":15.0},"end":{"x":20.0,"y":15.0},"width":0.2,"layer":"F.Cu"}),
        );
        app.run(
            "via.place",
            json!({"net":net,"position":{"x":20.0,"y":15.0},"diameter":0.6,"drill":0.3}),
        );
        app.run(
            "zone.place",
            json!({"net":net,"layer":"B.Cu","outline":[{"x":5.0,"y":5.0},{"x":30.0,"y":5.0},{"x":30.0,"y":30.0},{"x":5.0,"y":30.0},{"x":5.0,"y":5.0}]}),
        );
        app.refresh();
        let via = app.project.board.vias.first().ok_or("a via")?.id;
        app.show_finding(&row(vec![via]));
        assert_eq!(app.selected, Some(via), "{}", app.message);
        assert!(app.si_focus.is_some(), "the via finding opens its sections");
        let zone = app.project.board.zones.first().ok_or("a zone")?.id;
        app.show_finding(&row(vec![zone]));
        assert_eq!(app.selected, Some(zone), "{}", app.message);
        assert!(app.si_focus.is_none());
        Ok(())
    }

    #[test]
    fn signal_integrity_group_filters_codes() -> Result<(), String> {
        assert!(FindingsGroup::SignalIntegrity.allows("return_path"));
        assert!(!FindingsGroup::SignalIntegrity.allows("clearance"));
        assert!(FindingsGroup::All.allows("clearance"));
        Ok(())
    }

    #[test]
    fn sync_replaces_stale_focus_text_and_markers_from_checks() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.checks = json!({
            "drc": [{
                "code": "return_path",
                "severity": "warning",
                "message": "live finding text near (12.0, 20.0) mm",
                "objects": [20],
                "markers": {"gap_mm": [12.0, 20.0]}
            }]
        });
        app.si_focus = Some(SiFocus {
            code: "return_path".into(),
            net: 2,
            object: 20,
            objects: vec![20],
            kind: si_finding_match_kind("live finding text near (0.0, 0.0) mm"),
            message: "live finding text near (0.0, 0.0) mm".into(),
            markers: Default::default(),
        });
        app.sync_si_focus_from_findings();
        let f = app
            .si_focus
            .as_ref()
            .ok_or("the finding still exists in checks")?;
        assert_eq!(f.message, "live finding text near (12.0, 20.0) mm");
        assert_eq!(f.markers.gap_mm, Some([12.0, 20.0]));
        Ok(())
    }

    #[test]
    fn sync_keeps_the_focused_return_path_when_two_share_one_track() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.checks = json!({
            "drc": [
                {
                    "code": "return_path",
                    "severity": "warning",
                    "message": "GND: track 20 crosses a gap in the reference plane near (1.0, 2.0) mm",
                    "objects": [20],
                    "markers": {"gap_mm": [1.0, 2.0]}
                },
                {
                    "code": "return_path",
                    "severity": "warning",
                    "message": "GND: track 20 changes the ground net of its reference plane near (8.0, 9.0) mm",
                    "objects": [20],
                    "markers": {"gap_mm": [8.0, 9.0]}
                }
            ]
        });
        let plane_msg =
            "GND: track 20 changes the ground net of its reference plane near (8.0, 9.0) mm";
        app.si_focus = Some(SiFocus {
            code: "return_path".into(),
            net: 2,
            object: 20,
            objects: vec![20],
            kind: si_finding_match_kind(plane_msg),
            message: plane_msg.into(),
            markers: FindingMarkers {
                gap_mm: Some([8.0, 9.0]),
                ..FindingMarkers::default()
            },
        });
        app.sync_si_focus_from_findings();
        let f = app
            .si_focus
            .as_ref()
            .ok_or("the focused row still exists")?;
        assert!(
            f.message.contains("changes the ground net"),
            "the gap finding did not replace the plane finding: {}",
            f.message
        );
        assert_eq!(f.markers.gap_mm, Some([8.0, 9.0]));
        Ok(())
    }

    #[test]
    fn sync_keeps_focus_when_a_net_long_finding_routed_length_changes() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        let old = "N1 routed 40.000 mm; estimate treats tracks longer than 29.000 mm as electrically long for this rise time";
        let new = "N1 routed 55.000 mm; estimate treats tracks longer than 29.000 mm as electrically long for this rise time";
        app.checks = json!({
            "drc": [{
                "code": "net_electrically_long",
                "severity": "warning",
                "message": new,
                "objects": [3],
                "markers": {}
            }]
        });
        app.si_focus = Some(SiFocus {
            code: "net_electrically_long".into(),
            net: 3,
            object: 3,
            objects: vec![3],
            kind: si_finding_match_kind(old),
            message: old.into(),
            markers: Default::default(),
        });
        app.sync_si_focus_from_findings();
        let f = app
            .si_focus
            .as_ref()
            .ok_or("focus stays after the routed length in checks changes")?;
        assert_eq!(f.message, new);
        Ok(())
    }

    #[test]
    fn sync_keeps_properties_when_the_focused_finding_leaves_checks() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.checks = json!({"drc": []});
        app.si_focus = Some(SiFocus {
            code: "impedance".into(),
            net: 2,
            object: 20,
            objects: vec![20],
            kind: si_finding_match_kind("track 20 outside target"),
            message: "track 20 outside target".into(),
            markers: FindingMarkers {
                gap_mm: Some([1.0, 2.0]),
                ..FindingMarkers::default()
            },
        });
        app.sync_si_focus_from_findings();
        let f = app
            .si_focus
            .as_ref()
            .ok_or("resolved findings still leave si focus for Properties")?;
        assert_eq!(f.message, "track 20 outside target");
        assert_eq!(f.markers.gap_mm, None);
        Ok(())
    }

    #[test]
    fn mute_spots_cover_a_net_only_finding() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.refresh();
        app.run("project.set_auto_sync", json!({"auto_sync": false}));
        for (reference, x) in [("R1", 40.0), ("R2", 50.0)] {
            app.run(
                "component.add",
                json!({"kind":"resistor","reference":reference,"value":"1k","position":{"x":x,"y":40.0}}),
            );
        }
        app.run(
            "wire.connect",
            json!({"from":{"component":1,"pin":"1"},"to":{"component":2,"pin":"1"}}),
        );
        app.refresh();
        let net = app.project.nets.first().ok_or("the wire makes a net")?.id;
        app.run(
            "track.add",
            json!({"net":net,"start":{"x":1.0,"y":2.0},"end":{"x":9.0,"y":2.0},"width":0.2,"layer":"F.Cu"}),
        );
        app.refresh();
        let row = Row {
            key: "drc",
            code: "net_electrically_long".into(),
            message: String::new(),
            objects: vec![net],
            loudness: crate::finding_set::Loudness::Warning,
            footprint: None,
            hint: String::new(),
            markers: Default::default(),
        };
        let spots = app.mute_spots_for_finding(&row);
        assert_eq!(spots.len(), 1, "the net's track midpoint is used for mute");
        assert!(
            (spots[0].x - 5.0).abs() < 1e-6 && (spots[0].y - 2.0).abs() < 1e-6,
            "midpoint at ({:.3}, {:.3})",
            spots[0].x,
            spots[0].y
        );
        app.mute_area(&row);
        app.refresh();
        assert!(
            app.project
                .rule_region_excluded("net_electrically_long", &[net]),
            "the mute rectangle must cover the net's tracks"
        );
        Ok(())
    }
}
