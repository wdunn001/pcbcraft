//! Built-in interface rule profiles (TOML) and list, add, remove, read and apply commands.
//!
//! Profiles supply net classes, pairs, keepouts and companion parts. Built-in
//! files ship in the crate; the project library and user config folder can
//! override by id.
//!
//! # Rules
//! - `profile_apply` mutates the project unless `dry_run` is true; failures roll back.
//! - Resolution order for an id is project library, user folder, then [`BUILT_INS`].
//! - `rules.profile_add` TOML is at most [`MAX_EMBEDDED_TOML`] bytes, same as library validation.
//!
//! # Dependencies
//! - crates/engine/profiles/
//! - crates/engine/src/user_config.rs
//! - crates/io/src/lib.rs
//! - crates/doc/src/lib.rs
//! - crates/rules/src/net_pair_leg.rs (`pair_leg_matches_net`, `profile_leg_matches_net`)
use crate::user_config::UserConfig;
use pcbcraft_doc::{DiffPair, Id, NetClass, NetPairRule, RuleArea, RuleForbid, RuleRegion};
use pcbcraft_doc::{
    INTERFACE_PROFILE_RECORD_KIND, InterfaceProfileDocument, InterfaceProfileEntry,
    MAX_EMBEDDED_TOML, NetClassSpec, Project, collect_unsupported, companion_plan,
};
use pcbcraft_io::{
    interface_profile_content_hash, interface_profile_from_toml, interface_profile_to_toml,
};
use pcbcraft_rules::profile_leg_matches_net;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const MAX_PROFILE_ID: usize = 64;
const MAX_PATH: usize = 4096;

/// One compiled-in profile body and its stable id slug.
pub struct BuiltInProfile {
    /// Slug used in `profile_apply` and `profile_read` when `origin` is builtin.
    pub id: &'static str,
    /// TOML text included from `crates/engine/profiles/`.
    pub toml: &'static str,
}

macro_rules! builtin {
    ($id:literal, $file:literal) => {
        BuiltInProfile {
            id: $id,
            toml: include_str!(concat!("../profiles/", $file)),
        }
    };
}

/// Every built-in interface profile compiled into the engine binary.
///
/// # Dependencies
/// - crates/engine/profiles/
pub static BUILT_INS: &[BuiltInProfile] = &[
    builtin!("usb2", "usb2.toml"),
    builtin!("i2c", "i2c.toml"),
    builtin!("spi", "spi.toml"),
    builtin!("uart", "uart.toml"),
    builtin!("can", "can.toml"),
    builtin!("rs485", "rs485.toml"),
    builtin!("swd", "swd.toml"),
    builtin!("jtag", "jtag.toml"),
    builtin!("hdmi", "hdmi.toml"),
    builtin!("ethernet-100", "ethernet-100.toml"),
    builtin!("ethernet-1g", "ethernet-1g.toml"),
    builtin!("pcie-gen2", "pcie-gen2.toml"),
    builtin!("pcie-gen3", "pcie-gen3.toml"),
    builtin!("lvds", "lvds.toml"),
    builtin!("mipi-dsi", "mipi-dsi.toml"),
    builtin!("mipi-csi", "mipi-csi.toml"),
    builtin!("sdio", "sdio.toml"),
    builtin!("qspi", "qspi.toml"),
    builtin!("ddr3", "ddr3.toml"),
    builtin!("ddr4", "ddr4.toml"),
    builtin!("lpddr4", "lpddr4.toml"),
    builtin!("power-3v3", "power-3v3.toml"),
    builtin!("power-5v", "power-5v.toml"),
    builtin!("power-12v", "power-12v.toml"),
    builtin!("analog-audio", "analog-audio.toml"),
    builtin!("rf-50ohm", "rf-50ohm.toml"),
    builtin!("component-kinds", "component-kinds.toml"),
];

/// Profile fields the engine can apply. Any other value source field is reported
/// as unsupported.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
pub fn known_value_source_fields() -> &'static [&'static str] {
    pcbcraft_doc::known_value_source_fields()
}

fn validate_profile_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_PROFILE_ID {
        return Err("profile id must be 1 to 64 bytes".into());
    }
    Ok(())
}

fn user_profiles_dir(config: &UserConfig) -> Result<PathBuf, String> {
    config.subfolder("interface-profiles")
}

fn read_profile_file(path: &Path) -> Result<String, String> {
    pcbcraft_io::read_text(path).map_err(|message| {
        if pcbcraft_io::is_read_text_size_limit(&message) {
            "profile file exceeds 8 MiB".into()
        } else {
            message
        }
    })
}

/// Resolved TOML for a profile id (project library, user folder, then built-in).
pub fn profile_toml_for_project(
    p: &Project,
    config: &UserConfig,
    id: &str,
) -> Result<String, String> {
    validate_profile_id(id)?;
    resolve_profile_by_id(p, config, id).map(|(text, _)| text)
}

fn resolve_profile_by_id(
    p: &Project,
    config: &UserConfig,
    id: &str,
) -> Result<(String, String), String> {
    validate_profile_id(id)?;
    if let Some(entry) = p
        .library
        .interface_profiles
        .iter()
        .find(|entry| entry.id == id)
    {
        return Ok((entry.toml.clone(), "project".into()));
    }
    match user_profile_text(config, id) {
        Ok(text) => return Ok((text, "user".into())),
        Err(e) if e == format!("duplicate user profile {id}") => return Err(e),
        Err(_) => {}
    }
    if let Ok(dir) = user_profiles_dir(config) {
        let by_stem = dir.join(format!("{id}.toml"));
        if by_stem.is_file() {
            let text =
                read_profile_file(&by_stem).map_err(|e| format!("read user profile {id}: {e}"))?;
            let doc = interface_profile_from_toml(&text)
                .map_err(|e| format!("parse user profile {id}: {e}"))?;
            if doc.profile.id == id {
                return Ok((text, "user".into()));
            }
        }
    }
    let builtin = BUILT_INS
        .iter()
        .find(|b| b.id == id)
        .ok_or_else(|| format!("unknown profile {id}"))?;
    Ok((builtin.toml.to_string(), "builtin".into()))
}

fn preview_json(doc: &InterfaceProfileDocument, text: &str) -> Value {
    let unsupported = collect_unsupported(doc);
    let companions: Vec<Value> = companion_plan(doc)
        .into_iter()
        .map(|(role, source)| json!({"role": role, "source": source}))
        .collect();
    let bus = doc.bus.as_ref().map(|bus| {
        json!({
            "name": bus.name,
            "schematic_type": bus.schematic_type,
        })
    });
    json!({
        "schema": doc.schema,
        "id": doc.profile.id,
        "name": doc.profile.name,
        "category": doc.profile.category,
        "summary": doc.profile.summary,
        "bus": bus,
        "unsupported": unsupported,
        "companions": companions,
        "content_hash": interface_profile_content_hash(text),
    })
}

/// Each net class of the profile with the nets of this design its patterns catch.
fn class_matches(
    p: &Project,
    doc: &InterfaceProfileDocument,
    nets_override: Option<&[String]>,
) -> Vec<Value> {
    doc.net_class
        .iter()
        .map(|class| {
            let (ids, mut unmatched) = resolve_nets_for_class(p, class, nets_override);
            unmatched.extend(
                class
                    .patterns
                    .iter()
                    .filter(|pattern| {
                        !p.nets
                            .iter()
                            .any(|net| class_pattern_matches(pattern, &net.name))
                    })
                    .cloned(),
            );
            let nets: Vec<&str> = p
                .nets
                .iter()
                .filter(|net| ids.contains(&net.id))
                .map(|net| net.name.as_str())
                .collect();
            json!({"name": class.name, "nets": nets, "unmatched_patterns": unmatched})
        })
        .collect()
}

