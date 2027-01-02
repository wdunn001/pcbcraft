//! Old and new values for assistant approval before rule, net class or severity edits.
//!
//! # Rules
//! - Plain text lines only; one field change per line when both sides are known.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs
//! - crates/doc/src/fab.rs

use pcbcraft_doc::{BackDrill, FabRules, NetClass, Project, fab_preset};
use pcbcraft_doc::{default_pin_matrix_level, pin_matrix_key};
use serde_json::Value;

const MM_FIELDS: &[&str] = &[
    "clearance",
    "min_track",
    "min_space",
    "min_drill",
    "min_npth",
    "min_ring_via",
    "min_ring_pth",
    "hole_to_hole_via",
    "hole_to_hole_pad",
    "hole_to_copper_via",
    "hole_to_copper_pth",
    "hole_to_copper_npth",
    "mounting_hardware_position_tolerance",
    "edge_routed",
    "edge_vscore",
    "silk_line",
    "silk_text_height",
    "silk_to_pad",
    "mask_dam",
    "plating_allowance",
    "courtyard_excess",
    "width",
    "via_diameter",
    "via_drill",
    "pair_width",
    "pair_gap",
    "target_impedance",
    "min_width",
    "max_width",
    "target_length",
    "length_tolerance",
    "max_length",
    "max_stub",
    "track_width",
];

const PRESET_FAB_KEYS: &[&str] = &[
    "min_track",
    "min_space",
    "min_drill",
    "min_npth",
    "min_ring_via",
    "min_ring_pth",
    "hole_to_hole_via",
    "hole_to_hole_pad",
    "hole_to_copper_via",
    "hole_to_copper_pth",
    "hole_to_copper_npth",
    "mounting_hardware_position_tolerance",
    "edge_routed",
    "edge_vscore",
    "silk_line",
    "silk_text_height",
    "silk_to_pad",
    "mask_dam",
    "max_aspect_ratio",
    "plating_allowance",
    "courtyard_excess",
    "arcs",
    "remove_unused_inner_pads",
    "solder",
    "source_url",
    "retrieved",
];

/// True when `command` changes board rules, a net class or a check severity override.
pub fn is_rules_edit_command(command: &str) -> bool {
    if command.starts_with("netclass.") {
        return true;
    }
    matches!(
        command,
        "board.clearance.set"
            | "board.track_width.set"
            | "board.rules.set"
            | "board.fab_limits.set"
            | "board.set_pair_rule"
            | "board.remove_pair_rule"
            | "rules.preset_apply"
            | "rules.severity"
            | "rules.class_pair_set"
            | "rules.class_pair_remove"
            | "rules.area_add"
            | "rules.area_remove"
            | "rules.area_set_height"
            | "rules.profile_apply"
            | "rules.exclude"
            | "rules.include"
            | "rules.exclude_region"
            | "rules.include_region"
            | "erc.matrix_set"
            | "erc.matrix_reset"
            | "rules.decoupling_set"
            | "rules.crosstalk_limits"
            | "rules.esd_max_distance_mm"
            | "rules.stitch_distance_mm"
            | "rules.testpoint_ground_distance_mm"
            | "checks.custom_add"
            | "checks.custom_remove"
    )
}

/// Plain lines comparing current project state with `params` for one engine command.
pub fn preview_lines(project: &Project, command: &str, params: &Value) -> Vec<String> {
    if !is_rules_edit_command(command) {
        return Vec::new();
    }
    match command {
        "board.clearance.set" => {
            number_line("clearance", project.board.clearance, params, "clearance")
        }
        "board.track_width.set" => number_line(
            "track_width",
            project.board.track_width,
            params,
            "track_width",
        ),
        "board.rules.set" | "board.fab_limits.set" => fab_lines(project, params),
        "board.set_pair_rule" => net_pair_rule_lines(project, params, true),
        "board.remove_pair_rule" => net_pair_rule_lines(project, params, false),
        "rules.preset_apply" => preset_apply_lines(project, params),
        "rules.severity" => severity_line(project, params),
        "rules.class_pair_set" => class_pair_set_lines(project, params),
        "rules.class_pair_remove" => class_pair_remove_lines(project, params),
        "rules.area_add" => rule_area_add_lines(params),
        "rules.area_remove" => rule_area_remove_lines(project, params),
        "rules.area_set_height" => rule_area_height_lines(project, params),
        "rules.profile_apply" => Vec::new(),
        "rules.exclude" => rule_exclude_lines(project, params, true),
        "rules.include" => rule_exclude_lines(project, params, false),
        "rules.exclude_region" => rule_region_lines(project, params, true),
        "rules.include_region" => rule_region_lines(project, params, false),
        "erc.matrix_set" => erc_matrix_set_lines(project, params),
        "erc.matrix_reset" => vec!["pin matrix: overrides -> default table".into()],
        "rules.decoupling_set" => decoupling_lines(project, params),
        "rules.crosstalk_limits" => crosstalk_lines(project, params),
        "rules.esd_max_distance_mm" => number_line(
            "esd_max_distance_mm",
            project.esd_max_distance_mm,
            params,
            "max_mm",
        ),
        "rules.stitch_distance_mm" => number_line(
            "stitch_distance_mm",
            project.stitch_distance_mm,
            params,
            "distance_mm",
        ),
        "rules.testpoint_ground_distance_mm" => number_line(
            "testpoint_ground_distance_mm",
            project.testpoint_ground_distance_mm,
            params,
            "distance_mm",
        ),
        "checks.custom_add" => custom_check_add_lines(params),
        "checks.custom_remove" => custom_check_remove_lines(project, params),
        cmd if cmd.starts_with("netclass.") => netclass_lines(project, cmd, params),
        _ => Vec::new(),
    }
}

