//! Carry a design saved before format 3 into the corrected orientation.
//!
//! Until format 2 a footprint was placed by `position + offset.rotate(-rotation)`,
//! which mirrored library geometry and turned it clockwise, and an imported board
//! kept the y down coordinates of its file. This runs on the typed document after
//! the version chain, because it needs pad outlines.
//!
//! # Rules
//! - An imported board is mirrored as a whole about its height, so every part,
//!   track and zone keeps its place relative to the others.
//! - In any other design board geometry stays, and each footprint takes the
//!   rotation that keeps its copper. A part with no such rotation is listed in
//!   `reroute_parts`.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`place_local`)
//! - crates/io/src/migrate.rs (calls this once)
use pcbcraft_doc::{ArtShape, CutoutShape, Footprint, Id, Project};
use pcbcraft_geom::Point;

const TOLERANCE: f64 = 1e-6;

/// Rewrite the placed geometry of a design read from format 2 or older.
pub(crate) fn upgrade(project: &mut Project) {
    let imported = project.board_only || !project.board.preserved.nodes.is_empty();
    if imported {
        mirror_board(project);
    } else {
        turn_footprints(project);
    }
}

fn normal(degrees: f64) -> f64 {
    degrees.rem_euclid(360.0)
}

/// Closed outlines of each pad's copper and drill, in footprint space.
fn pad_rings(f: &Footprint) -> Vec<Vec<Point>> {
    f.pads
        .iter()
        .flat_map(|pad| [pad.outline_points(), pad.drill_outline_points()])
        .collect()
}

fn covers(a: &[Point], b: &[Point]) -> bool {
    a.iter()
        .all(|p| b.iter().any(|q| p.distance(*q) < TOLERANCE))
}

/// Whether turning `f` to `rotation` puts every pad where format 2 had it.
fn keeps_copper(f: &Footprint, rotation: f64) -> bool {
    pad_rings(f).iter().all(|ring| {
        let old: Vec<Point> = ring
            .iter()
            .map(|p| f.position.offset(p.rotate(-f.rotation)))
            .collect();
        let new: Vec<Point> = ring
            .iter()
            .map(|p| pcbcraft_doc::place_local(f.position, rotation, *p))
            .collect();
        covers(&old, &new) && covers(&new, &old)
    })
}

fn turn_footprints(project: &mut Project) {
    let mut moved: Vec<Id> = Vec::new();
    // Rule areas bound to a part are drawn in its footprint space.
    let mut turned: Vec<(Id, bool)> = Vec::new();
    for f in &mut project.board.footprints {
        let opposite = normal(-f.rotation);
        let across = normal(180.0 - f.rotation);
        let (rotation, half_turn) = if keeps_copper(f, opposite) {
            (opposite, false)
        } else if keeps_copper(f, across) {
            (across, true)
        } else {
            moved.push(f.component);
            (opposite, false)
        };
        f.rotation = rotation;
        turned.push((f.component, half_turn));
    }
    for area in &mut project.board.rule_areas {
        let Some(reference) = area.footprint_ref.as_deref() else {
            continue;
        };
        let Some(&(_, half_turn)) = project
            .components
            .iter()
            .find(|c| c.reference == reference)
            .and_then(|c| turned.iter().find(|(id, _)| *id == c.id))
        else {
            continue;
        };
        let r = &mut area.region;
        if half_turn {
            r.x = -(r.x + r.width);
        } else {
            r.y = -(r.y + r.height);
        }
    }
    project.reroute_parts = project
        .components
        .iter()
        .filter(|c| moved.contains(&c.id))
        .map(|c| c.reference.clone())
        .collect();
}

fn mirror_board(project: &mut Project) {
    let height = project.board.height;
    let flip = |p: &mut Point| p.y = height - p.y;
    let board = &mut project.board;
    flip(&mut board.drill_origin);
    board.outline.iter_mut().flatten().for_each(flip);
    board.outline_arcs.iter_mut().flatten().for_each(flip);
    for shape in board.layer_shapes.values_mut() {
        shape.outline.iter_mut().for_each(flip);
        shape.arcs.iter_mut().flatten().for_each(flip);
    }
    board
        .footprints
        .iter_mut()
        .for_each(|f| flip(&mut f.position));
    for t in &mut board.tracks {
        flip(&mut t.start);
        flip(&mut t.end);
        t.arc.iter_mut().for_each(flip);
    }
    board.vias.iter_mut().for_each(|v| flip(&mut v.position));
    board
        .fiducials
        .iter_mut()
        .for_each(|f| flip(&mut f.position));
    for tie in &mut board.netties {
        flip(&mut tie.position);
        tie.rotation = normal(-tie.rotation);
    }
    for hole in &mut board.holes {
        flip(&mut hole.position);
        hole.end.iter_mut().for_each(flip);
    }
    board.datums.iter_mut().for_each(|d| flip(&mut d.position));
    for zone in &mut board.zones {
        zone.outline.iter_mut().for_each(flip);
        zone.cutouts.iter_mut().flatten().for_each(flip);
    }
    for cutout in &mut board.cutouts {
        match &mut cutout.shape {
            CutoutShape::Circle { center, .. } => flip(center),
            CutoutShape::Path { points, arcs } => {
                points.iter_mut().for_each(flip);
                arcs.iter_mut().flatten().for_each(flip);
            }
        }
    }
    for text in &mut board.texts {
        flip(&mut text.position);
        text.rotation = normal(-text.rotation);
    }
    for area in &mut board.rule_areas {
        if area.footprint_ref.is_none() {
            area.region.y = height - area.region.y - area.region.height;
        }
    }
    for shape in board.user_layers.iter_mut().flat_map(|l| &mut l.shapes) {
        match shape {
            ArtShape::Line { start, end } => {
                flip(start);
                flip(end);
            }
            ArtShape::Rect {
                y,
                height: tall,
                rotate,
                ..
            } => {
                *y = height - *y - *tall;
                *rotate = -*rotate;
            }
            ArtShape::Circle { center, .. } => flip(center),
            ArtShape::Poly { points } => points.iter_mut().for_each(flip),
            ArtShape::Text { at, .. } => flip(at),
        }
    }
}