enum PairOverrideApply {
    Skip,
    Run,
}

/// With `nets_override`, skip a pair row when it is out of scope or only one leg is
/// selected. Run when both legs are in scope, or several nets are selected but the
/// pair cannot be resolved (so apply returns a leg error instead of a silent partial).
fn pair_override_apply(leg_a: &str, leg_b: &str, names: &[String]) -> PairOverrideApply {
    let touches_a = names
        .iter()
        .any(|n| n == leg_a || profile_leg_matches_net(leg_a, n));
    let touches_b = names
        .iter()
        .any(|n| n == leg_b || profile_leg_matches_net(leg_b, n));
    if !touches_a && !touches_b {
        return PairOverrideApply::Skip;
    }
    if (touches_a ^ touches_b) && names.len() == 1 {
        return PairOverrideApply::Skip;
    }
    PairOverrideApply::Run
}

fn bus_skew_budget_ps(doc: &InterfaceProfileDocument) -> Option<f64> {
    doc.bus
        .as_ref()
        .and_then(|bus| bus.limits.as_ref())
        .and_then(|lim| lim.skew_budget_ps)
        .filter(|skew| skew.is_finite() && (0.0..=1_000_000.0).contains(skew))
}

fn apply_bus_skew_to_pair(pair: &mut DiffPair, doc: &InterfaceProfileDocument) {
    if pair.skew_limit_ps.is_some() {
        return;
    }
    if let Some(skew) = bus_skew_budget_ps(doc) {
        pair.skew_limit_ps = Some(skew);
    }
}

fn pair_leg_candidates_in_pool(
    p: &Project,
    leg: &str,
    pool: &[&str],
) -> Result<Vec<String>, String> {
    let mut exact = Vec::new();
    let mut aliases = Vec::new();
    for name in pool {
        if net_id_by_name(p, name).is_none() {
            continue;
        }
        if *name == leg {
            exact.push((*name).to_owned());
        } else if profile_leg_matches_net(leg, name) {
            aliases.push((*name).to_owned());
        }
    }
    if let Some(name) = exact.into_iter().next() {
        return Ok(vec![name]);
    }
    Ok(aliases)
}

fn resolve_pair_leg_name(
    p: &Project,
    leg: &str,
    override_slice: Option<&[String]>,
) -> Result<String, String> {
    if net_id_by_name(p, leg).is_some()
        && override_slice.is_none_or(|names| names.is_empty() || names.iter().any(|n| n == leg))
    {
        return Ok(leg.to_owned());
    }
    let pool: Vec<&str> = match override_slice {
        Some(names) if !names.is_empty() => names.iter().map(String::as_str).collect(),
        _ => p.nets.iter().map(|n| n.name.as_str()).collect(),
    };
    let candidates = pair_leg_candidates_in_pool(p, leg, &pool)?;
    match candidates.len() {
        0 => Err(format!("pair needs net {leg}")),
        1 => Ok(candidates[0].clone()),
        _ => Err(format!(
            "pair leg {leg} matches more than one net in scope: {}",
            candidates.join(", ")
        )),
    }
}

/// Each differential pair of the profile, and the nets it needs that the design lacks.
fn pair_matches(
    p: &Project,
    doc: &InterfaceProfileDocument,
    nets_override: Option<&[String]>,
) -> Vec<Value> {
    doc.pair
        .iter()
        .filter_map(|pair| {
            if let Some(names) = nets_override
                && !names
                    .iter()
                    .any(|n| n == &pair.net_p || profile_leg_matches_net(&pair.net_p, n))
                && !names
                    .iter()
                    .any(|n| n == &pair.net_n || profile_leg_matches_net(&pair.net_n, n))
            {
                return None;
            }
            let missing: Vec<String> = [&pair.net_p, &pair.net_n]
                .into_iter()
                .filter(|name| {
                    if let Some(names) = nets_override {
                        names.iter().any(|n| n == *name || profile_leg_matches_net(name, n))
                    } else {
                        true
                    }
                })
                .filter(|name| resolve_pair_leg_name(p, name, nets_override).is_err())
                .map(|s| s.to_string())
                .collect();
            Some(
                json!({"name": pair.name, "net_p": pair.net_p, "net_n": pair.net_n, "missing": missing}),
            )
        })
        .collect()
}

/// Every rule area, keepout and placement row the profile would write.
fn preview_areas(doc: &InterfaceProfileDocument) -> Vec<Value> {
    doc.rule_area
        .iter()
        .chain(doc.keepout.iter())
        .chain(doc.placement.iter())
        .map(|a| {
            json!({"name": a.name, "net": a.net, "layer": a.layer, "forbid": a.forbid,
                   "footprint_ref": a.footprint_ref, "clearance": a.clearance,
                   "x": a.x, "y": a.y, "width": a.width, "height": a.height})
        })
        .collect()
}

/// Every number the profile would set. `cited` is true when the profile names a
/// document for it; a bare tag or no source marks a built-in default.
fn preview_values(doc: &InterfaceProfileDocument) -> Vec<Value> {
    let source_of = |field: &str| {
        doc.value_source
            .iter()
            .find(|v| v.field == field)
            .and_then(|v| v.source.clone())
    };
    let row = |field: &str, item: &str, value: f64, unit: &str, source: Option<String>| {
        let cited = source.as_deref().is_some_and(|s| s.trim().contains(' '));
        json!({"field": field, "item": item, "value": value, "unit": unit,
               "source": source, "cited": cited})
    };
    let mut out = Vec::new();
    for class in &doc.net_class {
        for (field, value, unit) in [
            ("net_class.clearance", class.clearance, "mm"),
            ("net_class.width", class.width, "mm"),
            ("net_class.min_width", class.min_width, "mm"),
            ("net_class.max_width", class.max_width, "mm"),
            ("net_class.target_length", class.target_length, "mm"),
            ("net_class.length_tolerance", class.length_tolerance, "mm"),
            ("net_class.target_impedance", class.target_impedance, "ohm"),
        ] {
            if let Some(value) = value {
                out.push(row(field, &class.name, value, unit, source_of(field)));
            }
        }
    }
    for pair in &doc.pair {
        out.push(row(
            "pair.gap",
            &pair.name,
            pair.gap,
            "mm",
            source_of("pair.gap"),
        ));
        if let Some(value) = pair.length_tolerance {
            let field = "pair.length_tolerance";
            out.push(row(field, &pair.name, value, "mm", source_of(field)));
        }
        if let Some(spec) = &pair.impedance {
            let source = source_of("pair.impedance");
            let target = spec.target;
            out.push(row(
                "pair.impedance",
                &pair.name,
                target,
                "ohm",
                source.clone(),
            ));
            let percent = spec.tolerance.unwrap_or(0.0) * 100.0;
            out.push(row(
                "pair.impedance_tolerance",
                &pair.name,
                percent,
                "percent",
                source,
            ));
        }
    }
    for rule in &doc.pair_rule {
        let item = format!("{} {}", rule.net_a, rule.net_b);
        let field = "pair_rule.clearance";
        out.push(row(field, &item, rule.clearance, "mm", source_of(field)));
    }
    for part in &doc.companion {
        if let Some(value) = part.placement_distance_max_mm {
            out.push(row(
                "companion.placement_distance_max_mm",
                &part.role,
                value,
                "mm",
                Some(part.source.clone()),
            ));
        }
    }
    out
}

