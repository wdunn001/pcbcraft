//! Poured copper: the fill that a zone actually becomes.
//!
//! A [`CopperZone`] stores an outline and the cutouts a designer drew. The fill
//! is computed from that and the rest of the board: keepouts first, then
//! foreign copper grown by its required clearance, then the board edge, then
//! same-net pads joined solid or through thermal spokes, then a morphological
//! opening that removes necks narrower than the minimum copper width, and
//! finally the island policy. Computing on demand keeps the document free of
//! derived copper that could go stale.
//!
//! Every step is bounded: a zone may carry [`MAX_OUTLINE_VERTICES`] vertices
//! and a zone may have [`MAX_FILL_ITEMS`] copper items within reach before the
//! fill refuses with a plain error rather than grinding on a pathological
//! board. Copper too far away to change the pour is not counted.

use crate::{
    CopperZone, Footprint, FootprintCopperShape, Id, Keepout, Layer, Pad, Project, ZoneConnect,
    ZonePour, footprint_copper_shapes, keepout_shapes,
};
use pcbcraft_geom::poly::{self, Piece, Region, Ring};
use pcbcraft_geom::{Point, polygon_area};

/// Most vertices a poured outline may carry before the fill gives up.
pub const MAX_OUTLINE_VERTICES: usize = 256;
/// Most copper items the fill considers for one zone.
pub const MAX_FILL_ITEMS: usize = 2048;
/// Fewest spokes a pad needs for the pour to count as connected to it.
const MIN_SPOKES: usize = 2;

/// The outcome of pouring one zone.
#[derive(Clone, Debug)]
pub struct ZoneFill {
    /// The zone this fill belongs to.
    pub zone: Id,
    /// Net the poured copper carries.
    pub net: Id,
    /// Copper side the pour sits on.
    pub layer: Layer,
    /// The copper that ships, one piece per connected area, holes included.
    pub pieces: Region,
    /// Narrowest copper the pour kept, in millimetres.
    pub min_width: f64,
    /// Detached pieces the fill found.
    pub islands: usize,
    /// Detached pieces the policy dropped.
    pub removed: usize,
    /// True when the zone touches none of its own net and was therefore kept
    /// whole as a deliberate shield or heatsink.
    pub unconnected: bool,
    /// Spokes that reach the poured copper.
    pub spokes: usize,
    /// Same-net pads or vias left with fewer than two spokes.
    pub starved: Vec<Id>,
}
impl ZoneFill {
    /// Total poured copper area in square millimetres.
    pub fn area(&self) -> f64 {
        poly::region_area(&self.pieces)
    }
    /// True when a point falls on poured copper.
    pub fn contains(&self, point: Point) -> bool {
        poly::region_contains(&self.pieces, point)
    }
}

/// One piece of copper on a layer, seen the way the pour sees it.
#[derive(Clone)]
struct Item {
    id: Id,
    net: Id,
    kind: Kind,
    piece: Piece,
    at: Point,
    /// Rotation of the part, used to line thermal spokes up with a pad.
    rotation: f64,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Pad,
    Via,
    Track,
    Zone,
    Hole,
}

impl Item {
    /// Pour clearance when this item is a via back-drill hole, else none.
    fn backdrill_pour_clearance(
        &self,
        project: &Project,
        zone_net: Id,
        layer: Layer,
    ) -> Option<f64> {
        if self.kind != Kind::Hole {
            return None;
        }
        let via = project.board.vias.iter().find(|via| via.id == self.id)?;
        project.via_backdrill_hole_radius_on_layer(via, layer)?;
        Some(project.backdrill_hole_pour_clearance(zone_net, via, self.at, layer))
    }
}

/// Poured copper for every zone on the board, in zone order.
pub fn zone_fills(project: &Project) -> Result<Vec<ZoneFill>, String> {
    project
        .board
        .zones
        .iter()
        .map(|zone| zone_fill(project, zone))
        .collect()
}

/// The poured copper of one zone, after knockouts, reliefs, the width opening
/// and the island policy.
pub fn zone_fill(project: &Project, zone: &CopperZone) -> Result<ZoneFill, String> {
    fill_among(project, zone, || items(project, zone.layer))
}

/// The copper that the zones inside placed footprints become on one layer.
///
/// # Rules
/// - `ZoneFill::zone` is the id of the footprint that carries the zone.
/// - The fill keeps clear of foreign pads, tracks, vias, holes, keepouts and the board edge,
///   as a board zone does. Same-net pads join solid and detached pieces stay, because the
///   source settings for both are not read.
/// - A board zone gives way to a footprint zone (`items` lists the footprint outline), so
///   board zones are not knocked out here. Where two footprint zones of different nets
///   overlap, the smaller one keeps the copper.
///
/// # Dependencies
/// - crates/doc/src/keepout.rs (`footprint_copper_shapes`)
///
/// # Do not
/// - Plot or check the bare outline instead: it can cross copper of another net.
pub fn footprint_zone_fills(project: &Project, layer: Layer) -> Result<Vec<ZoneFill>, String> {
    let shapes: Vec<FootprintCopperShape> = footprint_copper_shapes(project)
        .into_iter()
        .filter(|shape| shape.filled && shape.layers.contains(&layer))
        .collect();
    if shapes.is_empty() {
        return Ok(Vec::new());
    }
    let mut others = items(project, layer)?;
    others.retain(|item| item.kind != Kind::Zone);
    // Smallest first; the list position settles a tie.
    let rank =
        |index: usize, shape: &FootprintCopperShape| (polygon_area(&shape.outline).abs(), index);
    let mut fills = Vec::with_capacity(shapes.len());
    for (index, shape) in shapes.iter().enumerate() {
        let zone = CopperZone {
            id: shape.id,
            net: shape.net,
            layer,
            outline: shape.outline.clone(),
            cutouts: Vec::new(),
            filled: true,
            kind: None,
            preserved: Default::default(),
            pour: Some(ZonePour {
                pad_connect: ZoneConnect::Solid,
                islands: crate::ZoneIslands::Keep,
                ..ZonePour::default()
            }),
        };
        let own = rank(index, shape);
        let fill = fill_among(project, &zone, || {
            let mut near = others.clone();
            near.extend(
                shapes
                    .iter()
                    .enumerate()
                    .filter(|(other, shape)| rank(*other, shape) < own)
                    .filter_map(|(_, shape)| shape_item(shape)),
            );
            Ok(near)
        })
        .map_err(|e| format!("copper zone of footprint {}: {e}", shape.id))?;
        fills.push(fill);
    }
    Ok(fills)
}

