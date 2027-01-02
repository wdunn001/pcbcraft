//! Read-only comparison of two saved designs for review and automation.
#[path = "diff_design_fields.rs"]
mod diff_design_fields;
use diff_design_fields::{board_diff_touch_fields, project_diff_touch_fields};
use pcbcraft_doc::{Component, Footprint, Id, PreservedSource, Project, Track, Via};
use pcbcraft_geom::Point;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const EPS: f64 = 1e-6;
const MAX_JSON_CHANGES: usize = 4096;

/// One added, removed, or changed object when two saved designs are compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesignChange {
    /// `added`, `removed`, or `changed`.
    pub kind: String,
    /// Stable object id in the design that moved.
    pub object: Id,
    /// Short human label, such as `component R1` or `net GND`.
    pub summary: String,
    /// Field name when the change is scalar; absent for whole-object add/remove.
    pub field: Option<String>,
    /// Previous value for a field change, as text.
    pub before: Option<String>,
    /// New value for a field change, as text.
    pub after: Option<String>,
}

/// Sorted list of differences between an old and new [`Project`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesignDiff {
    /// Every change, ordered by kind, object id, then summary.
    pub changes: Vec<DesignChange>,
}

impl DesignDiff {
    /// True when no changes were recorded.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// One line per change, sorted lexicographically for stable logs and diffs.
    pub fn to_text(&self) -> String {
        let mut lines: Vec<String> = self
            .changes
            .iter()
            .map(|c| {
                if let (Some(field), Some(before), Some(after)) = (&c.field, &c.before, &c.after) {
                    format!(
                        "{} {} {} {}: {} -> {}",
                        c.kind, c.object, c.summary, field, before, after
                    )
                } else {
                    format!("{} {} {}", c.kind, c.object, c.summary)
                }
            })
            .collect();
        lines.sort();
        lines.join("\n")
    }

    /// JSON summary with `count`, `truncated`, and a `changes` array for automation.
    pub fn to_json(&self) -> Value {
        let count = self.changes.len();
        let truncated = count > MAX_JSON_CHANGES;
        let changes: Vec<Value> = self
            .changes
            .iter()
            .take(MAX_JSON_CHANGES)
            .map(|c| {
                json!({
                    "kind": c.kind,
                    "object": c.object,
                    "summary": c.summary,
                    "field": c.field,
                    "before": c.before,
                    "after": c.after,
                })
            })
            .collect();
        json!({
            "count": count,
            "truncated": truncated,
            "changes": changes,
        })
    }
}

fn f64_changed(a: f64, b: f64) -> bool {
    (a - b).abs() > EPS
}

fn point_changed(a: Point, b: Point) -> bool {
    f64_changed(a.x, b.x) || f64_changed(a.y, b.y)
}

fn push_change(
    changes: &mut Vec<DesignChange>,
    kind: &str,
    object: Id,
    summary: String,
    field: Option<&str>,
    before: Option<String>,
    after: Option<String>,
) {
    changes.push(DesignChange {
        kind: kind.into(),
        object,
        summary,
        field: field.map(str::to_owned),
        before,
        after,
    });
}

fn short_debug<T: std::fmt::Debug>(value: &T) -> String {
    let text = format!("{value:?}");
    if text.chars().count() > 64 {
        let truncated: String = text.chars().take(61).collect();
        format!("{truncated}...")
    } else {
        text
    }
}

fn short_len<T>(items: &[T]) -> String {
    format!("{} items", items.len())
}

fn push_object0_field<T: PartialEq + std::fmt::Debug>(
    changes: &mut Vec<DesignChange>,
    field: &str,
    summary: &str,
    old: &T,
    new: &T,
) {
    if old != new {
        push_change(
            changes,
            "changed",
            0,
            summary.into(),
            Some(field),
            Some(short_debug(old)),
            Some(short_debug(new)),
        );
    }
}

fn push_generic_changed(local: &mut Vec<DesignChange>, object: Id, summary: &str) {
    push_change(
        local,
        "changed",
        object,
        summary.into(),
        Some("fields"),
        Some("changed".into()),
        Some("changed".into()),
    );
}

fn track_for_diff(track: &Track) -> Track {
    let mut copy = track.clone();
    copy.preserved = PreservedSource::default();
    copy
}

fn via_for_diff(via: &Via) -> Via {
    let mut copy = via.clone();
    copy.preserved = PreservedSource::default();
    copy
}

fn footprint_for_diff(footprint: &Footprint) -> Footprint {
    let mut copy = footprint.clone();
    copy.preserved = PreservedSource::default();
    copy
}

fn ids_by_id<T>(items: &[T], id: &impl Fn(&T) -> Id) -> BTreeMap<Id, usize> {
    items
        .iter()
        .enumerate()
        .map(|(i, item)| (id(item), i))
        .collect()
}

fn diff_pair_maps(
    changes: &mut Vec<DesignChange>,
    old_ids: &BTreeSet<Id>,
    new_ids: &BTreeSet<Id>,
    summary: impl Fn(Id) -> String,
) {
    for id in new_ids.difference(old_ids) {
        push_change(changes, "added", *id, summary(*id), None, None, None);
    }
    for id in old_ids.difference(new_ids) {
        push_change(changes, "removed", *id, summary(*id), None, None, None);
    }
}

