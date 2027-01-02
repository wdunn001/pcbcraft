//! Apply protocol template: pick a bus profile for selected nets, tune limits, and
//! review required companion parts before one undo step applies the profile.
//!
//! Context: issue #410. Open from a net row in the Layers tree. The preview uses
//! `Session::profile_preview`; Apply runs `rules.profile_apply` with `nets_override`.
//!
//! # Dependencies
//! - crates/engine/src/profiles.rs (`BUILT_INS`, `profile_apply` via `App::run`)
//! - crates/ui-egui/src/ui_kit/dialog.rs
//! - crates/rules/src/companion.rs (`companion_findings`)
//! - crates/rules/src/net_pair_leg.rs (`pair_leg_matches_net`, `profile_leg_matches_net`)
//!
//! # Do not
//! - Open from programmatic command paths.
use crate::a11y::Named;
use crate::ui_kit::button::{self, Size};
use crate::ui_kit::chip::{self, BadgeKind};
use crate::ui_kit::dialog::{self, Dialog, Outcome};
use crate::ui_kit::segmented::{Segment, segmented};
use crate::ui_kit::select::select;
use crate::{App, fonts, number_entry, theme};
use pcbcraft_engine::Command;
use pcbcraft_engine::profiles::BUILT_INS;
use pcbcraft_io::interface_profile_from_toml;
use pcbcraft_rules::profile_leg_matches_net;
use pcbcraft_text::t;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// One template choice in the segmented control.
struct TemplateChoice {
    profile_id: &'static str,
    label_key: &'static str,
    tip_key: &'static str,
}

const TEMPLATES: [TemplateChoice; 5] = [
    TemplateChoice {
        profile_id: "usb2",
        label_key: "rules.protocol.template.usb_hs",
        tip_key: "rules.protocol.template.usb_hs.tip",
    },
    TemplateChoice {
        profile_id: "usb2",
        label_key: "rules.protocol.template.usb_fs",
        tip_key: "rules.protocol.template.usb_fs.tip",
    },
    TemplateChoice {
        profile_id: "spi",
        label_key: "rules.protocol.template.spi",
        tip_key: "rules.protocol.template.spi.tip",
    },
    TemplateChoice {
        profile_id: "i2c",
        label_key: "rules.protocol.template.i2c",
        tip_key: "rules.protocol.template.i2c.tip",
    },
    TemplateChoice {
        profile_id: "can",
        label_key: "rules.protocol.template.can",
        tip_key: "rules.protocol.template.can.tip",
    },
];

const PLANE_KEYS: [&str; 3] = [
    "rules.protocol.plane.required",
    "rules.protocol.plane.recommended",
    "rules.protocol.plane.optional",
];

/// Editable limits shown in the dialog; loaded from the profile bus and pair tables.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LimitsDraft {
    /// Target differential impedance in ohms.
    pub impedance_ohm: f64,
    /// Skew limit from the profile TOML when present; omitted on apply when `None` and still 0.
    pub skew_from_profile: Option<f64>,
    /// Skew budget in picoseconds.
    pub skew_ps: f64,
    /// Maximum stub length in millimetres.
    pub stub_mm: f64,
    /// Maximum via count on routed nets.
    pub max_vias: u32,
    /// Index into the reference-plane select (required, recommended, optional).
    pub reference_plane: usize,
    /// Show impedance when the profile sets bus or pair impedance.
    pub show_impedance: bool,
    /// Show skew when the profile defines a differential pair with skew budget.
    pub show_skew: bool,
    /// Bus edge-rate band from the resolved profile TOML.
    pub edge_rate_band: Option<String>,
}

/// Whether a companion row is satisfied on this design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartStatus {
    Found,
    Missing,
    Skip,
    Placed,
    Optional,
}

/// What the dialog keeps between frames.
#[derive(Default)]
pub(crate) struct State {
    /// Whether the dialog is open.
    pub open: bool,
    /// Nets the person picked before pair partners are added.
    pub anchor_nets: Vec<String>,
    /// Net names the template will apply to.
    pub nets: Vec<String>,
    /// Selected row in the template segmented control.
    pub template: usize,
    /// Loaded limits for the active profile, or none when load failed.
    pub limits: Option<LimitsDraft>,
    /// Last `profile_preview` JSON from the engine.
    pub preview: Option<Value>,
    /// Project revision when preview was fetched; stale previews refresh.
    pub revision: u64,
    /// Companion roles the user chose to skip.
    pub skipped: BTreeSet<String>,
    /// Engine or validation error shown at the top.
    pub error: Option<String>,
    /// Short confirmation after adding missing parts.
    pub add_note: Option<String>,
    /// Limits as loaded from the resolved profile, for sending only edits on apply.
    pub limits_baseline: Option<LimitsDraft>,
    /// Companion targets already placed this dialog session (`role:net` keys).
    pub placed_companion_keys: BTreeSet<String>,
}

fn profile_toml(id: &str) -> Result<&'static str, String> {
    BUILT_INS
        .iter()
        .find(|b| b.id == id)
        .map(|b| b.toml)
        .ok_or_else(|| format!("unknown profile {id}"))
}

