//! Keep routed copper joined to its pads across one edit.
//!
//! # Rules
//! - The pass runs inside the edit's own undo step.
//! - It reads pads before and after, so every command that moves a pad is
//!   covered: move, rotate, mirror, flip, nudge, align, snap, group, dock.
//! - Commands that move objects and follow one another are settled together.
//! - Only the copper that reaches a moved pad changes. Copper whose every end
//!   sits on parts that moved the same way keeps its shape and moves with them.
//! - Locked tracks and vias and curved tracks are never changed; new copper
//!   leads from them to the pad.
//! - A via inside a moved pad moves with it.
//! - A surface pad that changes side gets a via beside it, never in it (the
//!   via may be a rivet), with a short track on the new side. Without a clear
//!   spot the track is left as it was.
//! - New copper never overlaps another net. When no such path exists the track
//!   is left as it was and its id is returned in `unfollowed`.
//! - Copper the command itself changed is left alone.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`Footprint::pad_world_position`)
//! - crates/rules/src/lib.rs (`obstacles`)
//! - crates/engine/src/route/walk.rs (path search)
//!
//! # Do not
//! - Run the pass over a project import or replace; ids may be reused there.

use super::*;
use crate::route::walk::{self, Hull, Space};
use pcbcraft_doc::{Footprint, Layer, Pad, Track, Via};
use pcbcraft_geom::hull::octagon;
use pcbcraft_geom::segment_distance;
use pcbcraft_rules::obstacles;
use std::collections::BTreeMap;

/// Distance under which two track ends are the same point.
const JOIN: f64 = 1e-6;
/// Longest gap, in millimetres, searched around obstacles. A longer one is a
/// reroute, which costs seconds on a full board and is left to the router.
const SEARCH_REACH: f64 = 20.0;
const VIA_DIAMETER: f64 = 0.6;
const VIA_DRILL: f64 = 0.3;
const STUB_WIDTH: f64 = 0.25;
/// Least gap between a new via and a pad, via or board edge.
const VIA_GAP: f64 = 0.1;

/// True for a command that only moves objects, so a run of them is one move.
fn moves_objects(command: &str) -> bool {
    matches!(
        command,
        "footprint.move"
            | "footprint.rotate"
            | "footprint.mirror"
            | "footprint.flip"
            | "footprint.dock_edge"
            | "footprint.set_pad"
            | "component.move"
            | "object.nudge"
            | "object.group_translate"
            | "align.distribute"
            | "object.snap"
    )
}

/// The footprints and copper the next pass compares against.
#[derive(Clone)]
struct Snapshot {
    footprints: Vec<Footprint>,
    tracks: Vec<Track>,
    vias: Vec<Via>,
}

impl Snapshot {
    fn of(p: &Project) -> Self {
        Self {
            footprints: p.board.footprints.clone(),
            tracks: p.board.tracks.clone(),
            vias: p.board.vias.clone(),
        }
    }
}

/// The copper of one batch, watched command by command.
pub(super) struct Follow {
    base: Snapshot,
}

impl Follow {
    pub(super) fn start(p: &Project) -> Self {
        Self {
            base: Snapshot::of(p),
        }
    }

    /// Settle the copper after `command`, unless the next one is part of the
    /// same move. Returns the tracks and vias that could not follow.
    pub(super) fn after(
        &mut self,
        p: &mut Project,
        next: &mut Id,
        command: &str,
        following: Option<&str>,
    ) -> Result<Vec<Id>, Error> {
        if command.starts_with("project.") || command.contains("import") {
            self.base = Snapshot::of(p);
            return Ok(vec![]);
        }
        if following.is_some_and(|after| moves_objects(command) && moves_objects(after)) {
            return Ok(vec![]);
        }
        let left = settle(p, next, &self.base)?;
        if following.is_some() {
            self.base = Snapshot::of(p);
        }
        Ok(left)
    }
}

/// Where a pad is and which way its footprint's axes point.
#[derive(Clone, Copy)]
struct Frame {
    center: Point,
    x: Point,
    y: Point,
}

impl Frame {
    fn of(f: &Footprint, pad: &Pad) -> Self {
        let center = f.pad_world_position(pad);
        let axis = |dx: f64, dy: f64| {
            let mut probe = pad.clone();
            probe.offset = Point::new(pad.offset.x + dx, pad.offset.y + dy);
            let at = f.pad_world_position(&probe);
            Point::new(at.x - center.x, at.y - center.y)
        };
        Self {
            center,
            x: axis(1.0, 0.0),
            y: axis(0.0, 1.0),
        }
    }
}

/// The rigid motion of one pad from `old` to `new`.
#[derive(Clone, Copy)]
struct Motion {
    old: Frame,
    new: Frame,
}

impl Motion {
    fn map(&self, q: Point) -> Point {
        let (dx, dy) = (q.x - self.old.center.x, q.y - self.old.center.y);
        let a = dx * self.old.x.x + dy * self.old.x.y;
        let b = dx * self.old.y.x + dy * self.old.y.y;
        Point::new(
            self.new.center.x + self.new.x.x * a + self.new.y.x * b,
            self.new.center.y + self.new.x.y * a + self.new.y.y * b,
        )
    }

    /// True when both motions carry every point to the same place.
    fn same(&self, other: &Self) -> bool {
        [(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)].iter().all(|(x, y)| {
            let q = Point::new(*x, *y);
            self.map(q).distance(other.map(q)) < 1e-6
        })
    }
}

/// The copper of a pad as placed.
#[derive(Clone)]
struct Shape {
    center: Point,
    radius: f64,
    outline: Option<Vec<Point>>,
    layers: Vec<Layer>,
    net: Option<Id>,
}

impl Shape {
    fn of(p: &Project, f: &Footprint, pad: &Pad) -> Self {
        let outline = pad
            .geometry
            .as_ref()
            .filter(|g| g.shape != "circle")
            .map(|_| {
                pad.outline_points()
                    .into_iter()
                    .map(|point| {
                        let mut probe = pad.clone();
                        probe.offset = point;
                        f.pad_world_position(&probe)
                    })
                    .collect()
            });
        let layers = match pad.geometry.as_ref().map(|g| g.pad_type.as_str()) {
            Some("unplated") => vec![],
            Some("thru_hole") => p.copper_layers(),
            _ => vec![p.face_layer(f.pad_layer(pad))],
        };
        Self {
            center: f.pad_world_position(pad),
            radius: pad.bounding_radius(),
            outline,
            layers,
            net: pad.net,
        }
    }

    /// Distance from `q` to the pad copper; zero inside it.
    fn distance(&self, q: Point) -> f64 {
        let Some(outline) = &self.outline else {
            return (self.center.distance(q) - self.radius).max(0.0);
        };
        let mut inside = false;
        let mut nearest = f64::INFINITY;
        for (i, a) in outline.iter().enumerate() {
            let b = outline[(i + 1) % outline.len()];
            nearest = nearest.min(segment_distance(*a, b, q, q));
            if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
        }
        if inside { 0.0 } else { nearest }
    }

    /// True when copper of `net` on `layer`, `reach` wide about `q`, joins it.
    fn joins(&self, q: Point, net: Id, layer: Layer, reach: f64) -> bool {
        self.net == Some(net) && self.layers.contains(&layer) && self.distance(q) <= reach + 1e-6
    }
}

/// A pad that is not where it was.
struct MovedPad {
    was: Shape,
    now: Shape,
    motion: Motion,
}