fn diff_component_fields(
    changes: &mut Vec<DesignChange>,
    reference: &str,
    old: &Component,
    new: &Component,
) {
    let start = changes.len();
    let id = old.id;
    if old.reference != new.reference {
        push_change(
            changes,
            "changed",
            id,
            format!("component {reference}"),
            Some("reference"),
            Some(old.reference.clone()),
            Some(new.reference.clone()),
        );
    }
    if old.value != new.value {
        push_change(
            changes,
            "changed",
            id,
            format!("component {reference}"),
            Some("value"),
            Some(old.value.clone()),
            Some(new.value.clone()),
        );
    }
    if point_changed(old.position, new.position) {
        push_change(
            changes,
            "changed",
            id,
            format!("component {reference}"),
            Some("position"),
            Some(format!("{:.6},{:.6}", old.position.x, old.position.y)),
            Some(format!("{:.6},{:.6}", new.position.x, new.position.y)),
        );
    }
    if f64_changed(old.rotation, new.rotation) {
        push_change(
            changes,
            "changed",
            id,
            format!("component {reference}"),
            Some("rotation"),
            Some(format!("{:.6}", old.rotation)),
            Some(format!("{:.6}", new.rotation)),
        );
    }
    let old_sym = old
        .library_symbol
        .as_ref()
        .map(|s| format!("{}/{}", s.library, s.definition.name));
    let new_sym = new
        .library_symbol
        .as_ref()
        .map(|s| format!("{}/{}", s.library, s.definition.name));
    if old_sym != new_sym {
        push_change(
            changes,
            "changed",
            id,
            format!("component {reference}"),
            Some("library_symbol"),
            old_sym,
            new_sym,
        );
    }
    let old_fp = old
        .library_footprint
        .as_ref()
        .map(|s| format!("{}/{}", s.library, s.definition.name));
    let new_fp = new
        .library_footprint
        .as_ref()
        .map(|s| format!("{}/{}", s.library, s.definition.name));
    if old_fp != new_fp {
        push_change(
            changes,
            "changed",
            id,
            format!("component {reference}"),
            Some("library_footprint"),
            old_fp,
            new_fp,
        );
    }
    let mut old_fields: BTreeMap<String, String> = old
        .fields
        .iter()
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect();
    let mut new_fields: BTreeMap<String, String> = new
        .fields
        .iter()
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect();
    let field_keys: BTreeSet<String> = old_fields
        .keys()
        .chain(new_fields.keys())
        .cloned()
        .collect();
    for key in field_keys {
        let ob = old_fields.remove(&key);
        let nb = new_fields.remove(&key);
        if ob != nb {
            push_change(
                changes,
                "changed",
                id,
                format!("component {reference}"),
                Some(&format!("field:{key}")),
                ob,
                nb,
            );
        }
    }
    let old_pins: BTreeMap<String, Option<Id>> =
        old.pins.iter().map(|p| (p.number.clone(), p.net)).collect();
    let new_pins: BTreeMap<String, Option<Id>> =
        new.pins.iter().map(|p| (p.number.clone(), p.net)).collect();
    for number in old_pins
        .keys()
        .chain(new_pins.keys())
        .collect::<BTreeSet<_>>()
    {
        let on = old_pins.get(number.as_str()).copied().flatten();
        let nn = new_pins.get(number.as_str()).copied().flatten();
        if on != nn {
            push_change(
                changes,
                "changed",
                id,
                format!("component {reference} pin {number} re-pinned"),
                Some("pin_net"),
                on.map(|n| n.to_string()),
                nn.map(|n| n.to_string()),
            );
        }
    }
    if changes.len() == start && old != new {
        push_change(
            changes,
            "changed",
            id,
            format!("component {reference}"),
            Some("fields"),
            Some("changed".into()),
            Some("changed".into()),
        );
    }
}

fn diff_components(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    let old_map = ids_by_id(&old.components, &|c| c.id);
    let new_map = ids_by_id(&new.components, &|c| c.id);
    let old_ids: BTreeSet<Id> = old_map.keys().copied().collect();
    let new_ids: BTreeSet<Id> = new_map.keys().copied().collect();
    diff_pair_maps(changes, &old_ids, &new_ids, |id| {
        new.components
            .iter()
            .find(|c| c.id == id)
            .or_else(|| old.components.iter().find(|c| c.id == id))
            .map(|c| format!("component {}", c.reference))
            .unwrap_or_else(|| format!("component id {id}"))
    });
    for id in old_ids.intersection(&new_ids) {
        let o = &old.components[old_map[id]];
        let n = &new.components[new_map[id]];
        diff_component_fields(changes, &o.reference, o, n);
    }
}

fn diff_nets(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    let old_map = ids_by_id(&old.nets, &|n| n.id);
    let new_map = ids_by_id(&new.nets, &|n| n.id);
    let old_ids: BTreeSet<Id> = old_map.keys().copied().collect();
    let new_ids: BTreeSet<Id> = new_map.keys().copied().collect();
    diff_pair_maps(changes, &old_ids, &new_ids, |id| {
        new.nets
            .iter()
            .find(|n| n.id == id)
            .or_else(|| old.nets.iter().find(|n| n.id == id))
            .map(|n| format!("net {}", n.name))
            .unwrap_or_else(|| format!("net id {id}"))
    });
    for id in old_ids.intersection(&new_ids) {
        let o = &old.nets[old_map[id]];
        let n = &new.nets[new_map[id]];
        let start = changes.len();
        if o.name != n.name {
            push_change(
                changes,
                "changed",
                *id,
                format!("net {}", o.name),
                Some("name"),
                Some(o.name.clone()),
                Some(n.name.clone()),
            );
        }
        if changes.len() == start && o != n {
            push_change(
                changes,
                "changed",
                *id,
                format!("net {}", o.name),
                Some("fields"),
                Some("changed".into()),
                Some("changed".into()),
            );
        }
    }
}

fn diff_footprint(
    changes: &mut Vec<DesignChange>,
    old: &Footprint,
    new: &Footprint,
    reference: &str,
) {
    let start = changes.len();
    let id = old.id;
    if point_changed(old.position, new.position) {
        push_change(
            changes,
            "changed",
            id,
            format!("footprint {reference}"),
            Some("position"),
            Some(format!("{:.6},{:.6}", old.position.x, old.position.y)),
            Some(format!("{:.6},{:.6}", new.position.x, new.position.y)),
        );
    }
    if f64_changed(old.rotation, new.rotation) {
        push_change(
            changes,
            "changed",
            id,
            format!("footprint {reference}"),
            Some("rotation"),
            Some(format!("{:.6}", old.rotation)),
            Some(format!("{:.6}", new.rotation)),
        );
    }
    if old.locked != new.locked {
        push_change(
            changes,
            "changed",
            id,
            format!("footprint {reference}"),
            Some("locked"),
            old.locked.map(|v| v.to_string()),
            new.locked.map(|v| v.to_string()),
        );
    }
    if old.side != new.side {
        push_change(
            changes,
            "changed",
            id,
            format!("footprint {reference}"),
            Some("side"),
            old.side.map(|v| format!("{v:?}")),
            new.side.map(|v| format!("{v:?}")),
        );
    }
    let old_pads: BTreeMap<String, Option<Id>> =
        old.pads.iter().map(|p| (p.number.clone(), p.net)).collect();
    let new_pads: BTreeMap<String, Option<Id>> =
        new.pads.iter().map(|p| (p.number.clone(), p.net)).collect();
    for number in old_pads
        .keys()
        .chain(new_pads.keys())
        .collect::<BTreeSet<_>>()
    {
        let on = old_pads.get(number.as_str()).copied().flatten();
        let nn = new_pads.get(number.as_str()).copied().flatten();
        if on != nn {
            push_change(
                changes,
                "changed",
                id,
                format!("footprint {reference} pad {number}"),
                Some("pad_net"),
                on.map(|n| n.to_string()),
                nn.map(|n| n.to_string()),
            );
        }
    }
    if changes.len() == start && footprint_for_diff(old) != footprint_for_diff(new) {
        push_change(
            changes,
            "changed",
            id,
            format!("footprint {reference}"),
            Some("fields"),
            Some("changed".into()),
            Some("changed".into()),
        );
    }
}