/// Pour `zone` among the copper that `find` lists.
fn fill_among(
    project: &Project,
    zone: &CopperZone,
    find: impl FnOnce() -> Result<Vec<Item>, String>,
) -> Result<ZoneFill, String> {
    let settings = zone.pour_settings();
    let layer = zone.layer;
    let fill = ZoneFill {
        zone: zone.id,
        net: zone.net,
        layer,
        pieces: Vec::new(),
        min_width: settings
            .min_width
            .unwrap_or_else(|| default_pour_min_width(project)),
        islands: 0,
        removed: 0,
        unconnected: false,
        spokes: 0,
        starved: Vec::new(),
    };
    if !zone.filled {
        return Ok(fill);
    }
    if zone.outline.len() > MAX_OUTLINE_VERTICES {
        return Err(format!(
            "zone {} outline needs at most {MAX_OUTLINE_VERTICES} vertices to pour",
            zone.id
        ));
    }
    let Some(outline) = ring(&zone.outline) else {
        return Ok(fill);
    };
    let mut items = find()?;
    // A small board keeps every item. Past the limit, only the copper that can
    // change this pour counts, so copies on a panel do not add up.
    if items.len() > MAX_FILL_ITEMS {
        items = within_reach(project, zone, &settings, &outline, items);
    }
    if items.len() > MAX_FILL_ITEMS {
        return Err(format!(
            "zone {} sits on a layer with more than {MAX_FILL_ITEMS} copper items to pour around",
            zone.id
        ));
    }
    let key = memo::key(project, zone, &items, &settings, fill.min_width, &outline);
    if let Some(done) = memo::find(key) {
        return Ok(done);
    }
    let done = pour(project, zone, &settings, items, fill, outline)?;
    memo::keep(key, &done);
    Ok(done)
}

/// The items close enough to `outline` to change the pour: each one's bounding
/// box, grown by the clearance or relief gap it would be given, meets the box of
/// the outline.
fn within_reach(
    project: &Project,
    zone: &CopperZone,
    settings: &ZonePour,
    outline: &Ring,
    mut items: Vec<Item>,
) -> Vec<Item> {
    let (low, high) = bounds(outline.iter());
    let layer = zone.layer;
    items.retain(|item| {
        let grow = project
            .required_clearance_at(zone.net, item.net, item.at, item.at, layer, layer)
            .max(settings.relief_gap);
        let (min, max) = bounds(item.piece.iter().flatten());
        min.x - grow <= high.x
            && max.x + grow >= low.x
            && min.y - grow <= high.y
            && max.y + grow >= low.y
    });
    items
}

/// Lowest and highest corner of the box around `points`.
fn bounds<'a>(points: impl Iterator<Item = &'a Point>) -> (Point, Point) {
    points.fold(
        (
            Point::new(f64::INFINITY, f64::INFINITY),
            Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
        ),
        |(min, max), p| {
            (
                Point::new(min.x.min(p.x), min.y.min(p.y)),
                Point::new(max.x.max(p.x), max.y.max(p.y)),
            )
        },
    )
}

