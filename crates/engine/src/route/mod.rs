//! Octilinear routing: walkaround of octagonal hulls, then a bounded shove.
//!
//! Hulls come from `pcbcraft_rules::obstacles`, the same copper list the checks
//! use, grown by clearance plus half the track width. Limits are iteration
//! counts only (never time), so identical input gives identical copper.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs
//! - crates/doc/src/lib.rs
//! - crates/geom/src/lib.rs
//! - crates/rules/src/lib.rs
mod drag;
pub(crate) mod method;
mod shove;
pub(crate) mod walk;

use super::{PadRef, pad, pad_hint};
use crate::Error;
use pcbcraft_doc::fill::KeepoutKind;
use pcbcraft_doc::{Cutout, Id, Layer, Project, keepout_shapes};
use pcbcraft_geom::Point;
use pcbcraft_geom::hull::octagon;
use pcbcraft_geom::triangulate;
use pcbcraft_rules::{Obstacle, drc, obstacles};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use walk::{Failure, Hull, Space, find_path};

use walk::WALK_ITERATIONS;

pub(crate) use drag::run as drag;
pub(crate) use shove::lines;

/// Extra room added to every hull so routed copper never sits exactly on the limit.
pub(crate) const MARGIN: f64 = 1e-4;

#[derive(Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
/// How to route a track between two points.
///
/// # Rules
/// - Orthogonal ignores obstacles; Octilinear walks around them; OctilinearShove pushes other nets aside.
/// - Identical input always produces identical copper.
///
/// # Do not
/// - Change the default; UI and CLI expect Orthogonal when mode is not given.
pub(crate) enum Mode {
    /// One bend, right angles, no obstacle checks (the original behaviour).
    #[default]
    Orthogonal,
    /// 45-degree walkaround of every pad, track and cutout; nothing is moved.
    Octilinear,
    /// 45-degree walkaround of pads and cutouts, then push other nets' tracks aside.
    OctilinearShove,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
/// What a route command can target at each end.
///
/// # Rules
/// - Pad endpoints supply their net; bare points require `net` in the command.
/// - Both ends must resolve to the same layer.
///
/// # Do not
/// - Add a third variant; the resolver assumes pad-or-point at both ends.
pub(crate) enum Endpoint {
    Pad(PadRef),
    Point(Point),
}

impl Endpoint {
    /// Where this end is, roughly: enough to pick the nearest of several pads
    /// at the other end.
    fn hint(&self, p: &Project) -> Option<Point> {
        match self {
            Endpoint::Pad(r) => pad_hint(p, r),
            Endpoint::Point(point) => Some(*point),
        }
    }
}

/// Resolve both ends and the net being routed. Pads supply their net; a bare
/// point needs `net` in the command.
pub(crate) fn resolve(
    p: &Project,
    from: &Endpoint,
    to: &Endpoint,
    net: Option<Id>,
    layer: Layer,
) -> Result<(Point, Point, Id), Error> {
    let mismatch =
        || Error::Invalid("route requires distinct pads on the same net and a valid width".into());
    let mut nets = vec![];
    let mut points = vec![];
    for (e, other) in [(from, to), (to, from)] {
        match e {
            Endpoint::Pad(r) => {
                let toward = points.first().copied().or_else(|| other.hint(p));
                let (point, n) = pad(p, r, layer, toward)?;
                points.push(point);
                nets.push(n);
            }
            Endpoint::Point(point) => {
                if !point.valid()
                    || point.x < 0.0
                    || point.y < 0.0
                    || point.x > p.board.width
                    || point.y > p.board.height
                {
                    return Err(Error::Invalid("route point must lie on the board".into()));
                }
                points.push(*point);
            }
        }
    }
    nets.extend(net);
    let Some(first) = nets.first().copied() else {
        return Err(Error::Invalid(
            "routing between points needs a net; add \"net\" to the command".into(),
        ));
    };
    if nets.iter().any(|n| *n != first) {
        return Err(mismatch());
    }
    if !p.nets.iter().any(|n| n.id == first) {
        return Err(Error::Invalid("unknown net".into()));
    }
    match (points.first(), points.get(1)) {
        (Some(a), Some(b)) => Ok((*a, *b, first)),
        _ => Err(mismatch()),
    }
}

/// Resolve both ends when routing starts on one copper layer and finishes on
/// another. Each pad is checked against its own layer.
pub(crate) fn resolve_between_layers(
    p: &Project,
    from: &Endpoint,
    to: &Endpoint,
    net: Option<Id>,
    start_layer: Layer,
    end_layer: Layer,
) -> Result<(Point, Point, Id), Error> {
    let mismatch =
        || Error::Invalid("route requires distinct pads on the same net and a valid width".into());
    let mut nets = vec![];
    let start = match from {
        Endpoint::Pad(r) => {
            let (point, n) = pad(p, r, start_layer, to.hint(p))?;
            nets.push(n);
            point
        }
        Endpoint::Point(point) => {
            if !point.valid()
                || point.x < 0.0
                || point.y < 0.0
                || point.x > p.board.width
                || point.y > p.board.height
            {
                return Err(Error::Invalid("route point must lie on the board".into()));
            }
            *point
        }
    };
    let end = match to {
        Endpoint::Pad(r) => {
            let (point, n) = pad(p, r, end_layer, Some(start))?;
            nets.push(n);
            point
        }
        Endpoint::Point(point) => {
            if !point.valid()
                || point.x < 0.0
                || point.y < 0.0
                || point.x > p.board.width
                || point.y > p.board.height
            {
                return Err(Error::Invalid("route point must lie on the board".into()));
            }
            *point
        }
    };
    nets.extend(net);
    let Some(first) = nets.first().copied() else {
        return Err(Error::Invalid(
            "routing between points needs a net; add \"net\" to the command".into(),
        ));
    };
    if nets.iter().any(|n| *n != first) {
        return Err(mismatch());
    }
    if !p.nets.iter().any(|n| n.id == first) {
        return Err(Error::Invalid("unknown net".into()));
    }
    Ok((start, end, first))
}

/// Clearance a track of `net` must keep from `o`, as the checks demand it.
pub(crate) fn required(p: &Project, layer: Layer, net: Id, o: &Obstacle) -> f64 {
    p.required_clearance_at(net, o.net, o.at, o.at, layer, layer)
        .max(o.clearance.unwrap_or(0.0))
}

/// Bounding box of the board: its outline when one is traced, else the rectangle.
pub(crate) fn bounds(p: &Project) -> (Point, Point) {
    match &p.board.outline {
        Some(poly) if !poly.is_empty() => {
            let min_x = poly.iter().map(|q| q.x).fold(f64::INFINITY, f64::min);
            let min_y = poly.iter().map(|q| q.y).fold(f64::INFINITY, f64::min);
            let max_x = poly.iter().map(|q| q.x).fold(f64::NEG_INFINITY, f64::max);
            let max_y = poly.iter().map(|q| q.y).fold(f64::NEG_INFINITY, f64::max);
            (Point::new(min_x, min_y), Point::new(max_x, max_y))
        }
        _ => (
            Point::new(0.0, 0.0),
            Point::new(p.board.width, p.board.height),
        ),
    }
}

/// Convex hulls that keep a centre line `keep` millimetres from a cut-out.
///
/// # Rules
/// - A circle or a convex path is one hull.
/// - A concave path splits into triangles; each triangle is one hull so the hole
///   interior is blocked without growing past the shape's convex hull.
pub(crate) fn cutout_hulls(cut: &Cutout, keep: f64) -> Vec<Vec<Point>> {
    if let Some((center, radius)) = cut.as_circle() {
        return vec![octagon(&[center], radius + keep)];
    }
    let ring = cut.ring(0.02);
    let n = ring.len();
    let turn = |i: usize| {
        let (a, b, c) = (ring[i], ring[(i + 1) % n], ring[(i + 2) % n]);
        (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)
    };
    let convex = (0..n).all(|i| turn(i) >= -1e-9) || (0..n).all(|i| turn(i) <= 1e-9);
    if convex {
        return vec![octagon(&ring, keep)];
    }
    let tris = triangulate(&ring);
    if tris.is_empty() {
        return vec![octagon(&ring, keep)];
    }
    let hulls: Vec<Vec<Point>> = tris
        .into_iter()
        .map(|tri| {
            let (Some(a), Some(b), Some(c)) =
                (ring.get(tri[0]), ring.get(tri[1]), ring.get(tri[2]))
            else {
                return vec![];
            };
            octagon(&[*a, *b, *c], keep)
        })
        .filter(|h| h.len() >= 3)
        .collect();
    if hulls.is_empty() {
        return vec![octagon(&ring, keep)];
    }
    hulls
}

/// Hulls of every fixed copper item and cutout that a track of `net` and
/// `width` must avoid: everything except movable straight tracks.
pub(crate) fn solid_hulls(p: &Project, layer: Layer, net: Id, width: f64) -> Vec<Hull> {
    let clearance = p.board.clearance;
    let mut hulls: Vec<Hull> = obstacles(p, layer)
        .into_iter()
        .filter(|o| !o.is_track && (o.net != net || o.net == 0))
        .map(|o| Hull {
            pts: octagon(
                &o.points,
                required(p, layer, net, &o) + width / 2.0 + o.radius + MARGIN,
            ),
            net: o.net,
        })
        .collect();
    for c in &p.board.cutouts {
        let keep = clearance + width / 2.0 + MARGIN;
        hulls.extend(
            cutout_hulls(c, keep)
                .into_iter()
                .map(|pts| Hull { pts, net: 0 }),
        );
    }
    let keep = clearance + width / 2.0 + MARGIN;
    for area in keepout_shapes(p) {
        if !area.blocks(KeepoutKind::Tracks, layer, net) {
            continue;
        }
        let cut = Cutout::path(0, area.outline.clone(), vec![]);
        hulls.extend(
            cutout_hulls(&cut, keep)
                .into_iter()
                .map(|pts| Hull { pts, net: 0 }),
        );
    }
    hulls
}

fn track_hulls(p: &Project, layer: Layer, net: Id, width: f64) -> Vec<Hull> {
    obstacles(p, layer)
        .into_iter()
        .filter(|o| o.is_track && o.net != net)
        .map(|o| Hull {
            pts: octagon(
                &o.points,
                required(p, layer, net, &o) + width / 2.0 + o.radius + MARGIN,
            ),
            net: o.net,
        })
        .collect()
}

pub(crate) fn errors(p: &Project) -> BTreeSet<(&'static str, Vec<Id>)> {
    drc(p)
        .into_iter()
        .filter(|f| f.severity == "error")
        .map(|f| {
            let mut objects = f.objects;
            objects.sort_unstable();
            (f.code, objects)
        })
        .collect()
}

/// Route one net on one layer. On any refusal the project is left as it was by
/// the caller (`Session::batch` only commits a candidate that returns `Ok`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    p: &mut Project,
    next: &mut Id,
    start: Point,
    end: Point,
    net: Id,
    width: f64,
    layer: Layer,
    mode: Mode,
    protected_tracks: &BTreeSet<Id>,
) -> Result<Value, Error> {
    let before = errors(p);
    let lo = p.board.clearance + width / 2.0;
    let (min, max) = bounds(p);
    let mut hulls = solid_hulls(p, layer, net, width);
    if mode == Mode::Octilinear {
        hulls.extend(track_hulls(p, layer, net, width));
    }
    let space = Space {
        hulls,
        lo: Point::new(min.x + lo, min.y + lo),
        hi: Point::new(max.x - lo, max.y - lo),
    };
    let name = p.net_name(net);
    let path = find_path(start, end, &space).map_err(|f| match f {
        Failure::OutsideBoard => Error::Invalid(format!(
            "an end of the route is closer to the board edge than clearance plus half the track width ({lo:.3} mm); move the part or narrow the track"
        )),
        Failure::TooClose(other) => Error::Invalid(format!(
            "an end of the route is already too close to net {}; fix that first",
            p.net_name(other)
        )),
        Failure::NoPath => Error::Invalid(format!(
            "no clear 45-degree path for net {name} on {}: pads, cutouts or fixed copper leave no room within {WALK_ITERATIONS} detours; move a part or route in two steps",
            layer.name()
        )),
    })?;
    let new_line = shove::Line {
        ids: vec![],
        net,
        width,
        pts: path,
        rank: 0,
    };
    let lines = if mode == Mode::OctilinearShove {
        shove::push(p, layer, net, width, &new_line.pts)?
    } else {
        shove::Outcome {
            lines: vec![new_line],
            iterations: 0,
        }
    };
    let mut ids = vec![];
    let mut pushed = vec![];
    let mut touched = vec![];
    for (k, line) in lines.lines.iter().enumerate() {
        let used = shove::apply(p, next, line, layer, protected_tracks)?;
        touched.extend(used.iter().copied());
        if k == 0 {
            ids = used;
        } else {
            pushed.push(json!({"net":line.net,"ids":used,"rank":line.rank}));
        }
    }
    let after = errors(p);
    if let Some((code, objects)) = after
        .difference(&before)
        .find(|(_, objects)| objects.iter().any(|id| touched.contains(id)))
    {
        return Err(Error::Invalid(format!(
            "the route would break the {code} check on object(s) {objects:?}; nothing was changed"
        )));
    }
    Ok(
        json!({"ids":ids,"net":net,"mode":mode_name(mode),"pushed":pushed,"shove_steps":lines.iterations}),
    )
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Orthogonal => "orthogonal",
        Mode::Octilinear => "octilinear",
        Mode::OctilinearShove => "octilinear_shove",
    }
}

/// Snake-case mode name for command schemas and results.
pub(crate) fn command_mode_name(mode: Mode) -> &'static str {
    mode_name(mode)
}

#[cfg(test)]
mod tests;