/// Joined preview for several commands, empty when nothing would change on paper.
pub fn preview_text(project: &Project, commands: &[(&str, &Value)]) -> String {
    let lines: Vec<String> = commands
        .iter()
        .flat_map(|(cmd, params)| preview_lines(project, cmd, params))
        .collect();
    lines.join("\n")
}

fn number_line(label: &str, old: f64, params: &Value, key: &str) -> Vec<String> {
    params
        .get(key)
        .and_then(Value::as_f64)
        .map(|new| vec![format!("{label}: {} -> {}", fmt_mm(old), fmt_mm(new))])
        .unwrap_or_default()
}

fn fab_lines(project: &Project, params: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(clearance) = params.get("clearance").and_then(Value::as_f64) {
        out.push(format!(
            "clearance: {} -> {}",
            fmt_mm(project.board.clearance),
            fmt_mm(clearance)
        ));
    }
    let rules = project.board.rules.as_ref();
    for key in MM_FIELDS {
        if *key == "clearance" || *key == "width" {
            continue;
        }
        if let Some(new) = params.get(*key).and_then(Value::as_f64) {
            let old = fab_field(rules, key);
            out.push(format!("{key}: {old} -> {}", fmt_mm(new)));
        }
    }
    if let Some(new) = params.get("max_aspect_ratio").and_then(Value::as_f64) {
        let old = fab_field(rules, "max_aspect_ratio");
        out.push(format!("max_aspect_ratio: {old} -> {new}"));
    }
    if let Some(name) = params.get("preset").and_then(Value::as_str) {
        let old = rules.and_then(|r| r.preset.as_deref()).unwrap_or("none");
        out.push(format!("fabrication preset: {old} -> {name}"));
    }
    out
}

fn fab_field(rules: Option<&FabRules>, key: &str) -> String {
    let Some(rules) = rules else {
        return "not set".into();
    };
    let value = match key {
        "min_track" => rules.min_track,
        "min_space" => rules.min_space,
        "min_drill" => rules.min_drill,
        "min_npth" => rules.min_npth,
        "min_ring_via" => rules.min_ring_via,
        "min_ring_pth" => rules.min_ring_pth,
        "hole_to_hole_via" => rules.hole_to_hole_via,
        "hole_to_hole_pad" => rules.hole_to_hole_pad,
        "hole_to_copper_via" => rules.hole_to_copper_via,
        "hole_to_copper_pth" => rules.hole_to_copper_pth,
        "hole_to_copper_npth" => rules.hole_to_copper_npth,
        "mounting_hardware_position_tolerance" => rules.mounting_hardware_position_tolerance,
        "edge_routed" => rules.edge_routed,
        "edge_vscore" => rules.edge_vscore,
        "silk_line" => rules.silk_line,
        "silk_text_height" => rules.silk_text_height,
        "silk_to_pad" => rules.silk_to_pad,
        "mask_dam" => rules.mask_dam,
        "max_aspect_ratio" => rules.max_aspect_ratio,
        "plating_allowance" => rules.plating_allowance,
        "courtyard_excess" => rules.courtyard_excess,
        "arcs" => {
            return rules
                .arcs
                .map(|v| v.to_string())
                .unwrap_or_else(|| "not set".into());
        }
        "remove_unused_inner_pads" => {
            return rules
                .remove_unused_inner_pads
                .map(|v| v.to_string())
                .unwrap_or_else(|| "not set".into());
        }
        "solder" => {
            return rules.solder.clone().unwrap_or_else(|| "not set".into());
        }
        "source_url" => {
            return rules.source_url.clone().unwrap_or_else(|| "not set".into());
        }
        "retrieved" => {
            return rules.retrieved.clone().unwrap_or_else(|| "not set".into());
        }
        _ => None,
    };
    if key == "max_aspect_ratio" {
        return value
            .map(|v| v.to_string())
            .unwrap_or_else(|| "not set".into());
    }
    value.map(fmt_mm).unwrap_or_else(|| "not set".into())
}

fn preset_apply_lines(project: &Project, params: &Value) -> Vec<String> {
    let old_name = project
        .board
        .rules
        .as_ref()
        .and_then(|r| r.preset.as_deref())
        .unwrap_or("none");
    let new_name = params.get("name").and_then(Value::as_str).unwrap_or("?");
    let mut out = vec![format!("fabrication preset: {old_name} -> {new_name}")];
    let Some(preset) = fab_preset(new_name) else {
        return out;
    };
    let old_rules = project.board.rules.as_ref();
    for key in PRESET_FAB_KEYS {
        let old = fab_field(old_rules, key);
        let new = fab_field(Some(&preset.rules), key);
        if old != new {
            out.push(format!("{key}: {old} -> {new}"));
        }
    }
    out
}

fn severity_line(project: &Project, params: &Value) -> Vec<String> {
    let Some(code) = params.get("code").and_then(Value::as_str) else {
        return Vec::new();
    };
    let old = project
        .rule_severity
        .get(code)
        .map(String::as_str)
        .unwrap_or("not overridden");
    let new = match params.get("severity") {
        None | Some(Value::Null) => "not overridden",
        Some(v) => v.as_str().unwrap_or("?"),
    };
    vec![format!("{code} severity: {old} -> {new}")]
}

