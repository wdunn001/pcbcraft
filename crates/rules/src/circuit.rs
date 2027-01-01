//! Checks a placed chip against the application circuit its datasheet asks for.
//!
//! Context: issue #1774. A part record made from a datasheet can carry a
//! [`pcbcraft_library::circuit::Circuit`]. The schematic checks look for each support part and its
//! value; the board checks look at where it sits and how the sense tracks run.
//!
//! # Rules
//! - A finding names the datasheet page it comes from.
//! - A missing required part is an error, a missing recommended one is a note.
//! - A chip whose record has no circuit is never reported.
//!
//! # Dependencies
//! - crates/library/src/circuit.rs (the circuit and its formulas)
//!
//! # Do not
//! - Search by reference designator; a support part is found by what it connects.
use crate::{Finding, FindingMarkers};
use pcbcraft_doc::{Component, Footprint, Id, Project, Track};
use pcbcraft_geom::Point;
use pcbcraft_library::circuit::{Circuit, INPUT_FIELD, Inputs, LayoutRule, POWER_FIELD, Support};
use std::collections::{BTreeMap, BTreeSet};

/// Two track ends closer than this are joined, in mm.
const JOINED: f64 = 1e-3;

struct Fitted<'a> {
    chip: &'a Component,
    circuit: &'a Circuit,
    /// Support parts found on the schematic, by their id in the circuit.
    found: BTreeMap<&'a str, &'a Component>,
}

fn finding(
    project: &Project,
    code: &'static str,
    default: &str,
    message: String,
    objects: Vec<Id>,
) -> Finding {
    Finding {
        code,
        severity: project.rule_severity(code, default),
        message,
        objects,
        hint: None,
        markers: FindingMarkers::default(),
    }
}

/// Input values the person set on the placed chip.
fn typed(chip: &Component) -> Inputs {
    chip.fields
        .iter()
        .filter_map(|f| {
            let id = f.key.strip_prefix(INPUT_FIELD)?;
            Some((id.to_owned(), f.value.trim().parse().ok()?))
        })
        .collect()
}

fn pin_nets(chip: &Component, name: &str) -> BTreeSet<Id> {
    chip.pins
        .iter()
        .filter(|p| p.number == name || p.name.eq_ignore_ascii_case(name))
        .filter_map(|p| p.net)
        .collect()
}

/// The far net when `near` is on `end`, for a two-pin part.
fn other_end(part: &Component, near: &BTreeSet<Id>) -> Option<Id> {
    match part.pins.as_slice() {
        [a, b] => match (a.net?, b.net?) {
            (a, b) if near.contains(&a) && a != b => Some(b),
            (a, b) if near.contains(&b) && a != b => Some(a),
            _ => None,
        },
        _ => None,
    }
}

impl<'a> Fitted<'a> {
    fn all(project: &'a Project) -> Vec<Self> {
        project
            .components
            .iter()
            .filter_map(|chip| {
                let id = chip.part?;
                let record = project.library.parts.iter().find(|p| p.id == id)?;
                Some(Self::one(project, chip, record.circuit.as_ref()?))
            })
            .collect()
    }

    /// Match the circuit's parts to placed ones by the nets they join.
    fn one(project: &'a Project, chip: &'a Component, circuit: &'a Circuit) -> Self {
        let sizes = circuit.sizes(&typed(chip)).unwrap_or_default();
        let mut inside: BTreeMap<&str, Id> = BTreeMap::new();
        let mut found: BTreeMap<&str, &Component> = BTreeMap::new();
        let nets = |end: &str, inside: &BTreeMap<&str, Id>| -> BTreeSet<Id> {
            match end.strip_prefix('#') {
                Some(name) => inside.get(name).copied().into_iter().collect(),
                None => pin_nets(chip, end),
            }
        };
        // Parts of the right value first, so a small bypass capacitor is not taken for the bulk one.
        let order = [true, false].into_iter().flat_map(|exact| {
            circuit
                .parts
                .iter()
                .enumerate()
                .map(move |(i, p)| (exact, i, p))
        });
        for (exact, at, support) in order {
            if found.contains_key(support.id.as_str()) {
                continue;
            }
            let from = nets(&support.from, &inside);
            let to = nets(&support.to, &inside);
            // Start at the end that is known; the other may be a net inside the circuit.
            let (near, far, open) = if from.is_empty() {
                (&to, &from, support.from.strip_prefix('#'))
            } else {
                (&from, &to, support.to.strip_prefix('#'))
            };
            let mut best: Option<(&Component, Id)> = None;
            for part in &project.components {
                if part.id == chip.id
                    || part.kind != support.kind.id().0
                    || found.values().any(|c| c.id == part.id)
                {
                    continue;
                }
                let Some(end) = other_end(part, near) else {
                    continue;
                };
                let fits = far.contains(&end) || (far.is_empty() && open.is_some());
                if !fits {
                    continue;
                }
                let right = sizes.get(at).is_some_and(|s| {
                    support
                        .kind
                        .read(&part.value)
                        .is_some_and(|v| support.fit.holds(v, s.value))
                });
                if right || !exact {
                    best = Some((part, end));
                    break;
                }
            }
            if let Some((part, end)) = best {
                found.insert(&support.id, part);
                if let (true, Some(name)) = (far.is_empty(), open) {
                    inside.insert(name, end);
                }
            }
        }
        Self {
            chip,
            circuit,
            found,
        }
    }