fn profile_counts(doc: &InterfaceProfileDocument) -> Value {
    json!({
        "signal": doc.signal.len(),
        "net_class": doc.net_class.len(),
        "pair": doc.pair.len(),
        "pair_rule": doc.pair_rule.len(),
        "rule_area": doc.rule_area.len(),
        "keepout": doc.keepout.len(),
        "placement": doc.placement.len(),
        "companion": doc.companion.len(),
        "check": doc.check.len(),
        "value_source": doc.value_source.len(),
    })
}

fn profile_list_metadata(doc: &InterfaceProfileDocument) -> (String, String, Option<String>) {
    let record = doc.record.as_ref();
    let kind = record
        .map(|r| r.kind.as_str())
        .filter(|k| !k.is_empty())
        .or(doc.profile.kind.as_deref())
        .unwrap_or(INTERFACE_PROFILE_RECORD_KIND)
        .to_owned();
    let source = record
        .map(|r| r.source.as_str())
        .filter(|s| !s.is_empty())
        .or(doc.profile.source.as_deref())
        .unwrap_or("")
        .to_owned();
    let date = record
        .and_then(|r| r.date.as_deref())
        .or(doc.profile.date.as_deref())
        .filter(|d| !d.is_empty())
        .map(str::to_owned);
    (kind, source, date)
}

fn profile_list_row(doc: &InterfaceProfileDocument, origin: &str) -> Value {
    let (kind, source, date) = profile_list_metadata(doc);
    let bus_name = doc.bus.as_ref().map(|bus| bus.name.as_str());
    let mut row = json!({
        "id": doc.profile.id,
        "kind": kind,
        "name": doc.profile.name,
        "origin": origin,
        "source": source,
        "counts": profile_counts(doc),
        "category": doc.profile.category,
        "summary": doc.profile.summary,
        "schema": doc.schema,
        "bus_name": bus_name,
    });
    if let Some(date) = date {
        row["date"] = json!(date);
    }
    row
}

struct LoadedUserProfile {
    id: String,
    text: String,
}

/// Every valid TOML file in the user interface-profiles folder, keyed by id inside the file.
fn load_user_profiles(config: &UserConfig) -> (Vec<LoadedUserProfile>, Vec<String>) {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    let Ok(dir) = user_profiles_dir(config) else {
        return (out, skipped);
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return (out, skipped);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        match read_profile_file(&path) {
            Ok(text) => {
                let Ok(doc) = interface_profile_from_toml(&text) else {
                    continue;
                };
                let id = doc.profile.id.clone();
                if validate_profile_id(&id).is_err() {
                    continue;
                }
                out.push(LoadedUserProfile { id, text });
            }
            Err(message) => {
                if validate_profile_id(stem).is_ok() {
                    skipped.push(format!("{stem}: {message}"));
                }
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    skipped.sort();
    (out, skipped)
}

fn duplicate_user_profile_ids(profiles: &[LoadedUserProfile]) -> BTreeSet<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for profile in profiles {
        *counts.entry(profile.id.clone()).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(id, _)| id)
        .collect()
}

fn user_profile_text(config: &UserConfig, id: &str) -> Result<String, String> {
    let (profiles, _) = load_user_profiles(config);
    let loaded: Vec<&LoadedUserProfile> =
        profiles.iter().filter(|profile| profile.id == id).collect();
    match loaded.len() {
        0 => Err(format!("no user profile {id}")),
        1 => Ok(loaded[0].text.clone()),
        _ => Err(format!("duplicate user profile {id}")),
    }
}

/// True when `{id}.toml` exists in the user folder but cannot be read or parsed, so the
/// built-in with the same id must not be listed or returned.
fn user_stem_blocks_builtin(config: &UserConfig, id: &str) -> bool {
    let Ok(dir) = user_profiles_dir(config) else {
        return false;
    };
    let stem = dir.join(format!("{id}.toml"));
    if !stem.is_file() {
        return false;
    }
    match read_profile_file(&stem) {
        Err(_) => true,
        Ok(text) => interface_profile_from_toml(&text).is_err(),
    }
}

/// Lists built-in, user folder and project library profiles with metadata and counts.
///
/// User folder files whose id appears more than once, and built-in ids shadowed by a
/// broken `{id}.toml` in the user folder, are omitted from `profiles` and named in
/// `duplicate_ids`. User folder files over 8 MiB are left out of `profiles` and named in
/// `skipped`.
pub fn profile_list(p: &Project, config: &UserConfig) -> Value {
    let (user_loaded, skipped) = load_user_profiles(config);
    let duplicate_ids: BTreeSet<String> = duplicate_user_profile_ids(&user_loaded);
    let mut omitted_ids: BTreeSet<String> = duplicate_ids.clone();
    for builtin in BUILT_INS {
        if user_stem_blocks_builtin(config, builtin.id) {
            omitted_ids.insert(builtin.id.to_owned());
        }
    }
    let mut duplicate_list: Vec<String> = omitted_ids.iter().cloned().collect();
    duplicate_list.sort();
    let mut by_id: BTreeMap<String, (String, String)> = BTreeMap::new();
    for builtin in BUILT_INS {
        if omitted_ids.contains(builtin.id) {
            continue;
        }
        if let Ok(doc) = interface_profile_from_toml(builtin.toml) {
            by_id.insert(
                doc.profile.id.clone(),
                ("builtin".into(), builtin.toml.to_string()),
            );
        }
    }
    for profile in user_loaded {
        if duplicate_ids.contains(&profile.id) {
            continue;
        }
        by_id.insert(profile.id, ("user".into(), profile.text));
    }
    for entry in &p.library.interface_profiles {
        by_id.insert(entry.id.clone(), ("project".into(), entry.toml.clone()));
    }
    let profiles: Vec<Value> = by_id
        .into_iter()
        .filter_map(|(_, (origin, text))| {
            let doc = interface_profile_from_toml(&text).ok()?;
            Some(profile_list_row(&doc, &origin))
        })
        .collect();
    json!({
        "profiles": profiles,
        "duplicate_ids": duplicate_list,
        "skipped": skipped,
    })
}

fn profile_is_builtin(id: &str) -> bool {
    BUILT_INS.iter().any(|b| b.id == id)
}

fn profile_used_on_design(p: &Project, id: &str) -> bool {
    p.net_classes
        .iter()
        .any(|c| c.profile.as_deref() == Some(id))
        || p.board
            .diff_pairs
            .iter()
            .any(|d| d.profile.as_deref() == Some(id))
        || p.board
            .pair_rules
            .iter()
            .any(|r| r.profile.as_deref() == Some(id))
        || p.board
            .rule_areas
            .iter()
            .any(|a| a.profile.as_deref() == Some(id))
}

/// JSON parameters for `rules.profile_add`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileAddParams {
    /// Profile TOML as text.
    pub toml: String,
}

/// Adds one interface profile to the project library from TOML text.
pub fn profile_add(p: &mut Project, params: &Value) -> Result<Value, String> {
    let a: ProfileAddParams = serde_json::from_value(params.clone())
        .map_err(|e| format!("profile add parameters: {e}"))?;
    if a.toml.is_empty() || a.toml.len() > MAX_EMBEDDED_TOML {
        return Err(format!(
            "profile text must be 1 to {MAX_EMBEDDED_TOML} bytes"
        ));
    }
    let doc = interface_profile_from_toml(&a.toml)?;
    let id = doc.profile.id.clone();
    if profile_is_builtin(&id) {
        return Err("built in collections cannot be added to the project library".into());
    }
    if p.library
        .interface_profiles
        .iter()
        .any(|entry| entry.id == id)
    {
        return Err("that collection is already in the project library".into());
    }
    if p.library.interface_profiles.len() >= 64 {
        return Err("project library supports at most 64 interface profiles".into());
    }
    let entry = InterfaceProfileEntry {
        id: id.clone(),
        toml: a.toml,
    };
    entry.validate()?;
    p.library.interface_profiles.push(entry);
    p.library.validate()?;
    Ok(json!({"id": id, "origin": "project"}))
}

/// JSON parameters for `rules.profile_remove`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileRemoveParams {
    /// Project library profile id.
    pub id: String,
    /// Set when the design still carries rules from this profile.
    #[serde(default)]
    pub confirm: bool,
}