fn class_name(project: &Project, id: u64) -> String {
    project
        .net_classes
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.name.clone())
        .unwrap_or_else(|| format!("class {id}"))
}

fn class_pair_set_lines(project: &Project, params: &Value) -> Vec<String> {
    let (Some(a), Some(b), Some(clearance)) = (
        params.get("class_a").and_then(Value::as_u64),
        params.get("class_b").and_then(Value::as_u64),
        params.get("clearance").and_then(Value::as_f64),
    ) else {
        return Vec::new();
    };
    let key = (a.min(b), a.max(b));
    let old = project
        .class_pairs
        .iter()
        .find(|r| r.key() == key)
        .map(|r| fmt_mm(r.clearance))
        .unwrap_or_else(|| "not set".into());
    vec![format!(
        "class pair {} / {} clearance: {old} -> {}",
        class_name(project, key.0),
        class_name(project, key.1),
        fmt_mm(clearance)
    )]
}

fn class_pair_remove_lines(project: &Project, params: &Value) -> Vec<String> {
    let (Some(a), Some(b)) = (
        params.get("class_a").and_then(Value::as_u64),
        params.get("class_b").and_then(Value::as_u64),
    ) else {
        return Vec::new();
    };
    let key = (a.min(b), a.max(b));
    let old = project
        .class_pairs
        .iter()
        .find(|r| r.key() == key)
        .map(|r| fmt_mm(r.clearance))
        .unwrap_or_else(|| "not set".into());
    vec![format!(
        "class pair {} / {} clearance: {old} -> removed",
        class_name(project, key.0),
        class_name(project, key.1),
    )]
}

fn net_name(project: &Project, id: u64) -> String {
    project
        .nets
        .iter()
        .find(|n| n.id == id)
        .map(|n| n.name.clone())
        .unwrap_or_else(|| format!("net {id}"))
}

fn net_pair_rule_lines(project: &Project, params: &Value, set: bool) -> Vec<String> {
    let (Some(a), Some(b)) = (
        params.get("net_a").and_then(Value::as_u64),
        params.get("net_b").and_then(Value::as_u64),
    ) else {
        return Vec::new();
    };
    let key = (a.min(b), a.max(b));
    let old = project
        .board
        .pair_rules
        .iter()
        .find(|r| (r.a.min(r.b), r.a.max(r.b)) == key)
        .map(|r| fmt_mm(r.clearance))
        .unwrap_or_else(|| "not set".into());
    let label = format!(
        "{} / {}",
        net_name(project, key.0),
        net_name(project, key.1)
    );
    if set {
        let Some(clearance) = params.get("clearance").and_then(Value::as_f64) else {
            return Vec::new();
        };
        vec![format!(
            "net pair {label} clearance: {old} -> {}",
            fmt_mm(clearance)
        )]
    } else {
        vec![format!("net pair {label} clearance: {old} -> removed")]
    }
}

fn rule_area_add_lines(params: &Value) -> Vec<String> {
    let clearance = params
        .get("clearance")
        .and_then(Value::as_f64)
        .map(fmt_mm)
        .unwrap_or_else(|| "?".into());
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("rule area");
    vec![format!("rule area: none -> {name} ({clearance} clearance)")]
}

fn rule_area_remove_lines(project: &Project, params: &Value) -> Vec<String> {
    let Some(id) = params.get("id").and_then(Value::as_u64) else {
        return Vec::new();
    };
    let name = project
        .board
        .rule_areas
        .iter()
        .find(|a| a.id == id)
        .and_then(|a| a.name.as_deref())
        .unwrap_or("rule area");
    vec![format!("rule area: {name} -> removed")]
}

fn rule_area_height_lines(project: &Project, params: &Value) -> Vec<String> {
    let (Some(id), Some(height_val)) = (
        params.get("id").and_then(Value::as_u64),
        params.get("height"),
    ) else {
        return Vec::new();
    };
    let name = project
        .board
        .rule_areas
        .iter()
        .find(|a| a.id == id)
        .and_then(|a| a.name.as_deref())
        .unwrap_or("rule area");
    let old = project
        .board
        .rule_areas
        .iter()
        .find(|a| a.id == id)
        .and_then(|a| a.max_height)
        .map(fmt_mm)
        .unwrap_or_else(|| "not set".into());
    let new = if height_val.is_null() {
        "not set".into()
    } else {
        height_val
            .as_f64()
            .map(fmt_mm)
            .unwrap_or_else(|| "?".into())
    };
    vec![format!("{name} max height: {old} -> {new}")]
}

fn rule_exclude_lines(project: &Project, params: &Value, exclude: bool) -> Vec<String> {
    let Some(code) = params.get("code").and_then(Value::as_str) else {
        return Vec::new();
    };
    let count = params
        .get("ids")
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    if exclude {
        let before = project
            .rule_exclusions
            .get(code)
            .map(|v| v.len())
            .unwrap_or(0);
        vec![format!(
            "{code} silenced objects: {before} -> {}",
            before + count
        )]
    } else if count == 0 {
        let before = project
            .rule_exclusions
            .get(code)
            .map(|v| v.len())
            .unwrap_or(0);
        vec![format!("{code} silenced objects: {before} -> 0")]
    } else {
        vec![format!("{code}: lift silence for {count} objects")]
    }
}