fn load_limits_from_toml(text: &str) -> Result<LimitsDraft, String> {
    let doc = interface_profile_from_toml(text)?;
    let bus = doc.bus.as_ref();
    let limits = bus.and_then(|b| b.limits.as_ref());
    let pair_impedance = doc.pair.first().and_then(|p| {
        p.impedance
            .as_ref()
            .map(|z| z.target)
            .filter(|v| v.is_finite())
    });
    let bus_impedance = limits.and_then(|l| l.impedance_ohm);
    let show_impedance = pair_impedance.is_some() || bus_impedance.is_some();
    let impedance = pair_impedance.or(bus_impedance).unwrap_or(0.0);
    let skew_from_profile = limits.and_then(|l| l.skew_budget_ps);
    let show_skew = skew_from_profile.is_some();
    let skew = skew_from_profile.unwrap_or(0.0);
    let stub = limits
        .and_then(|l| l.max_stub_mm)
        .or_else(|| {
            doc.net_class
                .first()
                .and_then(|c| c.limits.as_ref())
                .and_then(|l| l.max_stub)
        })
        .unwrap_or(0.0);
    let max_vias = doc
        .net_class
        .first()
        .and_then(|c| c.limits.as_ref())
        .and_then(|l| l.max_vias)
        .unwrap_or(0);
    let reference_plane = limits
        .and_then(|l| l.reference_plane.as_deref())
        .map(|p| match p {
            "required" => 0,
            "recommended" => 1,
            _ => 2,
        })
        .unwrap_or(0);
    let edge_rate_band = limits.and_then(|l| l.edge_rate_band.clone());
    Ok(LimitsDraft {
        impedance_ohm: impedance,
        skew_from_profile,
        skew_ps: skew,
        stub_mm: stub,
        max_vias,
        reference_plane,
        show_impedance,
        show_skew,
        edge_rate_band,
    })
}

fn finding_for_role(role: &str) -> Option<&'static str> {
    match role {
        "series_resistor" => Some("missing_series_resistor"),
        "esd" => Some("missing_tvs"),
        "pull_up" => Some("missing_pullup"),
        "termination" => Some("missing_bus_termination"),
        _ => None,
    }
}

fn resolve_pair_leg_on_board(leg: &str, pool: &[&str]) -> Result<Option<String>, String> {
    let mut exact = None;
    let mut aliases = Vec::new();
    for name in pool {
        if *name == leg {
            exact = Some((*name).to_owned());
        } else if profile_leg_matches_net(leg, name) {
            aliases.push((*name).to_owned());
        }
    }
    if let Some(name) = exact {
        return Ok(Some(name));
    }
    match aliases.len() {
        0 => Ok(None),
        1 => Ok(Some(aliases[0].clone())),
        _ => Err(format!(
            "pair leg {leg} matches more than one net in scope: {}",
            aliases.join(", ")
        )),
    }
}

/// Prefix before a leg suffix when `net_name` matches `leg` (for example `I2C_` for `I2C_SDA`).
fn bus_prefix_for_scoped_leg(net_name: &str, leg: &str) -> Option<String> {
    let leg_u = leg.to_ascii_uppercase();
    let net_u = net_name.to_ascii_uppercase();
    if net_u == leg_u {
        return Some(String::new());
    }
    net_u
        .strip_suffix(&format!("_{leg_u}"))
        .map(|p| format!("{p}_"))
}

/// Whether `net_name` is the same leg as `leg` under a shared bus prefix from the anchor.
fn net_matches_leg_under_prefix(leg: &str, net_name: &str, prefix: &str) -> bool {
    if prefix.is_empty() {
        return net_name.eq_ignore_ascii_case(leg);
    }
    let leg_u = leg.to_ascii_uppercase();
    net_name.to_ascii_uppercase() == format!("{}{leg_u}", prefix.to_ascii_uppercase())
}

fn termination_pair_targets(scope: &[String]) -> Vec<String> {
    let scope_set: BTreeSet<&str> = scope.iter().map(String::as_str).collect();
    let mut pairs = Vec::new();
    for name in scope {
        let Some(low) = can_termination_partner(name) else {
            continue;
        };
        if scope_set.contains(low.as_str()) {
            pairs.push(format!("{name}:{low}"));
        }
    }
    pairs
}

fn companion_target_nets(
    role: &str,
    doc: &pcbcraft_doc::InterfaceProfileDocument,
    scope: &[String],
    board_nets: &[String],
) -> Vec<String> {
    if role == "termination" {
        return termination_pair_targets(scope);
    }
    if let Some(spec) = doc.companion.iter().find(|c| c.role == role)
        && !spec.nets.is_empty()
    {
        let mut matched = BTreeSet::new();
        let mut prefixes = BTreeSet::new();
        for leg in &spec.nets {
            if scope.is_empty() {
                matched.insert(leg.clone());
            } else {
                for name in scope {
                    if profile_leg_matches_net(leg, name) {
                        matched.insert(name.clone());
                        if let Some(prefix) = bus_prefix_for_scoped_leg(name, leg) {
                            prefixes.insert(prefix);
                        }
                    }
                }
            }
        }
        if !prefixes.is_empty() {
            for prefix in &prefixes {
                for leg in &spec.nets {
                    for name in board_nets {
                        if net_matches_leg_under_prefix(leg, name, prefix) {
                            matched.insert(name.clone());
                        }
                    }
                }
            }
        }
        if !matched.is_empty() {
            return matched.into_iter().collect();
        }
    }
    match role {
        "pull_up" => scope
            .iter()
            .filter(|name| {
                profile_leg_matches_net("SDA", name) || profile_leg_matches_net("SCL", name)
            })
            .cloned()
            .collect(),
        "esd" => Vec::new(),
        _ => scope.to_vec(),
    }
}