fn diff_footprints(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    let old_map = ids_by_id(&old.board.footprints, &|f| f.id);
    let new_map = ids_by_id(&new.board.footprints, &|f| f.id);
    let old_ids: BTreeSet<Id> = old_map.keys().copied().collect();
    let new_ids: BTreeSet<Id> = new_map.keys().copied().collect();
    diff_pair_maps(changes, &old_ids, &new_ids, |id| {
        let fp = new
            .board
            .footprints
            .iter()
            .find(|f| f.id == id)
            .or_else(|| old.board.footprints.iter().find(|f| f.id == id));
        fp.and_then(|f| {
            old.component(f.component)
                .or_else(|| new.component(f.component))
                .map(|c| format!("footprint {}", c.reference))
        })
        .unwrap_or_else(|| format!("footprint id {id}"))
    });
    for id in old_ids.intersection(&new_ids) {
        let o = &old.board.footprints[old_map[id]];
        let n = &new.board.footprints[new_map[id]];
        let reference = old
            .component(o.component)
            .or_else(|| new.component(n.component))
            .map(|c| c.reference.as_str())
            .unwrap_or("?");
        diff_footprint(changes, o, n, reference);
    }
}

fn diff_tracks(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    diff_id_entities(
        changes,
        &old.board.tracks,
        &new.board.tracks,
        &|t| t.id,
        |o, n| {
            let mut local = Vec::new();
            if point_changed(o.start, n.start) || point_changed(o.end, n.end) {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    "track geometry".into(),
                    Some("segment"),
                    Some(format!(
                        "{:.6},{:.6} -> {:.6},{:.6}",
                        o.start.x, o.start.y, o.end.x, o.end.y
                    )),
                    Some(format!(
                        "{:.6},{:.6} -> {:.6},{:.6}",
                        n.start.x, n.start.y, n.end.x, n.end.y
                    )),
                );
            }
            if o.net != n.net {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    "track net".into(),
                    Some("net"),
                    Some(o.net.to_string()),
                    Some(n.net.to_string()),
                );
            }
            if f64_changed(o.width, n.width) {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    "track width".into(),
                    Some("width"),
                    Some(format!("{:.6}", o.width)),
                    Some(format!("{:.6}", n.width)),
                );
            }
            if o.layer != n.layer {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    "track layer".into(),
                    Some("layer"),
                    Some(format!("{:?}", o.layer)),
                    Some(format!("{:?}", n.layer)),
                );
            }
            if local.is_empty() && track_for_diff(o) != track_for_diff(n) {
                push_generic_changed(&mut local, o.id, "track");
            }
            local
        },
    );
}

fn diff_vias(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    diff_id_entities(
        changes,
        &old.board.vias,
        &new.board.vias,
        &|v| v.id,
        |o, n| {
            let mut local = Vec::new();
            if point_changed(o.position, n.position) {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    "via position".into(),
                    Some("position"),
                    Some(format!("{:.6},{:.6}", o.position.x, o.position.y)),
                    Some(format!("{:.6},{:.6}", n.position.x, n.position.y)),
                );
            }
            if o.net != n.net {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    "via net".into(),
                    Some("net"),
                    Some(o.net.to_string()),
                    Some(n.net.to_string()),
                );
            }
            if f64_changed(o.diameter, n.diameter) {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    "via diameter".into(),
                    Some("diameter"),
                    Some(format!("{:.6}", o.diameter)),
                    Some(format!("{:.6}", n.diameter)),
                );
            }
            if f64_changed(o.drill, n.drill) {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    "via drill".into(),
                    Some("drill"),
                    Some(format!("{:.6}", o.drill)),
                    Some(format!("{:.6}", n.drill)),
                );
            }
            if local.is_empty() && via_for_diff(o) != via_for_diff(n) {
                push_generic_changed(&mut local, o.id, "via");
            }
            local
        },
    );
}

fn diff_id_entities<T>(
    changes: &mut Vec<DesignChange>,
    old_items: &[T],
    new_items: &[T],
    id: &impl Fn(&T) -> Id,
    compare: impl Fn(&T, &T) -> Vec<DesignChange>,
) {
    let old_map = ids_by_id(old_items, id);
    let new_map = ids_by_id(new_items, id);
    let old_ids: BTreeSet<Id> = old_map.keys().copied().collect();
    let new_ids: BTreeSet<Id> = new_map.keys().copied().collect();
    diff_pair_maps(changes, &old_ids, &new_ids, |oid| format!("id {oid}"));
    for oid in old_ids.intersection(&new_ids) {
        changes.extend(compare(&old_items[old_map[oid]], &new_items[new_map[oid]]));
    }
}

fn diff_board_scalar(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    if f64_changed(old.board.clearance, new.board.clearance) {
        push_change(
            changes,
            "changed",
            0,
            "board clearance".into(),
            Some("clearance"),
            Some(format!("{:.6}", old.board.clearance)),
            Some(format!("{:.6}", new.board.clearance)),
        );
    }
    if f64_changed(old.board.width, new.board.width) {
        push_change(
            changes,
            "changed",
            0,
            "board width".into(),
            Some("width"),
            Some(format!("{:.6}", old.board.width)),
            Some(format!("{:.6}", new.board.width)),
        );
    }
    if f64_changed(old.board.height, new.board.height) {
        push_change(
            changes,
            "changed",
            0,
            "board height".into(),
            Some("height"),
            Some(format!("{:.6}", old.board.height)),
            Some(format!("{:.6}", new.board.height)),
        );
    }
}

fn diff_net_classes(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    diff_id_entities(
        changes,
        &old.net_classes,
        &new.net_classes,
        &|c| c.id,
        |o, n| {
            let mut local = Vec::new();
            if o.name != n.name {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    format!("net class {}", o.name),
                    Some("name"),
                    Some(o.name.clone()),
                    Some(n.name.clone()),
                );
            }
            if f64_changed(o.clearance, n.clearance) {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    format!("net class {}", o.name),
                    Some("clearance"),
                    Some(format!("{:.6}", o.clearance)),
                    Some(format!("{:.6}", n.clearance)),
                );
            }
            if local.is_empty() && o != n {
                let summary = format!("net class {}", o.name);
                push_generic_changed(&mut local, o.id, &summary);
            }
            local
        },
    );
}

fn diff_custom_checks(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    diff_id_entities(
        changes,
        &old.custom_checks,
        &new.custom_checks,
        &|c| c.id,
        |o, n| {
            let mut local = Vec::new();
            if o.name != n.name || o.measure != n.measure || f64_changed(o.limit, n.limit) {
                push_change(
                    &mut local,
                    "changed",
                    o.id,
                    format!("custom check {}", o.name),
                    Some("definition"),
                    Some(format!("{} {} {}", o.name, o.measure, o.limit)),
                    Some(format!("{} {} {}", n.name, n.measure, n.limit)),
                );
            }
            if local.is_empty() && o != n {
                push_generic_changed(&mut local, o.id, &format!("custom check {}", o.name));
            }
            local
        },
    );
}