/// Removes one interface profile from the project library.
pub fn profile_remove(p: &mut Project, params: &Value) -> Result<Value, String> {
    let a: ProfileRemoveParams = serde_json::from_value(params.clone())
        .map_err(|e| format!("profile remove parameters: {e}"))?;
    validate_profile_id(&a.id)?;
    if profile_is_builtin(&a.id) {
        return Err("built in collections cannot be removed".into());
    }
    let Some(pos) = p
        .library
        .interface_profiles
        .iter()
        .position(|entry| entry.id == a.id)
    else {
        return Err("that collection is not in the project library".into());
    };
    if profile_used_on_design(p, &a.id) && !a.confirm {
        return Err(
            "this collection is applied on the design; set confirm to remove it from the library"
                .into(),
        );
    }
    p.library.interface_profiles.remove(pos);
    p.library.validate()?;
    Ok(json!({"id": a.id, "removed": true}))
}

/// A profile given as text, held to the file size limit.
fn given_text(text: String) -> Result<String, String> {
    if text.len() as u64 > pcbcraft_io::MAX_FILE_BYTES {
        return Err("profile exceeds 8 MiB".into());
    }
    Ok(text)
}

/// Exactly one of `id`, `path` or `text` for [`profile_read`].
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileIdOrPathParams {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    /// Profile TOML as text, for a caller with no file path.
    #[serde(default)]
    pub text: Option<String>,
    /// When non-empty, only these net names appear in `classes` and `pairs`.
    #[serde(default)]
    pub nets_override: Vec<String>,
}

/// Loads one interface profile by built-in id, project library, user folder, or
/// filesystem path, and returns preview JSON without changing the project.
///
/// The object includes schema, profile metadata, bus summary, unsupported fields,
/// companions, and a content hash of the TOML. It also adds `origin` (where the
/// text was loaded), `classes` and `pairs` matched against the current design,
/// `values` (numbers the profile would set), and `areas` (rule areas, keepouts and
/// placement rows it would write).
pub fn profile_read(p: &Project, config: &UserConfig, params: &Value) -> Result<Value, String> {
    let a: ProfileIdOrPathParams = serde_json::from_value(params.clone())
        .map_err(|e| format!("profile read parameters: {e}"))?;
    let has_id = a.id.as_ref().is_some_and(|s| !s.is_empty());
    let has_path = a.path.as_ref().is_some_and(|s| !s.is_empty());
    let has_text = a.text.as_ref().is_some_and(|s| !s.is_empty());
    if u8::from(has_id) + u8::from(has_path) + u8::from(has_text) != 1 {
        return Err("give exactly one of id or path or text".into());
    }
    let (text, origin) = if let Some(id) = a.id.filter(|s| !s.is_empty()) {
        let (text, origin) = resolve_profile_by_id(p, config, &id)?;
        (text, origin)
    } else if let Some(text) = a.text.filter(|s| !s.is_empty()) {
        (given_text(text)?, "file".into())
    } else {
        let path = a.path.as_ref().ok_or_else(|| "missing path".to_string())?;
        if path.len() > MAX_PATH {
            return Err("profile path is too long".into());
        }
        let text = read_profile_file(Path::new(path)).map_err(|e| format!("read profile: {e}"))?;
        (text, "path".into())
    };
    if a.nets_override.len() > 128 {
        return Err("nets_override lists at most 128 names".into());
    }
    for name in &a.nets_override {
        if name.is_empty() || name.len() > 128 {
            return Err("nets_override names must be 1 to 128 bytes".into());
        }
    }
    let override_slice = if a.nets_override.is_empty() {
        None
    } else {
        Some(a.nets_override.as_slice())
    };
    let doc = interface_profile_from_toml(&text)?;
    let mut preview = preview_json(&doc, &text);
    if let Some(obj) = preview.as_object_mut() {
        obj.insert("origin".into(), json!(origin));
        obj.insert(
            "classes".into(),
            json!(class_matches(p, &doc, override_slice)),
        );
        obj.insert("pairs".into(), json!(pair_matches(p, &doc, override_slice)));
        obj.insert("values".into(), json!(preview_values(&doc)));
        obj.insert("areas".into(), json!(preview_areas(&doc)));
    }
    Ok(preview)
}

/// Optional limit edits applied with the profile in the same undo step.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileApplyLimits {
    /// Target differential or single-ended impedance in ohms for the profile bus.
    #[serde(default)]
    pub impedance_ohm: Option<f64>,
    /// Allowed pair skew budget in picoseconds when the profile defines a diff pair.
    #[serde(default)]
    pub skew_budget_ps: Option<f64>,
    /// Maximum via stub length in millimetres written on matched net classes.
    #[serde(default)]
    pub max_stub_mm: Option<f64>,
    /// Maximum via count per net when the profile sets a class limit.
    #[serde(default)]
    pub max_vias: Option<u32>,
    /// Reference plane requirement: `required`, `recommended`, or `optional`.
    #[serde(default)]
    pub reference_plane: Option<String>,
    /// Bus edge-rate band written into an embedded project profile copy.
    #[serde(default)]
    pub edge_rate_band: Option<String>,
}

/// JSON parameters for `profile_apply`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileApplyParams {
    /// Built-in or project profile id; exactly one of this and `path` is allowed.
    #[serde(default)]
    pub id: Option<String>,
    /// Filesystem path to a profile TOML; exactly one of this and `id` is allowed.
    #[serde(default)]
    pub path: Option<String>,
    /// Profile TOML as text, for a caller with no file path.
    #[serde(default)]
    pub text: Option<String>,
    /// When non-empty, only these net names join net classes from the profile.
    #[serde(default)]
    pub nets_override: Vec<String>,
    /// When true, return the plan JSON without mutating the project.
    #[serde(default)]
    pub dry_run: bool,
    /// Edited bus and class limits applied before the project is validated.
    #[serde(default)]
    pub limits: Option<ProfileApplyLimits>,
}