fn can_termination_partner(high: &str) -> Option<String> {
    let u = high.to_ascii_uppercase();
    if u.ends_with("_H") {
        Some(high.replace("_H", "_L"))
    } else if u == "CANH" {
        Some("CANL".to_owned())
    } else {
        None
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "companion row status reads dialog state fields at the call site"
)]
fn part_status(
    project: &pcbcraft_doc::Project,
    skipped: &BTreeSet<String>,
    placed: &BTreeSet<String>,
    role: &str,
    nets: &[String],
    targets: &[String],
    usb_template: Option<usize>,
    active_target: Option<&str>,
) -> PartStatus {
    if skipped.contains(role) {
        return PartStatus::Skip;
    }
    if role == "series_resistor" && usb_template == Some(0) {
        return PartStatus::Optional;
    }
    if finding_for_role(role).is_none() {
        return PartStatus::Optional;
    }
    let scoped_nets: Vec<String> = match active_target {
        Some(target) if !target.is_empty() => {
            if target.contains(':') {
                target.split(':').map(str::to_owned).collect()
            } else {
                vec![target.to_owned()]
            }
        }
        _ => nets.to_vec(),
    };
    let placed_key = |target: &str| {
        if target.is_empty() {
            format!("{role}:")
        } else {
            format!("{role}:{target}")
        }
    };
    if let Some(target) = active_target {
        if placed.contains(&placed_key(target)) {
            return PartStatus::Placed;
        }
    } else if !targets.is_empty()
        && targets
            .iter()
            .all(|target| placed.contains(&placed_key(target)))
    {
        return PartStatus::Placed;
    }
    match pcbcraft_rules::companion_role_status(project, role, &scoped_nets) {
        pcbcraft_rules::CompanionRoleStatus::Missing => PartStatus::Missing,
        pcbcraft_rules::CompanionRoleStatus::Satisfied => PartStatus::Found,
    }
}

fn aggregate_part_status(
    project: &pcbcraft_doc::Project,
    skipped: &BTreeSet<String>,
    placed: &BTreeSet<String>,
    role: &str,
    nets: &[String],
    targets: &[String],
    usb_template: Option<usize>,
) -> PartStatus {
    let work: Vec<String> = if targets.is_empty() {
        vec![String::new()]
    } else {
        targets.to_vec()
    };
    let mut optional_rows = 0u32;
    let mut found_rows = 0u32;
    let mut placed_any = false;
    for target in &work {
        let status = part_status(
            project,
            skipped,
            placed,
            role,
            nets,
            targets,
            usb_template,
            Some(target),
        );
        match status {
            PartStatus::Skip => return PartStatus::Skip,
            PartStatus::Placed => placed_any = true,
            PartStatus::Found => found_rows += 1,
            PartStatus::Missing => return PartStatus::Missing,
            PartStatus::Optional => optional_rows += 1,
        }
    }
    if placed_any {
        return PartStatus::Placed;
    }
    if optional_rows > 0 && found_rows == 0 {
        return PartStatus::Optional;
    }
    PartStatus::Found
}

fn nets_with_pair_partners(
    profile_id: &str,
    anchor: &[String],
    board_nets: &[String],
) -> Result<Vec<String>, String> {
    let text = profile_toml(profile_id)?;
    let doc = interface_profile_from_toml(text)?;
    let mut names: BTreeSet<String> = anchor.iter().cloned().collect();
    let pool: Vec<&str> = board_nets.iter().map(String::as_str).collect();
    for pair in &doc.pair {
        let touches = anchor.iter().any(|n| {
            profile_leg_matches_net(&pair.net_p, n) || profile_leg_matches_net(&pair.net_n, n)
        });
        if !touches {
            continue;
        }
        for leg in [&pair.net_p, &pair.net_n] {
            if let Some(found) = resolve_pair_leg_on_board(leg, &pool)? {
                names.insert(found);
            }
        }
    }
    Ok(names.into_iter().collect())
}

fn companion_part_value(role: &str, spec: Option<&pcbcraft_doc::CompanionSpec>) -> String {
    if role == "esd" {
        return "TVS".to_owned();
    }
    let Some(spec) = spec else {
        return String::new();
    };
    match (spec.value_min, spec.value_max) {
        (Some(a), Some(b)) => {
            let unit = spec.unit.as_deref().unwrap_or("ohm");
            format!("{:.0} {}", (a + b) / 2.0, unit)
        }
        _ => String::new(),
    }
}

fn usb_template_edge_rate_band(template_index: usize) -> Option<&'static str> {
    match template_index {
        0 => Some("high_speed"),
        1 => Some("full_speed"),
        _ => None,
    }
}