fn diff_id_partials<T: PartialEq>(
    changes: &mut Vec<DesignChange>,
    old_items: &[T],
    new_items: &[T],
    id: impl Fn(&T) -> Id,
    summary: &str,
) {
    diff_id_entities(changes, old_items, new_items, &id, |o, n| {
        if o == n {
            vec![]
        } else {
            let mut local = Vec::new();
            push_generic_changed(&mut local, id(o), summary);
            local
        }
    });
}

fn diff_schematic_only(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    diff_id_partials(changes, &old.wires, &new.wires, |w| w.id, "wire");
    diff_id_partials(
        changes,
        &old.drawn_wires,
        &new.drawn_wires,
        |w| w.id,
        "drawn wire",
    );
    diff_id_partials(changes, &old.labels, &new.labels, |l| l.id, "label");
    diff_id_partials(changes, &old.graphics, &new.graphics, |g| g.id, "graphic");
    diff_id_partials(
        changes,
        &old.no_connects,
        &new.no_connects,
        |f| f.id,
        "no connect",
    );
}

fn diff_board_collections(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    diff_id_partials(
        changes,
        &old.board.zones,
        &new.board.zones,
        |z| z.id,
        "zone",
    );
    diff_id_partials(
        changes,
        &old.board.cutouts,
        &new.board.cutouts,
        |c| c.id,
        "cutout",
    );
    diff_id_partials(
        changes,
        &old.board.texts,
        &new.board.texts,
        |t| t.id,
        "board text",
    );
    diff_id_partials(
        changes,
        &old.board.holes,
        &new.board.holes,
        |h| h.id,
        "hole",
    );
    diff_id_partials(
        changes,
        &old.board.fiducials,
        &new.board.fiducials,
        |f| f.id,
        "fiducial",
    );
    diff_id_partials(
        changes,
        &old.board.netties,
        &new.board.netties,
        |n| n.id,
        "net tie",
    );
    diff_id_partials(
        changes,
        &old.board.datums,
        &new.board.datums,
        |d| d.id,
        "datum",
    );
}

fn diff_board_outline(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    if old.board.outline != new.board.outline {
        push_change(
            changes,
            "changed",
            0,
            "board outline".into(),
            Some("outline"),
            old.board
                .outline
                .as_ref()
                .map(|pts| short_len(pts))
                .or_else(|| Some("none".into())),
            new.board
                .outline
                .as_ref()
                .map(|pts| short_len(pts))
                .or_else(|| Some("none".into())),
        );
    }
    if old.board.outline_arcs != new.board.outline_arcs {
        push_change(
            changes,
            "changed",
            0,
            "board outline arcs".into(),
            Some("outline_arcs"),
            Some(short_len(&old.board.outline_arcs)),
            Some(short_len(&new.board.outline_arcs)),
        );
    }
}