/// Applies a built-in or file-based interface rule profile to the project.
///
/// # Rules
/// - Exactly one of `id`, `path`, or `text` is given; more than one or none is refused.
/// - `nets_override` lists at most 128 names of 1 to 128 bytes each.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
pub fn profile_apply(
    p: &mut Project,
    next: &mut Id,
    config: &UserConfig,
    params: &Value,
) -> Result<Value, String> {
    let a: ProfileApplyParams = serde_json::from_value(params.clone())
        .map_err(|e| format!("profile apply parameters: {e}"))?;
    let has_id = a.id.as_ref().is_some_and(|s| !s.is_empty());
    let has_path = a.path.as_ref().is_some_and(|s| !s.is_empty());
    let has_text = a.text.as_ref().is_some_and(|s| !s.is_empty());
    if u8::from(has_id) + u8::from(has_path) + u8::from(has_text) != 1 {
        return Err("give exactly one of id or path or text".into());
    }
    if a.nets_override.len() > 128 {
        return Err("nets_override lists at most 128 names".into());
    }
    for name in &a.nets_override {
        if name.is_empty() || name.len() > 128 {
            return Err("nets_override names must be 1 to 128 bytes".into());
        }
    }
    let (text, profile_id, origin) = if let Some(id) = a.id.filter(|s| !s.is_empty()) {
        let (text, origin) = resolve_profile_by_id(p, config, &id)?;
        (text, id, origin)
    } else if let Some(text) = a.text.filter(|s| !s.is_empty()) {
        let text = given_text(text)?;
        let doc = interface_profile_from_toml(&text)?;
        validate_profile_id(&doc.profile.id)?;
        (text, doc.profile.id, "file".into())
    } else {
        let path = a.path.as_ref().ok_or_else(|| "missing path".to_string())?;
        if path.len() > MAX_PATH {
            return Err("profile path is too long".into());
        }
        let text = read_profile_file(Path::new(path)).map_err(|e| format!("read profile: {e}"))?;
        let doc = interface_profile_from_toml(&text)?;
        validate_profile_id(&doc.profile.id)?;
        (text, doc.profile.id, "path".into())
    };
    let doc = interface_profile_from_toml(&text)?;
    if doc.profile.id != profile_id {
        return Err("profile id mismatch between parameter and file".into());
    }
    let unsupported = collect_unsupported(&doc);
    let companions: Vec<Value> = companion_plan(&doc)
        .into_iter()
        .map(|(role, source)| json!({"role": role, "source": source}))
        .collect();
    let override_slice = if a.nets_override.is_empty() {
        None
    } else {
        Some(a.nets_override.as_slice())
    };
    let mut plan_classes = Vec::new();
    for class in &doc.net_class {
        let (nets, unmatched) = resolve_nets_for_class(p, class, override_slice);
        plan_classes.push(json!({
            "name": class.name,
            "nets": nets,
            "unmatched_patterns": unmatched,
        }));
    }
    let value_sources: Vec<Value> = doc
        .value_source
        .iter()
        .map(|v| {
            json!({
                "field": v.field,
                "source": v.source,
            })
        })
        .collect();
    let bus = doc.bus.as_ref().map(|bus| {
        json!({
            "name": bus.name,
            "schematic_type": bus.schematic_type,
        })
    });
    let plan = json!({
        "profile": profile_id,
        "origin": origin,
        "schema": doc.schema,
        "bus": bus,
        "classes": plan_classes,
        "pairs": doc.pair.len(),
        "pair_rules": doc.pair_rule.len(),
        "rule_areas": doc.rule_area.len() + doc.keepout.len() + doc.placement.len(),
        "unsupported": unsupported,
        "companions": companions,
        "value_source": value_sources,
        "content_hash": interface_profile_content_hash(&text),
    });
    if a.dry_run {
        return Ok(json!({"dry_run": true, "plan": plan}));
    }
    if let Some(names) = override_slice {
        let class_matched = doc
            .net_class
            .iter()
            .any(|class| !resolve_nets_for_class(p, class, Some(names)).0.is_empty());
        let pair_matched = doc.pair.iter().any(|pair| {
            matches!(
                pair_override_apply(&pair.net_p, &pair.net_n, names),
                PairOverrideApply::Run
            )
        });
        let pair_rule_matched = doc.pair_rule.iter().any(|rule| {
            matches!(
                pair_override_apply(&rule.net_a, &rule.net_b, names),
                PairOverrideApply::Run
            )
        });
        if !class_matched && !pair_matched && !pair_rule_matched {
            return Err("no selected nets match this profile".into());
        }
    }
    let snapshot = p.clone();
    let apply_result = (|| -> Result<Value, String> {
        for class in &doc.net_class {
            let (net_ids, _) = resolve_nets_for_class(p, class, override_slice);
            let handle = find_or_create_class(p, next, &profile_id, class)?;
            let class_id = handle.id;
            apply_class_fields(handle, class);
            handle.profile = Some(profile_id.clone());
            if !net_ids.is_empty() {
                assign_nets_to_class(p, class_id, &net_ids)?;
            }
        }
        for pair in &doc.pair {
            if let Some(names) = override_slice
                && matches!(
                    pair_override_apply(&pair.net_p, &pair.net_n, names),
                    PairOverrideApply::Skip
                )
            {
                continue;
            }
            let leg_p = resolve_pair_leg_name(p, &pair.net_p, override_slice)?;
            let leg_n = resolve_pair_leg_name(p, &pair.net_n, override_slice)?;
            let net_p = net_id_by_name(p, &leg_p)
                .ok_or_else(|| format!("pair {} needs net {}", pair.name, leg_p))?;
            let net_n = net_id_by_name(p, &leg_n)
                .ok_or_else(|| format!("pair {} needs net {}", pair.name, leg_n))?;
            if !pair.gap.is_finite() || !(0.02..=10.0).contains(&pair.gap) {
                return Err("invalid pair gap".into());
            }
            let tolerance = pair.length_tolerance;
            if tolerance.is_some_and(|t| !t.is_finite() || !(0.0..=100.0).contains(&t)) {
                return Err("invalid pair length tolerance".into());
            }
            let (target_z, z_tol) = pair_impedance_fields(pair)?;
            let pairs = &mut p.board.diff_pairs;
            if let Some(existing) = pairs.iter_mut().find(|d| {
                d.name == pair.name && d.profile.as_deref().is_some_and(|t| t == profile_id)
            }) {
                existing.net_p = net_p;
                existing.net_n = net_n;
                existing.gap = pair.gap;
                existing.length_tolerance = tolerance;
                existing.target_impedance = target_z;
                existing.impedance_tolerance = z_tol;
                if let Some(equal_vias) = pair.equal_vias {
                    existing.equal_vias = equal_vias;
                }
                existing.profile = Some(profile_id.clone());
                apply_bus_skew_to_pair(existing, &doc);
            } else if let Some(existing) = pairs.iter_mut().find(|d| d.name == pair.name) {
                existing.net_p = net_p;
                existing.net_n = net_n;
                existing.gap = pair.gap;
                existing.length_tolerance = tolerance;
                existing.target_impedance = target_z;
                existing.impedance_tolerance = z_tol;
                if let Some(equal_vias) = pair.equal_vias {
                    existing.equal_vias = equal_vias;
                }
                existing.profile = Some(profile_id.clone());
                apply_bus_skew_to_pair(existing, &doc);
            } else {
                if pairs.len() >= 64 {
                    return Err("a board carries at most 64 differential pairs".into());
                }
                let id = allocate(next)?;
                let mut row = DiffPair {
                    id,
                    name: pair.name.clone(),
                    net_p,
                    net_n,
                    gap: pair.gap,
                    length_tolerance: tolerance,
                    profile: Some(profile_id.clone()),
                    equal_vias: pair.equal_vias.unwrap_or(false),
                    impedance_tolerance: z_tol,
                    max_uncoupled_length: None,
                    skew_limit_mm: None,
                    skew_limit_ps: None,
                    target_impedance: target_z,
                };
                apply_bus_skew_to_pair(&mut row, &doc);
                pairs.push(row);
            }
        }
        for rule in &doc.pair_rule {
            if let Some(names) = override_slice
                && matches!(
                    pair_override_apply(&rule.net_a, &rule.net_b, names),
                    PairOverrideApply::Skip
                )
            {
                continue;
            }
            let leg_a = resolve_pair_leg_name(p, &rule.net_a, override_slice)?;
            let leg_b = resolve_pair_leg_name(p, &rule.net_b, override_slice)?;
            let a_id = net_id_by_name(p, &leg_a)
                .ok_or_else(|| format!("pair rule needs net {}", leg_a))?;
            let b_id = net_id_by_name(p, &leg_b)
                .ok_or_else(|| format!("pair rule needs net {}", leg_b))?;
            if a_id == b_id {
                return Err("pair rule needs two different nets".into());
            }
            if !rule.clearance.is_finite() || rule.clearance <= 0.0 || rule.clearance > 100.0 {
                return Err("invalid pair rule clearance".into());
            }
            let key = (a_id.min(b_id), a_id.max(b_id));
            let rules = &mut p.board.pair_rules;
            if let Some(existing) = rules.iter_mut().find(|r| (r.a, r.b) == key) {
                existing.clearance = rule.clearance;
                existing.profile = Some(profile_id.clone());
            } else {
                if rules.len() >= 64 {
                    return Err("a board carries at most 64 net pair clearance rules".into());
                }
                rules.push(NetPairRule {
                    a: key.0,
                    b: key.1,
                    clearance: rule.clearance,
                    profile: Some(profile_id.clone()),
                });
                rules.sort_by_key(|r| (r.a, r.b));
            }
        }
        if doc.pair.is_empty()
            && let Some(z) = doc
                .bus
                .as_ref()
                .and_then(|bus| bus.limits.as_ref())
                .and_then(|lim| lim.impedance_ohm)
            && z.is_finite()
            && (1.0..=2000.0).contains(&z)
        {
            for class in p.net_classes.iter_mut() {
                if class.profile.as_deref() == Some(profile_id.as_str()) {
                    class.target_impedance = Some(z);
                }
            }
        }
        for area in &doc.rule_area {
            apply_rule_area_row(p, next, &profile_id, area, area.forbid.as_deref())?;
        }
        for row in doc.keepout.iter().chain(doc.placement.iter()) {
            apply_rule_area_row(p, next, &profile_id, row, row.forbid.as_deref())?;
        }
        if let Some(limits) = a.limits.as_ref() {
            apply_limits_override(p, &profile_id, limits, &text)?;
        }
        p.validate()?;
        Ok(json!({"applied": true, "plan": plan}))
    })();
    match apply_result {
        Ok(v) => Ok(v),
        Err(e) => {
            *p = snapshot;
            Err(e)
        }
    }
}