fn limits_apply_json(
    current: &LimitsDraft,
    base: &LimitsDraft,
    profile_id: &str,
    template_index: usize,
) -> Option<Value> {
    let plane = PLANE_KEYS
        .get(current.reference_plane)
        .map(|key| match *key {
            "rules.protocol.plane.required" => "required",
            "rules.protocol.plane.recommended" => "recommended",
            _ => "optional",
        });
    let base_plane = PLANE_KEYS.get(base.reference_plane).map(|key| match *key {
        "rules.protocol.plane.required" => "required",
        "rules.protocol.plane.recommended" => "recommended",
        _ => "optional",
    });
    let mut lim = serde_json::Map::new();
    if current.show_impedance && current.impedance_ohm != base.impedance_ohm {
        lim.insert("impedance_ohm".into(), json!(current.impedance_ohm));
    }
    let skew_changed =
        current.skew_ps != base.skew_ps || current.skew_from_profile != base.skew_from_profile;
    if current.show_skew
        && skew_changed
        && (current.skew_from_profile.is_some() || current.skew_ps != 0.0)
    {
        lim.insert("skew_budget_ps".into(), json!(current.skew_ps));
    }
    if current.stub_mm != base.stub_mm {
        lim.insert("max_stub_mm".into(), json!(current.stub_mm));
    }
    if current.max_vias != base.max_vias {
        lim.insert("max_vias".into(), json!(current.max_vias));
    }
    if plane != base_plane
        && let Some(plane) = plane
    {
        lim.insert("reference_plane".into(), json!(plane));
    }
    if profile_id == "usb2"
        && let Some(band) = usb_template_edge_rate_band(template_index)
        && base.edge_rate_band.as_deref() != Some(band)
    {
        lim.insert("edge_rate_band".into(), json!(band));
    }
    if lim.is_empty() {
        None
    } else {
        Some(Value::Object(lim))
    }
}

fn status_label(status: PartStatus) -> (&'static str, BadgeKind) {
    match status {
        PartStatus::Found => ("rules.protocol.status.found", BadgeKind::Success),
        PartStatus::Missing => ("rules.protocol.status.missing", BadgeKind::Warning),
        PartStatus::Skip => ("rules.protocol.status.skip", BadgeKind::Neutral),
        PartStatus::Placed => ("rules.protocol.status.placed", BadgeKind::Accent),
        PartStatus::Optional => ("rules.protocol.status.optional", BadgeKind::Accent),
    }
}

fn role_kind(role: &str) -> Option<&'static str> {
    match role {
        "series_resistor" | "pull_up" | "termination" => Some("resistor"),
        "esd" => Some("tvs"),
        _ => None,
    }
}

fn pairs_blocked(preview: &Value) -> bool {
    preview
        .get("pairs")
        .and_then(Value::as_array)
        .is_some_and(|pairs| {
            pairs.iter().any(|pair| {
                pair.get("missing")
                    .and_then(Value::as_array)
                    .is_some_and(|m| !m.is_empty())
            })
        })
}

impl App {
    /// Opens the dialog for the given net names.
    pub(crate) fn open_protocol_template_dialog(&mut self, nets: Vec<String>) {
        if nets.is_empty() {
            return;
        }
        self.protocol_template.open = true;
        self.protocol_template.anchor_nets = nets.clone();
        self.protocol_template.error = None;
        self.protocol_template.add_note = None;
        self.protocol_template.template = 0;
        self.protocol_template.skipped.clear();
        self.protocol_template.placed_companion_keys.clear();
        self.protocol_template.limits_baseline = None;
        self.sync_protocol_template_nets();
        self.load_protocol_template_limits();
        self.refresh_protocol_template_preview();
    }

    /// Updates scoped net names from the anchor selection. Returns false when pairing fails.
    fn sync_protocol_template_nets(&mut self) -> bool {
        let id = self.active_profile_id();
        let board_nets: Vec<String> = self.project.nets.iter().map(|n| n.name.clone()).collect();
        match nets_with_pair_partners(id, &self.protocol_template.anchor_nets, &board_nets) {
            Ok(names) => {
                self.protocol_template.nets = names;
                true
            }
            Err(reason) => {
                self.protocol_template.error = Some(reason);
                false
            }
        }
    }

    fn active_profile_id(&self) -> &str {
        let index = self
            .protocol_template
            .template
            .min(TEMPLATES.len().saturating_sub(1));
        TEMPLATES[index].profile_id
    }

    fn load_protocol_template_limits(&mut self) {
        let id = self.active_profile_id();
        match pcbcraft_engine::profiles::profile_toml_for_project(
            &self.project,
            &self.user_config(),
            id,
        ) {
            Ok(text) => match load_limits_from_toml(&text) {
                Ok(limits) => {
                    self.protocol_template.limits_baseline = Some(limits.clone());
                    self.protocol_template.limits = Some(limits);
                }
                Err(reason) => self.protocol_template.error = Some(reason),
            },
            Err(reason) => self.protocol_template.error = Some(reason),
        }
    }