    fn support(&self, id: &str) -> Option<&'a Support> {
        self.circuit.parts.iter().find(|p| p.id == id)
    }
}

fn end_text(end: &str) -> String {
    match end.strip_prefix('#') {
        Some(name) => format!("net {name}"),
        None => format!("pin {end}"),
    }
}

/// Schematic checks: every support part is there, with a value that does.
pub fn circuit_findings(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for fitted in Fitted::all(project) {
        let (chip, circuit) = (fitted.chip, fitted.circuit);
        let sizes = match circuit.sizes(&typed(chip)) {
            Ok(sizes) => sizes,
            Err(why) => {
                out.push(finding(
                    project,
                    "companion_value",
                    "warning",
                    format!("{}: the circuit cannot be sized. {why}", chip.reference),
                    vec![chip.id],
                ));
                continue;
            }
        };
        for (support, size) in circuit.parts.iter().zip(&sizes) {
            let wanted = support.kind.text(size.value);
            let Some(part) = fitted.found.get(support.id.as_str()) else {
                let (must, level) = if support.required {
                    ("needs", "error")
                } else {
                    ("is better with", "info")
                };
                out.push(finding(
                    project,
                    "missing_companion",
                    level,
                    format!(
                        "{} {must} a {} of {wanted} from {} to {} (datasheet page {})",
                        chip.reference,
                        support.label.to_lowercase(),
                        end_text(&support.from),
                        end_text(&support.to),
                        support.page
                    ),
                    vec![chip.id],
                ));
                continue;
            };
            let level = if support.required { "error" } else { "warning" };
            let fitted_value = support.kind.read(&part.value);
            if !fitted_value.is_some_and(|v| support.fit.holds(v, size.value)) {
                out.push(finding(
                    project,
                    "companion_value",
                    level,
                    format!(
                        "{} is {}; the {} of {} works out to {wanted} (datasheet page {})",
                        part.reference,
                        if part.value.is_empty() {
                            "not given a value"
                        } else {
                            &part.value
                        },
                        support.label.to_lowercase(),
                        chip.reference,
                        support.page
                    ),
                    vec![part.id, chip.id],
                ));
            }
            let rating = part
                .fields
                .iter()
                .find(|f| f.key == POWER_FIELD)
                .and_then(|f| {
                    f.value
                        .trim()
                        .trim_end_matches('W')
                        .trim()
                        .parse::<f64>()
                        .ok()
                });
            // The heat follows from the fitted value, not from the one worked out.
            let heat = size
                .power
                .zip(fitted_value)
                .map(|(p, v)| p * v / size.value);
            if let (Some(rating), Some(heat)) = (rating, heat)
                && rating < heat
            {
                out.push(finding(
                    project,
                    "companion_value",
                    level,
                    format!(
                        "{} is rated {rating} W and turns {heat:.2} W to heat at the largest \
                         current (datasheet page {})",
                        part.reference, support.page
                    ),
                    vec![part.id, chip.id],
                ));
            }
        }
    }
    out
}

fn footprint(project: &Project, component: Id) -> Option<&Footprint> {
    project
        .board
        .footprints
        .iter()
        .find(|f| f.component == component)
}