fn apply_limits_override(
    p: &mut Project,
    profile_id: &str,
    lim: &ProfileApplyLimits,
    base_toml: &str,
) -> Result<(), String> {
    for class in p.net_classes.iter_mut() {
        if class.profile.as_deref() != Some(profile_id) {
            continue;
        }
        if let Some(stub) = lim.max_stub_mm {
            if !stub.is_finite() || !(0.0..=100.0).contains(&stub) {
                return Err("max stub must be 0 to 100 millimetres".into());
            }
            if stub > 0.0 {
                class.max_stub = Some(stub);
            } else {
                class.max_stub = None;
            }
        }
        if let Some(vias) = lim.max_vias {
            if vias > 0 {
                class.max_vias = Some(vias);
            } else {
                class.max_vias = None;
            }
        }
    }
    let has_profile_pairs = p
        .board
        .diff_pairs
        .iter()
        .any(|pair| pair.profile.as_deref() == Some(profile_id));
    if let Some(z) = lim.impedance_ohm {
        if !z.is_finite() || !(1.0..=2000.0).contains(&z) {
            return Err("impedance must be 1 to 2000 ohms".into());
        }
        if has_profile_pairs {
            for pair in p.board.diff_pairs.iter_mut() {
                if pair.profile.as_deref() != Some(profile_id) {
                    continue;
                }
                pair.target_impedance = Some(z);
            }
        } else {
            for class in p.net_classes.iter_mut() {
                if class.profile.as_deref() == Some(profile_id) {
                    class.target_impedance = Some(z);
                }
            }
        }
    }
    if has_profile_pairs {
        for pair in p.board.diff_pairs.iter_mut() {
            if pair.profile.as_deref() != Some(profile_id) {
                continue;
            }
            if let Some(skew) = lim.skew_budget_ps {
                if !skew.is_finite() || !(0.0..=1_000_000.0).contains(&skew) {
                    return Err("skew budget must be 0 to 1000000 picoseconds".into());
                }
                pair.skew_limit_ps = Some(skew);
            }
        }
    }
    let embed_toml = lim.reference_plane.is_some() || lim.edge_rate_band.is_some();
    if embed_toml {
        if let Some(plane) = lim.reference_plane.as_deref()
            && !matches!(plane, "required" | "recommended" | "optional")
        {
            return Err("reference_plane must be required, recommended or optional".into());
        }
        if let Some(band) = lim.edge_rate_band.as_deref()
            && !(1..=64).contains(&band.len())
        {
            return Err("edge_rate_band must be 1 to 64 bytes".into());
        }
        let mut doc = interface_profile_from_toml(base_toml)?;
        let bus = doc.bus.get_or_insert_with(|| pcbcraft_doc::BusTemplate {
            name: doc.profile.name.clone(),
            schematic_type: String::new(),
            limits: None,
        });
        let limits = bus.limits.get_or_insert_with(Default::default);
        if let Some(plane) = lim.reference_plane.as_deref() {
            limits.reference_plane = Some(plane.to_owned());
        }
        if let Some(band) = lim.edge_rate_band.as_deref() {
            limits.edge_rate_band = Some(band.to_owned());
        }
        let text = interface_profile_to_toml(&doc)?;
        if let Some(entry) = p
            .library
            .interface_profiles
            .iter_mut()
            .find(|entry| entry.id == profile_id)
        {
            entry.toml = text;
        } else {
            p.library
                .interface_profiles
                .push(pcbcraft_doc::InterfaceProfileEntry {
                    id: profile_id.to_owned(),
                    toml: text,
                });
        }
    }
    Ok(())
}