fn diff_project_scalar_fields(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    project_diff_touch_fields(old);
    project_diff_touch_fields(new);
    push_object0_field(changes, "name", "project name", &old.name, &new.name);
    push_object0_field(changes, "unit", "project unit", &old.unit, &new.unit);
    push_object0_field(
        changes,
        "class_pairs",
        "class pair rules",
        &old.class_pairs,
        &new.class_pairs,
    );
    push_object0_field(changes, "sheets", "sheets", &old.sheets, &new.sheets);
    push_object0_field(
        changes,
        "root_sheet_name",
        "root sheet name",
        &old.root_sheet_name,
        &new.root_sheet_name,
    );
    push_object0_field(
        changes,
        "page_settings",
        "page settings",
        &old.page_settings,
        &new.page_settings,
    );
    push_object0_field(changes, "ports", "ports", &old.ports, &new.ports);
    push_object0_field(
        changes,
        "schematic_pages",
        "schematic pages",
        &old.schematic_pages,
        &new.schematic_pages,
    );
    push_object0_field(
        changes,
        "sheet_instances",
        "sheet instances",
        &old.sheet_instances,
        &new.sheet_instances,
    );
    push_object0_field(
        changes,
        "bom_fields",
        "bom fields",
        &old.bom_fields,
        &new.bom_fields,
    );
    push_object0_field(
        changes,
        "manufacturers",
        "manufacturers",
        &old.manufacturers,
        &new.manufacturers,
    );
    push_object0_field(
        changes,
        "compliance_settings",
        "compliance settings",
        &old.compliance_settings,
        &new.compliance_settings,
    );
    push_object0_field(
        changes,
        "compliance_mutes",
        "compliance mutes",
        &old.compliance_mutes,
        &new.compliance_mutes,
    );
    push_object0_field(
        changes,
        "export_trade",
        "export trade",
        &old.export_trade,
        &new.export_trade,
    );
    push_object0_field(
        changes,
        "drawing_frame",
        "drawing frame",
        &old.drawing_frame,
        &new.drawing_frame,
    );
    push_object0_field(changes, "files", "embedded files", &old.files, &new.files);
    push_object0_field(
        changes,
        "reference_images",
        "reference images",
        &old.reference_images,
        &new.reference_images,
    );
    push_object0_field(
        changes,
        "variants",
        "variants",
        &old.variants,
        &new.variants,
    );
    push_object0_field(
        changes,
        "graphic_groups",
        "graphic groups",
        &old.graphic_groups,
        &new.graphic_groups,
    );
    push_object0_field(
        changes,
        "object_groups",
        "object groups",
        &old.object_groups,
        &new.object_groups,
    );
    push_object0_field(
        changes,
        "locked_objects",
        "locked objects",
        &old.locked_objects,
        &new.locked_objects,
    );
    push_object0_field(
        changes,
        "output_jobs",
        "output jobs",
        &old.output_jobs,
        &new.output_jobs,
    );
    push_object0_field(
        changes,
        "artifacts",
        "artifacts",
        &old.artifacts,
        &new.artifacts,
    );
    push_object0_field(
        changes,
        "packages",
        "packages",
        &old.packages,
        &new.packages,
    );
    push_object0_field(
        changes,
        "package_runs",
        "package runs",
        &old.package_runs,
        &new.package_runs,
    );
    push_object0_field(changes, "panel", "panel", &old.panel, &new.panel);
    push_object0_field(
        changes,
        "assumptions",
        "assumptions",
        &old.assumptions,
        &new.assumptions,
    );
    push_object0_field(changes, "probes", "probes", &old.probes, &new.probes);
    push_object0_field(
        changes,
        "programming_recovery",
        "programming recovery",
        &old.programming_recovery,
        &new.programming_recovery,
    );
    push_object0_field(
        changes,
        "pin_matrix",
        "pin matrix",
        &old.pin_matrix,
        &new.pin_matrix,
    );
    push_object0_field(
        changes,
        "reroute_parts",
        "reroute parts",
        &old.reroute_parts,
        &new.reroute_parts,
    );
    push_object0_field(changes, "meta", "meta", &old.meta, &new.meta);
    push_object0_field(
        changes,
        "decoupling",
        "decoupling",
        &old.decoupling,
        &new.decoupling,
    );
    push_object0_field(
        changes,
        "eye_diagram",
        "eye diagram",
        &old.eye_diagram,
        &new.eye_diagram,
    );
    push_object0_field(
        changes,
        "parameters",
        "parameters",
        &old.parameters,
        &new.parameters,
    );
    push_object0_field(
        changes,
        "bindings",
        "bindings",
        &old.bindings,
        &new.bindings,
    );
    push_object0_field(
        changes,
        "constraints",
        "constraints",
        &old.constraints,
        &new.constraints,
    );
    if f64_changed(old.esd_max_distance_mm, new.esd_max_distance_mm) {
        push_change(
            changes,
            "changed",
            0,
            "esd max distance".into(),
            Some("esd_max_distance_mm"),
            Some(format!("{:.6}", old.esd_max_distance_mm)),
            Some(format!("{:.6}", new.esd_max_distance_mm)),
        );
    }
    if f64_changed(old.stitch_distance_mm, new.stitch_distance_mm) {
        push_change(
            changes,
            "changed",
            0,
            "stitch distance".into(),
            Some("stitch_distance_mm"),
            Some(format!("{:.6}", old.stitch_distance_mm)),
            Some(format!("{:.6}", new.stitch_distance_mm)),
        );
    }
    if f64_changed(
        old.testpoint_ground_distance_mm,
        new.testpoint_ground_distance_mm,
    ) {
        push_change(
            changes,
            "changed",
            0,
            "test point ground distance".into(),
            Some("testpoint_ground_distance_mm"),
            Some(format!("{:.6}", old.testpoint_ground_distance_mm)),
            Some(format!("{:.6}", new.testpoint_ground_distance_mm)),
        );
    }
    if f64_changed(old.crosstalk_gap_widths, new.crosstalk_gap_widths) {
        push_change(
            changes,
            "changed",
            0,
            "crosstalk gap widths".into(),
            Some("crosstalk_gap_widths"),
            Some(format!("{:.6}", old.crosstalk_gap_widths)),
            Some(format!("{:.6}", new.crosstalk_gap_widths)),
        );
    }
    if f64_changed(old.crosstalk_edge_fraction, new.crosstalk_edge_fraction) {
        push_change(
            changes,
            "changed",
            0,
            "crosstalk edge fraction".into(),
            Some("crosstalk_edge_fraction"),
            Some(format!("{:.6}", old.crosstalk_edge_fraction)),
            Some(format!("{:.6}", new.crosstalk_edge_fraction)),
        );
    }
    push_object0_field(
        changes,
        "rule_regions",
        "rule regions",
        &old.rule_regions,
        &new.rule_regions,
    );
    push_object0_field(
        changes,
        "companion_rules",
        "companion rules",
        &old.companion_rules,
        &new.companion_rules,
    );
    push_object0_field(
        changes,
        "part_links",
        "part links",
        &old.part_links,
        &new.part_links,
    );
    push_object0_field(
        changes,
        "library_table",
        "library table",
        &old.library_table,
        &new.library_table,
    );
    push_object0_field(
        changes,
        "padstacks",
        "padstacks",
        &old.padstacks,
        &new.padstacks,
    );
    push_object0_field(
        changes,
        "machine_profiles",
        "machine profiles",
        &old.machine_profiles,
        &new.machine_profiles,
    );
    push_object0_field(changes, "library", "library", &old.library, &new.library);
    push_object0_field(
        changes,
        "auto_sync",
        "auto sync",
        &old.auto_sync,
        &new.auto_sync,
    );
    push_object0_field(
        changes,
        "board_only",
        "board only",
        &old.board_only,
        &new.board_only,
    );
}

fn diff_board_scalar_fields(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    board_diff_touch_fields(&old.board);
    board_diff_touch_fields(&new.board);
    if f64_changed(old.board.thickness, new.board.thickness) {
        push_change(
            changes,
            "changed",
            0,
            "board thickness".into(),
            Some("thickness"),
            Some(format!("{:.6}", old.board.thickness)),
            Some(format!("{:.6}", new.board.thickness)),
        );
    }
    if f64_changed(old.board.track_width, new.board.track_width) {
        push_change(
            changes,
            "changed",
            0,
            "board track width".into(),
            Some("track_width"),
            Some(format!("{:.6}", old.board.track_width)),
            Some(format!("{:.6}", new.board.track_width)),
        );
    }
    push_object0_field(
        changes,
        "rules",
        "board fab rules",
        &old.board.rules,
        &new.board.rules,
    );
    push_object0_field(
        changes,
        "layer_connection",
        "layer connection",
        &old.board.layer_connection,
        &new.board.layer_connection,
    );
    push_object0_field(
        changes,
        "finish",
        "board finish",
        &old.board.finish,
        &new.board.finish,
    );
    if f64_changed(old.board.er, new.board.er) {
        push_change(
            changes,
            "changed",
            0,
            "board er".into(),
            Some("er"),
            Some(format!("{:.6}", old.board.er)),
            Some(format!("{:.6}", new.board.er)),
        );
    }
    if point_changed(old.board.drill_origin, new.board.drill_origin) {
        push_change(
            changes,
            "changed",
            0,
            "drill origin".into(),
            Some("drill_origin"),
            Some(format!(
                "{:.6},{:.6}",
                old.board.drill_origin.x, old.board.drill_origin.y
            )),
            Some(format!(
                "{:.6},{:.6}",
                new.board.drill_origin.x, new.board.drill_origin.y
            )),
        );
    }
    push_object0_field(
        changes,
        "via_covering_default",
        "via covering default",
        &old.board.via_covering_default,
        &new.board.via_covering_default,
    );
    push_object0_field(
        changes,
        "layer_records",
        "layer records",
        &old.board.layer_records,
        &new.board.layer_records,
    );
    push_object0_field(
        changes,
        "copper_layer_roles",
        "copper layer roles",
        &old.board.copper_layer_roles,
        &new.board.copper_layer_roles,
    );
    push_object0_field(
        changes,
        "via_spans",
        "via spans",
        &old.board.via_spans,
        &new.board.via_spans,
    );
    push_object0_field(
        changes,
        "machining",
        "machining notes",
        &old.board.machining,
        &new.board.machining,
    );
    push_object0_field(
        changes,
        "conformal_coat_keepout",
        "conformal coat keepout",
        &old.board.conformal_coat_keepout,
        &new.board.conformal_coat_keepout,
    );
    push_object0_field(
        changes,
        "pair_rules",
        "pair rules",
        &old.board.pair_rules,
        &new.board.pair_rules,
    );
    push_object0_field(
        changes,
        "diff_pairs",
        "diff pairs",
        &old.board.diff_pairs,
        &new.board.diff_pairs,
    );
    push_object0_field(
        changes,
        "length_groups",
        "length groups",
        &old.board.length_groups,
        &new.board.length_groups,
    );
    push_object0_field(
        changes,
        "rule_areas",
        "rule areas",
        &old.board.rule_areas,
        &new.board.rule_areas,
    );
    push_object0_field(
        changes,
        "layer_shapes",
        "layer shapes",
        &old.board.layer_shapes,
        &new.board.layer_shapes,
    );
    push_object0_field(
        changes,
        "enclosure",
        "enclosure",
        &old.board.enclosure,
        &new.board.enclosure,
    );
    push_object0_field(
        changes,
        "user_layers",
        "user layers",
        &old.board.user_layers,
        &new.board.user_layers,
    );
}