/// The pads of a component on one net, each with its reach from the centre.
fn pads_on(project: &Project, component: &Component, net: Id) -> Vec<(Point, f64)> {
    let Some(placed) = footprint(project, component.id) else {
        return Vec::new();
    };
    placed
        .pads
        .iter()
        .filter(|p| p.net == Some(net))
        .map(|p| (placed.pad_world_position(p), p.bounding_radius()))
        .collect()
}

/// The way from a sense pad to the shunt: its length, and other pads met before the shunt.
struct SenseRun {
    length: Option<f64>,
    shared: BTreeSet<Id>,
}

/// Follow the tracks of `net` from `start`, stopping at the pads of `goal`.
///
/// # Rules
/// - Tracks join at their ends, and a pad is met when a track ends on it.
/// - A pour is not followed; a net with one is left to the person.
fn sense_run(
    project: &Project,
    net: Id,
    chip: &Component,
    (start, start_reach): (Point, f64),
    goal: &Component,
) -> SenseRun {
    let goals = pads_on(project, goal, net);
    let mut others: Vec<(Id, Point, f64)> = Vec::new();
    for placed in &project.board.footprints {
        if placed.component == goal.id {
            continue;
        }
        for pad in placed.pads.iter().filter(|p| p.net == Some(net)) {
            let at = placed.pad_world_position(pad);
            if placed.component != chip.id || at.distance(start) > JOINED {
                others.push((placed.component, at, pad.bounding_radius()));
            }
        }
    }
    let reached = |at: Point| goals.iter().any(|(g, r)| g.distance(at) <= *r);
    let tracks: Vec<&Track> = project
        .board
        .tracks
        .iter()
        .filter(|t| t.net == net)
        .collect();
    let mut best: BTreeMap<usize, f64> = BTreeMap::new();
    let mut open: Vec<(Point, f64)> = vec![(start, 0.0)];
    let mut run = SenseRun {
        length: None,
        shared: BTreeSet::new(),
    };
    while let Some((at, so_far)) = open.pop() {
        for (i, track) in tracks.iter().enumerate() {
            let near = if so_far == 0.0 { start_reach } else { JOINED };
            let far = if track.start.distance(at) <= near {
                track.end
            } else if track.end.distance(at) <= near {
                track.start
            } else {
                continue;
            };
            let length = so_far + track.start.distance(track.end);
            if best.get(&i).is_some_and(|b| *b <= length) {
                continue;
            }
            best.insert(i, length);
            if reached(far) {
                run.length = Some(run.length.map_or(length, |l: f64| l.min(length)));
                continue;
            }
            for (owner, pad, radius) in &others {
                if pad.distance(far) <= *radius {
                    run.shared.insert(*owner);
                }
            }
            open.push((far, length));
        }
    }
    run
}

fn segment_meets(min: Point, max: Point, a: Point, b: Point) -> bool {
    // Clip the segment to the box, one axis at a time.
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (lo, hi, start, step) in [
        (min.x, max.x, a.x, b.x - a.x),
        (min.y, max.y, a.y, b.y - a.y),
    ] {
        if step.abs() < 1e-12 {
            if start < lo || start > hi {
                return false;
            }
            continue;
        }
        let (one, two) = ((lo - start) / step, (hi - start) / step);
        from = from.max(one.min(two));
        to = to.min(one.max(two));
    }
    from <= to
}

fn keep_clear(
    project: &Project,
    chip: &Component,
    min: [f64; 2],
    max: [f64; 2],
    page: u32,
) -> Option<Finding> {
    let placed = footprint(project, chip.id)?;
    let turn = |p: Point| placed.unplace(p);
    let (lo, hi) = (Point::new(min[0], min[1]), Point::new(max[0], max[1]));
    let inside = |p: Point, grow: f64| {
        p.x > lo.x - grow && p.x < hi.x + grow && p.y > lo.y - grow && p.y < hi.y + grow
    };
    let mut objects = Vec::new();
    for track in &project.board.tracks {
        if segment_meets(lo, hi, turn(track.start), turn(track.end)) {
            objects.push(track.id);
        }
    }
    for via in &project.board.vias {
        if inside(turn(via.position), via.diameter / 2.0) {
            objects.push(via.id);
        }
    }
    for other in &project.board.footprints {
        if other.id != placed.id
            && other
                .pads
                .iter()
                .any(|p| inside(turn(other.pad_world_position(p)), p.bounding_radius()))
        {
            objects.push(other.component);
        }
    }
    if objects.is_empty() {
        return None;
    }
    let count = objects.len();
    objects.truncate(32);
    objects.insert(0, chip.id);
    Some(finding(
        project,
        "part_keepout",
        "error",
        format!(
            "{count} tracks, vias or parts are in the area {} must keep clear (datasheet page {page})",
            chip.reference
        ),
        objects,
    ))
}