/// Pour one zone from scratch: everything `zone_fill` does after it has looked in the memo.
fn pour(
    project: &Project,
    zone: &CopperZone,
    settings: &ZonePour,
    items: Vec<Item>,
    mut fill: ZoneFill,
    outline: Ring,
) -> Result<ZoneFill, String> {
    let layer = zone.layer;

    // Keepouts go first: subtracting them after the knockouts leaves ragged
    // copper along their edges.
    let keepouts: Vec<Piece> = keepout_shapes(project)
        .iter()
        .filter(|area| area.blocks(KeepoutKind::Zones, layer, zone.net))
        .filter_map(|area| Some(vec![ring(&area.outline)?]))
        .collect();
    let mut copper = poly::difference(&[vec![outline]], &keepouts);

    // Foreign copper, zone cut-outs, drilled holes and board cut-outs, each grown
    // by the clearance the rules demand of it.
    let mut knockout: Vec<Piece> = Vec::new();
    for item in &items {
        if item.net == zone.net && item.net != 0 && item.kind != Kind::Hole {
            continue;
        }
        let clearance = item
            .backdrill_pour_clearance(project, zone.net, layer)
            .unwrap_or_else(|| {
                project.required_clearance_at(zone.net, item.net, item.at, item.at, layer, layer)
            });
        let grown =
            poly::offset(std::slice::from_ref(&item.piece), clearance).ok_or_else(|| {
                format!(
                    "zone {} clearance growth left the coordinate range",
                    zone.id
                )
            })?;
        knockout.extend(grown);
    }
    for cutout in &zone.cutouts {
        if let Some(hole) = ring(cutout) {
            knockout.push(vec![hole]);
        }
    }
    for cutout in &project.board.cutouts {
        if let Some((center, radius)) = cutout.as_circle() {
            knockout.push(poly::circle(center, radius + project.board.clearance));
        } else {
            let flat = cutout.ring(crate::CUTOUT_CHORD_ERROR);
            let Some(hole) = ring(&flat) else {
                return Err(format!(
                    "zone {} cannot knock out shaped board cut-out {}",
                    zone.id, cutout.id
                ));
            };
            let grown = poly::offset(&[vec![hole]], project.board.clearance).ok_or_else(|| {
                format!(
                    "zone {} clearance growth left the coordinate range",
                    zone.id
                )
            })?;
            knockout.extend(grown);
        }
    }
    copper = poly::difference(&copper, &knockout);

    // Copper never reaches the board edge, and never grows outside the board.
    if let Some(inset) = poly::offset(&[board_piece(project)], -project.board.clearance) {
        copper = poly::intersect(&copper, &inset);
    }

    // Same-net pads and vias either join solid, join through spokes, or keep
    // out of the pour entirely.
    let before_relief = copper.clone();
    let mut gap: Vec<Piece> = Vec::new();
    let mut relief: Vec<Relief> = Vec::new();
    for item in &items {
        if item.net != zone.net || item.net == 0 || item.id == zone.id {
            continue;
        }
        let connect = match item.kind {
            Kind::Pad => settings.pad_connect,
            Kind::Via => settings.via_connect,
            _ => continue,
        };
        if connect == ZoneConnect::Solid {
            continue;
        }
        if poly::intersect(std::slice::from_ref(&item.piece), &copper).is_empty() {
            continue;
        }
        let grown = poly::offset(std::slice::from_ref(&item.piece), settings.relief_gap)
            .ok_or_else(|| format!("zone {} relief growth left the coordinate range", zone.id))?;
        if connect == ZoneConnect::None {
            gap.extend(grown);
            continue;
        }
        gap.extend(poly::difference(&grown, std::slice::from_ref(&item.piece)));
        relief.push(Relief {
            grown: poly::offset(std::slice::from_ref(&item.piece), settings.relief_gap)
                .unwrap_or_default(),
            id: item.id,
            center: item.at,
            piece: item.piece.clone(),
            rotation: item.rotation,
        });
    }
    copper = poly::difference(&copper, &gap);

    // A neck narrower than the minimum copper width is not manufacturable, so
    // the opening removes it before the fill ships.
    let mut opened = open(&copper, fill.min_width);
    opened.retain(|piece| poly::piece_area(piece) >= 3.0 * fill.min_width * fill.min_width);

    // Spokes survive only when their far end lands on copper the opening kept.
    let mut spokes: Vec<Piece> = Vec::new();
    let mut kept_spokes = 0;
    for target in &relief {
        let reach = target.reach();
        let mut kept = 0;
        // Poured copper outside the cleared disc: a spoke only counts when it
        // lands there, not on the pad it starts from.
        let beyond = poly::difference(&opened, &target.grown);
        let count = f64::from(settings.spokes);
        let first = if settings.spokes == 2 { 0.0 } else { 45.0 };
        for step in 0..settings.spokes {
            let angle = first + 360.0 * f64::from(step) / count + target.rotation;
            let direction = Point::new(1.0, 0.0).rotate(angle);
            let far = Point::new(
                target.center.x + direction.x * (reach + settings.relief_gap + 1.0),
                target.center.y + direction.y * (reach + settings.relief_gap + 1.0),
            );
            let bar = poly::capsule(target.center, far, settings.spoke_width / 2.0);
            let clipped = poly::intersect(&[bar], &before_relief);
            if clipped.is_empty() {
                continue;
            }
            if poly::intersect(&clipped, &beyond).is_empty() {
                continue;
            }
            spokes.extend(clipped);
            kept += 1;
        }
        kept_spokes += kept;
        if kept < MIN_SPOKES {
            fill.starved.push(target.id);
        }
    }
    fill.spokes = kept_spokes;
    let mut pieces = poly::union(&opened, &spokes);

    // Islands: a piece that touches no same-net copper has nothing holding it
    // down in the etch bath.
    let copper_of_net: Vec<Piece> = if zone.is_generated() {
        Vec::new()
    } else {
        items
            .iter()
            .filter(|item| item.net == zone.net && item.net != 0 && item.id != zone.id)
            .map(|item| item.piece.clone())
            .collect()
    };
    let touches = |piece: &Piece| {
        zone.is_generated()
            || !poly::intersect(std::slice::from_ref(piece), &copper_of_net).is_empty()
    };
    let connected = pieces.iter().filter(|piece| touches(piece)).count();
    let all_detached = connected == 0;
    fill.unconnected = all_detached && !pieces.is_empty();
    let mut kept: Region = Vec::with_capacity(pieces.len());
    for piece in pieces.drain(..) {
        if touches(&piece) {
            kept.push(piece);
            continue;
        }
        fill.islands += 1;
        if all_detached {
            // A zone that touches nothing is a deliberate shield or heatsink,
            // not debris: keep it whole and report it once.
            kept.push(piece);
            continue;
        }
        let drop = match settings.islands {
            crate::ZoneIslands::Keep => false,
            crate::ZoneIslands::Remove => true,
            crate::ZoneIslands::RemoveBelow(area) => poly::piece_area(&piece) < area,
        };
        if drop {
            fill.removed += 1;
        } else {
            kept.push(piece);
        }
    }
    fill.pieces = kept;
    Ok(fill)
}