    fn refresh_protocol_template_preview(&mut self) {
        let id = self.active_profile_id().to_owned();
        if !self.sync_protocol_template_nets() {
            self.protocol_template.preview = None;
            return;
        }
        let params = json!({"id": id, "nets_override": self.protocol_template.nets});
        let read = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run.session_unavailable"))
            .and_then(|session| session.profile_preview(&params).map_err(|e| e.to_string()));
        self.protocol_template.revision = self.revision;
        match read {
            Ok(plan) => {
                self.protocol_template.preview = Some(plan);
                self.protocol_template.error = None;
            }
            Err(reason) => {
                self.protocol_template.preview = None;
                self.protocol_template.error = Some(reason);
            }
        }
    }

    fn apply_protocol_template(&mut self) {
        if self.protocol_template.preview.is_none() {
            return;
        }
        if !self.sync_protocol_template_nets() {
            return;
        }
        self.protocol_template.error = None;
        let id = self.active_profile_id();
        let nets = self.protocol_template.nets.clone();
        let mut params = json!({"id": id, "nets_override": nets});
        if let (Some(limits), Some(base)) = (
            &self.protocol_template.limits,
            &self.protocol_template.limits_baseline,
        ) && let Some(lim) = limits_apply_json(limits, base, id, self.protocol_template.template)
        {
            params["limits"] = lim;
        }
        self.run("rules.profile_apply", params);
        if let Some(reason) = self.canvas_refusal.clone() {
            self.protocol_template.error = Some(reason);
            return;
        }
        self.protocol_template.open = false;
    }