/// Write one rule-area, keepout or placement row onto the board, replacing the
/// row this profile wrote earlier under the same name.
fn apply_rule_area_row(
    p: &mut Project,
    next: &mut Id,
    profile_id: &str,
    row: &pcbcraft_doc::RuleAreaSpec,
    forbid: Option<&str>,
) -> Result<(), String> {
    let layer = row.layer.as_deref().map(parse_layer).transpose()?;
    let net = if let Some(name) = &row.net {
        Some(net_id_by_name(p, name).ok_or_else(|| format!("rule area needs net {name}"))?)
    } else {
        None
    };
    if !row.clearance.is_finite() || row.clearance <= 0.0 || row.clearance > 100.0 {
        return Err("invalid rule area clearance".into());
    }
    if row.width <= 0.0 || row.height <= 0.0 {
        return Err("invalid rule area size".into());
    }
    let forbid = if let Some(raw) = forbid {
        Some(RuleForbid::parse(raw)?)
    } else {
        None
    };
    let footprint_ref = row.footprint_ref.clone();
    if footprint_ref
        .as_ref()
        .is_some_and(|r| r.is_empty() || r.len() > 64)
    {
        return Err("footprint reference must be 1 to 64 bytes".into());
    }
    let region = RuleRegion {
        x: row.x,
        y: row.y,
        width: row.width,
        height: row.height,
    };
    let areas = &mut p.board.rule_areas;
    let name_key = row.name.as_deref().unwrap_or("");
    if let Some(existing) = areas.iter_mut().find(|a| {
        a.profile.as_deref() == Some(profile_id) && a.name.as_deref().unwrap_or("") == name_key
    }) {
        existing.net = net;
        existing.layer = layer;
        existing.clearance = row.clearance;
        existing.region = region;
        existing.forbid = forbid;
        existing.footprint_ref = footprint_ref;
        existing.profile = Some(profile_id.to_string());
    } else {
        if areas.len() >= 64 {
            return Err("a board carries at most 64 rule areas".into());
        }
        let id = allocate(next)?;
        areas.push(RuleArea {
            id,
            name: row.name.clone(),
            net,
            layer,
            clearance: row.clearance,
            keepout: None,
            max_height: None,
            region,
            profile: Some(profile_id.to_string()),
            forbid,
            footprint_ref,
        });
    }
    Ok(())
}

/// Impedance target and tolerance of one profile pair, checked.
fn pair_impedance_fields(
    pair: &pcbcraft_doc::PairSpec,
) -> Result<(Option<f64>, Option<f64>), String> {
    let Some(spec) = &pair.impedance else {
        return Ok((None, None));
    };
    if !spec.target.is_finite() || !(1.0..=2000.0).contains(&spec.target) {
        return Err(format!("invalid impedance target on pair {}", pair.name));
    }
    let tolerance = spec.tolerance.unwrap_or(0.0);
    if !tolerance.is_finite() || !(0.0..=1.0).contains(&tolerance) {
        return Err(format!("invalid impedance tolerance on pair {}", pair.name));
    }
    Ok((Some(spec.target), Some(tolerance)))
}

fn net_id_by_name(p: &Project, name: &str) -> Option<Id> {
    p.nets.iter().find(|n| n.name == name).map(|n| n.id)
}

/// True when `name` matches `pattern` with `?` and `*` wildcards.
///
/// # Rules
/// - Matching is character-wise; there is no case folding.
pub fn class_pattern_matches(pattern: &str, name: &str) -> bool {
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

fn resolve_nets_for_class(
    p: &Project,
    class: &NetClassSpec,
    nets_override: Option<&[String]>,
) -> (Vec<Id>, Vec<String>) {
    let mut ids = BTreeSet::new();
    let mut unmatched = Vec::new();
    let filter: BTreeSet<&str> = nets_override
        .map(|v| v.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let pool: Vec<&str> = if filter.is_empty() {
        p.nets.iter().map(|n| n.name.as_str()).collect()
    } else {
        filter.iter().copied().collect()
    };
    for spec_name in &class.nets {
        let mut found = false;
        for &board_name in &pool {
            if !profile_leg_matches_net(spec_name, board_name) {
                continue;
            }
            if let Some(id) = net_id_by_name(p, board_name) {
                ids.insert(id);
                found = true;
            }
        }
        if !found
            && (filter.is_empty() || filter.contains(spec_name.as_str()))
            && let Some(id) = net_id_by_name(p, spec_name)
        {
            ids.insert(id);
            found = true;
        }
        if !found {
            unmatched.push(spec_name.clone());
        }
    }
    for pattern in &class.patterns {
        for net in &p.nets {
            if !filter.is_empty() && !filter.contains(net.name.as_str()) {
                continue;
            }
            if class_pattern_matches(pattern, &net.name) {
                ids.insert(net.id);
            }
        }
    }
    (ids.into_iter().collect(), unmatched)
}

fn allocate(next: &mut Id) -> Result<Id, String> {
    let id = *next;
    if id == 0 || id > u32::MAX as u64 {
        return Err("object ID space exhausted".into());
    }
    *next = next.saturating_add(1);
    Ok(id)
}

fn find_or_create_class<'a>(
    p: &'a mut Project,
    next: &mut Id,
    profile_id: &str,
    spec: &NetClassSpec,
) -> Result<&'a mut NetClass, String> {
    if spec.name.is_empty() || spec.name.len() > 128 {
        return Err("net class name must be 1 to 128 bytes".into());
    }
    if let Some(existing) = p
        .net_classes
        .iter()
        .position(|c| c.name == spec.name && c.profile.as_deref().is_some_and(|t| t == profile_id))
    {
        return Ok(&mut p.net_classes[existing]);
    }
    if p.net_classes.iter().any(|c| c.name == spec.name) {
        let idx = p
            .net_classes
            .iter()
            .position(|c| c.name == spec.name)
            .ok_or_else(|| "missing class".to_string())?;
        p.net_classes[idx].profile = Some(profile_id.to_string());
        return Ok(&mut p.net_classes[idx]);
    }
    if p.net_classes.len() >= 64 {
        return Err("net class limit reached (64)".into());
    }
    let clearance = spec.clearance.unwrap_or(0.15);
    let width = spec.width.unwrap_or(0.2);
    if !clearance.is_finite() || clearance <= 0.0 || clearance > 100.0 {
        return Err("invalid class clearance".into());
    }
    if !width.is_finite() || width <= 0.0 || width > 100.0 {
        return Err("invalid class width".into());
    }
    let id = allocate(next)?;
    p.net_classes.push(NetClass {
        id,
        name: spec.name.clone(),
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
        nets: Vec::new(),
        profile: Some(profile_id.to_string()),
        backdrill: Default::default(),
        corner_radius: Default::default(),
        current: Default::default(),
        fast: Default::default(),
        impedance_target: Default::default(),
        impedance_tolerance_pct: Default::default(),
        insulation: Default::default(),
        line_structure: Default::default(),
        max_length: Default::default(),
        max_vias: Default::default(),
        min_radius: Default::default(),
        reference_layers: Default::default(),
        return_path_rule: Default::default(),
        rise_time: Default::default(),
        target_impedance: Default::default(),
        temperature_rise: Default::default(),
        working_voltage: Default::default(),
    });
    p.net_classes
        .last_mut()
        .ok_or_else(|| "class push".to_string())
}

fn apply_class_fields(class: &mut NetClass, spec: &NetClassSpec) {
    if let Some(c) = spec.clearance {
        class.clearance = c;
    }
    if let Some(w) = spec.width {
        class.width = w;
    }
    class.min_width = spec.min_width;
    class.max_width = spec.max_width;
    class.target_length = spec.target_length;
    class.length_tolerance = spec.length_tolerance;
    if let Some(z) = spec.target_impedance
        && z.is_finite()
        && (1.0..=2000.0).contains(&z)
    {
        class.target_impedance = Some(z);
    }
}