/// A memory of the pours already computed.
///
/// Why: a pour is the slowest thing the checks do, and the checks run again after every edit,
/// including edits that cannot change a pour (a new schematic page, a part parked off the
/// board). Each run also asks for the same zone several times. Without a memory, one page
/// added to the showcase board waited for the same five pours over and over.
///
/// # Rules
/// - The key is built from everything the pour reads: the zone, its settings, the minimum
///   width, the board edge, the board cutouts, the keepout areas, and every copper item on
///   the layer that is near enough to the zone to touch it, with the clearance it demands.
///   Copper farther away than its own clearance and the relief gap cannot change the result,
///   so a part moved far from the zone keeps the answer.
/// - A hit returns a copy of the stored pour. A miss is computed as before.
/// - The memory holds the latest [`MEMO_SIZE`] pours of any thread; the oldest goes first.
///
/// # Dependencies
/// - crates/doc/src/fill.rs (`pour` reads exactly what `key` hashes).
///
/// # Do not
/// - Read a new input in `pour` without adding it to `key`.
mod memo {
    use super::{
        CopperZone, Item, Kind, Project, Ring, ZoneFill, ZonePour, board_piece, keepout_shapes,
    };
    use pcbcraft_geom::Point;
    use std::collections::VecDeque;
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// Pours kept, shared by every thread so a check run on a worker finds what the
    /// window thread poured.
    const MEMO_SIZE: usize = 64;

    /// Two independent 64-bit hashes of the same input, so a clash is out of reach.
    pub(super) type Key = (u64, u64);

    static POURS: Mutex<VecDeque<(Key, ZoneFill)>> = Mutex::new(VecDeque::new());

    fn pours() -> MutexGuard<'static, VecDeque<(Key, ZoneFill)>> {
        POURS.lock().unwrap_or_else(PoisonError::into_inner)
    }

    struct Fingerprint(DefaultHasher, DefaultHasher);

    impl Fingerprint {
        fn new() -> Self {
            let mut second = DefaultHasher::new();
            second.write_u8(0x5a);
            Self(DefaultHasher::new(), second)
        }
        fn number(&mut self, value: f64) {
            self.0.write_u64(value.to_bits());
            self.1.write_u64(value.to_bits());
        }
        fn word(&mut self, value: u64) {
            self.0.write_u64(value);
            self.1.write_u64(value);
        }
        fn point(&mut self, p: Point) {
            self.number(p.x);
            self.number(p.y);
        }
        fn text(&mut self, text: &str) {
            text.hash(&mut self.0);
            text.hash(&mut self.1);
        }
        fn finish(self) -> Key {
            (self.0.finish(), self.1.finish())
        }
    }

    fn corners(points: impl Iterator<Item = Point>) -> Option<(Point, Point)> {
        points.fold(None, |box_, p| {
            Some(match box_ {
                None => (p, p),
                Some((lo, hi)) => (
                    Point::new(lo.x.min(p.x), lo.y.min(p.y)),
                    Point::new(hi.x.max(p.x), hi.y.max(p.y)),
                ),
            })
        })
    }

    /// The memory key of pouring `zone` among `items`.
    pub(super) fn key(
        project: &Project,
        zone: &CopperZone,
        items: &[Item],
        settings: &ZonePour,
        min_width: f64,
        outline: &Ring,
    ) -> Key {
        let mut print = Fingerprint::new();
        print.text(&serde_json::to_string(zone).unwrap_or_default());
        print.text(&serde_json::to_string(&project.net_classes).unwrap_or_default());
        print.text(&serde_json::to_string(&project.board.rule_areas).unwrap_or_default());
        print.text(&serde_json::to_string(&keepout_shapes(project)).unwrap_or_default());
        print.text(&serde_json::to_string(&project.board.cutouts).unwrap_or_default());
        print.number(project.board.clearance);
        print.number(min_width);
        for ring in board_piece(project) {
            for p in ring {
                print.point(p);
            }
        }
        let zone_box = corners(
            outline
                .iter()
                .copied()
                .chain(zone.cutouts.iter().flatten().copied()),
        );
        for item in items {
            let clearance = item
                .backdrill_pour_clearance(project, zone.net, zone.layer)
                .unwrap_or_else(|| {
                    project.required_clearance_at(
                        zone.net, item.net, item.at, item.at, zone.layer, zone.layer,
                    )
                });
            let reach = clearance.max(settings.relief_gap).max(0.0) + 1.0;
            let near = match (zone_box, corners(item.piece.iter().flatten().copied())) {
                (Some((zlo, zhi)), Some((ilo, ihi))) => {
                    ilo.x - reach <= zhi.x
                        && ihi.x + reach >= zlo.x
                        && ilo.y - reach <= zhi.y
                        && ihi.y + reach >= zlo.y
                }
                _ => true,
            };
            if !near {
                continue;
            }
            print.word(item.id);
            print.word(item.net);
            print.word(match item.kind {
                Kind::Pad => 1,
                Kind::Via => 2,
                Kind::Track => 3,
                Kind::Zone => 4,
                Kind::Hole => 5,
            });
            print.point(item.at);
            print.number(item.rotation);
            print.number(clearance);
            for ring in &item.piece {
                print.word(ring.len() as u64);
                for p in ring {
                    print.point(*p);
                }
            }
        }
        print.finish()
    }

    /// The pour stored under `key`, if the memory still has it.
    pub(super) fn find(key: Key) -> Option<ZoneFill> {
        pours()
            .iter()
            .find(|(seen, _)| *seen == key)
            .map(|(_, fill)| fill.clone())
    }

    /// Store a computed pour; the oldest one goes when the memory is full.
    pub(super) fn keep(key: Key, fill: &ZoneFill) {
        let mut pours = pours();
        pours.retain(|(seen, _)| *seen != key);
        if pours.len() >= MEMO_SIZE {
            pours.pop_front();
        }
        pours.push_back((key, fill.clone()));
    }
}