fn rule_region_lines(project: &Project, params: &Value, exclude: bool) -> Vec<String> {
    let Some(code) = params.get("code").and_then(Value::as_str) else {
        return Vec::new();
    };
    if exclude {
        vec![format!("{code}: add rectangular silence region")]
    } else {
        let before = project.rule_regions.get(code).map(|v| v.len()).unwrap_or(0);
        vec![format!("{code} silence regions: {before} -> fewer")]
    }
}

fn erc_matrix_set_lines(project: &Project, params: &Value) -> Vec<String> {
    let (Some(type_a), Some(type_b), Some(level)) = (
        params.get("type_a").and_then(Value::as_str),
        params.get("type_b").and_then(Value::as_str),
        params.get("level").and_then(Value::as_str),
    ) else {
        return Vec::new();
    };
    let key = pin_matrix_key(type_a, type_b);
    let old = project
        .pin_matrix
        .get(&key)
        .map(String::as_str)
        .unwrap_or_else(|| default_pin_matrix_level(type_a, type_b));
    vec![format!("pin matrix {type_a}/{type_b}: {old} -> {level}")]
}

fn decoupling_lines(project: &Project, params: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(class) = params.get("class").and_then(Value::as_u64) {
        let old = project
            .decoupling
            .class_max_mm
            .get(&class)
            .map(|v| fmt_mm(*v))
            .unwrap_or_else(|| "not set".into());
        let new = match params.get("max_distance_mm") {
            Some(Value::Null) => "not set".into(),
            Some(v) => v.as_f64().map(fmt_mm).unwrap_or_else(|| old.clone()),
            None => old.clone(),
        };
        out.push(format!(
            "decoupling {}: {old} -> {new}",
            class_name(project, class)
        ));
    } else if let Some(d) = params.get("max_distance_mm").and_then(Value::as_f64) {
        out.push(format!(
            "decoupling max distance: {} -> {}",
            fmt_mm(project.decoupling.max_distance_mm),
            fmt_mm(d)
        ));
    }
    if let Some(v) = params.get("suggested_value").and_then(Value::as_str) {
        out.push(format!(
            "decoupling suggested value: {} -> {v}",
            project.decoupling.suggested_value
        ));
    }
    out
}

fn crosstalk_lines(project: &Project, params: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(v) = params.get("gap_widths").and_then(Value::as_f64) {
        out.push(format!(
            "crosstalk gap_widths: {} -> {v}",
            project.crosstalk_gap_widths
        ));
    }
    if let Some(v) = params.get("edge_fraction").and_then(Value::as_f64) {
        out.push(format!(
            "crosstalk edge_fraction: {} -> {v}",
            project.crosstalk_edge_fraction
        ));
    }
    out
}

fn custom_check_add_lines(params: &Value) -> Vec<String> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("?");
    let measure = params.get("measure").and_then(Value::as_str).unwrap_or("?");
    let limit = params
        .get("limit")
        .and_then(Value::as_f64)
        .map(|l| l.to_string())
        .unwrap_or_else(|| "?".into());
    vec![format!("custom check: none -> {name} ({measure} {limit})")]
}

fn custom_check_remove_lines(project: &Project, params: &Value) -> Vec<String> {
    let Some(id) = params.get("id").and_then(Value::as_u64) else {
        return Vec::new();
    };
    let name = project
        .custom_checks
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.name.as_str())
        .unwrap_or("?");
    vec![format!("custom check: {name} -> removed")]
}

fn net_class_of_net(project: &Project, net_id: u64) -> String {
    project
        .net_classes
        .iter()
        .find(|c| c.nets.contains(&net_id))
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "none".into())
}

fn netclass_assign_lines(project: &Project, params: &Value) -> Vec<String> {
    let Some(net_id) = params.get("net").and_then(Value::as_u64) else {
        return Vec::new();
    };
    let net_name = net_name(project, net_id);
    let old = net_class_of_net(project, net_id);
    let new = match params.get("class") {
        None | Some(Value::Null) => "none".into(),
        Some(v) => v
            .as_u64()
            .map(|id| class_name(project, id))
            .unwrap_or_else(|| "?".into()),
    };
    vec![format!("{net_name} class: {old} -> {new}")]
}