fn assign_nets_to_class(p: &mut Project, class_id: Id, nets: &[Id]) -> Result<(), String> {
    for net in nets {
        if !p.nets.iter().any(|n| n.id == *net) {
            return Err("unknown net in class membership".into());
        }
        if let Some(existing) = p.net_class(*net)
            && existing.id != class_id
        {
            return Err(format!("net already belongs to class {}", existing.name));
        }
    }
    for class in p.net_classes.iter_mut() {
        class.nets.retain(|n| !nets.contains(n));
    }
    let class = p
        .net_classes
        .iter_mut()
        .find(|c| c.id == class_id)
        .ok_or_else(|| "missing class".to_string())?;
    for net in nets {
        if class.nets.len() >= 256 {
            return Err("a class holds at most 256 nets".into());
        }
        if !class.nets.contains(net) {
            class.nets.push(*net);
        }
    }
    Ok(())
}

fn parse_layer(name: &str) -> Result<pcbcraft_doc::Layer, String> {
    match name {
        "F.Cu" => Ok(pcbcraft_doc::Layer::Front),
        "B.Cu" => Ok(pcbcraft_doc::Layer::Back),
        other => Err(format!("unsupported layer {other}")),
    }
}

/// Fields an approval line leaves out because its label or the header line names them.
const APPROVAL_LABEL_FIELDS: &[&str] = &["id", "name", "profile", "a", "b"];

fn approval_net_name(p: &Project, id: Id) -> String {
    p.nets
        .iter()
        .find(|n| n.id == id)
        .map(|n| n.name.clone())
        .unwrap_or_else(|| format!("net {id}"))
}

fn approval_profiles_in_use(p: &Project) -> String {
    let board = &p.board;
    let ids: BTreeSet<&str> = p
        .net_classes
        .iter()
        .map(|c| &c.profile)
        .chain(board.diff_pairs.iter().map(|d| &d.profile))
        .chain(board.pair_rules.iter().map(|r| &r.profile))
        .chain(board.rule_areas.iter().map(|a| &a.profile))
        .filter_map(|profile| profile.as_deref())
        .collect();
    if ids.is_empty() {
        "none".into()
    } else {
        ids.into_iter().collect::<Vec<_>>().join(", ")
    }
}

/// One stored field as approval text, with its unit and with nets by name.
fn approval_value(p: &Project, key: &str, value: Option<&Value>) -> String {
    let value = value.filter(|v| !v.is_null());
    if key == "nets" {
        let mut names: Vec<String> = value
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .map(|id| approval_net_name(p, id))
            .collect();
        if names.is_empty() {
            return "none".into();
        }
        names.sort();
        return names.join(", ");
    }
    // A false flag may be left out of the stored object.
    if matches!(key, "fast" | "equal_vias") {
        return value.and_then(Value::as_bool).unwrap_or(false).to_string();
    }
    let Some(value) = value else {
        return "not set".into();
    };
    if key == "region" {
        let side = |k: &str| value.get(k).and_then(Value::as_f64).unwrap_or_default();
        return format!(
            "{} x {} mm at {}, {}",
            side("width"),
            side("height"),
            side("x"),
            side("y")
        );
    }
    if matches!(key, "net" | "net_p" | "net_n")
        && let Some(id) = value.as_u64()
    {
        return approval_net_name(p, id);
    }
    if let Some(number) = value.as_f64() {
        return match key {
            "clearance" | "width" | "min_width" | "max_width" | "target_length"
            | "length_tolerance" | "max_stub" | "gap" => format!("{number} mm"),
            "target_impedance" => format!("{number} ohm"),
            "skew_limit_ps" => format!("{number} ps"),
            // Stored as a fraction; rounded so that 0.07 does not read 7.000000000000001%.
            "impedance_tolerance" => format!("{}%", (number * 1e8).round() / 1e6),
            _ => number.to_string(),
        };
    }
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}

fn approval_fields<T: Serialize>(object: Option<&T>) -> serde_json::Map<String, Value> {
    match object.and_then(|o| serde_json::to_value(o).ok()) {
        Some(Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    }
}

/// One line for every field of `new` that reads differently in `old`, cleared fields included.
fn approval_object_lines<T: Serialize>(
    p: &Project,
    label: &str,
    old: Option<&T>,
    new: &T,
    out: &mut Vec<String>,
) {
    let old = approval_fields(old);
    let new = approval_fields(Some(new));
    let keys: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    for key in keys {
        if APPROVAL_LABEL_FIELDS.contains(&key.as_str()) {
            continue;
        }
        let was = approval_value(p, key, old.get(key));
        let now = approval_value(p, key, new.get(key));
        if was != now {
            out.push(format!("{label} {key}: {was} -> {now}"));
        }
    }
}

/// Lines for profile copies the apply writes into the project library.
fn approval_profile_copy_lines(
    before: &Project,
    after: &Project,
    config: &UserConfig,
    out: &mut Vec<String>,
) {
    let limits = |doc: Option<&InterfaceProfileDocument>| {
        doc.and_then(|d| d.bus.as_ref())
            .and_then(|bus| bus.limits.clone())
            .unwrap_or_default()
    };
    for entry in &after.library.interface_profiles {
        let stored = before
            .library
            .interface_profiles
            .iter()
            .find(|e| e.id == entry.id);
        if stored == Some(entry) {
            continue;
        }
        let old = profile_toml_for_project(before, config, &entry.id)
            .and_then(|text| interface_profile_from_toml(&text))
            .ok();
        let new = interface_profile_from_toml(&entry.toml).ok();
        approval_object_lines(
            after,
            &format!("profile {} bus", entry.id),
            Some(&limits(old.as_ref())),
            &limits(new.as_ref()),
            out,
        );
        let change = if stored.is_some() {
            "saved -> updated"
        } else {
            "none -> saved"
        };
        out.push(format!("profile {} project copy: {change}", entry.id));
    }
}

/// Plain lines comparing the design before and after `rules.profile_apply`.
///
/// # Rules
/// - `after` is the result of applying the command to a copy of `before`, so the
///   lines show what is written, requested limits included.
/// - Objects are matched by id, net pair rules by their two nets.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
pub fn profile_apply_approval_lines(
    before: &Project,
    after: &Project,
    config: &UserConfig,
) -> Vec<String> {
    let mut out = vec![format!(
        "interface profile: {} -> {}",
        approval_profiles_in_use(before),
        approval_profiles_in_use(after)
    )];
    for class in &after.net_classes {
        let old = before.net_classes.iter().find(|c| c.id == class.id);
        let label = format!("class {}", class.name);
        approval_object_lines(after, &label, old, class, &mut out);
    }
    for pair in &after.board.diff_pairs {
        let old = before.board.diff_pairs.iter().find(|d| d.id == pair.id);
        let label = format!("pair {}", pair.name);
        approval_object_lines(after, &label, old, pair, &mut out);
    }
    for rule in &after.board.pair_rules {
        let old = before
            .board
            .pair_rules
            .iter()
            .find(|r| (r.a, r.b) == (rule.a, rule.b));
        let label = format!(
            "nets {} / {}",
            approval_net_name(after, rule.a),
            approval_net_name(after, rule.b)
        );
        approval_object_lines(after, &label, old, rule, &mut out);
    }
    for area in &after.board.rule_areas {
        let old = before.board.rule_areas.iter().find(|a| a.id == area.id);
        let label = format!("area {}", area.name.as_deref().unwrap_or("(unnamed)"));
        approval_object_lines(after, &label, old, area, &mut out);
    }
    approval_profile_copy_lines(before, after, config, &mut out);
    out
}