/// A pad or via that joins the pour through thermal spokes.
struct Relief {
    /// The pad copper grown by the relief gap: the cleared disc that spokes cross.
    grown: Region,
    id: Id,
    center: Point,
    piece: Piece,
    rotation: f64,
}

impl Relief {
    /// How far the pad copper reaches from its centre.
    fn reach(&self) -> f64 {
        self.piece
            .iter()
            .flatten()
            .map(|point| point.distance(self.center))
            .fold(0.0, f64::max)
    }
}

/// Shrink by half the minimum width, grow back with round corners, and keep
/// only what the original copper still covers.
fn open(region: &[Piece], width: f64) -> Region {
    if !width.is_finite() || width <= 0.0 {
        return region.to_vec();
    }
    let half = width / 2.0;
    let Some(shrunk) = poly::offset(region, -half) else {
        return region.to_vec();
    };
    let Some(grown) = poly::offset(&shrunk, half) else {
        return region.to_vec();
    };
    poly::intersect(&grown, region)
}

/// Narrowest copper the board already uses: the thinnest track or class
/// minimum, never below a fab-friendly 0.05 mm, never above 1 mm.
pub fn default_pour_min_width(project: &Project) -> f64 {
    let tracks = project
        .board
        .tracks
        .iter()
        .map(|track| track.width)
        .fold(f64::INFINITY, f64::min);
    let classes = project
        .net_classes
        .iter()
        .map(|class| class.min_width.unwrap_or(class.width))
        .fold(f64::INFINITY, f64::min);
    let narrowest = tracks.min(classes);
    if narrowest.is_finite() {
        narrowest.clamp(0.05, 1.0)
    } else {
        0.2
    }
}

/// The copper kinds a keepout can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepoutKind {
    /// Tracks and other routed copper.
    Tracks,
    /// Vias.
    Vias,
    /// Pads.
    Pads,
    /// Poured zones and other copper regions.
    Zones,
}

impl Keepout {
    /// Whether this keepout forbids one kind of copper.
    pub fn forbids(&self, kind: KeepoutKind) -> bool {
        match kind {
            KeepoutKind::Tracks => self.tracks,
            KeepoutKind::Vias => self.vias,
            KeepoutKind::Pads => self.pads,
            KeepoutKind::Zones => self.zones,
        }
    }
}

/// Ids of the pads' footprints, vias, mechanical holes, tracks and zones that
/// still carry copper on one layer, in board order.
///
/// # Rules
/// - Matches the via and pad lands `zone_fill` uses for relief and same-net
///   join; back-drill routing keep-outs stay out of this list.
/// - `keepout_hits` walks `items` directly, including back-drill holes.
///
/// # Dependencies
/// - `crates/doc/src/fill.rs` (`items`) builds the list.
/// - `crates/doc/src/backdrill.rs` (`Project::via_backdrill_hole_radius_on_layer`) sizes back-drill knock-outs.
/// - `crates/doc/src/lib.rs` (`Project::via_conducting_layers`) decides which vias still conduct on the layer.
///
/// # Do not
/// - Use this to edit the board; it reports, it never changes the document.
pub fn layer_obstacles(project: &Project, layer: Layer) -> Result<Vec<Id>, String> {
    Ok(items(project, layer)?
        .iter()
        .filter(|item| {
            if item.kind != Kind::Hole {
                return true;
            }
            let Some(via) = project.board.vias.iter().find(|via| via.id == item.id) else {
                return true;
            };
            project
                .via_backdrill_hole_radius_on_layer(via, layer)
                .is_none()
        })
        .map(|item| item.id)
        .collect())
}