/// Case-sensitive net-name match: `*` any run, `?` one character.
fn class_pattern_matches(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let mut p = 0usize;
    let mut n = 0usize;
    let mut star: Option<usize> = None;
    let mut star_name = 0usize;
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            star_name = n;
            p += 1;
        } else if let Some(sp) = star {
            p = sp + 1;
            star_name += 1;
            n = star_name;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

fn netclass_assign_pattern_lines(project: &Project, params: &Value) -> Vec<String> {
    let (Some(class_id), Some(pattern)) = (
        params.get("class").and_then(Value::as_u64),
        params.get("pattern").and_then(Value::as_str),
    ) else {
        return Vec::new();
    };
    let target = class_name(project, class_id);
    let mut out = vec![format!("pattern {pattern} -> class {target}")];
    for net in project
        .nets
        .iter()
        .filter(|n| class_pattern_matches(pattern, &n.name))
    {
        let from = net_class_of_net(project, net.id);
        if from != target {
            out.push(format!("{}: {from} -> {target}", net.name));
        }
    }
    if out.len() == 1 {
        out.push("(no nets move from another class)".to_string());
    }
    out
}

fn netclass_lines(project: &Project, command: &str, params: &Value) -> Vec<String> {
    if command == "netclass.add" {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("?");
        let mut out = vec![format!("new net class: (none) -> {name}")];
        for key in ["clearance", "width"] {
            if let Some(v) = params.get(key) {
                out.push(format!(
                    "{key}: not set -> {}",
                    netclass_value_label(key, v)
                ));
            }
        }
        if let Some(nets) = params.get("nets").and_then(Value::as_array)
            && !nets.is_empty()
        {
            let names: Vec<String> = nets
                .iter()
                .filter_map(|v| v.as_u64())
                .map(|id| net_name(project, id))
                .collect();
            out.push(format!("member nets: none -> {}", names.join(", ")));
        }
        return out;
    }
    if command == "netclass.remove" {
        let id = params.get("class").and_then(Value::as_u64);
        let name = id
            .and_then(|i| project.net_classes.iter().find(|c| c.id == i))
            .map(|c| c.name.as_str())
            .unwrap_or("?");
        return vec![format!("net class: {name} -> removed")];
    }
    if command == "netclass.assign" {
        return netclass_assign_lines(project, params);
    }
    if command == "netclass.assign_pattern" {
        return netclass_assign_pattern_lines(project, params);
    }
    if command == "netclass.set_backdrill" {
        return netclass_backdrill_lines(project, params);
    }
    let Some(id) = params.get("class").and_then(Value::as_u64) else {
        return Vec::new();
    };
    let Some(class) = project.net_classes.iter().find(|c| c.id == id) else {
        return vec![format!("net class {id}: unknown")];
    };
    let prefix = format!("{} ({})", class.name, id);
    let mut out = Vec::new();
    let obj = params.as_object();
    if let Some(map) = obj {
        for (key, new_val) in map {
            if key == "class" {
                continue;
            }
            let old = netclass_field(class, key);
            let new = netclass_value_label(key, new_val);
            if old != new {
                out.push(format!("{prefix} {key}: {old} -> {new}"));
            }
        }
    }
    out
}

fn netclass_field(class: &NetClass, key: &str) -> String {
    match key {
        "name" => class.name.clone(),
        "clearance" => fmt_mm(class.clearance),
        "width" => fmt_mm(class.width),
        "min_width" => class
            .min_width
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "max_width" => class
            .max_width
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "target_length" => class
            .target_length
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "length_tolerance" => class
            .length_tolerance
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "max_length" => class
            .max_length
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "max_stub" => class
            .max_stub
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "via_diameter" => class
            .via_diameter
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "via_drill" => class
            .via_drill
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "pair_width" => class
            .pair_width
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "pair_gap" => class
            .pair_gap
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "target_impedance" => class
            .target_impedance
            .map(|z| format!("{z} ohm"))
            .unwrap_or_else(|| "not set".into()),
        "impedance_target" => class
            .impedance_target
            .map(|z| format!("{z} ohm"))
            .unwrap_or_else(|| "not set".into()),
        "reference_layers" => {
            if class.reference_layers.is_empty() {
                "not set".into()
            } else {
                class.reference_layers.join(", ")
            }
        }
        "backdrill" => class
            .backdrill
            .as_ref()
            .map(fmt_backdrill)
            .unwrap_or_else(|| "not set".into()),
        "impedance_tolerance_pct" => class
            .impedance_tolerance_pct
            .map(|z| format!("{z}%"))
            .unwrap_or_else(|| "not set".into()),
        "rise_time" => class
            .rise_time
            .map(fmt_seconds)
            .unwrap_or_else(|| "not set".into()),
        "min_radius" => class
            .min_radius
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "corner_radius" => class
            .corner_radius
            .map(fmt_mm)
            .unwrap_or_else(|| "not set".into()),
        "current" => class
            .current
            .map(|a| format!("{a} A"))
            .unwrap_or_else(|| "not set".into()),
        "working_voltage" => class
            .working_voltage
            .map(|v| format!("{v} V"))
            .unwrap_or_else(|| "not set".into()),
        "temperature_rise" => class
            .temperature_rise
            .map(|k| format!("{k} K"))
            .unwrap_or_else(|| "not set".into()),
        "line_structure" => class
            .line_structure
            .clone()
            .unwrap_or_else(|| "not set".into()),
        "insulation" => class.insulation.clone().unwrap_or_else(|| "not set".into()),
        "return_path_rule" => class
            .return_path_rule
            .clone()
            .unwrap_or_else(|| "not set".into()),
        "profile" => class.profile.clone().unwrap_or_else(|| "not set".into()),
        "fast" => class.fast.to_string(),
        "max_vias" => class
            .max_vias
            .map(|v| v.to_string())
            .unwrap_or_else(|| "not set".into()),
        _ => "not set".into(),
    }
}

fn netclass_value_label(key: &str, value: &Value) -> String {
    if value.is_null() {
        return "not set".into();
    }
    match key {
        "max_vias" => value
            .as_u64()
            .map(|v| v.to_string())
            .unwrap_or_else(|| value.to_string()),
        "fast" => value
            .as_bool()
            .map(|b| b.to_string())
            .unwrap_or_else(|| value.to_string()),
        "target_impedance" | "impedance_target" => value
            .as_f64()
            .map(|z| format!("{z} ohm"))
            .unwrap_or_else(|| value.to_string()),
        "impedance_tolerance_pct" => value
            .as_f64()
            .map(|z| format!("{z}%"))
            .unwrap_or_else(|| value.to_string()),
        "rise_time" => value
            .as_f64()
            .map(fmt_seconds)
            .unwrap_or_else(|| value.to_string()),
        "current" => value
            .as_f64()
            .map(|a| format!("{a} A"))
            .unwrap_or_else(|| value.to_string()),
        "working_voltage" => value
            .as_f64()
            .map(|v| format!("{v} V"))
            .unwrap_or_else(|| value.to_string()),
        "temperature_rise" => value
            .as_f64()
            .map(|k| format!("{k} K"))
            .unwrap_or_else(|| value.to_string()),
        "clearance" | "width" | "min_width" | "max_width" | "target_length"
        | "length_tolerance" | "max_length" | "max_stub" | "via_diameter" | "via_drill"
        | "pair_width" | "pair_gap" | "min_radius" | "corner_radius" => value
            .as_f64()
            .map(fmt_mm)
            .unwrap_or_else(|| value.to_string()),
        "name" | "line_structure" | "insulation" | "return_path_rule" | "profile" => value
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| value.to_string()),
        "reference_layers" => reference_layers_label(value),
        _ => value_label(value),
    }
}