    fn add_missing_protocol_parts(&mut self) {
        let Some(preview) = self.protocol_template.preview.clone() else {
            return;
        };
        let companions = preview
            .get("companions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let template_index = self.protocol_template.template;
        let profile_id = {
            let index = template_index.min(TEMPLATES.len().saturating_sub(1));
            TEMPLATES[index].profile_id.to_string()
        };
        let usb_pick = (profile_id == "usb2").then_some(template_index);
        let text = match pcbcraft_engine::profiles::profile_toml_for_project(
            &self.project,
            &self.user_config(),
            profile_id.as_str(),
        ) {
            Ok(text) => text,
            Err(reason) => {
                self.protocol_template.error = Some(reason);
                return;
            }
        };
        let doc = match interface_profile_from_toml(&text) {
            Ok(doc) => doc,
            Err(reason) => {
                self.protocol_template.error = Some(reason);
                return;
            }
        };
        let mut added = 0u32;
        let mut x = 30.0;
        let nets = self.protocol_template.nets.clone();
        let board_nets: Vec<String> = self.project.nets.iter().map(|n| n.name.clone()).collect();
        let mut batch_commands: Vec<Command> = Vec::new();
        let mut batch_keys: Vec<String> = Vec::new();
        for row in &companions {
            let role = row.get("role").and_then(Value::as_str).unwrap_or_default();
            let targets = companion_target_nets(role, &doc, &nets, &board_nets);
            let spec = doc.companion.iter().find(|c| c.role == role);
            let value = companion_part_value(role, spec);
            let Some(kind) = role_kind(role) else {
                continue;
            };
            let work: Vec<String> = if targets.is_empty() {
                vec![String::new()]
            } else {
                targets.clone()
            };
            for target in work {
                let key = if target.is_empty() {
                    format!("{role}:")
                } else {
                    format!("{role}:{target}")
                };
                if self.protocol_template.placed_companion_keys.contains(&key) {
                    continue;
                }
                let active = if target.is_empty() {
                    None
                } else {
                    Some(target.as_str())
                };
                if part_status(
                    &self.project,
                    &self.protocol_template.skipped,
                    &self.protocol_template.placed_companion_keys,
                    role,
                    &nets,
                    &targets,
                    usb_pick,
                    active,
                ) != PartStatus::Missing
                {
                    continue;
                }
                batch_commands.push(Command {
                    command: "component.add".into(),
                    params: json!({"kind": kind, "value": value, "position": {"x": x, "y": 30.0}}),
                });
                batch_keys.push(key);
                x += 15.0;
            }
        }
        if !batch_commands.is_empty() {
            let done = self.run_together(&batch_commands);
            if done {
                added = batch_keys.len() as u32;
                for key in batch_keys {
                    self.protocol_template.placed_companion_keys.insert(key);
                }
            }
        }
        self.protocol_template.add_note =
            Some(t!("rules.protocol.add_missing.done", count = added));
        self.refresh_protocol_template_preview();
    }

    /// Draws the dialog for one frame when it is open.
    pub(crate) fn protocol_template_dialog_window(&mut self, ctx: &egui::Context) {
        if !self.protocol_template.open {
            return;
        }
        if self.protocol_template.revision != self.revision {
            self.refresh_protocol_template_preview();
        }
        let title = t!("rules.protocol.title");
        let note = t!("rules.protocol.note");
        let blocked_tip = t!("rules.protocol.apply.blocked.tip");
        let close = (t!("rules.protocol.close"), t!("rules.protocol.close.tip"));
        let apply = (t!("rules.protocol.apply"), t!("rules.protocol.apply.tip"));
        let add = (
            t!("rules.protocol.add_missing"),
            t!("rules.protocol.add_missing.tip"),
        );
        let width = (ctx.content_rect().width() - 80.0).clamp(560.0, 920.0);
        let spec = Dialog {
            id: "protocol-template",
            title: &title,
            width,
            tabs: &[],
            note: Some(&note),
            cancel: Some((&close.0, &close.1)),
            primary: (&apply.0, &apply.1),
        };
        let blocked = self
            .protocol_template
            .preview
            .as_ref()
            .is_some_and(pairs_blocked);
        let mut tab = 0usize;
        let (outcome, extra) = dialog::show_with_extra(
            ctx,
            &spec,
            &mut tab,
            Some((&add.0, &add.1)),
            false,
            |ui, _| self.protocol_template_body(ui, blocked),
        );
        if extra {
            self.add_missing_protocol_parts();
        }
        match outcome {
            Outcome::Primary if !blocked => self.apply_protocol_template(),
            Outcome::Primary => {
                self.protocol_template.error = Some(blocked_tip);
            }
            Outcome::Cancel => self.protocol_template.open = false,
            Outcome::Open => {}
        }
    }

    fn protocol_template_body(&mut self, ui: &mut egui::Ui, blocked: bool) {
        if let Some(error) = self.protocol_template.error.clone() {
            ui.label(fonts::text(fonts::Role::Body, error).color(theme::tokens(ui.ctx()).red));
        }
        if let Some(note) = self.protocol_template.add_note.clone() {
            ui.label(fonts::caption(note).color(self.muted()));
        }
        ui.label(t!(
            "rules.protocol.nets",
            nets = self.protocol_template.nets.join(", ")
        ))
        .on_hover_text({
            let mut tip = t!("rules.protocol.title.tip");
            tip.push('\n');
            tip.push_str(&t!("rules.protocol.nets.tip"));
            tip
        });
        let labels: Vec<String> = TEMPLATES
            .iter()
            .map(|choice| pcbcraft_text::lookup(choice.label_key, &[]))
            .collect();
        let tips: Vec<String> = TEMPLATES
            .iter()
            .map(|choice| pcbcraft_text::lookup(choice.tip_key, &[]))
            .collect();
        let segments: Vec<Segment<'_>> = labels
            .iter()
            .zip(tips.iter())
            .map(|(label, tip)| Segment {
                label,
                tip,
                icon: None,
                count: None,
                disabled: None,
            })
            .collect();
        let pick = segmented(
            ui,
            "protocol-template-pick",
            &mut self.protocol_template.template,
            &segments,
        );
        if pick.changed() {
            self.protocol_template.skipped.clear();
            self.protocol_template.placed_companion_keys.clear();
            self.load_protocol_template_limits();
            self.refresh_protocol_template_preview();
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new(t!("rules.protocol.limits")).strong())
            .on_hover_text(t!("rules.protocol.limits.tip"));
        if let Some(limits) = &mut self.protocol_template.limits {
            if limits.show_impedance || limits.show_skew {
                ui.horizontal(|ui| {
                    if limits.show_impedance {
                        let impedance = t!("rules.protocol.impedance");
                        ui.label(impedance.clone());
                        ui.add(number_entry::localized_active(
                            egui::DragValue::new(&mut limits.impedance_ohm)
                                .range(1.0..=2000.0)
                                .speed(0.5),
                            1,
                        ))
                        .on_hover_text(t!("rules.protocol.impedance.tip"))
                        .named(&impedance);
                    }
                    if limits.show_skew {
                        let skew = t!("rules.protocol.skew");
                        ui.label(skew.clone());
                        ui.add(number_entry::localized_active(
                            egui::DragValue::new(&mut limits.skew_ps)
                                .range(0.0..=1_000_000.0)
                                .speed(1.0),
                            0,
                        ))
                        .on_hover_text(t!("rules.protocol.skew.tip"))
                        .named(&skew);
                    }
                });
            }
            ui.horizontal(|ui| {
                let stub = t!("rules.protocol.stub");
                ui.label(stub.clone());
                ui.add(number_entry::localized_active(
                    egui::DragValue::new(&mut limits.stub_mm)
                        .range(0.0..=100.0)
                        .speed(0.05),
                    2,
                ))
                .on_hover_text(t!("rules.protocol.stub.tip"))
                .named(&stub);
                let vias = t!("rules.protocol.vias");
                ui.label(vias.clone());
                ui.add(
                    egui::DragValue::new(&mut limits.max_vias)
                        .range(0..=1024)
                        .speed(1.0),
                )
                .on_hover_text(t!("rules.protocol.vias.tip"))
                .named(&vias);
            });
            let planes: Vec<String> = PLANE_KEYS
                .iter()
                .map(|k| pcbcraft_text::lookup(k, &[]))
                .collect();
            let plane_refs: Vec<&str> = planes.iter().map(String::as_str).collect();
            select(
                ui,
                "rules.protocol.plane",
                &mut limits.reference_plane,
                &plane_refs,
                &t!("rules.protocol.plane"),
                &t!("rules.protocol.plane.tip"),
                200.0,
            );
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new(t!("rules.protocol.parts")).strong())
            .on_hover_text(t!("rules.protocol.parts.tip"));
        if let Some(preview) = self.protocol_template.preview.clone() {
            let profile_doc = profile_toml_for_dialog(
                self.active_profile_id(),
                &self.project,
                &self.user_config(),
            );
            let companions = preview
                .get("companions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if companions.is_empty() {
                ui.label(
                    crate::fonts::caption(t!("rules.protocol.parts.empty")).color(self.muted()),
                );
            }
            for row in companions {
                let role = row
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let source = row
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let nets = self.protocol_template.nets.clone();
                let board_nets: Vec<String> =
                    self.project.nets.iter().map(|n| n.name.clone()).collect();
                let targets = profile_doc
                    .as_ref()
                    .ok()
                    .map(|doc| companion_target_nets(&role, doc, &nets, &board_nets))
                    .unwrap_or_default();
                let usb_pick =
                    (self.active_profile_id() == "usb2").then_some(self.protocol_template.template);
                let status = aggregate_part_status(
                    &self.project,
                    &self.protocol_template.skipped,
                    &self.protocol_template.placed_companion_keys,
                    &role,
                    &nets,
                    &targets,
                    usb_pick,
                );
                let (key, kind) = status_label(status);
                let status_word = pcbcraft_text::lookup(key, &[]);
                let status_tip = match status {
                    PartStatus::Found => t!("rules.protocol.status.found.tip"),
                    PartStatus::Missing => t!("rules.protocol.status.missing.tip"),
                    PartStatus::Skip => t!("rules.protocol.status.skip.tip"),
                    PartStatus::Placed => t!("rules.protocol.status.placed.tip"),
                    PartStatus::Optional => t!("rules.protocol.status.optional.tip"),
                };
                let role_label = pcbcraft_text::lookup(&format!("rules.protocol.role.{role}"), &[]);
                ui.horizontal(|ui| {
                    ui.label(role_label);
                    chip::badge(ui, &status_word, kind, &status_tip);
                    if status == PartStatus::Missing
                        && button::ghost_button(
                            ui,
                            None,
                            &t!("rules.protocol.mark_skip"),
                            &t!("rules.protocol.mark_skip.tip"),
                            Size::Small,
                            true,
                        )
                        .clicked()
                    {
                        self.protocol_template.skipped.insert(role);
                    }
                });
                ui.label(crate::fonts::caption(source).color(self.muted()));
            }
        }
        if blocked {
            ui.colored_label(ui.visuals().error_fg_color, t!("rules.protocol.blocked"));
        }
    }
}

fn profile_toml_for_dialog(
    id: &str,
    project: &pcbcraft_doc::Project,
    config: &pcbcraft_engine::user_config::UserConfig,
) -> Result<pcbcraft_doc::InterfaceProfileDocument, String> {
    let text = pcbcraft_engine::profiles::profile_toml_for_project(project, config, id)?;
    interface_profile_from_toml(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_target_placed_key_matches_part_status_lookup() {
        let project = pcbcraft_doc::Project::default();
        let placed = BTreeSet::from(["esd:".to_owned()]);
        let nets = vec!["USB_D+".to_owned(), "USB_D-".to_owned()];
        assert_eq!(
            part_status(
                &project,
                &BTreeSet::new(),
                &placed,
                "esd",
                &nets,
                &[],
                Some(0),
                Some(""),
            ),
            PartStatus::Placed,
            "add missing and status must share the same empty-target key"
        );
    }

    #[test]
    fn high_speed_series_resistor_stays_optional_with_two_profile_nets() {
        let project = pcbcraft_doc::Project::default();
        let nets = vec!["USB_D+".to_owned(), "USB_D-".to_owned()];
        let targets = nets.clone();
        assert_eq!(
            aggregate_part_status(
                &project,
                &BTreeSet::new(),
                &BTreeSet::new(),
                "series_resistor",
                &nets,
                &targets,
                Some(0),
            ),
            PartStatus::Optional,
            "USB HS optional series resistor must not downgrade to Found when both legs are listed"
        );
    }

    #[test]
    fn companion_status_uses_all_four_labels() {
        let project = pcbcraft_doc::Project::default();
        let skipped = BTreeSet::from(["series_resistor".to_owned()]);
        let empty_placed = BTreeSet::new();
        let nets = vec!["USB_D+".to_owned(), "USB_D-".to_owned()];
        assert_eq!(
            part_status(
                &project,
                &skipped,
                &empty_placed,
                "series_resistor",
                &nets,
                &[],
                None,
                None,
            ),
            PartStatus::Skip
        );
        assert_eq!(
            part_status(
                &project,
                &BTreeSet::new(),
                &empty_placed,
                "custom_part",
                &nets,
                &[],
                None,
                None,
            ),
            PartStatus::Optional
        );
        assert_eq!(
            part_status(
                &project,
                &BTreeSet::new(),
                &empty_placed,
                "series_resistor",
                &nets,
                &[],
                None,
                None,
            ),
            PartStatus::Missing
        );
        assert_eq!(
            status_label(PartStatus::Found).0,
            "rules.protocol.status.found"
        );
        assert_eq!(
            status_label(PartStatus::Missing).0,
            "rules.protocol.status.missing"
        );
    }

    #[test]
    fn preview_apply_and_dialog_share_profile_leg_matching() -> Result<(), String> {
        let pool = ["BUS_TXP", "BUS_TXN"];
        let txp = resolve_pair_leg_on_board("TXP", &pool)?;
        assert_eq!(txp.as_deref(), Some("BUS_TXP"));
        let txn = resolve_pair_leg_on_board("TXN", &pool)?;
        assert_eq!(txn.as_deref(), Some("BUS_TXN"));
        assert!(
            !profile_leg_matches_net("TXP", "PCIE_TX_DP"),
            "unrelated DP suffix must not stand in for TXP"
        );
        Ok(())
    }

    #[test]
    fn pair_partners_ignore_pcie_d_plus_when_anchor_is_not_a_usb_leg() -> Result<(), String> {
        let anchor = vec!["PCIE_D+".to_owned()];
        let board = vec![
            "PCIE_D+".to_owned(),
            "USB_D+".to_owned(),
            "USB_D-".to_owned(),
        ];
        let names = nets_with_pair_partners("usb2", &anchor, &board)?;
        assert_eq!(
            names,
            vec!["PCIE_D+"],
            "PCIE_D+ must not expand into the USB differential pair"
        );
        Ok(())
    }

    #[test]
    fn pair_partners_resolve_usb_dp_alias_from_board_nets() -> Result<(), String> {
        let anchor = vec!["USB_DP".to_owned()];
        let board = vec!["USB_DP".to_owned(), "USB_DM".to_owned()];
        let names = nets_with_pair_partners("usb2", &anchor, &board)?;
        assert!(
            names.iter().any(|n| n == "USB_DP"),
            "anchor net stays in scope"
        );
        assert!(
            names.iter().any(|n| n == "USB_DM"),
            "alias partner is pulled from the board net list"
        );
        Ok(())
    }

    #[test]
    fn pair_partners_ignore_pcie_tx_dp_on_the_board() -> Result<(), String> {
        let anchor = vec!["USB_DP".to_owned()];
        let board = vec![
            "PCIE_TX_DP".to_owned(),
            "USB_DP".to_owned(),
            "USB_DM".to_owned(),
        ];
        let names = nets_with_pair_partners("usb2", &anchor, &board)?;
        assert!(
            !names.iter().any(|n| n == "PCIE_TX_DP"),
            "PCIE_TX_DP must not join the USB template scope: {names:?}"
        );
        assert!(names.iter().any(|n| n == "USB_DM"), "USB_DM partner stays");
        Ok(())
    }

    #[test]
    fn pull_up_targets_list_each_prefixed_i2c_line_in_scope() -> Result<(), String> {
        let text = include_str!("../../engine/profiles/i2c.toml");
        let doc = interface_profile_from_toml(text)?;
        let scope = vec!["I2C_SDA".to_owned(), "I2C_SCL".to_owned()];
        let board = scope.clone();
        let targets = companion_target_nets("pull_up", &doc, &scope, &board);
        assert_eq!(
            targets.len(),
            2,
            "one target per scoped I2C line: {targets:?}"
        );
        assert!(targets.iter().any(|n| n == "I2C_SDA"));
        assert!(targets.iter().any(|n| n == "I2C_SCL"));
        Ok(())
    }

    #[test]
    fn pull_up_targets_find_the_scl_partner_when_only_sda_is_scoped() -> Result<(), String> {
        let text = include_str!("../../engine/profiles/i2c.toml");
        let doc = interface_profile_from_toml(text)?;
        let scope = vec!["I2C_SDA".to_owned()];
        let board = vec!["I2C_SDA".to_owned(), "I2C_SCL".to_owned()];
        let targets = companion_target_nets("pull_up", &doc, &scope, &board);
        assert_eq!(
            targets.len(),
            2,
            "scoped anchor still picks up the prefixed bus partner: {targets:?}"
        );
        Ok(())
    }

    #[test]
    fn pull_up_targets_use_board_net_names_for_prefixed_i2c_lines() -> Result<(), String> {
        let text = include_str!("../../engine/profiles/i2c.toml");
        let doc = interface_profile_from_toml(text)?;
        let scope = vec!["I2C_SDA".to_owned(), "I2C_SCL".to_owned()];
        let board = vec![
            "I2C_SDA".to_owned(),
            "I2C_SCL".to_owned(),
            "SDA".to_owned(),
            "SCL".to_owned(),
        ];
        let targets = companion_target_nets("pull_up", &doc, &scope, &board);
        assert_eq!(
            targets,
            vec!["I2C_SCL".to_owned(), "I2C_SDA".to_owned()],
            "one pull up target per scoped prefixed line, not bare bus legs: {targets:?}"
        );
        Ok(())
    }

    #[test]
    fn termination_targets_use_one_pair_key_for_canh_and_canl() -> Result<(), String> {
        let text = include_str!("../../engine/profiles/can.toml");
        let doc = interface_profile_from_toml(text)?;
        let scope = vec!["CANH".to_owned(), "CANL".to_owned()];
        let board = scope.clone();
        let targets = companion_target_nets("termination", &doc, &scope, &board);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0], "CANH:CANL");
        Ok(())
    }
}