/// Copper shapes on one layer, each with the net and rotation the pour needs.
fn items(project: &Project, layer: Layer) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for footprint in &project.board.footprints {
        for (id, pad, rotation, at, piece) in pad_items(footprint) {
            if pad_exports_on_layer(project, footprint, &pad, layer) {
                items.push(Item {
                    id,
                    net: pad.net.unwrap_or(0),
                    kind: Kind::Pad,
                    piece,
                    at,
                    rotation,
                });
                continue;
            }
            let Some(barrel) = pad_barrel_piece(footprint, &pad) else {
                continue;
            };
            // The land is off this layer but the plated barrel still spans it.
            items.push(Item {
                id,
                net: pad.net.unwrap_or(0),
                kind: Kind::Pad,
                piece: barrel,
                at,
                rotation,
            });
        }
    }
    for via in &project.board.vias {
        if let Some(radius) = project.via_backdrill_hole_radius_on_layer(via, layer) {
            // The back-drill hole is a keep-out on this layer even when the
            // via no longer conducts there.
            items.push(Item {
                id: via.id,
                net: 0,
                kind: Kind::Hole,
                piece: poly::circle(via.position, radius),
                at: via.position,
                rotation: 0.0,
            });
            continue;
        }
        // A via is copper only on the layers of its span: outside it, the
        // layer neither clears an antipad nor joins the via.
        if !project.via_conducting_layers(via).contains(&layer) {
            continue;
        }
        // An inner pad left off the plot still has its barrel through the
        // layer, so the pour keeps its clearance around the via.
        items.push(Item {
            id: via.id,
            net: via.net,
            kind: Kind::Via,
            piece: poly::circle(via.position, via.diameter / 2.0),
            at: via.position,
            rotation: 0.0,
        });
    }
    for hole in &project.board.holes {
        items.push(Item {
            id: hole.id,
            net: 0,
            kind: Kind::Hole,
            piece: poly::circle(hole.position, hole.diameter / 2.0),
            at: hole.position,
            rotation: 0.0,
        });
    }
    for track in project
        .board
        .tracks
        .iter()
        .filter(|track| track.layer == layer)
    {
        let piece = match track.curve() {
            None => poly::capsule(track.start, track.end, track.width / 2.0),
            Some(arc) => {
                let mut bars = Vec::new();
                let chords = 16;
                for step in 0..chords {
                    let start = arc.point_at(f64::from(step) / f64::from(chords));
                    let end = arc.point_at(f64::from(step + 1) / f64::from(chords));
                    bars.push(poly::capsule(start, end, track.width / 2.0));
                }
                poly::union(&bars, &[])
                    .into_iter()
                    .next()
                    .unwrap_or_default()
            }
        };
        items.push(Item {
            id: track.id,
            net: track.net,
            kind: Kind::Track,
            piece,
            at: Point::new(
                (track.start.x + track.end.x) / 2.0,
                (track.start.y + track.end.y) / 2.0,
            ),
            rotation: 0.0,
        });
    }
    for zone in project
        .board
        .zones
        .iter()
        .filter(|zone| zone.layer == layer)
    {
        let Some(outline) = ring(&zone.outline) else {
            continue;
        };
        let mut piece = vec![outline];
        piece.extend(zone.cutouts.iter().filter_map(|cutout| ring(cutout)));
        let at = zone
            .outline
            .iter()
            .fold(Point::default(), |sum, point| sum.offset(*point));
        let count = zone.outline.len().max(1) as f64;
        items.push(Item {
            id: zone.id,
            net: zone.net,
            kind: Kind::Zone,
            piece,
            at: Point::new(at.x / count, at.y / count),
            rotation: 0.0,
        });
    }
    items.extend(
        footprint_copper_shapes(project)
            .iter()
            .filter(|shape| shape.layers.contains(&layer))
            .filter_map(shape_item),
    );
    Ok(items)
}

/// A footprint copper zone as the pour sees it: its whole outline.
fn shape_item(shape: &FootprintCopperShape) -> Option<Item> {
    let outline = ring(&shape.outline)?;
    let at = shape
        .outline
        .iter()
        .fold(Point::default(), |sum, point| sum.offset(*point));
    let count = shape.outline.len().max(1) as f64;
    Some(Item {
        id: shape.id,
        net: shape.net,
        kind: Kind::Zone,
        piece: vec![outline],
        at: Point::new(at.x / count, at.y / count),
        rotation: 0.0,
    })
}

const LAYER_CONNECT_EPS: f64 = 0.01;

fn point_in_zone(point: Point, zone: &CopperZone) -> bool {
    if !pcbcraft_geom::point_in_polygon(point, &zone.outline) {
        return false;
    }
    !zone
        .cutouts
        .iter()
        .any(|cut| cut.len() >= 3 && pcbcraft_geom::point_in_polygon(point, cut))
}

fn distance_point_segment(at: Point, start: Point, end: Point) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-18 {
        return at.distance(start);
    }
    let t = ((at.x - start.x) * dx + (at.y - start.y) * dy) / len_sq;
    let t = t.clamp(0.0, 1.0);
    at.distance(Point::new(start.x + t * dx, start.y + t * dy))
}

fn angle_on_arc(arc: pcbcraft_geom::Arc, angle: f64) -> bool {
    let wrap = |a: f64| {
        let mut a = a % (2.0 * std::f64::consts::PI);
        if a < 0.0 {
            a += 2.0 * std::f64::consts::PI;
        }
        a
    };
    let a0 = arc.start_angle;
    let ccw = wrap(arc.start_angle + arc.sweep - a0);
    let on = wrap(angle - a0);
    if arc.sweep >= 0.0 {
        on <= ccw + 1e-9
    } else {
        on >= ccw - 1e-9
    }
}

fn distance_point_arc(at: Point, arc: pcbcraft_geom::Arc) -> f64 {
    let angle = (at.y - arc.center.y).atan2(at.x - arc.center.x);
    if angle_on_arc(arc, angle) {
        (at.distance(arc.center) - arc.radius).abs()
    } else {
        at.distance(arc.point_at(0.0))
            .min(at.distance(arc.point_at(1.0)))
    }
}