fn reference_layers_label(value: &Value) -> String {
    let Some(arr) = value.as_array() else {
        return value_label(value);
    };
    let joined: Vec<&str> = arr.iter().filter_map(|v| v.as_str()).collect();
    if joined.is_empty() {
        "not set".into()
    } else {
        joined.join(", ")
    }
}

fn netclass_backdrill_lines(project: &Project, params: &Value) -> Vec<String> {
    let Some(id) = params.get("class").and_then(Value::as_u64) else {
        return Vec::new();
    };
    let Some(class) = project.net_classes.iter().find(|c| c.id == id) else {
        return vec![format!("net class {id}: unknown")];
    };
    let prefix = format!("{} ({})", class.name, id);
    let old = class
        .backdrill
        .as_ref()
        .map(fmt_backdrill)
        .unwrap_or_else(|| "not set".into());
    let new = backdrill_params_label(params);
    if old == new {
        return Vec::new();
    }
    vec![format!("{prefix} backdrill: {old} -> {new}")]
}

fn backdrill_params_label(params: &Value) -> String {
    let Some(from) = params.get("from") else {
        return "not set".into();
    };
    if from.is_null() {
        return "not set".into();
    }
    let face = from.as_str().unwrap_or("?");
    let layer = params
        .get("must_not_cut")
        .and_then(Value::as_str)
        .unwrap_or("?");
    let stub = params
        .get("max_stub")
        .and_then(Value::as_f64)
        .map(fmt_mm)
        .unwrap_or_else(|| "?".into());
    let diameter = params
        .get("diameter")
        .and_then(Value::as_f64)
        .map(fmt_mm)
        .unwrap_or_else(|| "?".into());
    format!("from {face} must_not_cut {layer} max_stub {stub} diameter {diameter}")
}

fn fmt_backdrill(spec: &BackDrill) -> String {
    format!(
        "from {} must_not_cut {} max_stub {} mm diameter {} mm",
        spec.from.label(),
        spec.must_not_cut.name(),
        spec.max_stub,
        spec.diameter
    )
}

fn fmt_mm(v: f64) -> String {
    format!("{v} mm")
}

fn fmt_seconds(s: f64) -> String {
    serde_json::Number::from_f64(s)
        .map(|n| format!("{n} s"))
        .unwrap_or_else(|| format!("{s} s"))
}