/// Every pad, split into those that moved and those that stayed.
fn pads(p: &Project, base: &Snapshot) -> (Vec<MovedPad>, Vec<Shape>) {
    let mut moved = vec![];
    let mut still = vec![];
    for f in &p.board.footprints {
        let Some(old) = base.footprints.iter().find(|o| o.id == f.id) else {
            still.extend(f.pads.iter().map(|pad| Shape::of(p, f, pad)));
            continue;
        };
        for (index, pad) in f.pads.iter().enumerate() {
            let was_pad = old
                .pads
                .get(index)
                .filter(|o| o.number == pad.number)
                .or_else(|| old.pads_numbered(&pad.number).nth(f.pad_ordinal(index)));
            let now = Shape::of(p, f, pad);
            let Some(was_pad) = was_pad else {
                still.push(now);
                continue;
            };
            let was = Shape::of(p, old, was_pad);
            if was.center.distance(now.center) < JOIN && was.layers == now.layers {
                still.push(now);
                continue;
            }
            let motion = Motion {
                old: Frame::of(old, was_pad),
                new: Frame::of(f, pad),
            };
            moved.push(MovedPad { was, now, motion });
        }
    }
    (moved, still)
}

/// A track end or a via that has to reach a new place.
#[derive(Clone, Copy)]
struct Attachment {
    from: Point,
    to: Point,
    net: Id,
    layer: Layer,
    /// The moved pad that left this layer, so a via has to lead to it.
    cross: Option<usize>,
}

/// Copper owed to a track that ran through a pad: where from, how wide, and
/// the track.
type Tap = (Attachment, f64, Id);

/// The work of one pass.
struct Pass<'a> {
    p: &'a mut Project,
    next: &'a mut Id,
    moved: Vec<MovedPad>,
    still: Vec<Shape>,
    /// Straight and curved tracks the command left as they were.
    eligible: BTreeSet<Id>,
    left: Vec<Id>,
}

fn settle(p: &mut Project, next: &mut Id, base: &Snapshot) -> Result<Vec<Id>, Error> {
    if base.footprints == p.board.footprints || (base.tracks.is_empty() && base.vias.is_empty()) {
        return Ok(vec![]);
    }
    let (moved, still) = pads(p, base);
    if moved.is_empty() {
        return Ok(vec![]);
    }
    let eligible = p
        .board
        .tracks
        .iter()
        .filter(|t| base.tracks.iter().any(|b| b == *t))
        .map(|t| t.id)
        .collect();
    let untouched_vias: BTreeSet<Id> = p
        .board
        .vias
        .iter()
        .filter(|v| base.vias.iter().any(|b| b == *v))
        .map(|v| v.id)
        .collect();
    let mut pass = Pass {
        p,
        next,
        moved,
        still,
        eligible,
        left: vec![],
    };
    pass.drop_teardrops();
    pass.move_islands(&untouched_vias);
    let (mut attachments, stubs) = pass.move_vias(&untouched_vias);
    attachments.extend(pass.track_attachments());
    let taps = pass.crossing_taps();
    let (crossing, attachments): (Vec<_>, Vec<_>) =
        attachments.into_iter().partition(|a| a.cross.is_some());
    let mut failed = vec![];
    for a in attachments {
        if !pass.follow(&a)? {
            failed.push(a);
        }
    }
    // A path can be blocked by copper that had not moved yet.
    for a in failed {
        if !pass.follow(&a)? {
            pass.note_left(&a);
        }
    }
    for (a, width) in stubs {
        pass.stub(&a, width)?;
    }
    pass.pass_through()?;
    pass.cross(crossing, taps)?;
    pass.left.sort_unstable();
    pass.left.dedup();
    Ok(pass.left)
}

fn ends(t: &Track) -> [Point; 2] {
    [t.start, t.end]
}

fn octilinear(a: Point, b: Point) -> bool {
    let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    dx < 1e-9 || dy < 1e-9 || (dx - dy).abs() < 1e-9
}