fn zone_copper_piece(zone: &CopperZone) -> Option<Region> {
    let outline = ring(&zone.outline)?;
    let mut copper: Region = vec![vec![outline]];
    for cut in &zone.cutouts {
        if let Some(cut_ring) = ring(cut) {
            copper = poly::difference(&copper, &[vec![cut_ring]]);
        }
    }
    Some(copper)
}

/// True when a disc at `at` with `radius` overlaps the zone fill.
fn pad_disc_overlaps_zone(at: Point, radius: f64, zone: &CopperZone) -> bool {
    if radius <= 0.0 || !radius.is_finite() {
        return point_in_zone(at, zone);
    }
    let Some(zone_piece) = zone_copper_piece(zone) else {
        return false;
    };
    let pad = poly::capsule(at, at, radius);
    !poly::intersect(std::slice::from_ref(&pad), &zone_piece).is_empty()
}

/// Whether a plated via is tied to same-net copper on `layer`.
pub fn plated_item_connected_on_layer(
    project: &Project,
    net: Id,
    at: Point,
    contact_radius: f64,
    layer: Layer,
) -> bool {
    let reach = contact_radius + LAYER_CONNECT_EPS;
    for track in project
        .board
        .tracks
        .iter()
        .filter(|t| t.layer == layer && t.net == net)
    {
        let limit = reach + track.width / 2.0;
        let close = match track.curve() {
            None => distance_point_segment(at, track.start, track.end) <= limit,
            Some(arc) => distance_point_arc(at, arc) <= limit,
        };
        if close {
            return true;
        }
    }
    for zone in project
        .board
        .zones
        .iter()
        .filter(|z| z.layer == layer && z.net == net && z.filled)
    {
        if zone.pour_settings().via_connect == ZoneConnect::None {
            continue;
        }
        if pad_disc_overlaps_zone(at, contact_radius, zone) {
            return true;
        }
    }
    for via in project.board.vias.iter().filter(|v| v.net == net) {
        if !project.via_span_layers(via).contains(&layer) {
            continue;
        }
        // A via is not tied to the layer by its own barrel.
        if at.distance(via.position) < 1e-9 {
            continue;
        }
        if at.distance(via.position) <= reach + via.diameter / 2.0 {
            return true;
        }
    }
    false
}

/// Whether a through-hole pad ties to same-net copper on `layer` using its outline.
fn plated_pad_connected_on_layer(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
) -> bool {
    let net = pad.net.unwrap_or(0);
    let Some(pad_piece) = piece_of(&pad.outline_points(), |point| footprint.place(point)) else {
        return false;
    };
    let pad_ref = std::slice::from_ref(&pad_piece);
    let margin = pad.outline_error() + LAYER_CONNECT_EPS;
    for track in project
        .board
        .tracks
        .iter()
        .filter(|t| t.layer == layer && t.net == net)
    {
        let track_piece = poly::capsule(track.start, track.end, track.width / 2.0 + margin);
        if !poly::intersect(pad_ref, std::slice::from_ref(&track_piece)).is_empty() {
            return true;
        }
    }
    for zone in project
        .board
        .zones
        .iter()
        .filter(|z| z.layer == layer && z.net == net && z.filled)
    {
        if zone.pour_settings().pad_connect == ZoneConnect::None {
            continue;
        }
        let Some(outline) = ring(&zone.outline) else {
            continue;
        };
        let mut zone_piece = vec![outline];
        zone_piece.extend(zone.cutouts.iter().filter_map(|cutout| ring(cutout)));
        if !poly::intersect(pad_ref, std::slice::from_ref(&zone_piece)).is_empty() {
            return true;
        }
    }
    for via in project.board.vias.iter().filter(|v| v.net == net) {
        if !project.via_span_layers(via).contains(&layer) {
            continue;
        }
        let via_piece = poly::circle(via.position, via.diameter / 2.0 + margin);
        if !poly::intersect(pad_ref, std::slice::from_ref(&via_piece)).is_empty() {
            return true;
        }
    }
    false
}

/// Whether a pad is plotted on `layer`, including unused inner pad removal.
pub fn pad_exports_on_layer(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
) -> bool {
    if !pad_reaches(project, footprint, pad, layer) {
        return false;
    }
    if !project.remove_unused_inner_pads_enabled() || project.copper_layer_is_end(layer) {
        return true;
    }
    let through = pad
        .geometry
        .as_ref()
        .is_some_and(|g| g.pad_type == "thru_hole" || g.layers.iter().any(|l| l == "*.Cu"));
    if !through {
        return true;
    }
    let net = pad.net.unwrap_or(0);
    if net == 0 {
        return false;
    }
    plated_pad_connected_on_layer(project, footprint, pad, layer)
}

/// Whether a pad has copper on `layer` of this board: a through-hole pad on
/// every copper layer, a surface pad only on the face its part sits on, where
/// the bottom face is the last copper layer of the stackup.
///
/// # Rules
/// - Never compare against `Layer::Back`: on a board with inner copper that
///   constant is the second layer, not the bottom.
///
/// # Dependencies
/// - crates/doc/src/lib.rs for `Footprint::board_side` and `Project::copper_layer_count`
fn pad_reaches(project: &Project, footprint: &Footprint, pad: &Pad, layer: Layer) -> bool {
    let through = match pad.geometry.as_ref() {
        None => false,
        Some(g) => g.pad_type == "thru_hole" || g.layers.iter().any(|l| l == "*.Cu"),
    };
    if through {
        return true;
    }
    let face = if footprint.board_side() == Layer::Front {
        Layer::Front
    } else {
        Layer::from_index(project.copper_layer_count().saturating_sub(1)).unwrap_or(Layer::Back)
    };
    face == layer
}