fn value_label(value: &Value) -> String {
    match value {
        Value::Null => "not set".into(),
        Value::Number(n) => n.as_f64().map(fmt_mm).unwrap_or_else(|| n.to_string()),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{FabRules, NetClass, Project, fab_preset};
    use serde_json::json;

    fn board_with_class() -> (Project, u64) {
        let mut project = Project::default();
        project.board.clearance = 0.2;
        project.net_classes.push(NetClass {
            id: 7,
            name: "SIG".into(),
            clearance: 0.18,
            width: 0.25,
            min_width: None,
            max_width: None,
            target_length: None,
            length_tolerance: None,
            max_length: None,
            max_stub: None,
            max_vias: None,
            via_diameter: None,
            via_drill: None,
            pair_width: None,
            pair_gap: None,
            nets: Vec::new(),
            profile: None,
            backdrill: None,
            target_impedance: None,
            impedance_target: Some(50.0),
            impedance_tolerance_pct: None,
            line_structure: None,
            reference_layers: Vec::new(),
            current: None,
            temperature_rise: None,
            working_voltage: None,
            insulation: None,
            return_path_rule: None,
            fast: false,
            rise_time: Some(1e-9),
            min_radius: Some(0.3),
            corner_radius: None,
        });
        (project, 7)
    }

    #[test]
    fn assistant_rule_change_shows_old_and_new_values_before_apply() {
        let mut project = Project::default();
        project.board.clearance = 0.15;
        let lines = preview_lines(&project, "board.clearance.set", &json!({"clearance": 0.25}));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("0.15 mm"));
        assert!(lines[0].contains("0.25 mm"));
    }

    #[test]
    fn assistant_net_class_change_requires_approval_before_apply() {
        let (project, class) = board_with_class();
        let lines = preview_lines(
            &project,
            "netclass.set",
            &json!({"class": class, "width": 0.42}),
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("width") && l.contains("0.42")),
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l.contains("0.25 mm")), "{lines:?}");
    }

    #[test]
    fn assistant_finding_severity_change_requires_approval_before_apply() {
        let project = Project::default();
        let lines = preview_lines(
            &project,
            "rules.severity",
            &json!({"code": "clearance", "severity": "warning"}),
        );
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("clearance severity"));
        assert!(lines[0].contains("not overridden"));
        assert!(lines[0].contains("warning"));
    }

    #[test]
    fn small_board_fixture_exercises_assistant_rules_approval_flow() {
        let (project, class) = board_with_class();
        let preview = preview_text(
            &project,
            &[
                ("board.clearance.set", &json!({"clearance": 0.22})),
                ("netclass.set", &json!({"class": class, "width": 0.35})),
                (
                    "rules.severity",
                    &json!({"code": "stub_length", "severity": "error"}),
                ),
            ],
        );
        assert!(preview.contains("clearance"));
        assert!(preview.contains("width"));
        assert!(preview.contains("stub_length"));
    }

    #[test]
    fn netclass_assign_shows_old_and_new_class_including_unassign() {
        let (mut project, class) = board_with_class();
        project.net_classes[0].name = "PWR".into();
        project.net_classes[0].nets = vec![42];
        project.nets.push(pcbcraft_doc::Net {
            id: 42,
            name: "VCC".into(),
            ..Default::default()
        });
        let lines = preview_lines(
            &project,
            "netclass.assign",
            &json!({"net": 42, "class": null}),
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("VCC class") && l.contains("PWR -> none")),
        );
        let lines = preview_lines(
            &project,
            "netclass.assign",
            &json!({"net": 42, "class": class}),
        );
        assert!(lines.iter().any(|l| l.contains("PWR")), "{lines:?}");
    }

    #[test]
    fn netclass_field_preview_reads_rise_time_and_impedance() {
        let (project, class) = board_with_class();
        let lines = preview_lines(
            &project,
            "netclass.set",
            &json!({"class": class, "rise_time": 2e-9}),
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("rise_time") && l.contains("2e-9")),
            "{lines:?}"
        );
        let lines = preview_lines(
            &project,
            "netclass.set",
            &json!({"class": class, "impedance_target": 45.0}),
        );
        assert!(
            lines.iter().any(|l| l.contains("50") && l.contains("45")),
            "{lines:?}"
        );
    }

    #[test]
    fn preset_apply_preview_lists_fabrication_numbers() {
        let project = Project::default();
        let lines = preview_lines(
            &project,
            "rules.preset_apply",
            &json!({"name": "JLCPCB 1-2L"}),
        );
        assert!(lines.iter().any(|l| l.contains("fabrication preset")));
        assert!(
            lines.len() > 1,
            "preset preview should name changing fab limits: {lines:?}"
        );
    }

    /// Every [`FabRules`] field set explicitly so a new field breaks compilation until this test is updated.
    fn fab_rules_with_every_field_set() -> FabRules {
        FabRules {
            min_track: Some(0.011),
            min_space: Some(0.022),
            min_drill: Some(0.033),
            min_npth: Some(0.044),
            min_ring_via: Some(0.055),
            min_ring_pth: Some(0.066),
            hole_to_hole_via: Some(0.077),
            hole_to_hole_pad: Some(0.088),
            hole_to_copper_via: Some(0.099),
            hole_to_copper_pth: Some(0.012),
            hole_to_copper_npth: Some(0.021),
            mounting_hardware_position_tolerance: Some(0.032),
            edge_routed: Some(0.043),
            edge_vscore: Some(0.054),
            silk_line: Some(0.065),
            silk_text_height: Some(0.076),
            silk_to_pad: Some(0.087),
            mask_dam: Some(0.098),
            max_aspect_ratio: Some(5.0),
            plating_allowance: Some(0.013),
            courtyard_excess: Some(0.024),
            preset: Some("custom-distinct".into()),
            source_url: Some("https://example.test/old-rules".into()),
            retrieved: Some("1999-01-01".into()),
            solder: Some("distinct-alloy".into()),
            arcs: Some(false),
            remove_unused_inner_pads: Some(true),
        }
    }

    fn preset_apply_fab_field_keys() -> Result<Vec<String>, String> {
        let value =
            serde_json::to_value(fab_rules_with_every_field_set()).map_err(|e| e.to_string())?;
        let object = value.as_object().ok_or("FabRules as object")?;
        Ok(object
            .keys()
            .filter(|key| key.as_str() != "preset")
            .cloned()
            .collect())
    }

    fn fab_rules_as_json(rules: Option<&FabRules>) -> Result<Value, String> {
        match rules {
            Some(r) => serde_json::to_value(r).map_err(|e| e.to_string()),
            None => Ok(json!({})),
        }
    }

    fn assert_preset_apply_preview_matches_rules(
        project: &Project,
        preset_name: &str,
    ) -> Result<(), String> {
        let preset = fab_preset(preset_name).ok_or("known preset")?;
        let old_json = fab_rules_as_json(project.board.rules.as_ref())?;
        let new_json = fab_rules_as_json(Some(&preset.rules))?;
        let lines = preview_lines(project, "rules.preset_apply", &json!({"name": preset_name}));
        for key in preset_apply_fab_field_keys()? {
            let prefix = format!("{key}:");
            let changed = old_json.get(&key) != new_json.get(&key);
            if changed {
                assert!(
                    lines.iter().any(|l| l.starts_with(&prefix)),
                    "changed {key} ({:?} -> {:?}) missing from preset preview: {lines:?}",
                    old_json.get(&key),
                    new_json.get(&key),
                );
            } else {
                assert!(
                    !lines.iter().any(|l| l.starts_with(&prefix)),
                    "unchanged {key} should not appear in preset preview: {lines:?}"
                );
            }
        }
        Ok(())
    }

    fn assert_every_fab_field_listed_in_preset_apply_preview(
        project: &Project,
        preset_name: &str,
    ) -> Result<(), String> {
        let lines = preview_lines(project, "rules.preset_apply", &json!({"name": preset_name}));
        for key in preset_apply_fab_field_keys()? {
            let prefix = format!("{key}:");
            assert!(
                lines.iter().any(|l| l.starts_with(&prefix)),
                "distinct {key} should appear in preset preview: {lines:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn every_changed_fabrication_setting_has_old_and_new_in_preset_apply_preview()
    -> Result<(), String> {
        let project = Project::default();
        let lines = preview_lines(
            &project,
            "rules.preset_apply",
            &json!({"name": "JLCPCB 1-2L"}),
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("arcs:") && l.contains("true")),
            "non-numeric arcs change should appear in preview: {lines:?}"
        );
        assert_preset_apply_preview_matches_rules(&project, "JLCPCB 1-2L")?;
        Ok(())
    }

    #[test]
    fn unchanged_fabrication_settings_are_not_listed_in_preset_apply_preview() -> Result<(), String>
    {
        let preset = fab_preset("JLCPCB 1-2L").ok_or("known preset")?;
        let mut project = Project::default();
        project.board.rules = Some(FabRules {
            min_track: preset.rules.min_track,
            min_space: preset.rules.min_space,
            min_drill: preset.rules.min_drill,
            arcs: Some(false),
            preset: Some("custom".into()),
            ..FabRules::default()
        });
        let lines = preview_lines(
            &project,
            "rules.preset_apply",
            &json!({"name": "JLCPCB 1-2L"}),
        );
        assert!(
            !lines.iter().any(|l| l.starts_with("min_track:")),
            "matching min_track should be omitted: {lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.starts_with("arcs:")),
            "changed arcs should be listed: {lines:?}"
        );
        assert_preset_apply_preview_matches_rules(&project, "JLCPCB 1-2L")?;
        Ok(())
    }

    #[test]
    fn changed_fabrication_setting_missing_from_preview_causes_test_failure() -> Result<(), String>
    {
        let old_rules = fab_rules_with_every_field_set();
        for name in pcbcraft_doc::FAB_PRESET_NAMES {
            let mut project = Project::default();
            project.board.rules = Some(old_rules.clone());
            assert_every_fab_field_listed_in_preset_apply_preview(&project, name)?;
        }
        Ok(())
    }

    #[test]
    fn board_rules_set_previews_max_aspect_ratio() {
        let mut project = Project::default();
        project.board.rules = Some(FabRules {
            max_aspect_ratio: Some(10.0),
            ..FabRules::default()
        });
        let lines = preview_lines(
            &project,
            "board.rules.set",
            &json!({"max_aspect_ratio": 20.0}),
        );
        assert!(lines.iter().any(|l| l.contains("max_aspect_ratio")));
        assert!(
            lines.iter().any(|l| l.contains("10") && l.contains("20")),
            "{lines:?}"
        );
    }

    #[test]
    fn class_pair_and_custom_check_commands_are_rules_edits() {
        assert!(is_rules_edit_command("rules.class_pair_set"));
        assert!(is_rules_edit_command("checks.custom_add"));
        assert!(is_rules_edit_command("board.set_pair_rule"));
    }

    #[test]
    fn netclass_reference_layers_and_impedance_fields_use_the_right_old_value() {
        let (mut project, class) = board_with_class();
        project.net_classes[0].reference_layers = vec!["In1.Cu".into()];
        project.net_classes[0].target_impedance = Some(75.0);
        let lines = preview_lines(
            &project,
            "netclass.set",
            &json!({"class": class, "reference_layers": null}),
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("reference_layers") && l.contains("In1.Cu")),
            "{lines:?}"
        );
        let lines = preview_lines(
            &project,
            "netclass.set",
            &json!({"class": class, "target_impedance": 80.0}),
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("target_impedance") && l.contains("75") && l.contains("80")),
            "{lines:?}"
        );
        let lines = preview_lines(
            &project,
            "netclass.set",
            &json!({"class": class, "impedance_target": 48.0}),
        );
        assert!(
            lines.iter().any(|l| {
                l.contains("impedance_target")
                    && l.contains("50")
                    && l.contains("48")
                    && !l.contains("75")
            }),
            "{lines:?}"
        );
    }

    #[test]
    fn netclass_add_lists_member_nets_and_backdrill_clearing_shows_in_preview() {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 3,
            name: "CLK".into(),
            ..Default::default()
        });
        let lines = preview_lines(
            &project,
            "netclass.add",
            &json!({
                "name": "FAST",
                "clearance": 0.2,
                "width": 0.2,
                "nets": [3],
            }),
        );
        assert!(lines.iter().any(|l| l.contains("CLK")), "{lines:?}");
        let (project, class) = board_with_class();
        let lines = preview_lines(&project, "netclass.set_backdrill", &json!({"class": class}));
        assert!(
            lines.is_empty(),
            "unchanged clear when already absent: {lines:?}"
        );
        let mut project = project;
        project.net_classes[0].backdrill = Some(pcbcraft_doc::BackDrill {
            from: pcbcraft_doc::BackDrillFrom::Top,
            must_not_cut: pcbcraft_doc::Layer::Front,
            max_stub: 0.2,
            diameter: 0.5,
        });
        let lines = preview_lines(&project, "netclass.set_backdrill", &json!({"class": class}));
        assert!(
            lines
                .iter()
                .any(|l| l.contains("backdrill") && l.contains("not set")),
            "{lines:?}"
        );
    }
}