fn diff_rule_maps(changes: &mut Vec<DesignChange>, old: &Project, new: &Project) {
    if old.rule_severity != new.rule_severity {
        push_change(
            changes,
            "changed",
            0,
            "rule severity overrides".into(),
            Some("rule_severity"),
            Some(format!("{} entries", old.rule_severity.len())),
            Some(format!("{} entries", new.rule_severity.len())),
        );
    }
    if old.rule_exclusions != new.rule_exclusions {
        push_change(
            changes,
            "changed",
            0,
            "rule exclusions".into(),
            Some("rule_exclusions"),
            Some(format!("{} codes", old.rule_exclusions.len())),
            Some(format!("{} codes", new.rule_exclusions.len())),
        );
    }
}

/// Compare two validated designs and return every board and schematic delta found.
pub fn project_diff(old: &Project, new: &Project) -> DesignDiff {
    let mut changes = Vec::new();
    diff_components(&mut changes, old, new);
    diff_nets(&mut changes, old, new);
    diff_footprints(&mut changes, old, new);
    diff_tracks(&mut changes, old, new);
    diff_vias(&mut changes, old, new);
    diff_board_collections(&mut changes, old, new);
    diff_board_scalar(&mut changes, old, new);
    diff_board_outline(&mut changes, old, new);
    diff_board_scalar_fields(&mut changes, old, new);
    diff_net_classes(&mut changes, old, new);
    diff_custom_checks(&mut changes, old, new);
    diff_rule_maps(&mut changes, old, new);
    diff_project_scalar_fields(&mut changes, old, new);
    diff_schematic_only(&mut changes, old, new);
    changes.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then(a.object.cmp(&b.object))
            .then(a.summary.cmp(&b.summary))
    });
    DesignDiff { changes }
}

#[cfg(test)]
#[path = "diff_field_audit.rs"]
mod field_audit;

#[cfg(test)]
mod tests {
    use super::field_audit;
    use super::*;
    use pcbcraft_doc::{Component, CustomCheck, Footprint, Net, Pad, Pin, Project};