/// The one-bend paths from `a` to `b`, 45 degree bends first.
fn doglegs(a: Point, b: Point) -> Vec<Vec<Point>> {
    if octilinear(a, b) {
        return vec![vec![a, b]];
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let m = dx.abs().min(dy.abs());
    let (sx, sy) = (dx.signum() * m, dy.signum() * m);
    [
        Point::new(a.x + sx, a.y + sy),
        Point::new(b.x - sx, b.y - sy),
        Point::new(b.x, a.y),
        Point::new(a.x, b.y),
    ]
    .into_iter()
    .map(|corner| vec![a, corner, b])
    .collect()
}

impl Pass<'_> {
    /// The motion of the moved pad joined by copper at `q`.
    fn pad_at(&self, q: Point, net: Id, layer: Layer, reach: f64) -> Option<&MovedPad> {
        self.moved
            .iter()
            .filter(|m| m.was.joins(q, net, layer, reach))
            .min_by(|a, b| {
                a.was
                    .center
                    .distance(q)
                    .total_cmp(&b.was.center.distance(q))
            })
    }

    fn on_still_pad(&self, q: Point, net: Id, layer: Layer, reach: f64) -> bool {
        self.still.iter().any(|s| s.joins(q, net, layer, reach))
    }

    fn drop_teardrops(&mut self) {
        let moved = &self.moved;
        self.p.board.zones.retain(|z| {
            !(z.is_generated()
                && moved.iter().any(|m| {
                    m.was.net == Some(z.net)
                        && z.outline
                            .iter()
                            .any(|q| m.was.center.distance(*q) <= m.was.radius + 0.1)
                }))
        });
    }

    /// Copper whose every loose end sits on pads that moved the same way is
    /// carried with them, shape and all.
    fn move_islands(&mut self, untouched_vias: &BTreeSet<Id>) {
        let mut seen: BTreeSet<Id> = BTreeSet::new();
        let seeds: Vec<Id> = self.eligible.iter().copied().collect();
        for seed in seeds {
            if seen.contains(&seed) {
                continue;
            }
            let mut island = vec![seed];
            let mut vias: Vec<Id> = vec![];
            let mut rigid = true;
            let mut motion: Option<Motion> = None;
            seen.insert(seed);
            let mut at = 0;
            while at < island.len() {
                let id = island[at];
                at += 1;
                let Some(t) = self.p.board.tracks.iter().find(|t| t.id == id).cloned() else {
                    continue;
                };
                rigid &= self.eligible.contains(&id) && !self.p.is_locked(id);
                // Running over a pad that stays put ties the island there.
                rigid &= !self.still.iter().any(|s| {
                    s.net == Some(t.net)
                        && s.layers.contains(&t.layer)
                        && segment_distance(t.start, t.end, s.center, s.center)
                            <= s.radius + t.width / 2.0
                });
                for end in ends(&t) {
                    let via = self.p.board.vias.iter().find(|v| {
                        v.net == t.net
                            && v.position.distance(end) <= v.diameter / 2.0
                            && self.p.via_span_layers(v).contains(&t.layer)
                    });
                    if let Some(v) = via
                        && !vias.contains(&v.id)
                    {
                        vias.push(v.id);
                        rigid &= untouched_vias.contains(&v.id) && !self.p.is_locked(v.id);
                    }
                    let layers = via.map_or_else(|| vec![t.layer], |v| self.p.via_span_layers(v));
                    let mut joined = 0;
                    for other in &self.p.board.tracks {
                        let meets = other.id != id
                            && other.net == t.net
                            && layers.contains(&other.layer)
                            && ends(other).iter().any(|e| {
                                e.distance(end) < JOIN
                                    || via
                                        .is_some_and(|v| e.distance(v.position) <= v.diameter / 2.0)
                            });
                        if !meets {
                            continue;
                        }
                        joined += 1;
                        if !seen.contains(&other.id) {
                            seen.insert(other.id);
                            island.push(other.id);
                        }
                    }
                    match self.pad_at(end, t.net, t.layer, t.width / 2.0) {
                        Some(pad) => {
                            // Copper cannot be carried to the other side.
                            rigid &= pad.was.layers == pad.now.layers;
                            match motion {
                                Some(m) => rigid &= m.same(&pad.motion),
                                None => motion = Some(pad.motion),
                            }
                        }
                        None => rigid &= joined > 0,
                    }
                }
            }
            let Some(motion) = motion.filter(|_| rigid) else {
                continue;
            };
            let clean = island.iter().all(|id| {
                self.p.board.tracks.iter().any(|t| {
                    t.id == *id
                        && self.clean(
                            &[motion.map(t.start), motion.map(t.end)],
                            t.net,
                            t.layer,
                            t.width,
                            false,
                        )
                })
            });
            if !clean {
                continue;
            }
            for t in &mut self.p.board.tracks {
                if island.contains(&t.id) {
                    t.start = motion.map(t.start);
                    t.end = motion.map(t.end);
                    t.arc = t.arc.map(|q| motion.map(q));
                    self.eligible.remove(&t.id);
                }
            }
            for v in &mut self.p.board.vias {
                if vias.contains(&v.id) {
                    v.position = motion.map(v.position);
                }
            }
        }
    }

    /// Move the vias that sit in a moved pad. Returns what has to follow them,
    /// and the stubs owed by locked vias, which stay.
    fn move_vias(&mut self, untouched: &BTreeSet<Id>) -> (Vec<Attachment>, Vec<(Attachment, f64)>) {
        let mut attachments = vec![];
        let mut stubs = vec![];
        let vias: Vec<Via> = self
            .p
            .board
            .vias
            .iter()
            .filter(|v| untouched.contains(&v.id))
            .cloned()
            .collect();
        for v in vias {
            let layers = self.p.via_span_layers(&v);
            let found = layers.iter().find_map(|layer| {
                self.pad_at(v.position, v.net, *layer, 0.0).map(|m| {
                    // A via that stays reaches a pad that changed side there.
                    let across = m.now.layers.iter().find(|l| layers.contains(l));
                    let held = self.p.is_locked(v.id) && !m.now.layers.contains(layer);
                    (m.motion, across.filter(|_| held).copied().unwrap_or(*layer))
                })
            });
            let Some((motion, layer)) = found else {
                continue;
            };
            let to = motion.map(v.position);
            if to.distance(v.position) < JOIN {
                continue;
            }
            if self.p.is_locked(v.id) {
                let a = Attachment {
                    from: v.position,
                    to,
                    net: v.net,
                    layer,
                    cross: None,
                };
                stubs.push((a, self.width_on(v.net)));
                continue;
            }
            for layer in layers {
                for t in &self.p.board.tracks {
                    if t.net != v.net || t.layer != layer || !self.eligible.contains(&t.id) {
                        continue;
                    }
                    for end in ends(t) {
                        if end.distance(v.position) <= v.diameter / 2.0 {
                            attachments.push(Attachment {
                                from: end,
                                to,
                                net: v.net,
                                layer,
                                cross: None,
                            });
                        }
                    }
                }
            }
            if let Some(via) = self.p.board.vias.iter_mut().find(|x| x.id == v.id) {
                via.position = to;
            }
        }
        (attachments, stubs)
    }

    fn width_on(&self, net: Id) -> f64 {
        self.p
            .board
            .tracks
            .iter()
            .find(|t| t.net == net)
            .map_or(STUB_WIDTH, |t| t.width)
    }

    fn track_attachments(&self) -> Vec<Attachment> {
        let mut out: Vec<Attachment> = vec![];
        for t in &self.p.board.tracks {
            if !self.eligible.contains(&t.id) {
                continue;
            }
            for end in ends(t) {
                let Some(pad) = self.pad_at(end, t.net, t.layer, t.width / 2.0) else {
                    continue;
                };
                // A pad that stays, or one that now covers this end, still holds it.
                if self.on_still_pad(end, t.net, t.layer, 0.0) {
                    continue;
                }
                let mut to = pad.motion.map(end);
                let mut cross = None;
                if !pad.now.layers.contains(&t.layer) {
                    // A via already in the pad carries the track across;
                    // otherwise one has to be placed beside it.
                    match self.via_in(pad, t.layer) {
                        Some(via) => to = via,
                        None => {
                            to = pad.now.center;
                            cross = self.moved.iter().position(|m| std::ptr::eq(m, pad));
                        }
                    }
                } else if pad.was.layers != pad.now.layers {
                    to = pad.now.center;
                }
                let known = out
                    .iter()
                    .any(|a| a.net == t.net && a.layer == t.layer && a.from.distance(end) < JOIN);
                if (to.distance(end) >= JOIN || cross.is_some()) && !known {
                    out.push(Attachment {
                        from: end,
                        to,
                        net: t.net,
                        layer: t.layer,
                        cross,
                    });
                }
            }
        }
        out
    }

    /// Where a via that sat in the pad is now, when it spans `layer` and the
    /// side the pad went to.
    fn via_in(&self, pad: &MovedPad, layer: Layer) -> Option<Point> {
        let net = pad.was.net?;
        self.p.board.vias.iter().find_map(|v| {
            let span = self.p.via_span_layers(v);
            let across = span.contains(&layer) && pad.now.layers.iter().any(|l| span.contains(l));
            // A via that moved now sits in the pad's new place; a locked one
            // stayed in the old.
            (v.net == net
                && across
                && (pad.now.distance(v.position) < JOIN
                    || (self.p.is_locked(v.id) && pad.was.distance(v.position) < JOIN)))
                .then_some(v.position)
        })
    }

    /// An eligible track of the attachment that still ends at its old place.
    fn track_from(&self, a: &Attachment) -> Option<Track> {
        self.p
            .board
            .tracks
            .iter()
            .find(|t| {
                self.eligible.contains(&t.id)
                    && t.net == a.net
                    && t.layer == a.layer
                    && ends(t).iter().any(|e| e.distance(a.from) < JOIN)
            })
            .cloned()
    }

    fn note_left(&mut self, a: &Attachment) {
        if let Some(t) = self.track_from(a) {
            self.left.push(t.id);
        }
    }

    /// Lead every track at the attachment to its new place. False when one of
    /// them has no path clear of other nets.
    fn follow(&mut self, a: &Attachment) -> Result<bool, Error> {
        for _ in 0..512 {
            let Some(t) = self.track_from(a) else {
                return Ok(true);
            };
            let id = t.id;
            if t.arc.is_some() || self.p.is_locked(t.id) {
                self.eligible.remove(&t.id);
                if !self.stub(a, t.width)? {
                    self.left.push(t.id);
                }
                continue;
            }
            if !self.relay(&t, a)? {
                return Ok(false);
            }
            // A pad that changed side may keep the first piece eligible for
            // another pass; when relay leaves the same segment waiting, stop.
            if self.track_from(a).is_some_and(|u| u.id == id) {
                return Ok(false);
            }
        }
        Ok(false)
    }

    /// The straight run that leaves `a.from` along `first`: its tracks and its
    /// corners, up to the first pad, via, junction or fixed track.
    fn run_from(&self, first: &Track, from: Point) -> (Vec<Id>, Vec<Point>) {
        let far = |t: &Track, near: Point| {
            if t.start.distance(near) < JOIN {
                t.end
            } else {
                t.start
            }
        };
        let mut ids = vec![first.id];
        let mut points = vec![from, far(first, from)];
        while let Some(&tip) = points.last() {
            let net = first.net;
            let reach = first.width / 2.0;
            if self.pad_at(tip, net, first.layer, reach).is_some()
                || self.on_still_pad(tip, net, first.layer, reach)
                || self
                    .p
                    .board
                    .vias
                    .iter()
                    .any(|v| v.net == net && v.position.distance(tip) <= v.diameter / 2.0)
            {
                break;
            }
            let mut beyond = self.p.board.tracks.iter().filter(|t| {
                t.net == net
                    && ids.last() != Some(&t.id)
                    && ends(t).iter().any(|e| e.distance(tip) < JOIN)
            });
            let (Some(t), None) = (beyond.next(), beyond.next()) else {
                break;
            };
            if ids.contains(&t.id)
                || !self.eligible.contains(&t.id)
                || self.p.is_locked(t.id)
                || t.arc.is_some()
                || t.layer != first.layer
                || (t.width - first.width).abs() > 1e-9
            {
                break;
            }
            ids.push(t.id);
            points.push(far(t, tip));
        }
        (ids, points)
    }

    /// Where the far end of a run has to be: its pad's new place when it sits
    /// on a moved pad.
    fn anchor(&self, q: Point, net: Id, layer: Layer, width: f64) -> Point {
        match self.pad_at(q, net, layer, width / 2.0) {
            // A pad that left this layer is reached through its own via, so the
            // run keeps its end here until that is placed.
            Some(pad)
                if pad.now.layers.contains(&layer) && !self.on_still_pad(q, net, layer, 0.0) =>
            {
                if pad.was.layers == pad.now.layers {
                    pad.motion.map(q)
                } else {
                    pad.now.center
                }
            }
            _ => q,
        }
    }

    /// Lay the end of the run again so it reaches `a.to`, replacing as few
    /// pieces as gives a tidy path. False when nothing clear of other nets fits.
    fn relay(&mut self, first: &Track, a: &Attachment) -> Result<bool, Error> {
        let (ids, points) = self.run_from(first, a.from);
        let count = ids.len();
        let width = first.width;
        let mut chosen: Option<(usize, Vec<Point>)> = None;
        // Keep the run no longer in pieces than it was, so repeated nudges do
        // not pile up corners; then allow one more piece, then anything.
        'search: for keep_clear in [true, false] {
            // A path search is costly on a full board and a drag preview runs
            // this every frame, so each rejoin point is searched for once.
            let mut found: Vec<Option<Option<Vec<Point>>>> = vec![None; count];
            for spare in [Some(0), Some(1), None] {
                for i in 1..=count {
                    let Some(&corner) = points.get(i) else {
                        continue;
                    };
                    let anchor = if i == count {
                        self.anchor(corner, a.net, a.layer, width)
                    } else {
                        corner
                    };
                    let beyond = points.get(i + 1).copied();
                    let Some(slot) = found.get_mut(i - 1) else {
                        continue;
                    };
                    // Around obstacles only from the nearest corner or the far
                    // end; the corners between are tried with plain bends.
                    let search = i == 1 || i == count;
                    let path = slot.get_or_insert_with(|| {
                        self.path(
                            anchor, a.to, beyond, a.net, a.layer, width, keep_clear, search,
                        )
                    });
                    let Some(path) = path.clone() else {
                        continue;
                    };
                    let pieces = path.len() - 1 + (count - i);
                    if spare.is_none_or(|extra| pieces <= count + extra) {
                        chosen = Some((i, path));
                        break 'search;
                    }
                }
            }
        }
        let Some((i, path)) = chosen else {
            return Ok(false);
        };
        let replaced = &ids[..i];
        let mut spare: Vec<Id> = replaced.to_vec();
        for id in replaced {
            self.eligible.remove(id);
        }
        // A far pad that changed side still has to find this end.
        let owed = i == count
            && points.get(count).is_some_and(|q| {
                self.pad_at(*q, a.net, a.layer, width / 2.0)
                    .is_some_and(|m| !m.now.layers.contains(&a.layer))
            });
        // `path` runs from the anchor to the new place.
        for (n, segment) in path.windows(2).enumerate() {
            if spare.is_empty() {
                let mut t = first.clone();
                t.id = allocate(self.next)?;
                t.preserved = Default::default();
                (t.start, t.end) = (segment[0], segment[1]);
                if n == 0 && owed {
                    self.eligible.insert(t.id);
                }
                self.p.board.tracks.push(t);
            } else {
                let id = spare.remove(0);
                if n == 0 && owed {
                    self.eligible.insert(id);
                }
                if let Some(t) = self.p.board.tracks.iter_mut().find(|t| t.id == id) {
                    (t.start, t.end) = (segment[0], segment[1]);
                }
            }
        }
        self.p.board.tracks.retain(|t| !spare.contains(&t.id));
        Ok(true)
    }

    /// A path from `anchor` to `to` that stays off other nets and does not turn
    /// back on the copper it continues.
    #[allow(clippy::too_many_arguments)]
    fn path(
        &self,
        anchor: Point,
        to: Point,
        beyond: Option<Point>,
        net: Id,
        layer: Layer,
        width: f64,
        keep_clear: bool,
        search: bool,
    ) -> Option<Vec<Point>> {
        if anchor.distance(to) < JOIN {
            return Some(vec![anchor]);
        }
        let turns_back = |path: &[Point]| {
            let lead: Vec<Point> = beyond.into_iter().chain(path.iter().copied()).collect();
            walk::acute(&lead)
        };
        let best = doglegs(anchor, to)
            .into_iter()
            .map(|path| walk::tidy(&path))
            .filter(|path| self.clean(path, net, layer, width, keep_clear))
            .min_by_key(|path| (turns_back(path), path.len()));
        let settled = best.as_ref().is_some_and(|path| turns_back(path) == 0);
        if !search || settled || anchor.distance(to) > SEARCH_REACH {
            return best;
        }
        let space = self.space(anchor, to, net, layer, width, keep_clear);
        walk::find_path(anchor, to, &space)
            .ok()
            .filter(|path| turns_back(path) == 0)
            .or(best)
    }

    /// What a track of `net` must stay out of. With `keep_clear` it keeps the
    /// board's clearance; without, it only must not touch.
    fn space(
        &self,
        a: Point,
        b: Point,
        net: Id,
        layer: Layer,
        width: f64,
        keep_clear: bool,
    ) -> Space {
        let gap = |o: &pcbcraft_rules::Obstacle| {
            if keep_clear {
                crate::route::required(self.p, layer, net, o)
            } else {
                0.0
            }
        };
        let mut hulls: Vec<Hull> = obstacles(self.p, layer)
            .into_iter()
            .filter(|o| o.net != net || o.net == 0)
            .map(|o| Hull {
                pts: octagon(&o.points, gap(&o) + width / 2.0 + o.radius + 1e-4),
                net: o.net,
            })
            .collect();
        let keep = width / 2.0 + 1e-4;
        for c in &self.p.board.cutouts {
            for pts in crate::route::cutout_hulls(c, keep) {
                hulls.push(Hull { pts, net: 0 });
            }
        }
        // An end already inside other copper is a matter of placement; a path
        // that could not start there would leave the track behind.
        hulls.retain(|h| {
            ![a, b]
                .iter()
                .any(|q| pcbcraft_geom::hull::strictly_inside(&h.pts, *q, 1e-6))
        });
        let (min, max) = crate::route::bounds(self.p);
        let edge = width / 2.0;
        Space {
            hulls,
            lo: Point::new(
                (min.x + edge).min(a.x).min(b.x),
                (min.y + edge).min(a.y).min(b.y),
            ),
            hi: Point::new(
                (max.x - edge).max(a.x).max(b.x),
                (max.y - edge).max(a.y).max(b.y),
            ),
        }
    }

    fn clean(&self, path: &[Point], net: Id, layer: Layer, width: f64, keep_clear: bool) -> bool {
        let (Some(&a), Some(&b)) = (path.first(), path.last()) else {
            return true;
        };
        walk::path_ok(path, &self.space(a, b, net, layer, width, keep_clear))
    }

    /// Add copper from a fixed point to the pad. False when nothing fits.
    fn stub(&mut self, a: &Attachment, width: f64) -> Result<bool, Error> {
        let path = self
            .path(a.from, a.to, None, a.net, a.layer, width, true, true)
            .or_else(|| self.path(a.from, a.to, None, a.net, a.layer, width, false, true));
        let Some(path) = path else {
            return Ok(false);
        };
        for segment in path.windows(2) {
            self.p.board.tracks.push(Track {
                id: allocate(self.next)?,
                net: a.net,
                start: segment[0],
                end: segment[1],
                width,
                layer: a.layer,
                arc: None,
                preserved: Default::default(),
            });
        }
        Ok(true)
    }

    /// A track that runs through the pad's old place on `layer` without ending
    /// there, and the point of it nearest the pad.
    fn through(&self, m: &MovedPad, layer: Layer) -> Option<Tap> {
        let net = m.was.net?;
        let t = self
            .p
            .board
            .tracks
            .iter()
            .filter(|t| self.eligible.contains(&t.id) && t.net == net && t.layer == layer)
            .find(|t| {
                t.arc.is_none()
                    && ends(t).iter().all(|e| m.was.distance(*e) > t.width / 2.0)
                    && segment_distance(t.start, t.end, m.was.center, m.was.center)
                        <= t.width / 2.0 + m.was.radius / 2.0
            })?;
        let (dx, dy) = (t.end.x - t.start.x, t.end.y - t.start.y);
        let along = ((m.was.center.x - t.start.x) * dx + (m.was.center.y - t.start.y) * dy)
            / (dx * dx + dy * dy).max(1e-12);
        let along = along.clamp(0.0, 1.0);
        let a = Attachment {
            from: Point::new(t.start.x + dx * along, t.start.y + dy * along),
            to: m.now.center,
            net,
            layer,
            cross: None,
        };
        Some((a, t.width, t.id))
    }

    /// A track that ran through a pad stays, and a stub leads from where the
    /// pad was to where it is now.
    fn pass_through(&mut self) -> Result<(), Error> {
        let mut owed = vec![];
        for m in &self.moved {
            for layer in &m.was.layers {
                if m.now.layers.contains(layer) {
                    owed.extend(self.through(m, *layer));
                }
            }
        }
        for (a, width, id) in owed {
            if !self.stub(&a, width)? {
                self.left.push(id);
            }
        }
        Ok(())
    }

    /// The tracks that ran through a pad which then left their layer.
    fn crossing_taps(&self) -> Vec<(usize, Tap)> {
        let mut out = vec![];
        for (i, m) in self.moved.iter().enumerate() {
            for layer in &m.was.layers {
                if !m.now.layers.contains(layer) && self.via_in(m, *layer).is_none() {
                    out.extend(self.through(m, *layer).map(|tap| (i, tap)));
                }
            }
        }
        out
    }

    /// Lead the copper of each pad that changed side to a via beside it.
    fn cross(&mut self, crossing: Vec<Attachment>, taps: Vec<(usize, Tap)>) -> Result<(), Error> {
        let mut pads: BTreeMap<usize, (Vec<Attachment>, Vec<Tap>)> = BTreeMap::new();
        for a in crossing {
            if let Some(i) = a.cross {
                pads.entry(i).or_default().0.push(a);
            }
        }
        for (i, tap) in taps {
            pads.entry(i).or_default().1.push(tap);
        }
        for (i, (attachments, taps)) in pads {
            if !self.via_beside(i, &attachments, &taps)? {
                for a in &attachments {
                    self.note_left(a);
                }
                self.left.extend(taps.iter().map(|(_, _, id)| *id));
            }
        }
        Ok(())
    }

    /// Places for a via around a pad, the nearest ring first and in each ring
    /// the side facing `toward`.
    fn spots(pad: &Shape, diameter: f64, gap: f64, toward: Point) -> Vec<Point> {
        let near = pad.radius + diameter / 2.0 + gap + 1e-3;
        let d = std::f64::consts::FRAC_1_SQRT_2;
        let mut out = vec![];
        for extra in [0.0, 0.4, 0.8, 1.6] {
            let r = near + extra;
            let mut ring: Vec<Point> = [
                (1.0, 0.0),
                (0.0, 1.0),
                (-1.0, 0.0),
                (0.0, -1.0),
                (d, d),
                (-d, d),
                (-d, -d),
                (d, -d),
            ]
            .iter()
            .map(|(x, y)| Point::new(pad.center.x + x * r, pad.center.y + y * r))
            .collect();
            ring.sort_by(|a, b| a.distance(toward).total_cmp(&b.distance(toward)));
            out.extend(ring);
        }
        out
    }

    /// True when a via of `net` at `at` keeps off every pad, via, hole, mark
    /// and the board edge, and off the copper of other nets on every layer.
    /// Poured zones are computed on demand from the current board geometry.
    fn via_fits(&self, at: Point, net: Id, diameter: f64) -> bool {
        let r = diameter / 2.0;
        let gap = self.p.board.clearance.max(VIA_GAP);
        let d = std::f64::consts::FRAC_1_SQRT_2;
        let edge = r + gap;
        let inside = [
            (1.0, 0.0),
            (0.0, 1.0),
            (-1.0, 0.0),
            (0.0, -1.0),
            (d, d),
            (-d, d),
            (-d, -d),
            (d, -d),
        ]
        .iter()
        .all(|(x, y)| {
            self.p
                .board_contains(Point::new(at.x + x * edge, at.y + y * edge))
        });
        let board = &self.p.board;
        let off_pads = board.footprints.iter().all(|f| {
            f.pads
                .iter()
                .all(|pad| Shape::of(self.p, f, pad).distance(at) >= r + gap)
        });
        let off_vias = board
            .vias
            .iter()
            .all(|v| v.position.distance(at) >= r + v.diameter / 2.0 + gap);
        let off_marks = board.cutouts.iter().all(|c| c.edge_distance(at) >= r + gap)
            && board
                .fiducials
                .iter()
                .all(|m| m.position.distance(at) >= r + m.diameter / 2.0 + gap);
        inside
            && off_pads
            && off_vias
            && off_marks
            && self.p.copper_layers().into_iter().all(|layer| {
                obstacles(self.p, layer)
                    .into_iter()
                    .filter(|o| o.net != net || o.net == 0)
                    .filter(|o| !board.zones.iter().any(|z| z.id == o.id))
                    .all(|o| {
                        let grow = crate::route::required(self.p, layer, net, &o) + r + o.radius;
                        !pcbcraft_geom::hull::strictly_inside(&octagon(&o.points, grow), at, 1e-6)
                    })
            })
    }

    /// Place a via beside the pad, join it to the pad on the pad's side and
    /// lead the copper to it. False, with nothing changed, when no spot works.
    fn via_beside(
        &mut self,
        i: usize,
        attachments: &[Attachment],
        taps: &[Tap],
    ) -> Result<bool, Error> {
        let Some(pad) = self.moved.get(i).map(|m| m.now.clone()) else {
            return Ok(false);
        };
        let (Some(net), Some(&layer)) = (pad.net, pad.layers.first()) else {
            return Ok(false);
        };
        let toward = attachments
            .first()
            .map(|a| a.from)
            .or_else(|| taps.first().map(|t| t.0.from))
            .unwrap_or(pad.center);
        let width = attachments
            .first()
            .and_then(|a| self.track_from(a))
            .map(|t| t.width)
            .or_else(|| taps.first().map(|t| t.1))
            .unwrap_or(STUB_WIDTH);
        let class = self.p.net_class(net);
        let diameter = class.and_then(|c| c.via_diameter).unwrap_or(VIA_DIAMETER);
        let drill = class.and_then(|c| c.via_drill).unwrap_or(VIA_DRILL);
        let gap = self.p.board.clearance.max(VIA_GAP);
        for spot in Self::spots(&pad, diameter, gap, toward) {
            if !self.via_fits(spot, net, diameter) {
                continue;
            }
            // A short track only: one that has to wander is no spot.
            let Some(lead) = self
                .path(spot, pad.center, None, net, layer, width, true, true)
                .filter(|path| {
                    let length: f64 = path.windows(2).map(|s| s[0].distance(s[1])).sum();
                    length <= spot.distance(pad.center) * 1.5
                })
            else {
                continue;
            };
            let saved = (
                self.p.board.tracks.clone(),
                self.p.board.vias.clone(),
                self.eligible.clone(),
                self.left.len(),
                *self.next,
            );
            let via = allocate(self.next)?;
            self.p.board.vias.push(Via {
                id: via,
                net,
                position: spot,
                diameter,
                drill,
                preserved: Default::default(),
                from_layer: None,
                to_layer: None,
                covering: None,
                covering_bottom: None,
                backdrill: None,
            });
            for segment in lead.windows(2) {
                self.p.board.tracks.push(Track {
                    id: allocate(self.next)?,
                    net,
                    start: segment[0],
                    end: segment[1],
                    width,
                    layer,
                    arc: None,
                    preserved: Default::default(),
                });
            }
            let mut joined = !pcbcraft_doc::keepout_hits(self.p)
                .is_ok_and(|hits| hits.iter().any(|h| h.object >= via));
            for a in attachments {
                let to_spot = Attachment { to: spot, ..*a };
                joined = joined && self.follow(&to_spot)?;
            }
            for (a, width, _) in taps {
                let to_spot = Attachment { to: spot, ..*a };
                joined = joined && self.stub(&to_spot, *width)?;
            }
            if joined && self.left.len() == saved.3 {
                return Ok(true);
            }
            (self.p.board.tracks, self.p.board.vias, self.eligible) = (saved.0, saved.1, saved.2);
            self.left.truncate(saved.3);
            *self.next = saved.4;
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ids in the sample design.
    const J1: Id = 10;
    const R1: Id = 11;
    const D1: Id = 12;

    fn missing() -> Error {
        Error::Invalid("missing".into())
    }

    fn run(s: &mut Session, id: &str, params: Value) -> Result<Value, Error> {
        Ok(s.execute(id, params, None)?["result"].clone())
    }

    fn id_of(v: &Value) -> Result<Id, Error> {
        v["id"].as_u64().ok_or_else(missing)
    }

    fn route(s: &mut Session, from: (Id, &str), to: (Id, &str)) -> Result<(), Error> {
        run(
            s,
            "track.route",
            json!({"from":{"footprint":from.0,"pad":from.1},
                   "to":{"footprint":to.0,"pad":to.1},"mode":"octilinear"}),
        )?;
        Ok(())
    }

    fn pad(s: &Session, footprint: Id, number: &str) -> Result<Point, Error> {
        s.project
            .board
            .footprints
            .iter()
            .find(|f| f.id == footprint)
            .and_then(|f| f.pad_position(number))
            .ok_or_else(missing)
    }

    fn net(s: &Session, name: &str) -> Result<Id, Error> {
        s.project
            .nets
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.id)
            .ok_or_else(missing)
    }

    /// Nets the checks still see as not joined by copper.
    fn open_nets(s: &Session) -> Vec<Id> {
        s.checks()["airwires"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["net"].as_u64())
            .collect()
    }

    /// Error findings that name a track.
    fn track_errors(s: &Session) -> Vec<String> {
        let tracks: BTreeSet<Id> = s.project.board.tracks.iter().map(|t| t.id).collect();
        s.checks()["drc"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| {
                f["severity"] == "error"
                    && f["objects"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|id| id.as_u64().is_some_and(|id| tracks.contains(&id)))
            })
            .map(ToString::to_string)
            .collect()
    }

    fn of_net(s: &Session, net: Id) -> Vec<Track> {
        s.project
            .board
            .tracks
            .iter()
            .filter(|t| t.net == net)
            .cloned()
            .collect()
    }

    fn move_j1(s: &mut Session) -> Result<Value, Error> {
        run(
            s,
            "footprint.move",
            json!({"id":J1,"position":{"x":11.5,"y":29.5}}),
        )
    }

    /// The sample with VCC, LED and GND routed.
    fn routed() -> Result<Session, Error> {
        let mut s = Session::sample()?;
        route(&mut s, (J1, "1"), (R1, "1"))?;
        route(&mut s, (R1, "2"), (D1, "1"))?;
        route(&mut s, (J1, "2"), (D1, "2"))?;
        Ok(s)
    }

    #[test]
    fn moving_the_sample_connector_keeps_its_tracks_on_its_pads() -> Result<(), Error> {
        let mut s = routed()?;
        let led = net(&s, "LED")?;
        assert!(open_nets(&s).is_empty());
        let was = s.project.board.clone();
        let led_copper = of_net(&s, led);
        let result = move_j1(&mut s)?;
        assert!(result.get("unfollowed").is_none(), "{result}");
        assert!(open_nets(&s).is_empty(), "{:?}", s.project.board.tracks);
        assert!(track_errors(&s).is_empty(), "{:?}", track_errors(&s));
        for (number, name) in [("1", "VCC"), ("2", "GND")] {
            let at = pad(&s, J1, number)?;
            let tracks = of_net(&s, net(&s, name)?);
            assert!(
                tracks
                    .iter()
                    .any(|t| ends(t).iter().any(|e| e.distance(at) < JOIN)),
                "{name}: {tracks:?}"
            );
            assert!(
                tracks.iter().all(|t| octilinear(t.start, t.end)),
                "{name}: {tracks:?}"
            );
        }
        assert_eq!(of_net(&s, led), led_copper, "copper of other parts stays");
        s.undo()?;
        assert_eq!(s.project.board, was, "one undo puts everything back");
        Ok(())
    }

    #[test]
    fn every_way_of_moving_a_footprint_keeps_its_track_on_the_pad() -> Result<(), Error> {
        for command in [
            "footprint.move",
            "footprint.rotate",
            "footprint.mirror",
            "footprint.flip",
            "footprint.dock_edge",
            "footprint.set_pad",
            "object.nudge",
            "object.group_translate",
            "align.distribute",
            "object.snap",
        ] {
            let mut s = Session::sample()?;
            route(&mut s, (J1, "1"), (R1, "1"))?;
            let vcc = net(&s, "VCC")?;
            let params = match command {
                "footprint.move" => json!({"id":J1,"position":{"x":11.5,"y":29.5}}),
                "footprint.rotate" => json!({"id":J1,"degrees":90.0}),
                "footprint.mirror" => json!({"id":J1,"axis":"horizontal"}),
                "footprint.flip" => json!({"id":J1}),
                "footprint.dock_edge" => json!({"id":J1,"edge":"left"}),
                "footprint.set_pad" => json!({"id":J1,"pad":"1","offset":{"x":-2.5,"y":3.0}}),
                "object.nudge" => json!({"id":J1,"dx":0.0,"dy":5.0}),
                "object.group_translate" => {
                    let group = run(&mut s, "object.group", json!({"members":[J1, D1]}))?;
                    json!({"id":id_of(&group)?,"delta":{"x":3.0,"y":4.0}})
                }
                "align.distribute" => json!({"ids":[J1, R1],"mode":"top"}),
                _ => json!({"ids":[J1],"grid":7.0}),
            };
            let was = s.project.board.clone();
            let from = pad(&s, J1, "1")?;
            run(&mut s, command, params)?;
            assert_ne!(pad(&s, J1, "1")?, from, "{command} should move the pad");
            assert!(
                !open_nets(&s).contains(&vcc),
                "{command}: {:?}",
                s.project.board.tracks
            );
            let to = pad(&s, J1, "1")?;
            assert!(
                of_net(&s, vcc)
                    .iter()
                    .any(|t| ends(t).iter().any(|e| e.distance(to) < JOIN)),
                "{command}: no track ends on the pad: {:?}",
                s.project.board.tracks
            );
            assert!(
                track_errors(&s).is_empty(),
                "{command}: {:?}",
                track_errors(&s)
            );
            s.undo()?;
            assert_eq!(s.project.board, was, "{command} undo");
        }
        Ok(())
    }

    #[test]
    fn repeated_nudges_do_not_pile_up_corners() -> Result<(), Error> {
        let mut s = Session::sample()?;
        route(&mut s, (J1, "1"), (R1, "1"))?;
        let vcc = net(&s, "VCC")?;
        let pieces = s.project.board.tracks.len();
        for _ in 0..8 {
            run(&mut s, "object.nudge", json!({"id":J1,"dx":0.1,"dy":0.1}))?;
        }
        assert!(!open_nets(&s).contains(&vcc));
        assert!(
            s.project.board.tracks.len() <= pieces + 1,
            "{:?}",
            s.project.board.tracks
        );
        Ok(())
    }

    #[test]
    fn copper_between_two_parts_moved_together_keeps_its_shape() -> Result<(), Error> {
        let mut s = Session::sample()?;
        route(&mut s, (J1, "1"), (R1, "1"))?;
        let was = s.project.board.tracks.clone();
        s.batch(
            &[J1, R1].map(|id| Command {
                command: "object.nudge".into(),
                params: json!({"id":id,"dx":3.0,"dy":4.0}),
            }),
            None,
        )?;
        let shift = |q: Point| Point::new(q.x + 3.0, q.y + 4.0);
        assert_eq!(s.project.board.tracks.len(), was.len());
        for (now, old) in s.project.board.tracks.iter().zip(&was) {
            assert!(now.start.distance(shift(old.start)) < JOIN, "{now:?}");
            assert!(now.end.distance(shift(old.end)) < JOIN, "{now:?}");
        }
        Ok(())
    }

    #[test]
    fn a_dry_run_shows_the_copper_the_move_would_change() -> Result<(), Error> {
        let mut s = routed()?;
        let moves = [Command {
            command: "footprint.move".into(),
            params: json!({"id":J1,"position":{"x":11.5,"y":29.5}}),
        }];
        let previewed = s.dry_run(&moves, None)?.summary;
        assert!(
            previewed
                .added
                .iter()
                .chain(&previewed.removed)
                .chain(&previewed.moved)
                .chain(&previewed.changed)
                .any(|(kind, _)| kind == "track"),
            "{previewed:?}"
        );
        let shown = s.preview(&moves)?.board.tracks;
        s.batch(&moves, None)?;
        assert_eq!(s.project.board.tracks, shown);
        Ok(())
    }

    #[test]
    fn parts_turned_about_one_point_share_one_motion() {
        // Two pads far apart, both turned a quarter turn about the origin.
        let turned = |x: f64, y: f64| Motion {
            old: Frame {
                center: Point::new(x, y),
                x: Point::new(1.0, 0.0),
                y: Point::new(0.0, 1.0),
            },
            new: Frame {
                center: Point::new(-y, x),
                x: Point::new(0.0, 1.0),
                y: Point::new(-1.0, 0.0),
            },
        };
        assert!(turned(3.0, 4.0).same(&turned(20.0, -7.0)));
        // Each turned about its own centre is not one motion.
        let mut spun = turned(20.0, -7.0);
        spun.new.center = spun.old.center;
        assert!(!turned(3.0, 4.0).same(&spun));
    }

    #[test]
    fn a_curved_track_is_kept_and_led_to_the_pad() -> Result<(), Error> {
        let mut s = Session::sample()?;
        let vcc = net(&s, "VCC")?;
        let at = pad(&s, J1, "1")?;
        run(
            &mut s,
            "track.add_arc",
            json!({"net":vcc,"start":at,"mid":{"x":at.x + 2.0,"y":at.y - 1.0},
                   "end":{"x":at.x + 4.0,"y":at.y}}),
        )?;
        let was = s.project.board.tracks.clone();
        move_j1(&mut s)?;
        assert!(was.iter().all(|t| s.project.board.tracks.contains(t)));
        let to = pad(&s, J1, "1")?;
        assert!(
            of_net(&s, vcc)
                .iter()
                .any(|t| ends(t).iter().any(|e| e.distance(to) < JOIN)),
            "{:?}",
            s.project.board.tracks
        );
        Ok(())
    }

    #[test]
    fn a_locked_track_is_kept_and_led_to_the_pad() -> Result<(), Error> {
        let mut s = Session::sample()?;
        route(&mut s, (J1, "1"), (R1, "1"))?;
        let ids: Vec<Id> = s.project.board.tracks.iter().map(|t| t.id).collect();
        for id in &ids {
            run(&mut s, "object.set_locked", json!({"id":id,"locked":true}))?;
        }
        let was = s.project.board.tracks.clone();
        move_j1(&mut s)?;
        assert!(was.iter().all(|t| s.project.board.tracks.contains(t)));
        let vcc = net(&s, "VCC")?;
        assert!(
            !open_nets(&s).contains(&vcc),
            "{:?}",
            s.project.board.tracks
        );
        Ok(())
    }

    #[test]
    fn a_via_in_a_pad_moves_with_it() -> Result<(), Error> {
        let mut s = Session::sample()?;
        let vcc = net(&s, "VCC")?;
        let at = pad(&s, J1, "1")?;
        let via = id_of(&run(
            &mut s,
            "via.place",
            json!({"net":vcc,"position":at,"diameter":0.6,"drill":0.3}),
        )?)?;
        run(
            &mut s,
            "track.add",
            json!({"net":vcc,"start":at,"end":{"x":at.x,"y":8.0},"layer":"B.Cu"}),
        )?;
        move_j1(&mut s)?;
        let to = pad(&s, J1, "1")?;
        let moved = s.project.board.vias.iter().find(|v| v.id == via);
        assert!(moved.is_some_and(|v| v.position.distance(to) < JOIN));
        assert!(
            of_net(&s, vcc)
                .iter()
                .any(|t| ends(t).iter().any(|e| e.distance(to) < JOIN))
        );
        Ok(())
    }

    #[test]
    fn a_pad_that_changes_side_gets_its_via_beside_it() -> Result<(), Error> {
        let mut s = Session::sample()?;
        route(&mut s, (J1, "1"), (R1, "1"))?;
        let vcc = net(&s, "VCC")?;
        let was = s.project.board.clone();
        run(&mut s, "footprint.flip", json!({"id":J1}))?;
        let at = pad(&s, J1, "1")?;
        let via = s.project.board.vias.first().ok_or_else(missing)?.clone();
        for f in &s.project.board.footprints {
            for p in &f.pads {
                assert!(
                    f.pad_world_position(p).distance(via.position)
                        >= p.bounding_radius() + via.diameter / 2.0,
                    "{via:?} is on a pad"
                );
            }
        }
        let touches = |layer: Layer, point: Point| {
            of_net(&s, vcc)
                .iter()
                .any(|t| t.layer == layer && ends(t).iter().any(|e| e.distance(point) < JOIN))
        };
        assert!(touches(Layer::Front, via.position), "old side to the via");
        assert!(touches(Layer::Back, via.position), "via to the new side");
        assert!(touches(Layer::Back, at), "new side to the pad");
        assert!(!open_nets(&s).contains(&vcc));
        assert!(track_errors(&s).is_empty(), "{:?}", track_errors(&s));
        s.undo()?;
        assert_eq!(s.project.board, was);
        Ok(())
    }

    #[test]
    fn both_ends_changing_side_each_get_a_via_beside_the_pad() -> Result<(), Error> {
        let mut s = Session::sample()?;
        route(&mut s, (J1, "1"), (R1, "1"))?;
        let vcc = net(&s, "VCC")?;
        s.batch(
            &[J1, R1].map(|id| Command {
                command: "footprint.flip".into(),
                params: json!({"id":id}),
            }),
            None,
        )?;
        assert_eq!(s.project.board.vias.len(), 2, "{:?}", s.project.board.vias);
        assert!(
            !open_nets(&s).contains(&vcc),
            "{:?}",
            s.project.board.tracks
        );
        Ok(())
    }

    #[test]
    fn with_no_clear_spot_for_a_via_the_connection_is_left_unrouted() -> Result<(), Error> {
        let mut s = Session::sample()?;
        route(&mut s, (J1, "1"), (R1, "1"))?;
        let led = net(&s, "LED")?;
        // Another net's copper under the whole neighbourhood of the pad.
        let at = pad(&s, J1, "1")?;
        let mut cover = s.project.board.tracks.first().ok_or_else(missing)?.clone();
        cover.id = 9000;
        cover.net = led;
        cover.layer = Layer::Back;
        cover.width = 12.0;
        cover.start = Point::new(at.x - 6.0, at.y);
        cover.end = Point::new(at.x + 6.0, at.y);
        s.project.board.tracks.push(cover);
        let was = s.project.board.tracks.clone();
        let result = run(&mut s, "footprint.flip", json!({"id":J1}))?;
        assert!(
            s.project.board.vias.is_empty(),
            "{:?}",
            s.project.board.vias
        );
        assert_eq!(s.project.board.tracks, was);
        assert!(
            result["unfollowed"]
                .as_array()
                .is_some_and(|a| !a.is_empty()),
            "{result}"
        );
        Ok(())
    }

    #[test]
    fn a_track_with_no_clear_path_is_left_rather_than_shorted() -> Result<(), Error> {
        let mut s = Session::sample()?;
        route(&mut s, (J1, "1"), (R1, "1"))?;
        let led = net(&s, "LED")?;
        // Copper of another net from one board edge to the other.
        run(
            &mut s,
            "track.add",
            json!({"net":led,"start":{"x":0.2,"y":25.0},"end":{"x":59.8,"y":25.0}}),
        )?;
        let was = s.project.board.tracks.clone();
        let result = move_j1(&mut s)?;
        assert_eq!(s.project.board.tracks, was);
        let vcc = net(&s, "VCC")?;
        assert!(open_nets(&s).contains(&vcc), "the net is shown as open");
        assert!(
            result["unfollowed"]
                .as_array()
                .is_some_and(|a| !a.is_empty()),
            "{result}"
        );
        Ok(())
    }

    #[test]
    fn more_than_one_batch_of_moves_settles_copper_like_one_preview() -> Result<(), Error> {
        let mut s = routed()?;
        for i in 0..130 {
            run(
                &mut s,
                "pad.add",
                json!({"shape":"circle","width":0.5,
                       "position":{"x":2.0 + f64::from(i % 26) * 2.0,
                                  "y":2.0 + f64::from(i / 26) * 2.0}}),
            )?;
        }
        let ids: Vec<Id> = s.project.board.footprints.iter().map(|f| f.id).collect();
        assert!(ids.len() > 128, "{}", ids.len());
        let commands: Vec<Command> = ids
            .iter()
            .map(|id| Command {
                command: "object.nudge".into(),
                params: json!({"id":id,"dx":0.0,"dy":1.0}),
            })
            .collect();
        let previewed = s.preview(&commands)?.board.tracks.clone();
        let before_moves = s.project.board.clone();
        for chunk in commands.chunks(128) {
            s.batch(chunk, None)?;
        }
        s.squash_last_undo(commands.len().div_ceil(128));
        assert_eq!(s.project.board.tracks, previewed);
        let vcc = net(&s, "VCC")?;
        let at = pad(&s, J1, "1")?;
        assert!(
            of_net(&s, vcc)
                .iter()
                .any(|t| ends(t).iter().any(|e| e.distance(at) < JOIN)),
            "VCC still reaches J1 after a large move"
        );
        s.undo()?;
        assert_eq!(
            s.project.board, before_moves,
            "one undo puts the board back"
        );
        Ok(())
    }

    #[test]
    fn poured_copper_reflects_pad_positions_after_a_move() -> Result<(), Error> {
        let mut s = Session::sample()?;
        let gnd = net(&s, "GND")?;
        let at = pad(&s, J1, "2")?;
        let outline: Vec<Value> = [
            (-8.0, -8.0),
            (8.0, -8.0),
            (8.0, 8.0),
            (-8.0, 8.0),
            (-8.0, -8.0),
        ]
        .iter()
        .map(|(x, y)| json!({"x":at.x + x,"y":at.y + y}))
        .collect();
        run(
            &mut s,
            "zone.place",
            json!({"net":gnd,"layer":"F.Cu","outline":outline}),
        )?;
        let zone = s.project.board.zones.last().ok_or_else(missing)?.clone();
        let before = pcbcraft_doc::zone_fill(&s.project, &zone).map_err(Error::Invalid)?;
        let was = at;
        run(&mut s, "object.nudge", json!({"id":J1,"dx":4.0,"dy":0.0}))?;
        let after = pcbcraft_doc::zone_fill(&s.project, &zone).map_err(Error::Invalid)?;
        let here = pad(&s, J1, "2")?;
        assert!(
            after.contains(here),
            "pour still reaches the pad at its new place"
        );
        assert!(
            was.distance(here) > JOIN,
            "the pad actually moved for this check"
        );
        assert_ne!(
            before.pieces, after.pieces,
            "moving the pad changes the poured shape"
        );
        Ok(())
    }
}