/// Drill-sized copper for a plated pad when the land is omitted on a layer.
fn pad_barrel_piece(footprint: &Footprint, pad: &Pad) -> Option<Piece> {
    let hole = pad.drill_capsule().filter(|h| h.plated && h.radius > 0.0)?;
    let start = footprint.place(hole.start);
    let end = footprint.place(hole.end);
    Some(if start.distance(end) < 1e-9 {
        poly::circle(start, hole.radius)
    } else {
        poly::capsule(start, end, hole.radius)
    })
}

/// A footprint's pads as world-space copper, with the combined part and pad
/// rotation that thermal spokes line up with.
fn pad_items(footprint: &Footprint) -> Vec<(Id, Pad, f64, Point, Piece)> {
    let mut result = Vec::new();
    for pad in &footprint.pads {
        let Some(piece) = piece_of(&pad.outline_points(), |point| footprint.place(point)) else {
            continue;
        };
        let at = footprint.pad_world_position(pad);
        let rotation =
            footprint.rotation + pad.geometry.as_ref().map(|g| g.rotation).unwrap_or(0.0);
        result.push((footprint.id, pad.clone(), rotation, at, piece));
    }
    result
}

fn piece_of(points: &[Point], map: impl Fn(Point) -> Point) -> Option<Piece> {
    let world: Ring = points.iter().map(|point| map(*point)).collect();
    ring(&world).map(|ring| vec![ring])
}

/// A closed ring from a vertex list, or none when it is degenerate.
pub fn outline_ring(points: &[Point]) -> Option<Ring> {
    ring(points)
}

/// A closed ring from a vertex list, or none when it is degenerate.
pub(crate) fn ring(points: &[Point]) -> Option<Ring> {
    let mut ring: Ring = points
        .iter()
        .copied()
        .filter(|point| point.valid())
        .collect();
    if ring.first() == ring.last() {
        ring.pop();
    }
    if ring.len() < 3 || polygon_area(&ring).abs() < 1e-12 {
        return None;
    }
    if let Some(first) = ring.first().copied() {
        ring.push(first);
    }
    Some(ring)
}

/// The board surface as a piece: the traced outline, or the plain rectangle.
fn board_piece(project: &Project) -> Piece {
    let board = &project.board;
    if let Some(outline) = &board.outline
        && let Some(ring) = ring(outline)
    {
        return vec![ring];
    }
    vec![vec![
        Point::new(0.0, 0.0),
        Point::new(board.width, 0.0),
        Point::new(board.width, board.height),
        Point::new(0.0, board.height),
        Point::new(0.0, 0.0),
    ]]
}

/// One object that enters a keepout area.
#[derive(Clone, Copy, Debug)]
pub struct KeepoutHit {
    /// The rule area that forbids it, or the footprint that carries the area.
    pub area: Id,
    /// True when `area` is a footprint.
    pub carried: bool,
    /// The track, via or pad that entered.
    pub object: Id,
    /// Net the object carries.
    pub net: Id,
    /// What kind of copper the object is.
    pub kind: KeepoutKind,
}

impl KeepoutKind {
    /// Plain word for a finding message.
    pub fn label(self) -> &'static str {
        match self {
            Self::Tracks => "track",
            Self::Vias => "via",
            Self::Pads => "pad",
            Self::Zones => "zone",
        }
    }
}

/// Every track, via and pad that enters a keepout area, on every copper layer of
/// the board. One hit per object and area, so a via that crosses on
/// several layers is reported once.
pub fn keepout_hits(project: &Project) -> Result<Vec<KeepoutHit>, String> {
    let mut hits: Vec<KeepoutHit> = Vec::new();
    let areas = keepout_shapes(project);
    if areas.is_empty() {
        return Ok(hits);
    }
    for layer in project.copper_layers() {
        let items = items(project, layer)?;
        for area in areas.iter().filter(|a| a.layers.contains(&layer)) {
            let Some(outline) = ring(&area.outline) else {
                continue;
            };
            let piece: Piece = vec![outline];
            for item in &items {
                // The part's own pads are what its area surrounds.
                if item.kind == Kind::Pad && Some(item.id) == area.owner {
                    continue;
                }
                let kind = match item.kind {
                    Kind::Pad => KeepoutKind::Pads,
                    Kind::Via => KeepoutKind::Vias,
                    Kind::Track => KeepoutKind::Tracks,
                    // A pour never enters: `pour` cuts the area out of it, so an outline
                    // drawn across a keepout, such as a ground plane, is no fault.
                    Kind::Zone | Kind::Hole => continue,
                };
                if !area.blocks(kind, layer, item.net) {
                    continue;
                }
                if poly::intersect(
                    std::slice::from_ref(&item.piece),
                    std::slice::from_ref(&piece),
                )
                .is_empty()
                {
                    continue;
                }
                if hits
                    .iter()
                    .any(|hit| hit.area == area.id && hit.object == item.id)
                {
                    continue;
                }
                hits.push(KeepoutHit {
                    area: area.id,
                    carried: area.carried,
                    object: item.id,
                    net: item.net,
                    kind,
                });
            }
        }
    }
    Ok(hits)
}