    fn minimal_project() -> Project {
        let mut p = Project::default();
        p.components.push(Component {
            id: 10,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pins: vec![Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point::default(),
                net: Some(1),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        p.board.footprints.push(Footprint {
            id: 20,
            component: 10,
            position: Point::new(15.0, 15.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: Some(1),
                castellated: None,
                geometry: None,
            }],
            preserved: Default::default(),
        });
        p
    }

    #[test]
    fn moving_one_footprint_and_changing_one_value_yields_exactly_two_changes() {
        let old = minimal_project();
        let mut new = minimal_project();
        new.components[0].value = "2k2".into();
        new.board.footprints[0].position = Point::new(18.0, 15.0);
        let diff = project_diff(&old, &new);
        assert_eq!(diff.changes.len(), 2, "{:?}", diff.changes);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("value"))
        );
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("position"))
        );
    }

    #[test]
    fn identical_projects_yield_empty_diff() {
        let p = minimal_project();
        assert!(project_diff(&p, &p).is_empty());
    }

    #[test]
    fn renamed_net_with_same_id_records_name_change() {
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        new.nets.push(Net {
            id: 1,
            name: "VSS".into(),
            ..Default::default()
        });
        let diff = project_diff(&old, &new);
        assert_eq!(diff.changes.len(), 1);
        assert_eq!(diff.changes[0].field.as_deref(), Some("name"));
    }

    #[test]
    fn repinned_component_pin_records_one_change() {
        let mut old = minimal_project();
        let mut new = minimal_project();
        for net in [(1, "A"), (2, "B")] {
            old.nets.push(Net {
                id: net.0,
                name: net.1.into(),
                ..Default::default()
            });
            new.nets.push(Net {
                id: net.0,
                name: net.1.into(),
                ..Default::default()
            });
        }
        new.components[0].pins[0].net = Some(2);
        let diff = project_diff(&old, &new);
        assert_eq!(diff.changes.len(), 1);
        assert!(diff.changes[0].summary.contains("re-pinned"));
    }

    #[test]
    fn text_and_json_summaries_list_field_changes_in_stable_order() -> Result<(), String> {
        let old = minimal_project();
        let mut new = minimal_project();
        new.components[0].reference = "R9".into();
        new.components[0].value = "2k2".into();
        let diff = project_diff(&old, &new);
        assert_eq!(diff.changes.len(), 2);
        let text = diff.to_text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(
            lines[0].contains("reference: R1 -> R9"),
            "first line must sort before value: {text}"
        );
        assert!(
            lines[1].contains("value: 1k -> 2k2"),
            "second line must follow reference: {text}"
        );
        let json = diff.to_json();
        assert_eq!(json.get("count").and_then(|v| v.as_u64()), Some(2));
        assert_eq!(json.get("truncated").and_then(|v| v.as_bool()), Some(false));
        let changes = json
            .get("changes")
            .and_then(|v| v.as_array())
            .ok_or("changes array")?;
        assert_eq!(changes.len(), 2);
        let fields: Vec<&str> = changes
            .iter()
            .map(|c| {
                c.get("field")
                    .and_then(|v| v.as_str())
                    .ok_or("field string")
            })
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(fields, ["reference", "value"]);
        Ok(())
    }

    #[test]
    fn adding_and_removing_a_net_lists_both_kinds() {
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.nets.push(Net {
            id: 5,
            name: "OLD".into(),
            ..Default::default()
        });
        new.nets.push(Net {
            id: 6,
            name: "NEW".into(),
            ..Default::default()
        });
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.kind == "removed" && c.summary.contains("OLD"))
        );
        assert!(
            diff.changes
                .iter()
                .any(|c| c.kind == "added" && c.summary.contains("NEW"))
        );
    }

    #[test]
    fn track_geometry_net_width_and_layer_each_record_a_change() {
        use pcbcraft_doc::{Layer, Track};
        use std::collections::BTreeSet;
        let mut old = minimal_project();
        let mut new = minimal_project();
        let track = Track {
            id: 40,
            net: 1,
            start: Point::new(1.0, 2.0),
            end: Point::new(3.0, 2.0),
            width: 0.2,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        };
        old.board.tracks.push(track.clone());
        let mut moved = track.clone();
        moved.end = Point::new(5.0, 2.0);
        moved.net = 2;
        moved.width = 0.4;
        moved.layer = Layer::Back;
        new.board.tracks.push(moved);
        for net in [(1, "A"), (2, "B")] {
            old.nets.push(Net {
                id: net.0,
                name: net.1.into(),
                ..Default::default()
            });
            new.nets.push(Net {
                id: net.0,
                name: net.1.into(),
                ..Default::default()
            });
        }
        let diff = project_diff(&old, &new);
        let fields: BTreeSet<_> = diff
            .changes
            .iter()
            .filter_map(|c| c.field.as_deref())
            .collect();
        assert!(fields.contains("segment"));
        assert!(fields.contains("net"));
        assert!(fields.contains("width"));
        assert!(fields.contains("layer"));
    }

    #[test]
    fn via_position_and_net_changes_are_reported() {
        use pcbcraft_doc::{Net, Via};
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.board.vias.push(Via {
            id: 50,
            net: 1,
            position: Point::new(4.0, 4.0),
            diameter: 0.6,
            drill: 0.3,
            preserved: Default::default(),
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
        });
        new.board.vias.push(Via {
            id: 50,
            net: 2,
            position: Point::new(6.0, 4.0),
            diameter: 0.6,
            drill: 0.3,
            preserved: Default::default(),
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
        });
        for net in [(1, "A"), (2, "B")] {
            old.nets.push(Net {
                id: net.0,
                name: net.1.into(),
                ..Default::default()
            });
            new.nets.push(Net {
                id: net.0,
                name: net.1.into(),
                ..Default::default()
            });
        }
        let diff = project_diff(&old, &new);
        assert_eq!(diff.changes.len(), 2);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("position"))
        );
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("net"))
        );
    }

    #[test]
    fn board_clearance_and_size_changes_surface_as_scalar_deltas() {
        let old = minimal_project();
        let mut new = minimal_project();
        new.board.clearance = old.board.clearance + 0.05;
        new.board.width = old.board.width + 1.0;
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("clearance"))
        );
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("width"))
        );
    }

    #[test]
    fn board_size_and_outline_polygon_use_distinct_field_names() {
        let mut old = minimal_project();
        let mut new = minimal_project();
        new.board.width = old.board.width + 1.0;
        let outline = vec![
            Point::new(0.0, 0.0),
            Point::new(50.0, 0.0),
            Point::new(50.0, 30.0),
            Point::new(0.0, 30.0),
        ];
        old.board.outline = Some(outline.clone());
        let mut moved = outline;
        moved[2] = Point::new(55.0, 30.0);
        new.board.outline = Some(moved);
        let diff = project_diff(&old, &new);
        let fields: BTreeSet<_> = diff
            .changes
            .iter()
            .filter_map(|c| c.field.as_deref())
            .collect();
        assert!(fields.contains("width"));
        assert!(fields.contains("outline"));
        assert_eq!(fields.len(), 2);
    }

    #[test]
    fn net_class_and_custom_check_edits_are_listed() {
        use pcbcraft_doc::{CustomCheck, NetClass};
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.net_classes.push(NetClass {
            id: 70,
            name: "fast".into(),
            clearance: 0.15,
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
            backdrill: None,
            pair_width: None,
            pair_gap: None,
            target_impedance: None,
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
            fast: false,
            rise_time: None,
            min_radius: None,
            corner_radius: None,
        });
        new.net_classes.push(NetClass {
            id: 70,
            name: "slow".into(),
            clearance: 0.2,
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
            backdrill: None,
            pair_width: None,
            pair_gap: None,
            target_impedance: None,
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
            fast: false,
            rise_time: None,
            min_radius: None,
            corner_radius: None,
        });
        old.custom_checks.push(CustomCheck {
            id: 80,
            name: "width".into(),
            measure: "track width below".into(),
            limit: 0.1,
            severity: "warning".into(),
        });
        new.custom_checks.push(CustomCheck {
            id: 80,
            name: "width".into(),
            measure: "track width below".into(),
            limit: 0.12,
            severity: "warning".into(),
        });
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.summary.contains("net class") && c.field.as_deref() == Some("name"))
        );
        assert!(diff.changes.iter().any(|c| {
            c.summary.contains("net class") && c.field.as_deref() == Some("clearance")
        }));
        assert!(
            diff.changes
                .iter()
                .any(|c| c.summary.contains("custom check"))
        );
    }

    #[test]
    fn rule_override_maps_and_schematic_adds_are_counted() {
        use pcbcraft_doc::{Graphic, Label, NoConnectFlag, PinRef, Wire};
        let old = minimal_project();
        let mut new = minimal_project();
        new.rule_severity.insert("clearance".into(), "error".into());
        new.rule_exclusions
            .insert("testpoint_coverage".into(), vec![1]);
        new.wires.push(Wire {
            id: 90,
            net: 1,
            from: PinRef {
                component: 10,
                pin: "1".into(),
                unit: None,
            },
            to: PinRef {
                component: 10,
                pin: "1".into(),
                unit: None,
            },
        });
        new.labels.push(Label {
            id: 91,
            kind: "label".into(),
            net: 1,
            position: Point::default(),
            rotation: 0.0,
            text: "LBL".into(),
            style: String::new(),
        });
        new.graphics.push(Graphic {
            id: 92,
            layer: "schematic".into(),
            shape: "line".into(),
            points: vec![Point::default(), Point::new(1.0, 0.0)],
            width: 0.1,
            text: String::new(),
            rotation: 0.0,
            sublayer: String::new(),
            color: String::new(),
        });
        new.no_connects.push(NoConnectFlag {
            id: 93,
            pin: PinRef {
                component: 10,
                pin: "1".into(),
                unit: None,
            },
        });
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("rule_severity"))
        );
        assert!(
            diff.changes
                .iter()
                .any(|c| c.kind == "added" && c.object == 90)
        );
        for id in [91, 92, 93] {
            assert!(
                diff.changes
                    .iter()
                    .any(|c| c.kind == "added" && c.object == id),
                "object {id} must be an add"
            );
        }
    }

    #[test]
    fn footprint_lock_and_pad_net_changes_are_reported() {
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.board.footprints[0].locked = Some(false);
        new.board.footprints[0].locked = Some(true);
        old.nets.push(Net {
            id: 7,
            name: "N7".into(),
            ..Default::default()
        });
        new.nets.push(Net {
            id: 8,
            name: "N8".into(),
            ..Default::default()
        });
        old.board.footprints[0].pads[0].net = Some(7);
        new.board.footprints[0].pads[0].net = Some(8);
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("locked"))
        );
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("pad_net"))
        );
    }

    #[test]
    fn a_zone_edit_is_reported() {
        use pcbcraft_doc::{CopperZone, Layer, Net};
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        new.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        let zone = CopperZone {
            id: 100,
            net: 1,
            layer: Layer::Front,
            outline: vec![
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(10.0, 10.0),
                Point::new(0.0, 0.0),
            ],
            cutouts: vec![],
            filled: true,
            kind: None,
            preserved: Default::default(),
            pour: None,
        };
        old.board.zones.push(zone.clone());
        let mut edited = zone;
        edited.outline[1] = Point::new(12.0, 0.0);
        new.board.zones.push(edited);
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.kind == "changed" && c.object == 100)
        );
    }

    #[test]
    fn an_outline_edit_is_reported() {
        let mut old = minimal_project();
        let mut new = minimal_project();
        let outline = vec![
            Point::new(0.0, 0.0),
            Point::new(50.0, 0.0),
            Point::new(50.0, 30.0),
            Point::new(0.0, 30.0),
        ];
        old.board.outline = Some(outline.clone());
        let mut moved = outline;
        moved[2] = Point::new(55.0, 30.0);
        new.board.outline = Some(moved);
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("outline")
                    && c.summary.contains("board outline"))
        );
    }

    #[test]
    fn a_moved_wire_is_reported() {
        use pcbcraft_doc::DrawnWire;
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.drawn_wires.push(DrawnWire {
            id: 120,
            net: None,
            points: vec![Point::new(1.0, 1.0), Point::new(5.0, 1.0)],
        });
        new.drawn_wires.push(DrawnWire {
            id: 120,
            net: None,
            points: vec![Point::new(1.0, 1.0), Point::new(8.0, 1.0)],
        });
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.kind == "changed" && c.object == 120)
        );
    }

    #[test]
    fn schematic_labels_and_board_holes_use_the_same_generic_partial_diff() {
        use pcbcraft_doc::{Hole, Label};
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.labels.push(Label {
            id: 200,
            kind: "label".into(),
            net: 1,
            position: Point::new(2.0, 2.0),
            rotation: 0.0,
            text: String::new(),
            style: String::new(),
        });
        new.labels.push(Label {
            id: 200,
            kind: "label".into(),
            net: 1,
            position: Point::new(4.0, 2.0),
            rotation: 0.0,
            text: String::new(),
            style: String::new(),
        });
        old.board.holes.push(Hole {
            id: 201,
            position: Point::new(10.0, 10.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        new.board.holes.push(Hole {
            id: 201,
            position: Point::new(12.0, 10.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let diff = project_diff(&old, &new);
        assert_eq!(diff.changes.len(), 2);
        assert!(
            diff.changes
                .iter()
                .any(|c| { c.kind == "changed" && c.object == 200 && c.summary == "label" }),
            "{:?}",
            diff.changes
        );
        assert!(
            diff.changes
                .iter()
                .any(|c| { c.kind == "changed" && c.object == 201 && c.summary == "hole" }),
            "{:?}",
            diff.changes
        );
    }

    #[test]
    fn a_via_size_edit_is_reported() {
        use pcbcraft_doc::{Net, Via};
        let mut old = minimal_project();
        let mut new = minimal_project();
        old.board.vias.push(Via {
            id: 130,
            net: 1,
            position: Point::new(4.0, 4.0),
            diameter: 0.6,
            drill: 0.3,
            preserved: Default::default(),
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
        });
        new.board.vias.push(Via {
            id: 130,
            net: 1,
            position: Point::new(4.0, 4.0),
            diameter: 0.8,
            drill: 0.3,
            preserved: Default::default(),
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
        });
        old.nets.push(Net {
            id: 1,
            name: "A".into(),
            ..Default::default()
        });
        new.nets.push(Net {
            id: 1,
            name: "A".into(),
            ..Default::default()
        });
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.field.as_deref() == Some("diameter"))
        );
    }

    #[test]
    fn every_design_field_is_compared_or_excluded() {
        let base = minimal_project();
        project_diff_touch_fields(&base);
        board_diff_touch_fields(&base.board);
        field_audit::run_field_audit(&base);
    }

    #[test]
    fn an_outline_arc_only_edit_is_reported() {
        let mut old = minimal_project();
        old.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(50.0, 0.0),
            Point::new(50.0, 30.0),
        ]);
        old.board.outline_arcs = vec![None, None, None];
        let mut new = old.clone();
        new.board.outline_arcs[1] = Some(Point::new(55.0, 15.0));
        let diff = project_diff(&old, &new);
        assert_eq!(diff.changes.len(), 1, "{:?}", diff.changes);
        assert_eq!(diff.changes[0].field.as_deref(), Some("outline_arcs"));
    }

    #[test]
    fn a_wire_end_only_edit_is_reported() {
        use pcbcraft_doc::{PinRef, Wire};
        let pin = |number: &str| PinRef {
            component: 10,
            pin: number.into(),
            unit: None,
        };
        let mut old = minimal_project();
        old.wires.push(Wire {
            id: 121,
            net: 1,
            from: pin("1"),
            to: pin("1"),
        });
        let mut new = old.clone();
        new.wires[0].to = pin("2");
        let diff = project_diff(&old, &new);
        assert_eq!(diff.changes.len(), 1, "{:?}", diff.changes);
        assert_eq!(
            (diff.changes[0].kind.as_str(), diff.changes[0].object),
            ("changed", 121)
        );
    }

    #[test]
    fn short_debug_truncates_on_char_boundaries_for_non_ascii_names() {
        let old = minimal_project();
        let mut new = minimal_project();
        new.name = format!("a{}", "\u{03a9}".repeat(100));
        let diff = project_diff(&old, &new);
        let expected = format!("\"a{}...", "\u{03a9}".repeat(59));
        assert!(
            diff.changes
                .iter()
                .any(|c| c.after.as_deref() == Some(expected.as_str()))
        );
    }

    #[test]
    fn custom_check_severity_only_change_is_reported() {
        let mut old = minimal_project();
        let mut new = minimal_project();
        let check = CustomCheck {
            id: 95,
            name: "vias".into(),
            measure: "via count above".into(),
            limit: 3.0,
            severity: "warning".into(),
        };
        old.custom_checks.push(check.clone());
        let mut severe = check;
        severe.severity = "error".into();
        new.custom_checks.push(severe);
        let diff = project_diff(&old, &new);
        assert!(
            diff.changes
                .iter()
                .any(|c| c.summary.contains("custom check"))
        );
    }
}