/// Board checks: support parts sit close, sense tracks are their own and about equally long.
pub fn circuit_board_findings(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for fitted in Fitted::all(project) {
        let chip = fitted.chip;
        for rule in &fitted.circuit.layout {
            match rule {
                LayoutRule::Near {
                    part,
                    pin,
                    max_mm,
                    page,
                } => {
                    let Some(support) = fitted.found.get(part.as_str()) else {
                        continue;
                    };
                    let gap = pin_nets(chip, pin)
                        .into_iter()
                        .flat_map(|net| {
                            let there = pads_on(project, support, net);
                            pads_on(project, chip, net)
                                .into_iter()
                                .flat_map(move |(a, _)| {
                                    there.clone().into_iter().map(move |(b, _)| a.distance(b))
                                })
                        })
                        .fold(f64::INFINITY, f64::min);
                    if gap.is_finite() && gap > max_mm + 1e-9 {
                        out.push(finding(
                            project,
                            "companion_far",
                            "warning",
                            format!(
                                "{} is {gap:.1} mm from {} pin {pin}; keep it within {max_mm} mm \
                                 (datasheet page {page})",
                                support.reference, chip.reference
                            ),
                            vec![support.id, chip.id],
                        ));
                    }
                }
                LayoutRule::Kelvin { part, pins, page }
                | LayoutRule::Matched {
                    part, pins, page, ..
                } => {
                    let (Some(shunt), Some(support)) =
                        (fitted.found.get(part.as_str()), fitted.support(part))
                    else {
                        continue;
                    };
                    let runs: Vec<(Id, SenseRun)> = pins
                        .iter()
                        .filter_map(|pin| {
                            let net = pin_nets(chip, pin).into_iter().next()?;
                            let start = pads_on(project, chip, net).into_iter().next()?;
                            Some((net, sense_run(project, net, chip, start, shunt)))
                        })
                        .collect();
                    if let LayoutRule::Matched { max_mm, .. } = rule {
                        if let [(_, a), (_, b)] = runs.as_slice()
                            && let (Some(a), Some(b)) = (a.length, b.length)
                            && (a - b).abs() > max_mm + 1e-9
                        {
                            out.push(finding(
                                project,
                                "sense_mismatch",
                                "warning",
                                format!(
                                    "The sense tracks from {} to {} differ by {:.2} mm; keep them \
                                     within {max_mm} mm (datasheet page {page})",
                                    chip.reference,
                                    shunt.reference,
                                    (a - b).abs()
                                ),
                                vec![chip.id, shunt.id],
                            ));
                        }
                        continue;
                    }
                    for (net, run) in runs {
                        if run.shared.is_empty() {
                            continue;
                        }
                        let mut objects = vec![chip.id, shunt.id, net];
                        objects.extend(run.shared);
                        out.push(finding(
                            project,
                            "sense_shared",
                            "error",
                            format!(
                                "The sense track of {} on {} also feeds another part before it \
                                 reaches the {} {}; run it straight to that pad (datasheet page {page})",
                                chip.reference,
                                project.net_name(net),
                                support.label.to_lowercase(),
                                shunt.reference
                            ),
                            objects,
                        ));
                    }
                }
                LayoutRule::KeepClear { min, max, page } => {
                    out.extend(keep_clear(project, chip, *min, *max, *page));
                }
            }
        }
    }
    out
}

/// Which support parts of a placed chip are already there: circuit id and component id.
///
/// Why: adding the circuit a second time must not add a second shunt.
pub fn fitted_support(project: &Project, chip: Id) -> Vec<(String, Id)> {
    Fitted::all(project)
        .into_iter()
        .filter(|f| f.chip.id == chip)
        .flat_map(|f| f.found)
        .map(|(id, part)| (id.to_owned(), part.id))
        .collect()
}
