//! Pure 3D mesh builder for the board. No rendering. No UI types.
//! # Rules
//! - Engine, MCP and later viewers share the triangle lists.
//! - x and y are board millimetres, matching the STEP and VRML writers. z is up.
//! - The slab sits from z = 0 to board thickness. Triangles wind counter-clockwise from outside.
//! - The mesh holds the slab, holes, copper prisms, mask, silk and one body per footprint.
//! - [`crate::parametric_body`] builds bodies with leads and pin-1 marks.
//! - [`model_matrix`] and [`with_models`] place loaded models. [`BoardMesh::warnings`] names skips.
//! # Dependencies
//! - crates/io/src/parametric_body.rs (parametric footprint bodies)
#[path = "board_mesh_bench.rs"]
mod board_mesh_bench;
use crate::mesh_material::{MaterialClass, parametric_body_material};
use crate::model_load::LoadedModel;
use crate::parametric_body::ParametricBody;
pub use board_mesh_bench::bench_project_600_parts;
use pcbcraft_doc::{ArtKind, ArtShape, Footprint, Id, Layer, Pad, Project};
use pcbcraft_geom::Point;
use pcbcraft_geom::poly::{Region, difference};
use pcbcraft_library::Model3D;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Copper foil thickness in millimetres (one ounce).
pub const COPPER_THICKNESS: f64 = 0.035;
/// Solder mask thickness above copper in millimetres.
pub const MASK_THICKNESS: f64 = 0.02;
/// Silk screen ink thickness in millimetres.
pub const SILK_THICKNESS: f64 = 0.02;
/// Mask opening grown around every pad, in millimetres.
const MASK_MARGIN: f64 = 0.05;
/// Largest triangle count one mesh may hold.
pub const MAX_TRIANGLES: usize = 600_000;
const MAX_RING: usize = 256;
const MAX_MERGED_VERTICES: usize = 12_000;
const MAX_HOLES_PER_POLYGON: usize = 2_000;
const EPS: f64 = 1e-9;
/// How far part marking text stands above the top of its body, in millimetres.
const DECAL_RAISE: f64 = 0.06;

/// Labels each top-level part of a [`BoardMesh`] so a viewer can group and
/// toggle whole parts without touching their triangles.
///
/// # Rules
/// - `name` is a stable id used in JSON output, so never rename a variant or
///   its string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// The bare board slab.
    Board,
    /// Copper foil on the top side.
    CopperTop,
    /// Copper foil on the bottom side.
    CopperBottom,
    /// Optical assembly marks on the top face, kept apart from the copper so they stand out.
    MarkTop,
    /// Optical assembly marks on the bottom face.
    MarkBottom,
    /// Solder mask on the top side.
    MaskTop,
    /// Solder mask on the bottom side.
    MaskBottom,
    /// Silkscreen ink on the top side.
    SilkTop,
    /// Silkscreen ink on the bottom side.
    SilkBottom,
    /// A placed footprint body or its loaded model shell.
    Body,
    /// Metal terminals of a part body: chip end caps, gull-wing leads, header pins.
    Lead,
}
impl PartKind {
    /// Stable string id for JSON and viewers, one per variant.
    pub fn name(self) -> &'static str {
        match self {
            Self::Board => "board",
            Self::CopperTop => "copper_top",
            Self::CopperBottom => "copper_bottom",
            Self::MarkTop => "mark_top",
            Self::MarkBottom => "mark_bottom",
            Self::MaskTop => "mask_top",
            Self::MaskBottom => "mask_bottom",
            Self::SilkTop => "silk_top",
            Self::SilkBottom => "silk_bottom",
            Self::Body => "body",
            Self::Lead => "lead",
        }
    }
}

/// Which parts to build. All on by default.
///
/// Callers pick the groups they display; `Default` turns everything on so a
/// full board never silently loses copper or bodies.
///
/// # Rules
/// - A new group gets a flag here and defaults to off only when skipping it
///   is a real cost saving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshLayers {
    /// Board slab with outline and drills.
    pub board: bool,
    /// Top and bottom copper artwork.
    pub copper: bool,
    /// Top and bottom solder mask sheets.
    pub mask: bool,
    /// Top and bottom silk strokes.
    pub silk: bool,
    /// Parametric or loaded component bodies.
    pub bodies: bool,
    /// Part marking text raised on the top of bodies; only drawn with `bodies`.
    pub marking: bool,
}
impl Default for MeshLayers {
    fn default() -> Self {
        Self {
            board: true,
            copper: true,
            mask: true,
            silk: true,
            bodies: true,
            marking: true,
        }
    }
}

/// Where a model file belongs, as a row-major 4x4 matrix taking the model's
/// own millimetre coordinates to board coordinates.
///
/// # Rules
/// - The matrix is already in board coordinates; consumers only apply it.
///
/// # Do not
/// - Compose a second matrix at the call site; `model_matrix` is the one
///   source.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelPlacement {
    /// Path to the model file on disk, when not preloaded from the footprint.
    pub path: String,
    /// Part name inside a companion CAD project, when the file holds more than one.
    pub cad_part: Option<String>,
    /// Row-major 4x4 matrix from model millimetres to board millimetres.
    pub matrix: [f64; 16],
    /// True once [`with_models`] replaced the default box by the file's triangles.
    pub loaded: bool,
    /// Decoded from the footprint when the project carries a compact model.
    pub preloaded: Option<std::sync::Arc<LoadedModel>>,
}

/// Shared triangle list for instanced part bodies and loaded models.
///
/// Bodies of the same kind and size are identical, so the builder keeps one
/// prototype plus a matrix per placement instead of rebuilding triangles.
///
/// # Dependencies
/// - crates/io/src/parametric_body.rs
#[derive(Clone, Debug, PartialEq)]
pub struct BodyPrototype {
    /// Vertex positions in local millimetres before [`apply_matrix`].
    pub positions: Vec<[f64; 3]>,
    /// Triangle corner indices into [`Self::positions`].
    pub indices: Vec<u32>,
    /// Main package shell triangles before pin posts, for level-of-detail.
    pub shell_triangles: u32,
    /// Diffuse colour 0..1 when the source had a single body colour.
    pub color: Option<[f32; 3]>,
    /// One material per triangle, in index order; empty when the source had none.
    pub materials: Vec<MaterialClass>,
    /// sRGB 0..1 for triangles with [`MaterialClass::Authored`]; same length as `materials`.
    pub authored_colors: Vec<[f32; 3]>,
}

/// One named triangle list.
///
/// One named triangle list: the slab, the copper, the mask, the silk, or one
/// placed body, tagged with its [`PartKind`].
///
/// Vertices, normals and per-triangle material ids are parallel arrays. The
/// methods on this type read them; only the private builder inside this file
/// writes them. `flattened` and `world_bounds` let a viewer collapse or frame
/// a part without walking the triangles itself.
///
/// # Do not
/// - Sort or reorder the triangles: consumers index them by position.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshPart {
    /// Which layer group this part belongs to.
    pub kind: PartKind,
    /// Viewer id, unique among parts of the same kind.
    pub name: String,
    /// Id of the component when this part belongs to one placed component.
    pub component: Option<Id>,
    /// Package family of a parametric body, such as `chip` or `soic`.
    pub family: Option<String>,
    /// Where a body height came from: `default`, `field`, or `footprint`.
    pub height_source: Option<&'static str>,
    /// The placement a loaded model would take, when the footprint names one.
    pub model: Option<ModelPlacement>,
    /// Diffuse colour 0..1 from a loaded model file, when it has one.
    pub color: Option<[f32; 3]>,
    /// Instanced body geometry in local millimetres; [`Self::instance`] places it.
    pub prototype: Option<Arc<BodyPrototype>>,
    /// Row-major 4x4 local-to-board matrix when [`Self::prototype`] is set.
    pub instance: Option<[f64; 16]>,
    /// One material per triangle, in index order.
    pub materials: Vec<MaterialClass>,
    /// sRGB 0..1 for triangles with [`MaterialClass::Authored`]; same length as `materials`.
    pub authored_colors: Vec<[f32; 3]>,
    /// Vertex positions in board millimetres; see the module header for the frame.
    pub positions: Vec<[f64; 3]>,
    /// Triangle corner indices into `positions`.
    pub indices: Vec<u32>,
}
impl MeshPart {
    pub(crate) fn new(kind: PartKind, name: String) -> Self {
        Self {
            kind,
            name,
            component: None,
            family: None,
            height_source: None,
            model: None,
            color: None,
            prototype: None,
            instance: None,
            materials: vec![],
            authored_colors: vec![],
            positions: vec![],
            indices: vec![],
        }
    }
    /// World-space bounds, including instanced bodies.
    pub fn world_bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        if let (Some(proto), Some(m)) = (&self.prototype, &self.instance) {
            let first = apply_matrix(m, *proto.positions.first()?);
            let mut min = first;
            let mut max = first;
            for p in &proto.positions {
                let w = apply_matrix(m, *p);
                min = [min[0].min(w[0]), min[1].min(w[1]), min[2].min(w[2])];
                max = [max[0].max(w[0]), max[1].max(w[1]), max[2].max(w[2])];
            }
            return Some((min, max));
        }
        self.bounds()
    }
    /// The part with its instanced prototype expanded into plain world-space
    /// triangles, for writers that take a flat mesh. A part that is not
    /// instanced comes back unchanged.
    pub fn flattened(&self) -> MeshPart {
        let (Some(proto), Some(m)) = (&self.prototype, &self.instance) else {
            return self.clone();
        };
        let mut out = self.clone();
        out.positions = proto
            .positions
            .iter()
            .map(|p| apply_matrix(m, *p))
            .collect();
        out.indices = proto.indices.clone();
        out.materials = proto.materials.clone();
        out.authored_colors = proto.authored_colors.clone();
        out.prototype = None;
        out.instance = None;
        out
    }
    /// Number of triangles, counting an instanced prototype when present.
    pub fn triangle_count(&self) -> usize {
        if let Some(proto) = &self.prototype {
            return proto.indices.len() / 3;
        }
        self.indices.len() / 3
    }
    /// Vertex count stored on this part or its prototype.
    pub fn stored_vertex_count(&self) -> usize {
        if let Some(proto) = &self.prototype {
            return proto.positions.len();
        }
        self.positions.len()
    }
    /// Axis-aligned bounds in board millimetres, or none when empty.
    pub fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        if self.prototype.is_some() && self.instance.is_some() {
            return self.world_bounds();
        }
        let first = *self.positions.first()?;
        let mut min = first;
        let mut max = first;
        for p in &self.positions {
            min = [min[0].min(p[0]), min[1].min(p[1]), min[2].min(p[2])];
            max = [max[0].max(p[0]), max[1].max(p[1]), max[2].max(p[2])];
        }
        Some((min, max))
    }
}

/// The finished mesh.
///
/// A mesh is one [`MeshPart`] per [`PartKind`] that was requested, plus a
/// warning list. It is plain data: encoders and the 3D tab read it without
/// changing it, and bounds and counts come from the parts, never stored
/// separately.
///
/// # Do not
/// - Rebuild geometry in a getter; every triangle is produced once by
///   `board_mesh_with_dir`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardMesh {
    /// One part per built layer group and placed body.
    pub parts: Vec<MeshPart>,
    /// Human-readable notes for geometry that was skipped or clamped.
    pub warnings: Vec<String>,
}
impl BoardMesh {
    /// Sum of [`MeshPart::stored_vertex_count`] over every part.
    pub fn vertex_count(&self) -> usize {
        self.parts.iter().map(MeshPart::stored_vertex_count).sum()
    }
    /// Sum of [`MeshPart::triangle_count`] over every part.
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(MeshPart::triangle_count).sum()
    }
    /// Union of every part's [`MeshPart::bounds`], or none when all are empty.
    pub fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        let mut found: Option<([f64; 3], [f64; 3])> = None;
        for (lo, hi) in self.parts.iter().filter_map(MeshPart::bounds) {
            found = Some(match found {
                None => (lo, hi),
                Some((min, max)) => (
                    [min[0].min(lo[0]), min[1].min(lo[1]), min[2].min(lo[2])],
                    [max[0].max(hi[0]), max[1].max(hi[1]), max[2].max(hi[2])],
                ),
            });
        }
        found
    }
    /// JSON for the engine and MCP. `geometry` false leaves out the vertex
    /// and index arrays and keeps counts and bounds.
    pub fn to_json(&self, geometry: bool) -> Value {
        let parts: Vec<Value> = self
            .parts
            .iter()
            .map(|part| {
                let mut v = json!({
                    "kind": part.kind.name(),
                    "name": part.name,
                    "vertices": part.stored_vertex_count(),
                    "triangles": part.triangle_count(),
                    "bounds": bounds_json(part.bounds()),
                });
                if let Some(map) = v.as_object_mut() {
                    if let Some(id) = part.component {
                        map.insert("component".into(), json!(id));
                    }
                    if let Some(family) = &part.family {
                        map.insert("family".into(), json!(family));
                        map.insert("source".into(), json!("parametric"));
                    }
                    if let Some(source) = part.height_source {
                        map.insert("height_source".into(), json!(source));
                    }
                    if let Some(model) = &part.model {
                        map.insert(
                            "model".into(),
                            json!({"path": model.path, "matrix": model.matrix.to_vec(), "loaded": model.loaded}),
                        );
                    }
                    if geometry {
                        let (positions, indices) = if let (Some(proto), Some(m)) =
                            (&part.prototype, &part.instance)
                        {
                            let positions: Vec<f64> = proto
                                .positions
                                .iter()
                                .flat_map(|p| rounded(apply_matrix(m, *p)))
                                .collect();
                            (positions, proto.indices.clone())
                        } else {
                            let flat: Vec<f64> =
                                part.positions.iter().flat_map(|p| rounded(*p)).collect();
                            (flat, part.indices.clone())
                        };
                        map.insert("positions".into(), json!(positions));
                        map.insert("indices".into(), json!(indices));
                        let materials = match (&part.prototype, &part.instance) {
                            (Some(proto), Some(_)) => &proto.materials,
                            _ => &part.materials,
                        };
                        if !materials.is_empty() {
                            map.insert(
                                "materials".into(),
                                json!(materials.iter().map(|m| m.name()).collect::<Vec<_>>()),
                            );
                        }
                    }
                }
                v
            })
            .collect();
        json!({
            "units": "millimetres",
            "axes": "x and y are board coordinates, z is up; the board bottom face is z=0",
            "winding": "counter-clockwise seen from outside",
            "vertices": self.vertex_count(),
            "triangles": self.triangle_count(),
            "bounds": bounds_json(self.bounds()),
            "parts": parts,
            "warnings": self.warnings,
        })
    }
}
fn bounds_json(b: Option<([f64; 3], [f64; 3])>) -> Value {
    match b {
        Some((lo, hi)) => json!({"min": rounded(lo).to_vec(), "max": rounded(hi).to_vec()}),
        None => Value::Null,
    }
}
fn r6(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}
fn rounded(p: [f64; 3]) -> [f64; 3] {
    [r6(p[0]), r6(p[1]), r6(p[2])]
}

/// Counts of things skipped, reported once per kind so output stays short.
#[derive(Default)]
struct Warnings {
    counts: BTreeMap<&'static str, usize>,
}
impl Warnings {
    fn note(&mut self, message: &'static str) {
        self.add(message, 1);
    }
    fn add(&mut self, message: &'static str, n: usize) {
        let count = self.counts.entry(message).or_insert(0);
        *count = count.saturating_add(n);
    }
    fn finish(self) -> Vec<String> {
        self.counts
            .into_iter()
            .map(|(m, n)| format!("{n} {m}"))
            .collect()
    }
}

struct Budget {
    triangles: usize,
}
impl Budget {
    fn spend(&mut self, n: usize) -> Result<(), String> {
        self.triangles = self.triangles.saturating_add(n);
        if self.triangles > MAX_TRIANGLES {
            return Err(format!(
                "3D mesh exceeds the limit of {MAX_TRIANGLES} triangles"
            ));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- polygons

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}
fn signed_area(ring: &[Point]) -> f64 {
    let mut sum = 0.0;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum / 2.0
}
fn same(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < EPS && (a.y - b.y).abs() < EPS
}
/// Drop a repeated closing vertex and repeated neighbours, thin very long
/// rings, and wind the result counter-clockwise. None when under 3 vertices
/// or without area.
fn clean_ring(points: &[Point]) -> Option<Vec<Point>> {
    let mut ring: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        if !p.x.is_finite() || !p.y.is_finite() {
            return None;
        }
        if ring.last().is_none_or(|last| !same(*last, *p)) {
            ring.push(*p);
        }
    }
    while ring.len() > 1
        && ring
            .first()
            .zip(ring.last())
            .is_some_and(|(a, b)| same(*a, *b))
    {
        ring.pop();
    }
    while ring.len() > MAX_RING {
        ring = ring.into_iter().step_by(2).collect();
    }
    if ring.len() < 3 {
        return None;
    }
    let area = signed_area(&ring);
    if area.abs() < 1e-12 {
        return None;
    }
    if area < 0.0 {
        ring.reverse();
    }
    Some(ring)
}
fn point_in_polygon(ring: &[Point], p: Point) -> bool {
    let mut inside = false;
    let mut j = ring.len().saturating_sub(1);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}
fn on_segment(a: Point, b: Point, p: Point) -> bool {
    cross(a, b, p).abs() <= 1e-9
        && p.x >= a.x.min(b.x) - 1e-9
        && p.x <= a.x.max(b.x) + 1e-9
        && p.y >= a.y.min(b.y) - 1e-9
        && p.y <= a.y.max(b.y) + 1e-9
}
/// True when the closed segments share any point.
fn segments_touch(a: Point, b: Point, c: Point, d: Point) -> bool {
    let d1 = cross(a, b, c);
    let d2 = cross(a, b, d);
    let d3 = cross(c, d, a);
    let d4 = cross(c, d, b);
    if ((d1 > 1e-9 && d2 < -1e-9) || (d1 < -1e-9 && d2 > 1e-9))
        && ((d3 > 1e-9 && d4 < -1e-9) || (d3 < -1e-9 && d4 > 1e-9))
    {
        return true;
    }
    on_segment(a, b, c) || on_segment(a, b, d) || on_segment(c, d, a) || on_segment(c, d, b)
}
fn ring_bounds(ring: &[Point]) -> (Point, Point) {
    let mut lo = Point::new(f64::MAX, f64::MAX);
    let mut hi = Point::new(f64::MIN, f64::MIN);
    for p in ring {
        lo.x = lo.x.min(p.x);
        lo.y = lo.y.min(p.y);
        hi.x = hi.x.max(p.x);
        hi.y = hi.y.max(p.y);
    }
    (lo, hi)
}
fn bounds_overlap(a: &(Point, Point), b: &(Point, Point)) -> bool {
    a.0.x <= b.1.x && b.0.x <= a.1.x && a.0.y <= b.1.y && b.0.y <= a.1.y
}
/// Whether any edge of `a` touches any edge of `b`.
fn edges_conflict(a: &[Point], b: &[Point]) -> bool {
    for i in 0..a.len() {
        let (p, q) = (a[i], a[(i + 1) % a.len()]);
        for j in 0..b.len() {
            if segments_touch(p, q, b[j], b[(j + 1) % b.len()]) {
                return true;
            }
        }
    }
    false
}
fn rings_conflict(a: &[Point], b: &[Point]) -> bool {
    edges_conflict(a, b)
        || a.first().is_some_and(|p| point_in_polygon(b, *p))
        || b.first().is_some_and(|p| point_in_polygon(a, *p))
}
/// Keep the holes that lie wholly inside the outline and touch no other
/// kept hole; the rest cannot be cut without breaking the polygon.
fn usable_holes(outer: &[Point], holes: Vec<Vec<Point>>, skipped: &mut usize) -> Vec<Vec<Point>> {
    let outer_bounds = ring_bounds(outer);
    let mut kept: Vec<(Vec<Point>, (Point, Point))> = vec![];
    for hole in holes {
        let b = ring_bounds(&hole);
        let inside = b.0.x > outer_bounds.0.x
            && b.1.x < outer_bounds.1.x
            && b.0.y > outer_bounds.0.y
            && b.1.y < outer_bounds.1.y
            && hole.iter().all(|p| point_in_polygon(outer, *p))
            && !edges_conflict(outer, &hole);
        let clear = kept
            .iter()
            .all(|(other, ob)| !bounds_overlap(&b, ob) || !rings_conflict(&hole, other));
        if inside && clear && kept.len() < MAX_HOLES_PER_POLYGON {
            kept.push((hole, b));
        } else {
            *skipped += 1;
        }
    }
    kept.into_iter().map(|(h, _)| h).collect()
}
/// One surface to extrude: a counter-clockwise outline and the holes inside it.
type Surface = (Vec<Point>, Vec<Vec<Point>>);

/// Apply cut-outs to an outline before it is extruded. Each ring is paired with
/// true when it is a cut-out.
///
/// A cut-out that crosses the outline or overlaps another ring is merged with
/// every ring it touches and subtracted from the outline, which may leave a
/// notch or split the surface. Two drill holes that overlap each other merge
/// the same way. Other rings stay as holes, in their given order.
///
/// # Dependencies
/// - crates/geom/src/poly.rs (`difference`)
fn carve(outline: &[Point], rings: Vec<(Vec<Point>, bool)>) -> Vec<Surface> {
    let bounds: Vec<(Point, Point)> = rings.iter().map(|(r, _)| ring_bounds(r)).collect();
    let touch = |i: usize, j: usize| {
        i != j && bounds_overlap(&bounds[i], &bounds[j]) && rings_conflict(&rings[i].0, &rings[j].0)
    };
    let mut merged = vec![false; rings.len()];
    let merge_seed = |i: usize| {
        let (ring, cutout) = &rings[i];
        if *cutout {
            !ring.iter().all(|p| point_in_polygon(outline, *p))
                || edges_conflict(outline, ring)
                || (0..rings.len()).any(|j| touch(i, j))
        } else {
            (0..rings.len()).any(|j| i != j && !rings[j].1 && touch(i, j))
        }
    };
    let mut queue: Vec<usize> = (0..rings.len()).filter(|&i| merge_seed(i)).collect();
    for &i in &queue {
        merged[i] = true;
    }
    while let Some(i) = queue.pop() {
        for (j, taken) in merged.iter_mut().enumerate() {
            if !*taken && touch(i, j) {
                *taken = true;
                queue.push(j);
            }
        }
    }
    let mut cut: Region = vec![];
    let mut free: Vec<Vec<Point>> = vec![];
    for ((ring, _), taken) in rings.into_iter().zip(merged) {
        if taken {
            cut.push(vec![ring]);
        } else {
            free.push(ring);
        }
    }
    if cut.is_empty() {
        return vec![(outline.to_vec(), free)];
    }
    let mut surfaces: Vec<Surface> = difference(&[vec![outline.to_vec()]], &cut)
        .iter()
        .filter_map(|piece| {
            let (outer, inner) = piece.split_first()?;
            Some((
                clean_ring(outer)?,
                inner.iter().filter_map(|r| clean_ring(r)).collect(),
            ))
        })
        .collect();
    let mut outside = vec![];
    for ring in free {
        let home = ring.first().and_then(|p| {
            surfaces
                .iter()
                .position(|(outer, _)| point_in_polygon(outer, *p))
        });
        match home {
            Some(i) => surfaces[i].1.push(ring),
            None => outside.push(ring),
        }
    }
    // A ring outside every surface is left for `prism` to report as not cut.
    if let Some(first) = surfaces.first_mut() {
        first.1.extend(outside);
    }
    surfaces
}
/// Split one copper pad or via ring for extrusion, cutting every drill that
/// touches it, including overlapping drills on other pads or vias.
fn copper_cut_surfaces(outer: &[Point], drill_rings: &[Vec<Point>]) -> Vec<Surface> {
    let outer_bounds = ring_bounds(outer);
    let touches: Vec<(Vec<Point>, bool)> = drill_rings
        .iter()
        .filter(|d| {
            let db = ring_bounds(d);
            bounds_overlap(&outer_bounds, &db) && rings_conflict(outer, d)
        })
        .cloned()
        .map(|ring| {
            let wholly_inside =
                ring.iter().all(|p| point_in_polygon(outer, *p)) && !edges_conflict(outer, &ring);
            (ring, !wholly_inside)
        })
        .collect();
    if touches.is_empty() {
        vec![(outer.to_vec(), vec![])]
    } else {
        carve(outer, touches)
    }
}

/// Outline pieces and inner holes for the board STEP solid, after the same
/// carve rules as the 3D slab.
pub(crate) fn step_board_surfaces_for_solid(
    outline: &[Point],
    cutouts: &[pcbcraft_doc::Cutout],
) -> Result<Vec<Surface>, String> {
    let outline = clean_ring(outline).ok_or_else(|| "board outline has no area".to_string())?;
    let rings: Vec<(Vec<Point>, bool)> = cutouts
        .iter()
        .filter_map(|cut| {
            let ring = match cut.as_circle() {
                Some((center, radius)) => clean_ring(&circle_ring(center, radius))?,
                None => clean_ring(&cut.ring(pcbcraft_doc::CUTOUT_CHORD_ERROR))?,
            };
            Some((ring, true))
        })
        .collect();
    Ok(carve(&outline, rings))
}

fn convex(ring: &[Point]) -> bool {
    (0..ring.len()).all(|i| {
        cross(
            ring[i],
            ring[(i + 1) % ring.len()],
            ring[(i + 2) % ring.len()],
        ) > 1e-12
    })
}
fn in_triangle(a: Point, b: Point, c: Point, p: Point) -> bool {
    cross(a, b, p) >= -1e-12 && cross(b, c, p) >= -1e-12 && cross(c, a, p) >= -1e-12
}
/// Ear clipping over one counter-clockwise ring that may carry bridge
/// duplicates. Triangles index into `pts`.
fn ear_clip(pts: &[Point]) -> Option<Vec<[usize; 3]>> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let mut prev: Vec<usize> = (0..n).map(|i| (i + n - 1) % n).collect();
    let mut next: Vec<usize> = (0..n).map(|i| (i + 1) % n).collect();
    let mut remaining = n;
    let mut tris: Vec<[usize; 3]> = Vec::with_capacity(n.saturating_sub(2));
    let mut cur = 0usize;
    let mut idle = 0usize;
    while remaining > 3 {
        let (p, nx) = (prev[cur], next[cur]);
        let c = cross(pts[p], pts[cur], pts[nx]);
        let mut done = false;
        if c.abs() <= 1e-12 {
            done = true;
        } else if c > 0.0 {
            let mut ear = true;
            let mut v = next[nx];
            while v != p {
                let q = pts[v];
                if !same(q, pts[p])
                    && !same(q, pts[cur])
                    && !same(q, pts[nx])
                    && in_triangle(pts[p], pts[cur], pts[nx], q)
                {
                    ear = false;
                    break;
                }
                v = next[v];
            }
            if ear {
                tris.push([p, cur, nx]);
                done = true;
            }
        }
        cur = nx;
        if done {
            next[p] = nx;
            prev[nx] = p;
            remaining -= 1;
            idle = 0;
        } else {
            idle += 1;
            if idle > remaining {
                return None;
            }
        }
    }
    let (a, b) = (next[cur], prev[cur]);
    if cross(pts[b], pts[cur], pts[a]) > 1e-12 {
        tris.push([b, cur, a]);
    }
    Some(tris)
}
fn edges_clear(h: Point, v: Point, rings: &[&[Point]]) -> bool {
    for ring in rings {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            if same(a, h) || same(b, h) || same(a, v) || same(b, v) {
                continue;
            }
            if segments_touch(h, v, a, b) {
                return false;
            }
        }
    }
    true
}
type Triangulation = (Vec<Point>, Vec<[usize; 3]>);
/// Triangulate a counter-clockwise outline with clockwise holes. Returns the
/// vertex list the triangles index into, or None when the shape defeats the
/// clipper.
fn triangulate(outer: &[Point], holes: &[Vec<Point>]) -> Option<Triangulation> {
    if holes.is_empty() {
        if outer.len() == 3 || convex(outer) {
            let tris = (1..outer.len().saturating_sub(1))
                .map(|i| [0, i, i + 1])
                .collect();
            return Some((outer.to_vec(), tris));
        }
        return ear_clip(outer).map(|t| (outer.to_vec(), t));
    }
    let mut order: Vec<usize> = (0..holes.len()).collect();
    let max_x = |h: &[Point]| h.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    order.sort_by(|a, b| {
        max_x(&holes[*b])
            .total_cmp(&max_x(&holes[*a]))
            .then(a.cmp(b))
    });
    let mut ring: Vec<Point> = outer.to_vec();
    for (done, &hi) in order.iter().enumerate() {
        let hole = &holes[hi];
        let start = hole.iter().enumerate().fold(
            0usize,
            |best, (i, p)| if p.x > hole[best].x { i } else { best },
        );
        let h = hole[start];
        let mut candidates: Vec<usize> = (0..ring.len()).collect();
        candidates.sort_by(|a, b| {
            ring[*a]
                .distance(h)
                .total_cmp(&ring[*b].distance(h))
                .then(a.cmp(b))
        });
        let mut blockers: Vec<&[Point]> = vec![ring.as_slice(), hole.as_slice()];
        for &later in order.iter().skip(done + 1) {
            blockers.push(holes[later].as_slice());
        }
        let mut bridge = None;
        for &c in candidates.iter().take(256) {
            let v = ring[c];
            let mid = Point::new((h.x + v.x) / 2.0, (h.y + v.y) / 2.0);
            if edges_clear(h, v, &blockers)
                && point_in_polygon(outer, mid)
                && !holes.iter().any(|other| point_in_polygon(other, mid))
            {
                bridge = Some(c);
                break;
            }
        }
        let c = bridge?;
        let mut merged: Vec<Point> = Vec::with_capacity(ring.len() + hole.len() + 2);
        merged.extend_from_slice(&ring[..=c]);
        for k in 0..hole.len() {
            merged.push(hole[(start + k) % hole.len()]);
        }
        merged.push(h);
        merged.extend_from_slice(&ring[c..]);
        ring = merged;
        if ring.len() > MAX_MERGED_VERTICES {
            return None;
        }
    }
    ear_clip(&ring).map(|t| (ring, t))
}

// ----------------------------------------------------------------- builder

struct Builder<'a> {
    part: MeshPart,
    budget: &'a mut Budget,
    cap_mat: MaterialClass,
    wall_mat: MaterialClass,
}
impl Builder<'_> {
    fn vertex(&mut self, x: f64, y: f64, z: f64) -> u32 {
        self.part.positions.push([x, y, z]);
        u32::try_from(self.part.positions.len().saturating_sub(1)).unwrap_or(u32::MAX)
    }
    fn push_material(&mut self, mat: MaterialClass, authored: [f32; 3]) {
        self.part.materials.push(mat);
        self.part.authored_colors.push(authored);
    }
    fn tri(&mut self, a: u32, b: u32, c: u32, mat: MaterialClass) {
        self.part.indices.extend([a, b, c]);
        self.push_material(mat, [0.0; 3]);
    }
    /// Extrude a counter-clockwise ring with optional holes from z0 to z1.
    /// Returns false when the shape could not be triangulated.
    fn prism(
        &mut self,
        outer: &[Point],
        holes: Vec<Vec<Point>>,
        z0: f64,
        z1: f64,
        warnings: &mut Warnings,
    ) -> Result<bool, String> {
        let mut skipped = 0usize;
        let holes: Vec<Vec<Point>> = usable_holes(outer, holes, &mut skipped)
            .into_iter()
            .map(|mut h| {
                h.reverse();
                h
            })
            .collect();
        for _ in 0..skipped {
            warnings.note("holes overlapped or left their polygon and were not cut");
        }
        let (cut, verts, tris) = match if holes.is_empty() {
            None
        } else {
            triangulate(outer, &holes)
        } {
            Some((v, t)) => (true, v, t),
            None => match triangulate(outer, &[]) {
                Some((v, t)) => {
                    if !holes.is_empty() {
                        warnings.add(
                            "holes were left out because their surface could not be triangulated",
                            holes.len(),
                        );
                    }
                    (false, v, t)
                }
                None => {
                    warnings.note("polygons could not be triangulated and were skipped");
                    return Ok(false);
                }
            },
        };
        let wall_edges = if cut {
            outer.len() + holes.iter().map(Vec::len).sum::<usize>()
        } else {
            outer.len()
        };
        self.budget
            .spend(tris.len().saturating_mul(2).saturating_add(wall_edges * 2))?;
        let top: Vec<u32> = verts.iter().map(|p| self.vertex(p.x, p.y, z1)).collect();
        let bottom: Vec<u32> = verts.iter().map(|p| self.vertex(p.x, p.y, z0)).collect();
        for t in &tris {
            self.tri(top[t[0]], top[t[1]], top[t[2]], self.cap_mat);
            self.tri(bottom[t[0]], bottom[t[2]], bottom[t[1]], self.cap_mat);
        }
        self.walls(outer, z0, z1);
        if cut {
            for hole in &holes {
                self.walls(hole, z0, z1);
            }
        }
        Ok(true)
    }
    /// Side faces; the face normal is on the right of the walking direction,
    /// so counter-clockwise rings face out and clockwise rings face inward.
    fn walls(&mut self, ring: &[Point], z0: f64, z1: f64) {
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let a0 = self.vertex(a.x, a.y, z0);
            let b0 = self.vertex(b.x, b.y, z0);
            let b1 = self.vertex(b.x, b.y, z1);
            let a1 = self.vertex(a.x, a.y, z1);
            self.tri(a0, b0, b1, self.wall_mat);
            self.tri(a0, b1, a1, self.wall_mat);
        }
    }
}

fn board_part_materials(kind: PartKind, gold_finish: bool) -> (MaterialClass, MaterialClass) {
    match kind {
        PartKind::Board => (MaterialClass::Ceramic, MaterialClass::Ceramic),
        PartKind::CopperTop | PartKind::CopperBottom | PartKind::MarkTop | PartKind::MarkBottom => {
            if gold_finish {
                (MaterialClass::GoldContact, MaterialClass::GoldContact)
            } else {
                (MaterialClass::TinLead, MaterialClass::TinLead)
            }
        }
        PartKind::MaskTop | PartKind::MaskBottom => {
            (MaterialClass::MouldCompound, MaterialClass::MouldCompound)
        }
        PartKind::SilkTop | PartKind::SilkBottom => {
            (MaterialClass::Marking, MaterialClass::Marking)
        }
        PartKind::Body => (MaterialClass::MouldCompound, MaterialClass::MouldCompound),
        PartKind::Lead => (MaterialClass::TinLead, MaterialClass::TinLead),
    }
}

fn new_builder<'a>(
    part: MeshPart,
    budget: &'a mut Budget,
    cap: MaterialClass,
    wall: MaterialClass,
) -> Builder<'a> {
    Builder {
        part,
        budget,
        cap_mat: cap,
        wall_mat: wall,
    }
}

// --------------------------------------------------------------- transforms

pub(crate) fn to_board(fp: &Footprint, local: Point) -> Point {
    fp.place(local)
}
pub(crate) fn map_ring(fp: &Footprint, local: &[Point]) -> Vec<Point> {
    local.iter().map(|p| to_board(fp, *p)).collect()
}
fn circle_segments(radius: f64) -> usize {
    if radius < 0.5 {
        12
    } else if radius < 2.0 {
        24
    } else {
        36
    }
}
pub(crate) fn circle_ring(center: Point, radius: f64) -> Vec<Point> {
    let n = circle_segments(radius);
    (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * (i as f64) / (n as f64);
            Point::new(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}
/// A stadium outline around the segment `a` to `b`: the shape a routed slot
/// leaves, with half-circle caps at each centre.
fn capsule_ring(a: Point, b: Point, radius: f64) -> Vec<Point> {
    let mut points = Vec::new();
    let length = a.distance(b);
    if length < 1e-6 {
        return circle_ring(a, radius);
    }
    let n = circle_segments(radius).max(8);
    let axis = (b.y - a.y).atan2(b.x - a.x);
    let half = std::f64::consts::PI;
    // Counter-clockwise: the cap around `b` sweeps from its right side to its
    // left side, then the cap around `a` sweeps from the left side back to the
    // right, so the straight edges join the caps without a gap.
    for i in 0..=n {
        let angle = axis - half / 2.0 + half * (i as f64) / (n as f64);
        points.push(Point::new(
            b.x + radius * angle.cos(),
            b.y + radius * angle.sin(),
        ));
    }
    for i in 0..=n {
        let angle = axis + half / 2.0 + half * (i as f64) / (n as f64);
        points.push(Point::new(
            a.x + radius * angle.cos(),
            a.y + radius * angle.sin(),
        ));
    }
    clean_ring(&points).unwrap_or_default()
}
pub(crate) fn grow(ring: &[Point], margin: f64) -> Vec<Point> {
    let (lo, hi) = ring_bounds(ring);
    let (hx, hy) = ((hi.x - lo.x) / 2.0, (hi.y - lo.y) / 2.0);
    let (cx, cy) = ((hi.x + lo.x) / 2.0, (hi.y + lo.y) / 2.0);
    let sx = if hx > EPS { (hx + margin) / hx } else { 1.0 };
    let sy = if hy > EPS { (hy + margin) / hy } else { 1.0 };
    ring.iter()
        .map(|p| Point::new(cx + (p.x - cx) * sx, cy + (p.y - cy) * sy))
        .collect()
}
fn stroke_ring(a: Point, b: Point, width: f64) -> Option<Vec<Point>> {
    let len = a.distance(b);
    if len < 1e-6 {
        return None;
    }
    let (dx, dy) = ((b.x - a.x) / len, (b.y - a.y) / len);
    let (nx, ny) = (-dy * width / 2.0, dx * width / 2.0);
    clean_ring(&[
        Point::new(a.x - nx, a.y - ny),
        Point::new(b.x - nx, b.y - ny),
        Point::new(b.x + nx, b.y + ny),
        Point::new(a.x + nx, a.y + ny),
    ])
}

/// Row-major 4x4 matrix that places a footprint's 3D model on the board.
///
/// The model's own transform is: scale first, then turn about X by minus rx,
/// then about Y by minus ry, then about Z by minus rz, then offset in
/// millimetres. The footprint's position and rotation (about Z, sign
/// matching the 2D canvas) come after that. A bottom-side part is flipped
/// about the board plane: the model matrix applies inside the footprint
/// frame before the flip, so a model offset of +1 mm in z ends up 1 mm below
/// the bottom face. Front parts stand on the top face at `thickness`.
pub fn model_matrix(
    model: &Model3D,
    position: Point,
    rotation: f64,
    bottom: bool,
    thickness: f64,
) -> [f64; 16] {
    let scale = diag(model.scale[0], model.scale[1], model.scale[2]);
    let turn = mul(
        &rot_z(-model.rotate[2]),
        &mul(&rot_y(-model.rotate[1]), &rot_x(-model.rotate[0])),
    );
    let local = mul(
        &translate(model.offset[0], model.offset[1], model.offset[2]),
        &mul(&turn, &scale),
    );
    let flip = if bottom {
        rot_y(180.0)
    } else {
        diag(1.0, 1.0, 1.0)
    };
    let footprint = mul(
        &translate(position.x, position.y, if bottom { 0.0 } else { thickness }),
        &mul(&rot_z(rotation), &flip),
    );
    mul(&footprint, &local)
}
fn hash_solid(solid: &crate::parametric_body::Solid, state: &mut impl Hasher) {
    solid.z0.to_bits().hash(state);
    solid.z1.to_bits().hash(state);
    for p in &solid.ring {
        p.x.to_bits().hash(state);
        p.y.to_bits().hash(state);
    }
}

/// Key of a parametric body prototype: two bodies with the same shape and side
/// share one prototype and differ only by their placement matrix.
fn parametric_body_key(body: &ParametricBody, bottom: bool, marking: bool) -> u64 {
    let mut state = std::collections::hash_map::DefaultHasher::new();
    marking_text(body, marking).hash(&mut state);
    body.family.hash(&mut state);
    body.height.to_bits().hash(&mut state);
    body.standoff.to_bits().hash(&mut state);
    bottom.hash(&mut state);
    for p in &body.ring {
        p.x.to_bits().hash(&mut state);
        p.y.to_bits().hash(&mut state);
    }
    for group in [&body.leads, &body.pins, &body.extras] {
        group.len().hash(&mut state);
        for solid in group {
            hash_solid(solid, &mut state);
        }
    }
    for solid in [&body.pin1_chamfer, &body.polarity].into_iter().flatten() {
        hash_solid(solid, &mut state);
    }
    state.finish()
}

/// The marking text a body shows, when marking is on and the top face is flat.
///
/// Why: bodies with solids stacked on top (domes, cans, keys) have no flat
/// face to print on, so they show no text.
fn marking_text(body: &ParametricBody, marking: bool) -> Option<&str> {
    if !marking || !body.extras.is_empty() {
        return None;
    }
    body.decal.as_deref().filter(|t| !t.is_empty())
}

/// A footprint-space ring mirrored into the y up frame of the part, and flipped
/// across its vertical axis for a part on the bottom side.
fn local_ring(ring: &[Point], bottom: bool) -> Vec<Point> {
    let mut out: Vec<Point> = ring
        .iter()
        .map(|p| Point::new(if bottom { -p.x } else { p.x }, -p.y))
        .collect();
    // One mirror reverses the winding; two keep it.
    if !bottom {
        out.reverse();
    }
    out
}

/// Footprint pose for a parametric body prototype (local mm to board mm).
pub fn footprint_body_matrix(fp: &Footprint, bottom: bool, thickness: f64) -> [f64; 16] {
    let z = if bottom { 0.0 } else { thickness };
    mul(
        &translate(fp.position.x, fp.position.y, z),
        &rot_z(fp.rotation),
    )
}

fn build_parametric_prototype(
    body: &ParametricBody,
    bottom: bool,
    marking: bool,
    budget: &mut Budget,
    warnings: &mut Warnings,
) -> Result<BodyPrototype, String> {
    let compound = parametric_body_material(body.family, body.height);
    let mut b = new_builder(
        MeshPart::new(PartKind::Body, "prototype".into()),
        budget,
        compound,
        compound,
    );
    // A bottom-side part hangs below the board: z runs downward from the seat.
    let span = |z0: f64, z1: f64| -> (f64, f64) {
        let (lo, hi) = (body.standoff + z0, body.standoff + z1);
        if bottom { (-hi, -lo) } else { (lo, hi) }
    };
    let extrude = |b: &mut Builder<'_>,
                   ring: &[Point],
                   z0: f64,
                   z1: f64,
                   mat: MaterialClass,
                   warnings: &mut Warnings|
     -> Result<(), String> {
        b.cap_mat = mat;
        b.wall_mat = mat;
        let (lo, hi) = span(z0, z1);
        if let Some(ring) = clean_ring(&local_ring(ring, bottom)) {
            b.prism(&ring, vec![], lo, hi, warnings)?;
        }
        Ok(())
    };
    extrude(&mut b, &body.ring, 0.0, body.height, compound, warnings)?;
    let shell = u32::try_from(b.part.triangle_count()).unwrap_or(u32::MAX);
    for solid in &body.extras {
        extrude(&mut b, &solid.ring, solid.z0, solid.z1, compound, warnings)?;
    }
    for solid in &body.leads {
        extrude(
            &mut b,
            &solid.ring,
            solid.z0,
            solid.z1,
            MaterialClass::TinLead,
            warnings,
        )?;
    }
    for solid in &body.pins {
        extrude(
            &mut b,
            &solid.ring,
            solid.z0,
            solid.z1,
            MaterialClass::TinLead,
            warnings,
        )?;
    }
    for solid in [&body.pin1_chamfer, &body.polarity].into_iter().flatten() {
        extrude(
            &mut b,
            &solid.ring,
            solid.z0,
            solid.z1,
            MaterialClass::Marking,
            warnings,
        )?;
    }
    if let Some(text) = marking_text(body, marking) {
        let (lo, hi) = ring_bounds(&body.ring);
        let dots = decal_rings(
            text,
            (lo.x + hi.x) / 2.0,
            (lo.y + hi.y) / 2.0,
            hi.x - lo.x,
            hi.y - lo.y,
        );
        for dot in &dots {
            extrude(
                &mut b,
                dot,
                body.height,
                body.height + DECAL_RAISE,
                MaterialClass::Marking,
                warnings,
            )?;
        }
    }
    Ok(BodyPrototype {
        positions: b.part.positions,
        indices: b.part.indices,
        shell_triangles: shell,
        color: None,
        materials: b.part.materials,
        authored_colors: b.part.authored_colors,
    })
}

/// What a model lookup answered for one part.
pub enum ModelLookup {
    /// The file is still being read; keep the box for now.
    Loading,
    /// The file loaded.
    Ready(std::sync::Arc<LoadedModel>),
    /// The file cannot be used; the sentence says why.
    Failed(String),
}
/// The load state of one part's model, for the parts list.
///
/// It is the per-model answer inside `ModelLookup` reported to callers of
/// `with_models`; a missing or unreadable model downgrades to the parametric
/// body instead of failing the mesh.
///
/// # Do not
/// - Add a variant without handling it wherever `ModelStatus` is matched.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelStatus {
    /// The file is still being read.
    Loading,
    /// The model replaced the box.
    Loaded,
    /// The box stayed; the sentence says why.
    Failed(String),
}

/// Replace default boxes by model files. For each body that names a model,
/// `lookup` is asked once for the path; a ready model's triangles go through
/// the part's placement matrix and take the box's place. Returns the state
/// per component so the UI can say why a box stayed.
///
/// # Rules
/// The part keeps its component id and `PartKind::Body`, so picking works.
/// A failed or pending model leaves the box untouched.
/// # Dependencies
/// `./model_load.rs` for [`LoadedModel`]; `model_matrix` above for placement.
/// # Do not
/// Do not read files here; the caller owns loading and caching.
pub fn with_models(
    mesh: &mut BoardMesh,
    mut lookup: impl FnMut(&ModelPlacement) -> ModelLookup,
) -> Vec<(Id, ModelStatus)> {
    let mut notes = vec![];
    let mut loaded_ids: Vec<Id> = vec![];
    let mut file_prototypes: HashMap<(String, Option<String>), Arc<BodyPrototype>> = HashMap::new();
    for part in &mut mesh.parts {
        let (Some(id), Some(model)) = (part.component, part.model.as_mut()) else {
            continue;
        };
        if part.kind != PartKind::Body {
            continue;
        }
        let looked = match &model.preloaded {
            Some(m) => ModelLookup::Ready(m.clone()),
            None => lookup(model),
        };
        match looked {
            ModelLookup::Loading => notes.push((id, ModelStatus::Loading)),
            ModelLookup::Failed(reason) => notes.push((id, ModelStatus::Failed(reason))),
            ModelLookup::Ready(m) => {
                let proto = file_prototypes
                    .entry((
                        model.path.clone(),
                        model.cad_part.clone().filter(|p| !p.is_empty()),
                    ))
                    .or_insert_with(|| {
                        Arc::new(BodyPrototype {
                            positions: m.positions.clone(),
                            indices: m.indices.clone(),
                            shell_triangles: u32::try_from(m.indices.len() / 3).unwrap_or(u32::MAX),
                            color: m.color,
                            materials: m.triangle_materials.clone(),
                            authored_colors: m.authored_colors.clone(),
                        })
                    })
                    .clone();
                part.prototype = Some(proto);
                part.instance = Some(model.matrix);
                part.positions.clear();
                part.indices.clear();
                part.family = Some("model".into());
                part.color = m.color;
                model.loaded = true;
                loaded_ids.push(id);
                notes.push((id, ModelStatus::Loaded));
            }
        }
    }
    // A loaded model brings its own terminals and marks; drop the default ones.
    mesh.parts.retain(|p| {
        let detail = p.kind == PartKind::Lead || p.family.as_deref() == Some("mark");
        !(detail && p.component.is_some_and(|c| loaded_ids.contains(&c)))
    });
    notes
}

/// Apply a [`model_matrix`] to one model vertex.
pub fn apply_matrix(m: &[f64; 16], p: [f64; 3]) -> [f64; 3] {
    [
        m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
        m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
        m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
    ]
}
pub(crate) fn diag(x: f64, y: f64, z: f64) -> [f64; 16] {
    [
        x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}
pub(crate) fn translate(x: f64, y: f64, z: f64) -> [f64; 16] {
    [
        1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, y, 0.0, 0.0, 1.0, z, 0.0, 0.0, 0.0, 1.0,
    ]
}
pub(crate) fn rot_x(degrees: f64) -> [f64; 16] {
    let (s, c) = degrees.to_radians().sin_cos();
    [
        1.0, 0.0, 0.0, 0.0, 0.0, c, -s, 0.0, 0.0, s, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}
pub(crate) fn rot_y(degrees: f64) -> [f64; 16] {
    let (s, c) = degrees.to_radians().sin_cos();
    [
        c, 0.0, s, 0.0, 0.0, 1.0, 0.0, 0.0, -s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}
pub(crate) fn rot_z(degrees: f64) -> [f64; 16] {
    let (s, c) = degrees.to_radians().sin_cos();
    [
        c, -s, 0.0, 0.0, s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}
pub(crate) fn mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for row in 0..4 {
        for col in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += a[row * 4 + k] * b[k * 4 + col];
            }
            out[row * 4 + col] = sum;
        }
    }
    out
}

pub(crate) fn rect_ring(cx: f64, cy: f64, w: f64, h: f64) -> Vec<Point> {
    vec![
        Point::new(cx - w / 2.0, cy - h / 2.0),
        Point::new(cx + w / 2.0, cy - h / 2.0),
        Point::new(cx + w / 2.0, cy + h / 2.0),
        Point::new(cx - w / 2.0, cy + h / 2.0),
    ]
}
fn parse_height(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let number = trimmed.strip_suffix("mm").unwrap_or(trimmed).trim();
    let v: f64 = number.parse().ok()?;
    (v.is_finite() && (0.05..=100.0).contains(&v)).then_some(v)
}

fn glyph_rows(ch: char) -> [u8; 3] {
    match ch {
        '0' => [0b111, 0b101, 0b111],
        '1' => [0b010, 0b010, 0b010],
        '2' => [0b111, 0b110, 0b011],
        '3' => [0b111, 0b110, 0b111],
        '4' => [0b101, 0b111, 0b001],
        '5' => [0b111, 0b011, 0b111],
        '6' => [0b111, 0b011, 0b111],
        '7' => [0b111, 0b001, 0b001],
        '8' => [0b111, 0b111, 0b111],
        '9' => [0b111, 0b111, 0b001],
        'A' | 'a' => [0b010, 0b111, 0b101],
        'B' | 'b' => [0b111, 0b101, 0b111],
        'C' | 'c' => [0b111, 0b100, 0b111],
        'D' | 'd' => [0b110, 0b101, 0b110],
        'E' | 'e' => [0b111, 0b100, 0b111],
        'F' | 'f' => [0b111, 0b100, 0b100],
        'G' | 'g' => [0b111, 0b101, 0b111],
        'H' | 'h' => [0b101, 0b111, 0b101],
        'I' | 'i' => [0b111, 0b010, 0b111],
        'K' | 'k' => [0b101, 0b110, 0b101],
        'L' | 'l' => [0b100, 0b100, 0b111],
        'M' | 'm' => [0b101, 0b111, 0b101],
        'N' | 'n' => [0b101, 0b111, 0b101],
        'O' | 'o' => [0b111, 0b101, 0b111],
        'P' | 'p' => [0b111, 0b110, 0b100],
        'R' | 'r' => [0b111, 0b110, 0b101],
        'S' | 's' => [0b111, 0b011, 0b111],
        'T' | 't' => [0b111, 0b010, 0b010],
        'U' | 'u' => [0b101, 0b101, 0b111],
        'V' | 'v' => [0b101, 0b101, 0b010],
        'X' | 'x' => [0b101, 0b010, 0b101],
        'Y' | 'y' => [0b101, 0b111, 0b010],
        'Z' | 'z' => [0b111, 0b010, 0b111],
        '.' => [0b000, 0b000, 0b010],
        '-' => [0b000, 0b111, 0b000],
        ' ' => [0b000, 0b000, 0b000],
        _ => [0b010, 0b010, 0b010],
    }
}

fn decal_rings(text: &str, cx: f64, cy: f64, span_w: f64, span_h: f64) -> Vec<Vec<Point>> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return vec![];
    }
    let char_w = span_w / (chars.len() as f64 * 1.35).max(1.0);
    let char_h = span_h * 0.35;
    let dot = char_w * 0.22;
    let gap = char_w * 0.35;
    let mut rings = Vec::new();
    let total_w = chars.len() as f64 * (char_w + gap) - gap;
    let mut x0 = cx - total_w / 2.0 + char_w / 2.0;
    for ch in chars {
        let upper = if ch.is_ascii_lowercase() {
            ch.to_ascii_uppercase()
        } else {
            ch
        };
        let rows = glyph_rows(upper);
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..3 {
                if bits & (1 << (2 - col)) != 0 {
                    let px = x0 + (col as f64 - 1.0) * char_w * 0.32;
                    let py = cy + (row as f64 - 1.0) * char_h * 0.32;
                    rings.push(rect_ring(px, py, dot, dot));
                }
            }
        }
        x0 += char_w + gap;
    }
    rings
}

// -------------------------------------------------------------------- build

/// Counter-clockwise outer perimeter of the board, without holes or cutouts.
pub fn board_outer_ring(project: &Project) -> Option<Vec<Point>> {
    let outline_points: Vec<Point> = match &project.board.outline {
        Some(o) if o.len() >= 3 => o.clone(),
        _ => vec![
            Point::new(0.0, 0.0),
            Point::new(project.board.width, 0.0),
            Point::new(project.board.width, project.board.height),
            Point::new(0.0, project.board.height),
        ],
    };
    clean_ring(&outline_points)
}

/// Through rings and cut-outs that [`carve`] uses before the slab is extruded.
fn slab_carve_holes(project: &Project) -> Vec<(Vec<Point>, bool)> {
    let mut drills: Vec<Vec<Point>> = vec![];
    for fp in &project.board.footprints {
        for pad in &fp.pads {
            drills.extend(clean_ring(&map_ring(fp, &pad.drill_outline_points())));
        }
    }
    for via in &project.board.vias {
        if via.drill > 0.0 {
            drills.extend(clean_ring(&circle_ring(via.position, via.drill / 2.0)));
        }
    }
    for hole in &project.board.holes {
        if hole.is_slot() {
            drills.extend(clean_ring(&capsule_ring(
                hole.start(),
                hole.finish(),
                hole.diameter / 2.0,
            )));
        } else {
            drills.extend(clean_ring(&circle_ring(hole.position, hole.diameter / 2.0)));
        }
    }
    let cutouts: Vec<Vec<Point>> = project
        .board
        .cutouts
        .iter()
        .filter_map(|cut| match cut.as_circle() {
            Some((center, radius)) => clean_ring(&circle_ring(center, radius)),
            None => clean_ring(&cut.ring(0.01)),
        })
        .collect();
    drills
        .into_iter()
        .map(|ring| (ring, false))
        .chain(cutouts.into_iter().map(|ring| (ring, true)))
        .collect()
}

/// Outer outline of each board surface after cut-outs and through-holes are carved.
pub fn board_carved_outline_rings(project: &Project) -> Result<Vec<Vec<Point>>, String> {
    project.validate()?;
    let outline = board_outer_ring(project)
        .ok_or("board outline has no area, so there is nothing to build")?;
    Ok(carve(&outline, slab_carve_holes(project))
        .into_iter()
        .map(|(outer, _)| outer)
        .collect())
}

/// Build the whole mesh for a validated project.
pub fn board_mesh(p: &Project, layers: MeshLayers) -> Result<BoardMesh, String> {
    board_mesh_with_dir(p, layers, None)
}

/// Like [`board_mesh`], with `design_dir` used to resolve relative model paths.
pub fn board_mesh_with_dir(
    p: &Project,
    layers: MeshLayers,
    design_dir: Option<&std::path::Path>,
) -> Result<BoardMesh, String> {
    p.validate()?;
    let thickness = p.board.thickness;
    let finish = p.board.finish.to_ascii_uppercase();
    let gold_finish = finish.contains("ENIG") || finish.contains("GOLD");
    let mut budget = Budget { triangles: 0 };
    let mut warnings = Warnings::default();
    let mut parts: Vec<MeshPart> = vec![];

    let outline =
        board_outer_ring(p).ok_or("board outline has no area, so there is nothing to build")?;

    let slab_holes = slab_carve_holes(p);
    let drill_rings: Vec<Vec<Point>> = slab_holes
        .iter()
        .filter(|(_, cutout)| !cutout)
        .map(|(ring, _)| ring.clone())
        .collect();

    if layers.board {
        let (cap, wall) = board_part_materials(PartKind::Board, gold_finish);
        let mut b = new_builder(
            MeshPart::new(PartKind::Board, "board".into()),
            &mut budget,
            cap,
            wall,
        );
        let mut built = false;
        for (outer, holes) in carve(&outline, slab_holes.clone()) {
            built |= b.prism(&outer, holes, 0.0, thickness, &mut warnings)?;
        }
        if !built {
            return Err("the board outline could not be triangulated".into());
        }
        parts.push(b.part);
    }

    if layers.copper {
        for (kind, top) in [(PartKind::CopperTop, true), (PartKind::CopperBottom, false)] {
            let (z0, z1) = if top {
                (thickness, thickness + COPPER_THICKNESS)
            } else {
                (-COPPER_THICKNESS, 0.0)
            };
            let side = if top { Layer::Front } else { Layer::Back };
            let (cap, wall) = board_part_materials(kind, gold_finish);
            let mut b = new_builder(
                MeshPart::new(kind, kind.name().into()),
                &mut budget,
                cap,
                wall,
            );
            for fp in &p.board.footprints {
                for pad in &fp.pads {
                    let (front, back, copper) = pad_sides(fp, pad);
                    if !copper || (top && !front) || (!top && !back) {
                        continue;
                    }
                    let Some(ring) = clean_ring(&map_ring(fp, &pad.outline_points())) else {
                        continue;
                    };
                    for (outer, holes) in copper_cut_surfaces(&ring, &drill_rings) {
                        b.prism(&outer, holes, z0, z1, &mut warnings)?;
                    }
                }
            }
            for via in &p.board.vias {
                let ring = circle_ring(via.position, via.diameter / 2.0);
                for (outer, holes) in copper_cut_surfaces(&ring, &drill_rings) {
                    b.prism(&outer, holes, z0, z1, &mut warnings)?;
                }
            }
            if top {
                for tie in &p.board.netties {
                    let (s, c) = tie.rotation.to_radians().sin_cos();
                    let r = tie.diameter / 2.0;
                    for sign in [-1.0, 1.0] {
                        let centre = Point::new(
                            tie.position.x + sign * r * c,
                            tie.position.y + sign * r * s,
                        );
                        b.prism(&circle_ring(centre, r), vec![], z0, z1, &mut warnings)?;
                    }
                }
            }
            for t in p.board.tracks.iter().filter(|t| t.layer == side) {
                if let Some(ring) = track_ring(t) {
                    b.prism(&ring, vec![], z0, z1, &mut warnings)?;
                }
            }
            for z in p.board.zones.iter().filter(|z| z.layer == side && z.filled) {
                let Some(ring) = clean_ring(&z.outline) else {
                    warnings.note("zones had no area and were skipped");
                    continue;
                };
                let holes = z.cutouts.iter().filter_map(|c| clean_ring(c)).collect();
                b.prism(&ring, holes, z0, z1, &mut warnings)?;
            }
            if !b.part.indices.is_empty() {
                parts.push(b.part);
            }
            let kind = if top {
                PartKind::MarkTop
            } else {
                PartKind::MarkBottom
            };
            let mut marks = new_builder(
                MeshPart::new(kind, kind.name().into()),
                &mut budget,
                cap,
                wall,
            );
            for f in p.board.fiducials.iter().filter(|f| f.layer == side) {
                let ring = circle_ring(f.position, f.diameter / 2.0);
                marks.prism(&ring, vec![], z0, z1, &mut warnings)?;
            }
            if !marks.part.indices.is_empty() {
                parts.push(marks.part);
            }
        }
    }

    if layers.mask {
        for (kind, top) in [(PartKind::MaskTop, true), (PartKind::MaskBottom, false)] {
            let (z0, z1) = if top {
                (
                    thickness + COPPER_THICKNESS,
                    thickness + COPPER_THICKNESS + MASK_THICKNESS,
                )
            } else {
                (-COPPER_THICKNESS - MASK_THICKNESS, -COPPER_THICKNESS)
            };
            let mut holes = slab_holes.clone();
            let mut openings: Vec<Vec<Point>> = vec![];
            for fp in &p.board.footprints {
                let margin = p
                    .component(fp.component)
                    .and_then(|c| c.library_footprint.as_ref())
                    .and_then(|l| l.definition.rules.as_ref())
                    .and_then(|r| r.mask_margin)
                    .filter(|m| m.is_finite() && m.abs() <= 1.0)
                    .unwrap_or(MASK_MARGIN);
                for pad in &fp.pads {
                    let (front, back, _) = pad_sides(fp, pad);
                    if (top && !front) || (!top && !back) {
                        continue;
                    }
                    if let Some(ring) = clean_ring(&map_ring(fp, &pad.outline_points())) {
                        openings.extend(clean_ring(&grow(&ring, margin)));
                    }
                }
            }
            // A mark is bare copper, so the mask is open over it.
            let side = if top { Layer::Front } else { Layer::Back };
            for f in p.board.fiducials.iter().filter(|f| f.layer == side) {
                let ring = circle_ring(f.position, f.diameter / 2.0 + MASK_MARGIN);
                openings.extend(clean_ring(&ring));
            }
            if holes.len() + openings.len() > MAX_HOLES_PER_POLYGON {
                warnings.note("mask sheets had too many openings; pad openings were left out");
            } else {
                // An opening over its own pad drill takes the drill with it.
                holes.extend(openings.into_iter().map(|ring| (ring, true)));
            }
            let (cap, wall) = board_part_materials(kind, gold_finish);
            let mut b = new_builder(
                MeshPart::new(kind, kind.name().into()),
                &mut budget,
                cap,
                wall,
            );
            for (outer, inner) in carve(&outline, holes) {
                b.prism(&outer, inner, z0, z1, &mut warnings)?;
            }
            parts.push(b.part);
        }
    }

    if layers.silk {
        let top_z0 = thickness + COPPER_THICKNESS + MASK_THICKNESS;
        let top_z1 = top_z0 + SILK_THICKNESS;
        let bottom_z0 = -COPPER_THICKNESS - MASK_THICKNESS - SILK_THICKNESS;
        let bottom_z1 = -COPPER_THICKNESS - MASK_THICKNESS;
        // Collect strokes first: (start, end, width, on_top).
        let mut strokes: Vec<(Point, Point, f64, bool)> = vec![];
        for fp in &p.board.footprints {
            let Some(lib) = p
                .component(fp.component)
                .and_then(|c| c.library_footprint.as_ref())
            else {
                continue;
            };
            for g in &lib.definition.graphics {
                let Some((_, width)) = graphic_layer(g) else {
                    continue;
                };
                for (export_layer, on_top_stroke) in [(Layer::Front, true), (Layer::Back, false)] {
                    let Some(path) = footprint_silk_polyline(fp, g, export_layer, 48) else {
                        continue;
                    };
                    if path.is_empty() {
                        continue;
                    }
                    for pair in path.windows(2) {
                        strokes.push((pair[0], pair[1], width.clamp(0.1, 1.0), on_top_stroke));
                    }
                }
            }
        }
        for layer in p
            .board
            .user_layers
            .iter()
            .filter(|l| l.visible && l.kind == ArtKind::Silk)
        {
            for shape in &layer.shapes {
                let polyline: Vec<Point> = match shape {
                    ArtShape::Line { start, end } => vec![*start, *end],
                    ArtShape::Rect {
                        x,
                        y,
                        width,
                        height,
                        rotate,
                    } => {
                        let c = Point::new(x + width / 2.0, y + height / 2.0);
                        let mut pts: Vec<Point> = rect_ring(0.0, 0.0, *width, *height)
                            .iter()
                            .map(|q| c.offset(q.rotate(*rotate)))
                            .collect();
                        pts.extend(pts.first().copied());
                        pts
                    }
                    ArtShape::Circle { center, radius } => {
                        let mut pts = circle_ring(*center, *radius);
                        pts.extend(pts.first().copied());
                        pts
                    }
                    ArtShape::Poly { points } => {
                        let mut pts = points.clone();
                        pts.extend(pts.first().copied());
                        pts
                    }
                    ArtShape::Text { .. } => {
                        warnings.note("drawn text labels are not shown in 3D");
                        vec![]
                    }
                };
                for pair in thin_polyline(&polyline, 48).windows(2) {
                    strokes.push((pair[0], pair[1], 0.15, true));
                }
            }
        }
        for _ in &p.board.texts {
            warnings.note("board text labels are not shown in 3D");
        }
        for (kind, top) in [(PartKind::SilkTop, true), (PartKind::SilkBottom, false)] {
            let (z0, z1) = if top {
                (top_z0, top_z1)
            } else {
                (bottom_z0, bottom_z1)
            };
            let (cap, wall) = board_part_materials(kind, gold_finish);
            let mut b = new_builder(
                MeshPart::new(kind, kind.name().into()),
                &mut budget,
                cap,
                wall,
            );
            for (a, c, w, on_top) in &strokes {
                if *on_top == top
                    && let Some(ring) = stroke_ring(*a, *c, *w)
                {
                    b.prism(&ring, vec![], z0, z1, &mut warnings)?;
                }
            }
            parts.push(b.part);
        }
    }

    if layers.bodies {
        let mut parametric_prototypes: HashMap<u64, Arc<BodyPrototype>> = HashMap::new();
        let mut marking_skipped = false;
        for fp in &p.board.footprints {
            let component = p.component(fp.component);
            let Some(mut body) = crate::parametric_body::resolve(fp, component) else {
                continue;
            };
            let mut height_source = "default";
            if let Some(explicit) = component
                .and_then(|c| c.library_footprint.as_ref())
                .and_then(|l| l.definition.box_body)
            {
                body = ParametricBody::plain("box", explicit.outline(), explicit.height);
                height_source = "footprint";
            } else if let Some(text) = component.and_then(|c| c.field("height")) {
                match parse_height(text) {
                    Some(h) => {
                        body.height = h;
                        height_source = "field";
                    }
                    None => warnings
                        .note("component height fields were not a size between 0.05 and 100 mm"),
                }
            }
            let name = component
                .map(|c| c.reference.clone())
                .unwrap_or_else(|| format!("footprint {}", fp.id));
            let bottom = fp.board_side() == Layer::Back;
            let marking = layers.marking && budget.triangles < MAX_TRIANGLES / 2;
            if layers.marking && !marking && !marking_skipped {
                marking_skipped = true;
                warnings.note("part marking was left off to keep the 3D view fast");
            }
            let key = parametric_body_key(&body, bottom, marking);
            let proto = match parametric_prototypes.get(&key) {
                Some(p) => p.clone(),
                None => {
                    let built = build_parametric_prototype(
                        &body,
                        bottom,
                        marking,
                        &mut budget,
                        &mut warnings,
                    )?;
                    let arc = Arc::new(built);
                    parametric_prototypes.insert(key, Arc::clone(&arc));
                    arc
                }
            };
            if proto.indices.is_empty() {
                continue;
            }
            let mut part = MeshPart::new(PartKind::Body, name);
            part.component = Some(fp.component);
            part.family = Some(body.family.to_string());
            part.height_source = Some(height_source);
            part.prototype = Some(proto);
            part.instance = Some(footprint_body_matrix(fp, bottom, thickness));
            if let Some(model) = component
                .and_then(|c| c.library_footprint.as_ref())
                .and_then(|l| l.definition.model.as_ref())
            {
                let preloaded = (!model.embedded.is_empty())
                    .then(|| crate::decode_compact_base64(&model.embedded).ok())
                    .flatten()
                    .map(std::sync::Arc::new);
                part.model = Some(ModelPlacement {
                    path: crate::model_resolve::resolve_model_path(
                        p,
                        &model.path,
                        component
                            .and_then(|c| c.library_footprint.as_ref())
                            .map(|l| l.library.as_str()),
                        design_dir,
                    ),
                    cad_part: model.cad_part.clone().filter(|p| !p.is_empty()),
                    matrix: model_matrix(model, fp.position, fp.rotation, bottom, thickness),
                    loaded: false,
                    preloaded,
                });
            }
            parts.push(part);
        }
    }

    Ok(BoardMesh {
        parts,
        warnings: warnings.finish(),
    })
}

/// Which copper sides a pad touches, and whether it has copper at all.
pub(crate) fn pad_sides(fp: &Footprint, pad: &Pad) -> (bool, bool, bool) {
    match &pad.geometry {
        None => (true, false, true),
        Some(g) => {
            if g.pad_type == "np_thru_hole" || g.pad_type == "unplated" {
                return (false, false, false);
            }
            if g.pad_type == "thru_hole" {
                return (true, true, true);
            }
            let layers = fp.pad_geometry_layers(pad);
            let front = layers
                .iter()
                .any(|l| l == "F.Cu" || l == "*.Cu" || l == "F&B.Cu");
            let back = layers
                .iter()
                .any(|l| l == "B.Cu" || l == "*.Cu" || l == "F&B.Cu");
            if front || back {
                (front, back, true)
            } else if fp.board_side() == Layer::Back {
                (false, true, true)
            } else {
                (true, false, true)
            }
        }
    }
}
/// Whether a library `F.` or `B.` footprint graphic prints on `export_layer`.
///
/// When true, mirror its local path about the vertical axis before placement.
pub(crate) fn footprint_graphic_on_layer(
    fp: &Footprint,
    layer_name: &str,
    export_layer: Layer,
) -> Option<bool> {
    let graphic_front = layer_name.starts_with('F');
    if !graphic_front && !layer_name.starts_with('B') {
        return None;
    }
    let fp_front = fp.board_side() == Layer::Front;
    let (on_front, mirror_local) = if fp_front {
        (graphic_front, false)
    } else if graphic_front {
        (false, true)
    } else {
        (true, true)
    };
    if on_front != (export_layer == Layer::Front) {
        return None;
    }
    Some(mirror_local)
}

/// Whether a library silk graphic prints on `export_layer` for a placed footprint.
///
/// When true, mirror its local path about the vertical axis before placement.
pub(crate) fn footprint_silk_on_layer(
    fp: &Footprint,
    graphic: &pcbcraft_library::Graphic,
    export_layer: Layer,
) -> Option<bool> {
    let (name, _width) = graphic_layer(graphic)?;
    if !name.contains("Silk") {
        return None;
    }
    footprint_graphic_on_layer(fp, name, export_layer)
}

/// Footprint silk as a board-space polyline for one export layer.
pub(crate) fn footprint_silk_polyline(
    fp: &Footprint,
    graphic: &pcbcraft_library::Graphic,
    export_layer: Layer,
    max_segments: usize,
) -> Option<Vec<Point>> {
    let mirror_local = footprint_silk_on_layer(fp, graphic, export_layer)?;
    let local = graphic.path_points();
    if local.is_empty() {
        return Some(Vec::new());
    }
    let local: Vec<Point> = if mirror_local {
        local.iter().map(|p| Point::new(-p.x, p.y)).collect()
    } else {
        local
    };
    Some(thin_polyline(&map_ring(fp, &local), max_segments))
}

pub(crate) fn graphic_layer(g: &pcbcraft_library::Graphic) -> Option<(&str, f64)> {
    use pcbcraft_library::Graphic as G;
    match g {
        G::Line { width, layer, .. }
        | G::Rectangle { width, layer, .. }
        | G::Circle { width, layer, .. }
        | G::Arc { width, layer, .. }
        | G::Polyline { width, layer, .. } => Some((layer.as_str(), *width)),
        G::Text { .. } => None,
    }
}
pub(crate) fn thin_polyline(points: &[Point], max_segments: usize) -> Vec<Point> {
    if points.len() <= max_segments + 1 {
        return points.to_vec();
    }
    let step = points.len().div_ceil(max_segments);
    let mut out: Vec<Point> = points.iter().copied().step_by(step).collect();
    if let (Some(last), Some(kept)) = (points.last().copied(), out.last().copied())
        && !same(last, kept)
    {
        out.push(last);
    }
    out
}
/// Copper outline of one track: a rectangle, or a strip along its arc.
fn track_ring(t: &pcbcraft_doc::Track) -> Option<Vec<Point>> {
    let half = t.width / 2.0;
    if let Some(arc) = t.curve() {
        let steps =
            ((arc.sweep.abs() / (std::f64::consts::PI / 18.0)).ceil() as usize).clamp(1, 64);
        let inner = (arc.radius - half).max(0.001);
        let outer = arc.radius + half;
        let at = |i: usize, r: f64| {
            let a = arc.start_angle + arc.sweep * (i as f64) / (steps as f64);
            Point::new(arc.center.x + r * a.cos(), arc.center.y + r * a.sin())
        };
        let mut ring: Vec<Point> = (0..=steps).map(|i| at(i, outer)).collect();
        ring.extend((0..=steps).rev().map(|i| at(i, inner)));
        return clean_ring(&ring);
    }
    stroke_ring(t.start, t.end, t.width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{CopperZone, Cutout, Hole, Net, Track, Via};

    type Check = Result<(), String>;

    fn base() -> Project {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 30.0;
        p.board.thickness = 1.6;
        p.nets.push(Net {
            id: 1,
            name: "N1".into(),
            ..Net::default()
        });
        p
    }
    fn slab_only() -> MeshLayers {
        MeshLayers {
            copper: false,
            mask: false,
            silk: false,
            bodies: false,
            ..MeshLayers::default()
        }
    }
    fn copper_only() -> MeshLayers {
        MeshLayers {
            board: false,
            mask: false,
            silk: false,
            bodies: false,
            marking: false,
            ..MeshLayers::default()
        }
    }
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
        vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
        ]
    }
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }
    /// Area of a regular polygon inscribed in a circle.
    fn polygon_area(radius: f64, n: usize) -> f64 {
        let n = n as f64;
        0.5 * n * radius * radius * (std::f64::consts::TAU / n).sin()
    }
    /// Sum of signed volumes: positive for a closed solid wound outward.
    fn volume(part: &MeshPart) -> f64 {
        let mut v = 0.0;
        for t in part.indices.chunks(3) {
            let at = |i: usize| {
                part.positions
                    .get(t[i] as usize)
                    .copied()
                    .unwrap_or([0.0; 3])
            };
            let (a, b, c) = (at(0), at(1), at(2));
            v += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
        v / 6.0
    }
    fn part(mesh: &BoardMesh, kind: PartKind) -> Result<&MeshPart, String> {
        mesh.parts
            .iter()
            .find(|p| p.kind == kind)
            .ok_or_else(|| format!("no {} part", kind.name()))
    }

    #[test]
    fn plain_rectangle_slab_has_golden_counts_and_bounds() -> Check {
        let mesh = board_mesh(&base(), slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        assert_eq!(
            slab.positions.len(),
            24,
            "two caps of 4 plus four wall quads"
        );
        assert_eq!(slab.triangle_count(), 12);
        let (lo, hi) = slab.bounds().ok_or("no bounds")?;
        assert_eq!(lo, [0.0, 0.0, 0.0]);
        assert_eq!(hi, [40.0, 30.0, 1.6]);
        assert!(close(volume(slab), 40.0 * 30.0 * 1.6), "wound outward");
        Ok(())
    }

    #[test]
    fn concave_outline_triangulates_with_the_exact_volume() -> Check {
        let mut p = base();
        // An L shape: 40x30 with a 20x15 notch removed.
        p.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 15.0),
            Point::new(20.0, 15.0),
            Point::new(20.0, 30.0),
            Point::new(0.0, 30.0),
        ]);
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        assert!(close(volume(slab), 900.0 * 1.6), "{}", volume(slab));
        assert_eq!(slab.triangle_count(), 4 * 2 + 6 * 2);
        Ok(())
    }

    #[test]
    fn cutouts_holes_and_via_drills_are_cut_from_the_slab() -> Check {
        let mut p = base();
        p.board
            .cutouts
            .push(Cutout::circle(2, Point::new(10.0, 10.0), 2.0));
        p.board.holes.push(Hole {
            id: 3,
            position: Point::new(30.0, 20.0),
            diameter: 3.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.vias.push(Via {
            id: 4,
            net: 1,
            position: Point::new(20.0, 15.0),
            diameter: 0.8,
            drill: 0.4,
            preserved: pcbcraft_doc::PreservedSource::default(),
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        // Cutout r2.0 -> 36 segments, hole r1.6 -> 24, via r0.2 -> 12.
        let cut = polygon_area(2.0, 36) + polygon_area(1.6, 24) + polygon_area(0.2, 12);
        assert!(
            close(volume(slab), (1200.0 - cut) * 1.6),
            "{}",
            volume(slab)
        );
        // Merged cap ring: 4 + (36 + 24 + 12) + 2 per bridge; walls 4 per edge.
        let caps = 2 * (4 + 36 + 24 + 12 + 2 * 3);
        let walls = 4 * (4 + 36 + 24 + 12);
        assert_eq!(slab.positions.len(), caps + walls);
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    /// True when a top face triangle of the slab lies over `at`.
    fn covered(slab: &MeshPart, at: Point) -> bool {
        let top = slab.positions.iter().map(|v| v[2]).fold(f64::MIN, f64::max);
        slab.indices.as_chunks::<3>().0.iter().any(|t| {
            let v = t.map(|i| slab.positions[i as usize]);
            let [a, b, c] = v.map(|p| Point::new(p[0], p[1]));
            v.iter().all(|p| close(p[2], top))
                && [cross(a, b, at), cross(b, c, at), cross(c, a, at)]
                    .iter()
                    .all(|side| *side > 0.0)
        })
    }

    #[test]
    fn a_cutout_inside_the_outline_leaves_no_top_face_over_its_centre() -> Check {
        let mut p = base();
        p.board
            .cutouts
            .push(Cutout::circle(201, Point::new(11.0, 13.0), 4.0));
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        assert!(!covered(slab, Point::new(11.1, 13.2)));
        assert!(covered(slab, Point::new(25.1, 13.2)));
        Ok(())
    }

    #[test]
    fn an_l_shaped_cutout_leaves_no_top_face_inside_its_opening() -> Check {
        let mut p = base();
        let pt = Point::new;
        p.board.cutouts.push(Cutout::path(
            202,
            vec![
                pt(10.0, 10.0),
                pt(20.0, 10.0),
                pt(20.0, 14.0),
                pt(14.0, 14.0),
                pt(14.0, 20.0),
                pt(10.0, 20.0),
            ],
            vec![],
        ));
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        assert!(!covered(slab, Point::new(12.0, 12.0)));
        assert!(covered(slab, Point::new(25.0, 12.0)));
        Ok(())
    }

    #[test]
    fn a_cutout_that_crosses_the_outline_notches_the_board_and_mask() -> Check {
        let mut p = base();
        // An L shape: the upper right quarter of the board is missing.
        p.board.outline = Some(
            [
                (0.0, 0.0),
                (40.0, 0.0),
                (40.0, 20.0),
                (20.0, 20.0),
                (20.0, 30.0),
                (0.0, 30.0),
            ]
            .map(|(x, y)| Point::new(x, y))
            .to_vec(),
        );
        p.board
            .cutouts
            .push(Cutout::circle(201, Point::new(20.0, 25.0), 3.0));
        let mesh = board_mesh(
            &p,
            MeshLayers {
                board: true,
                mask: true,
                ..slab_only()
            },
        )?;
        for kind in [PartKind::Board, PartKind::MaskTop, PartKind::MaskBottom] {
            let surface = part(&mesh, kind)?;
            assert!(!covered(surface, Point::new(18.1, 25.2)), "{kind:?}");
            assert!(covered(surface, Point::new(5.1, 25.2)), "{kind:?}");
        }
        // The outline is 1000 mm^2 and half of the 36 sided circle lies inside it.
        let slab = part(&mesh, PartKind::Board)?;
        assert!(
            // The boolean works on a nanometre grid.
            (volume(slab) - (1000.0 - polygon_area(3.0, 36) / 2.0) * 1.6).abs() < 1e-3,
            "{}",
            volume(slab)
        );
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    fn ray_hits_slab(part: &MeshPart, at: Point, z_above: f64) -> bool {
        const NEAR: f64 = 1e-6;
        let o = [at.x, at.y, z_above];
        let d = [0.0, 0.0, -1.0];
        for t in part.indices.chunks(3) {
            let at_idx = |i: usize| {
                part.positions
                    .get(t[i] as usize)
                    .copied()
                    .unwrap_or([0.0; 3])
            };
            let (a, b, c) = (at_idx(0), at_idx(1), at_idx(2));
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let p = [
                d[1] * e2[2] - d[2] * e2[1],
                d[2] * e2[0] - d[0] * e2[2],
                d[0] * e2[1] - d[1] * e2[0],
            ];
            let det = e1[0] * p[0] + e1[1] * p[1] + e1[2] * p[2];
            if det.abs() < 1e-12 {
                continue;
            }
            let inv = 1.0 / det;
            let t0 = [o[0] - a[0], o[1] - a[1], o[2] - a[2]];
            let u = (t0[0] * p[0] + t0[1] * p[1] + t0[2] * p[2]) * inv;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = [
                t0[1] * e1[2] - t0[2] * e1[1],
                t0[2] * e1[0] - t0[0] * e1[2],
                t0[0] * e1[1] - t0[1] * e1[0],
            ];
            let v = (d[0] * q[0] + d[1] * q[1] + d[2] * q[2]) * inv;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let hit = (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]) * inv;
            if hit > NEAR {
                return true;
            }
        }
        false
    }

    #[test]
    fn overlapping_drills_make_one_opening_without_a_warning() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 201,
            position: Point::new(10.0, 10.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.holes.push(Hole {
            id: 202,
            position: Point::new(12.0, 10.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        let open = Point::new(13.0, 10.0);
        assert!(!covered(slab, open), "the merged opening has no top cap");
        assert!(
            !covered(slab, Point::new(9.0, 10.0)),
            "the first drill is open"
        );
        assert!(
            !covered(slab, Point::new(11.0, 10.0)),
            "the overlap centre is open"
        );
        assert!(covered(slab, Point::new(25.0, 10.0)), "solid board remains");
        assert!(
            !ray_hits_slab(slab, open, 5.0),
            "a vertical ray through the opening hits no slab triangle"
        );
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    #[test]
    fn ray_check_samples_correct_point() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 201,
            position: Point::new(10.0, 10.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.holes.push(Hole {
            id: 202,
            position: Point::new(12.0, 10.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        let probe = Point::new(13.0, 10.0);
        assert!(
            !ray_hits_slab(slab, probe, 5.0),
            "only the far side of the pair proves merge carved both drills"
        );
        Ok(())
    }

    #[test]
    fn overlapping_drills_cut_each_other() -> Check {
        let mut p = base();
        for (id, x) in [(201, 10.0), (202, 10.6)] {
            p.board.vias.push(Via {
                id,
                net: 1,
                position: Point::new(x, 10.0),
                diameter: 2.0,
                drill: 0.8,
                preserved: Default::default(),
                from_layer: None,
                to_layer: None,
                covering: None,
                covering_bottom: None,
                backdrill: None,
            });
        }
        let mesh = board_mesh(&p, copper_only())?;
        let copper = part(&mesh, PartKind::CopperTop)?;
        assert!(
            !covered(copper, Point::new(10.7, 10.13)),
            "copper must clear inside the neighbour's drill but outside the host via's drill"
        );
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    #[test]
    fn slot_overlaps_hole() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 201,
            position: Point::new(10.0, 10.0),
            diameter: 2.0,
            end: Some(Point::new(18.0, 10.0)),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.holes.push(Hole {
            id: 202,
            position: Point::new(14.0, 10.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        assert!(!covered(slab, Point::new(14.0, 10.0)));
        assert!(!covered(slab, Point::new(11.0, 10.0)));
        Ok(())
    }

    #[test]
    fn chain_of_three_drills() -> Check {
        let mut p = base();
        for (id, x) in [(201, 10.0), (202, 12.0), (203, 14.0)] {
            p.board.holes.push(Hole {
                id,
                position: Point::new(x, 10.0),
                diameter: 4.0,
                end: None,
                screw_head_diameter: None,
                washer_diameter: None,
                standoff_diameter: None,
            });
        }
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        assert!(!covered(slab, Point::new(12.0, 10.0)));
        assert!(!covered(slab, Point::new(10.5, 10.0)));
        assert!(!covered(slab, Point::new(13.5, 10.0)));
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    #[test]
    fn overlapping_drills_cross_outline() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 201,
            position: Point::new(1.0, 15.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.holes.push(Hole {
            id: 202,
            position: Point::new(3.0, 15.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        assert!(!covered(slab, Point::new(0.5, 15.0)));
        assert!(!covered(slab, Point::new(2.0, 15.0)));
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    #[test]
    fn mask_sheets_with_overlapping_drills() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 201,
            position: Point::new(10.0, 10.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.holes.push(Hole {
            id: 202,
            position: Point::new(12.0, 10.0),
            diameter: 4.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(
            &p,
            MeshLayers {
                board: false,
                copper: false,
                silk: false,
                bodies: false,
                marking: false,
                ..MeshLayers::default()
            },
        )?;
        for kind in [PartKind::MaskTop, PartKind::MaskBottom] {
            let mask = part(&mesh, kind)?;
            assert!(!covered(mask, Point::new(11.0, 10.0)), "{kind:?}");
            assert!(!covered(mask, Point::new(13.0, 10.0)), "{kind:?}");
        }
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    #[test]
    fn a_cutout_that_overlaps_a_mounting_hole_cuts_both() -> Check {
        let mut p = base();
        p.board
            .cutouts
            .push(Cutout::circle(201, Point::new(10.0, 10.0), 3.0));
        p.board.holes.push(Hole {
            id: 202,
            position: Point::new(14.0, 10.0),
            diameter: 3.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        assert!(!covered(slab, Point::new(8.1, 10.2)), "the cutout is open");
        assert!(!covered(slab, Point::new(14.6, 10.2)), "the hole is open");
        assert!(covered(slab, Point::new(20.1, 10.2)));
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    #[test]
    fn a_hole_inside_a_cutout_is_cut_without_a_warning() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 202,
            position: Point::new(10.0, 10.0),
            diameter: 1.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board
            .cutouts
            .push(Cutout::circle(203, Point::new(10.0, 10.0), 2.0));
        let mesh = board_mesh(&p, slab_only())?;
        assert!(!covered(
            part(&mesh, PartKind::Board)?,
            Point::new(11.6, 10.2)
        ));
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    #[test]
    fn a_surface_that_loses_its_holes_warns_with_how_many() -> Check {
        // 400 holes of 36 corners pass the merged vertex limit of one surface.
        let outer =
            [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)].map(|(x, y)| Point::new(x, y));
        let holes: Vec<Vec<Point>> = (0..400)
            .map(|i| {
                let at = Point::new(f64::from(i % 20) * 4.5 + 5.0, f64::from(i / 20) * 4.5 + 5.0);
                circle_ring(at, 2.0)
            })
            .collect();
        let mut budget = Budget { triangles: 0 };
        let mut warnings = Warnings::default();
        let mut b = new_builder(
            MeshPart::new(PartKind::Board, "board".into()),
            &mut budget,
            MaterialClass::MouldCompound,
            MaterialClass::MouldCompound,
        );
        assert!(b.prism(&outer, holes, 0.0, 1.6, &mut warnings)?);
        assert_eq!(
            warnings.finish(),
            vec!["400 holes were left out because their surface could not be triangulated"]
        );
        Ok(())
    }

    #[test]
    fn one_assembly_mark_on_each_side_makes_one_part_on_each_side() -> Check {
        let mut p = base();
        for (id, x, layer) in [(201, 8.0, Layer::Front), (202, 20.0, Layer::Back)] {
            p.board.fiducials.push(pcbcraft_doc::Fiducial {
                id,
                position: Point::new(x, 10.0),
                diameter: 1.0,
                layer,
            });
        }
        let mesh = board_mesh(&p, MeshLayers::default())?;
        for (kind, z0) in [
            (PartKind::MarkTop, p.board.thickness),
            (PartKind::MarkBottom, -COPPER_THICKNESS),
        ] {
            assert_eq!(mesh.parts.iter().filter(|m| m.kind == kind).count(), 1);
            let (lo, hi) = part(&mesh, kind)?.bounds().ok_or("an empty mark")?;
            assert!(close(lo[2], z0) && close(hi[2], z0 + COPPER_THICKNESS));
        }
        assert!(
            mesh.parts
                .iter()
                .all(|m| !matches!(m.kind, PartKind::CopperTop | PartKind::CopperBottom))
        );
        assert!(mesh.warnings.is_empty(), "{:?}", mesh.warnings);
        Ok(())
    }

    #[test]
    fn a_hole_that_leaves_the_outline_is_skipped_and_reported() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 2,
            position: Point::new(0.5, 15.0),
            diameter: 3.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        assert_eq!(part(&mesh, PartKind::Board)?.positions.len(), 24);
        assert_eq!(
            mesh.warnings,
            vec!["1 holes overlapped or left their polygon and were not cut".to_string()]
        );
        Ok(())
    }

    fn pad_at(number: &str, x: f64, y: f64, w: f64, h: f64, shape: &str) -> Pad {
        Pad {
            number: number.into(),
            offset: Point::new(x, y),
            diameter: w.min(h),
            net: None,
            castellated: None,
            geometry: Some(pcbcraft_library::FootprintPad {
                number: number.into(),
                pad_type: "smd".into(),
                shape: shape.into(),
                position: Point::new(x, y),
                rotation: 0.0,
                size: Point::new(w, h),
                layers: vec!["F.Cu".into()],
                drill: None,
                roundrect_ratio: None,
                raw_source: String::new(),
                chamfer: None,
                polygon: Vec::new(),
            }),
        }
    }
    fn through_pad(number: &str, x: f64, y: f64, d: f64, drill: f64) -> Pad {
        let mut pad = pad_at(number, x, y, d, d, "circle");
        if let Some(g) = pad.geometry.as_mut() {
            g.pad_type = "thru_hole".into();
            g.layers = vec!["*.Cu".into()];
            g.drill = Some(pcbcraft_library::Drill {
                size: Point::new(drill, drill),
                offset: Point::new(0.0, 0.0),
            });
        }
        pad
    }
    fn footprint(pads: Vec<Pad>) -> Footprint {
        Footprint {
            id: 10,
            component: 11,
            position: Point::new(20.0, 15.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads,
            preserved: pcbcraft_doc::PreservedSource::default(),
        }
    }
    /// A valid project with one component whose embedded footprint holds
    /// these pads, placed at (20, 15).
    fn placed(pads: Vec<Pad>) -> Project {
        let mut p = base();
        let definition = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            description: String::new(),
            keywords: String::new(),
            pads: pads.iter().filter_map(|pad| pad.geometry.clone()).collect(),
            graphics: vec![],
            model: None,
            rules: None,
            raw_source: String::new(),
            unsupported: vec![],
            box_body: Default::default(),
            source: None,
            retained: Default::default(),
        };
        p.components.push(pcbcraft_doc::Component {
            id: 11,
            reference: "R1".into(),
            value: "10k".into(),
            kind: "resistor".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            pins: pads
                .iter()
                .map(|pad| pcbcraft_doc::Pin {
                    number: pad.number.clone(),
                    name: pad.number.clone(),
                    offset: Point::new(0.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                })
                .collect(),
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "test".into(),
                definition,
            }),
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
        p.board.footprints.push(footprint(pads));
        p
    }
    fn resistor_project() -> Project {
        placed(vec![
            pad_at("1", -0.9, 0.0, 1.025, 1.4, "roundrect"),
            pad_at("2", 0.9, 0.0, 1.025, 1.4, "roundrect"),
        ])
    }

    /// A dual in-line chip marked LM358, large enough to carry printed text.
    fn marked_chip_project() -> Project {
        let mut pads = vec![];
        for i in 0..4 {
            let x = -3.81 + 2.54 * f64::from(i);
            pads.push(through_pad(&format!("{}", i + 1), x, -3.81, 1.6, 0.8));
            pads.push(through_pad(&format!("{}", i + 5), x, 3.81, 1.6, 0.8));
        }
        let mut p = placed(pads);
        for c in &mut p.components {
            c.reference = "U1".into();
            c.value = "LM358".into();
            c.kind = "ic".into();
        }
        p
    }

    /// Highest vertex used by a marking triangle of the first body, with the
    /// number of marking triangles.
    fn marking_top(mesh: &BoardMesh) -> Result<(usize, f64), String> {
        let body = part(mesh, PartKind::Body)?;
        let proto = body.prototype.as_ref().ok_or("body has no prototype")?;
        let mut count = 0;
        let mut top = f64::MIN;
        for (tri, material) in proto.materials.iter().enumerate() {
            if *material != MaterialClass::Marking {
                continue;
            }
            count += 1;
            for corner in 0..3 {
                let vertex = proto.indices[tri * 3 + corner] as usize;
                top = top.max(proto.positions[vertex][2]);
            }
        }
        Ok((count, top))
    }

    #[test]
    fn chip_marking_text_stands_on_the_body_top_and_switches_off() -> Check {
        let project = marked_chip_project();
        let on = board_mesh(&project, MeshLayers::default())?;
        let off = board_mesh(
            &project,
            MeshLayers {
                marking: false,
                ..MeshLayers::default()
            },
        )?;
        let (on_count, on_top) = marking_top(&on)?;
        let (off_count, off_top) = marking_top(&off)?;
        assert!(
            on_count > off_count,
            "text adds marking triangles ({on_count} against {off_count})"
        );
        assert!(
            close(on_top - off_top, DECAL_RAISE),
            "text stands {DECAL_RAISE} mm above the body top, got {}",
            on_top - off_top
        );
        Ok(())
    }

    #[test]
    fn marking_follows_the_value_of_the_part() -> Check {
        let mut project = marked_chip_project();
        let (short, _) = marking_top(&board_mesh(&project, MeshLayers::default())?)?;
        for c in &mut project.components {
            c.value = "LM358-LONG".into();
        }
        let (long, _) = marking_top(&board_mesh(&project, MeshLayers::default())?)?;
        assert!(long > short, "more characters print more marking triangles");
        Ok(())
    }

    #[test]
    fn body_mesh_has_no_degenerate_triangles() -> Check {
        let mesh = board_mesh(&resistor_project(), MeshLayers::default())?;
        let body = part(&mesh, PartKind::Body)?;
        for chunk in body.indices.chunks(3) {
            let a = body.positions[chunk[0] as usize];
            let b = body.positions[chunk[1] as usize];
            let c = body.positions[chunk[2] as usize];
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let cross = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            let area2 = (cross[0].powi(2) + cross[1].powi(2) + cross[2].powi(2)).sqrt();
            assert!(area2 > 1e-12, "degenerate triangle {chunk:?}");
        }
        Ok(())
    }

    fn unit_model(offset: [f64; 3], rotate: [f64; 3], scale: f64) -> Model3D {
        Model3D {
            path: "m.step".into(),
            offset,
            scale: [scale; 3],
            rotate,
            cad_part: None,
            raw_source: String::new(),
            body_id: Default::default(),
            embedded: Default::default(),
        }
    }

    #[test]
    fn embedded_model_renders_without_a_file_lookup() -> Check {
        let source = include_bytes!("../tests/fixtures/box.step");
        let loaded = crate::load_model("box.step", source).map_err(|e| e.0)?;
        let digest = crate::source_digest(source);
        let embedded = crate::encode_compact_base64(&loaded, crate::LOADER_VERSION, 0.05, &digest)
            .map_err(|e| e.0)?;
        let mut mesh = BoardMesh {
            parts: vec![MeshPart {
                kind: PartKind::Body,
                name: "U1".into(),
                component: Some(1),
                family: Some("chip".into()),
                height_source: Some("default"),
                model: Some(ModelPlacement {
                    path: "missing/box.step".into(),
                    matrix: [
                        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
                        1.0,
                    ],
                    loaded: false,
                    preloaded: Some(std::sync::Arc::new(loaded)),
                    cad_part: Default::default(),
                }),
                color: None,
                positions: vec![[0.0; 3]; 8],
                indices: vec![0; 36],
                instance: Default::default(),
                prototype: Default::default(),
                authored_colors: Default::default(),
                materials: Default::default(),
            }],
            ..Default::default()
        };
        let lookup_ran = std::cell::Cell::new(false);
        let notes = with_models(&mut mesh, |_| {
            lookup_ran.set(true);
            ModelLookup::Failed("lookup should not run for an embedded model".into())
        });
        if lookup_ran.get() {
            return Err("lookup must not run when the project embeds the model".into());
        }
        assert_eq!(notes, vec![(1, ModelStatus::Loaded)]);
        assert!(mesh.parts[0].model.as_ref().is_some_and(|m| m.loaded));
        assert!(embedded.len() > 20);
        Ok(())
    }

    #[test]
    fn model_transform_applies_scale_then_x_y_z_turns_then_offset() -> Check {
        let model = unit_model([2.54, 0.0, 1.0], [90.0, 0.0, 90.0], 2.0);
        let m = model_matrix(&model, Point::new(10.0, 20.0), 0.0, false, 1.6);
        // (0,1,0): scale -> (0,2,0); Rx(-90) -> (0,0,-2); Rz(-90) leaves z;
        // offset -> (2.54, 0, -1); footprint at (10,20) on the 1.6 top face.
        let v = apply_matrix(&m, [0.0, 1.0, 0.0]);
        assert!(
            close(v[0], 12.54) && close(v[1], 20.0) && close(v[2], 0.6),
            "{v:?}"
        );
        // (1,0,0): scale -> (2,0,0); Rx leaves x; Rz(-90) -> (0,-2,0).
        let v = apply_matrix(&m, [1.0, 0.0, 0.0]);
        assert!(
            close(v[0], 12.54) && close(v[1], 18.0) && close(v[2], 2.6),
            "{v:?}"
        );
        Ok(())
    }

    #[test]
    fn footprint_rotation_turns_the_model_counter_clockwise() -> Check {
        let model = unit_model([0.0; 3], [0.0; 3], 1.0);
        let m = model_matrix(&model, Point::new(0.0, 0.0), 90.0, false, 0.0);
        let v = apply_matrix(&m, [1.0, 0.0, 0.0]);
        assert!(close(v[0], 0.0) && close(v[1], 1.0), "{v:?}");
        Ok(())
    }

    #[test]
    fn a_bottom_part_with_z_offset_sits_below_the_bottom_face() -> Check {
        let model = unit_model([0.0, 0.0, 1.0], [0.0; 3], 1.0);
        let m = model_matrix(&model, Point::new(5.0, 5.0), 0.0, true, 1.6);
        let v = apply_matrix(&m, [0.0, 0.0, 0.0]);
        assert!(close(v[2], -1.0), "{v:?}");
        Ok(())
    }

    #[test]
    fn a_placed_resistor_gets_pads_mask_openings_and_a_chip_body() -> Check {
        let mesh = board_mesh(&resistor_project(), MeshLayers::default())?;
        let copper = part(&mesh, PartKind::CopperTop)?;
        // Two rectangular pads: 24 vertices each.
        assert_eq!(copper.positions.len(), 48);
        let (lo, hi) = copper.bounds().ok_or("no copper bounds")?;
        assert!(close(lo[2], 1.6) && close(hi[2], 1.6 + COPPER_THICKNESS));
        assert!(lo[0] > 18.0 && hi[0] < 22.0);
        let mask = part(&mesh, PartKind::MaskTop)?;
        // Outer 4 plus two 4-corner openings with 2 bridge vertices each.
        assert_eq!(
            mask.positions.len(),
            2 * (4 + 2 * (4 + 2)) + 4 * (4 + 2 * 4)
        );
        let body = part(&mesh, PartKind::Body)?;
        assert_eq!(body.family.as_deref(), Some("chip"));
        assert_eq!(body.component, Some(11));
        // The body shell is the first solid of the instanced prototype; the
        // leads and the polarity mark that follow reach past it.
        let proto = body.prototype.as_ref().ok_or("body is not instanced")?;
        let m = body.instance.as_ref().ok_or("body has no placement")?;
        let shell = proto.shell_triangles as usize * 3;
        let world: Vec<[f64; 3]> = proto.indices[..shell]
            .iter()
            .map(|i| apply_matrix(m, proto.positions[*i as usize]))
            .collect();
        let blo = world.iter().fold([f64::MAX; 3], |a, p| {
            [a[0].min(p[0]), a[1].min(p[1]), a[2].min(p[2])]
        });
        let bhi = world.iter().fold([f64::MIN; 3], |a, p| {
            [a[0].max(p[0]), a[1].max(p[1]), a[2].max(p[2])]
        });
        assert!(
            close(blo[2], 1.6) && close(bhi[2], 1.6 + 0.55),
            "{blo:?} {bhi:?}"
        );
        assert!(close(bhi[0] - blo[0], 1.95));
        // The two pad-sized leads reach to the outer pad edges.
        let (wlo, whi) = body.bounds().ok_or("no body bounds")?;
        assert!(whi[0] - wlo[0] > 2.8, "{wlo:?} {whi:?}");
        assert!(mesh.parts.iter().all(|p| p.kind != PartKind::CopperBottom));
        Ok(())
    }

    #[test]
    fn every_triangle_has_a_material_id() -> Check {
        let mesh = board_mesh(&resistor_project(), MeshLayers::default())?;
        for part in &mesh.parts {
            // An instanced body keeps its materials on the shared prototype.
            let materials = part
                .prototype
                .as_ref()
                .map_or(&part.materials, |proto| &proto.materials);
            assert_eq!(materials.len(), part.triangle_count(), "{}", part.name);
        }
        Ok(())
    }

    #[test]
    fn output_is_deterministic() -> Check {
        let p = resistor_project();
        let a = board_mesh(&p, MeshLayers::default())?;
        let b = board_mesh(&p, MeshLayers::default())?;
        assert_eq!(a, b);
        assert_eq!(a.to_json(true).to_string(), b.to_json(true).to_string());
        Ok(())
    }

    #[test]
    fn a_footprint_box_body_overrides_pad_defaults() -> Check {
        let mut p = resistor_project();
        if let Some(c) = p.components.first_mut()
            && let Some(l) = c.library_footprint.as_mut()
        {
            l.definition.box_body = Some(pcbcraft_library::FootprintBoxBody {
                width: 3.0,
                depth: 2.0,
                height: 4.0,
            });
        }
        let mesh = board_mesh(&p, MeshLayers::default())?;
        let body = part(&mesh, PartKind::Body)?;
        assert_eq!(body.height_source, Some("footprint"));
        assert_eq!(body.family.as_deref(), Some("box"));
        let (blo, bhi) = body.bounds().ok_or("no bounds")?;
        assert!(close(bhi[2] - blo[2], 4.0));
        let span_x = bhi[0] - blo[0];
        let span_y = bhi[1] - blo[1];
        assert!(span_x > 2.5 && span_x < 3.5);
        assert!(span_y > 1.5 && span_y < 2.5);
        Ok(())
    }

    #[test]
    fn a_height_field_overrides_the_default() -> Check {
        let mut p = resistor_project();
        if let Some(c) = p.components.first_mut() {
            c.fields.push(pcbcraft_doc::ComponentField {
                key: "height".into(),
                value: "2.5 mm".into(),
            });
        }
        let mesh = board_mesh(&p, MeshLayers::default())?;
        let body = part(&mesh, PartKind::Body)?;
        assert_eq!(body.height_source, Some("field"));
        let (blo, bhi) = body.bounds().ok_or("no bounds")?;
        assert!(close(bhi[2] - blo[2], 2.5));
        if let Some(f) = p.components.first_mut().and_then(|c| c.fields.first_mut()) {
            f.value = "huge".into();
        }
        let mesh = board_mesh(&p, MeshLayers::default())?;
        assert_eq!(part(&mesh, PartKind::Body)?.height_source, Some("default"));
        assert_eq!(mesh.warnings.len(), 1);
        Ok(())
    }

    #[test]
    fn through_hole_pads_cut_the_slab_and_plate_both_sides() -> Check {
        let p = placed(vec![
            through_pad("1", -1.27, 0.0, 1.7, 1.0),
            through_pad("2", 1.27, 0.0, 1.7, 1.0),
        ]);
        let mesh = board_mesh(&p, MeshLayers::default())?;
        assert!(part(&mesh, PartKind::CopperBottom).is_ok());
        let slab = part(&mesh, PartKind::Board)?;
        // Drill 1.0 mm oval outline: 4 corner arcs of 17 points, thinned and
        // cleaned; only check the slab lost the drilled volume.
        assert!(volume(slab) < 1200.0 * 1.6 - 1.0);
        assert!(volume(slab) > 1200.0 * 1.6 - 3.0);
        Ok(())
    }

    #[test]
    fn tracks_and_arc_tracks_become_copper_strips() -> Check {
        let mut p = base();
        p.board.tracks.push(Track {
            id: 2,
            net: 1,
            start: Point::new(5.0, 5.0),
            end: Point::new(15.0, 5.0),
            width: 0.5,
            layer: Layer::Front,
            arc: None,

            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        p.board.tracks.push(Track {
            id: 3,
            net: 1,
            start: Point::new(5.0, 10.0),
            end: Point::new(15.0, 10.0),
            width: 0.5,
            layer: Layer::Back,
            arc: Some(Point::new(10.0, 12.0)),

            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        let mesh = board_mesh(&p, MeshLayers::default())?;
        let top = part(&mesh, PartKind::CopperTop)?;
        assert_eq!(top.positions.len(), 24, "one straight strip");
        assert!(close(volume(top), 10.0 * 0.5 * COPPER_THICKNESS));
        let bottom = part(&mesh, PartKind::CopperBottom)?;
        let (lo, hi) = bottom.bounds().ok_or("no bounds")?;
        assert!(hi[1] > 11.9 && lo[2] < 0.0 && close(hi[2], 0.0));
        Ok(())
    }

    #[test]
    fn zones_pour_with_cutouts_and_unfilled_zones_are_left_out() -> Check {
        let mut p = base();
        let mut outline = rect(5.0, 5.0, 25.0, 25.0);
        outline.push(outline[0]);
        let mut cut = rect(10.0, 10.0, 12.0, 12.0);
        cut.push(cut[0]);
        p.board.zones.push(CopperZone {
            id: 2,
            net: 1,
            layer: Layer::Front,
            outline: outline.clone(),
            cutouts: vec![cut],
            filled: true,
            kind: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
            pour: None,
        });
        p.board.zones.push(CopperZone {
            id: 3,
            net: 1,
            layer: Layer::Front,
            outline,
            cutouts: vec![],
            filled: false,
            kind: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
            pour: None,
        });
        let mesh = board_mesh(&p, MeshLayers::default())?;
        let top = part(&mesh, PartKind::CopperTop)?;
        assert!(
            close(volume(top), (400.0 - 4.0) * COPPER_THICKNESS),
            "{}",
            volume(top)
        );
        Ok(())
    }

    #[test]
    fn flipped_footprint_silk_lands_on_the_bottom_ink_layer() -> Check {
        let mut p = resistor_project();
        let line = pcbcraft_library::Graphic::Line {
            start: Point::new(2.0, 1.0),
            end: Point::new(3.0, 1.0),
            width: 0.12,
            layer: "F.SilkS".into(),
        };
        if let Some(c) = p.components.first_mut()
            && let Some(lib) = c.library_footprint.as_mut()
        {
            lib.definition.graphics.push(line);
        }
        if let Some(fp) = p.board.footprints.first_mut() {
            fp.side = Some(Layer::Back);
        }
        p.validate()?;
        let mesh = board_mesh(&p, MeshLayers::default())?;
        let top = part(&mesh, PartKind::SilkTop)?;
        let bottom = part(&mesh, PartKind::SilkBottom)?;
        assert_eq!(top.indices.len(), 0, "top silk stays empty");
        assert!(
            !bottom.indices.is_empty(),
            "bottom silk carries the mirrored stroke"
        );
        let (lo, hi) = bottom.bounds().ok_or("bottom silk bounds")?;
        assert!(
            hi[0] < 19.0 && lo[0] > 16.0,
            "the stroke sits on the mirrored x side: {:?}..{:?}",
            lo,
            hi
        );
        Ok(())
    }

    #[test]
    fn silk_user_layers_become_thin_strokes_above_the_mask() -> Check {
        let mut p = base();
        p.board.user_layers.push(pcbcraft_doc::ArtLayer {
            side: Default::default(),
            id: 2,
            name: "Marks".into(),
            kind: ArtKind::Silk,
            dotted: false,
            dot_pitch: 1.0,
            dot_size: 0.5,
            visible: true,
            shapes: vec![
                ArtShape::Line {
                    start: Point::new(5.0, 5.0),
                    end: Point::new(10.0, 5.0),
                },
                ArtShape::Text {
                    at: Point::new(1.0, 1.0),
                    text: "x".into(),
                    size: 1.0,
                    rotate: 0.0,
                },
            ],
        });
        let mesh = board_mesh(&p, MeshLayers::default())?;
        let silk = part(&mesh, PartKind::SilkTop)?;
        assert_eq!(silk.positions.len(), 24);
        let (lo, hi) = silk.bounds().ok_or("no bounds")?;
        assert!(close(lo[2], 1.6 + COPPER_THICKNESS + MASK_THICKNESS));
        assert!(close(hi[2] - lo[2], SILK_THICKNESS));
        assert_eq!(
            mesh.warnings,
            vec!["1 drawn text labels are not shown in 3D".to_string()]
        );
        Ok(())
    }

    #[test]
    fn the_triangle_budget_refuses_a_runaway_board() -> Check {
        let mut budget = Budget {
            triangles: MAX_TRIANGLES - 1,
        };
        assert!(budget.spend(1).is_ok());
        assert!(budget.spend(1).is_err());
        Ok(())
    }

    #[test]
    fn the_six_hundred_part_bench_fixture_places_six_hundred_bodies() -> Check {
        let mesh = board_mesh(&bench_project_600_parts(), MeshLayers::default())?;
        let bodies = mesh
            .parts
            .iter()
            .filter(|p| p.kind == PartKind::Body)
            .count();
        assert_eq!(bodies, 600);
        assert!(
            mesh.parts
                .iter()
                .filter(|p| p.kind == PartKind::Body)
                .all(|p| p.prototype.is_some() && p.instance.is_some())
        );
        Ok(())
    }

    #[test]
    fn json_carries_counts_bounds_and_optional_geometry() -> Check {
        let mesh = board_mesh(&resistor_project(), MeshLayers::default())?;
        let full = mesh.to_json(true);
        let summary = mesh.to_json(false);
        assert_eq!(full["vertices"], summary["vertices"]);
        assert!(full["parts"][0].get("positions").is_some());
        assert!(summary["parts"][0].get("positions").is_none());
        assert_eq!(full["bounds"]["min"][0], 0.0);
        Ok(())
    }

    #[test]
    fn vertex_count_of_a_box_mesh_is_eight() -> Check {
        let mesh = BoardMesh {
            parts: vec![MeshPart {
                kind: PartKind::Board,
                name: "box".into(),
                component: None,
                family: None,
                height_source: None,
                model: None,
                color: None,
                positions: (0..8).map(|i| [i as f64, 0.0, 0.0]).collect(),
                indices: vec![0, 1, 2, 0, 2, 3],
                instance: Default::default(),
                prototype: Default::default(),
                authored_colors: Default::default(),
                materials: Default::default(),
            }],
            warnings: vec![],
        };
        assert_eq!(mesh.vertex_count(), 8);
        Ok(())
    }

    // Issue #627: mounting holes in 3D view
    #[test]
    fn a_round_hole_shows_no_board_top_face_triangle_over_its_centre() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 100,
            position: Point::new(10.0, 10.0),
            diameter: 3.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        // 1200 mm^2 board minus pi * 1.5^2 = ~7.07 mm^2
        let expected = 1200.0 * 1.6 - std::f64::consts::PI * 1.5 * 1.5;
        assert!(
            volume(slab) < expected + 5.0,
            "slab not cut: {}",
            volume(slab)
        );
        assert!(
            volume(slab) > expected - 5.0,
            "slab over-cut: {}",
            volume(slab)
        );
        Ok(())
    }

    #[test]
    fn a_slot_shows_the_capsule_cut() -> Check {
        let mut p = base();
        // Slot from (8,10) to (12,10) with diameter 2.0
        p.board.holes.push(Hole {
            id: 101,
            position: Point::new(8.0, 10.0),
            diameter: 2.0,
            end: Some(Point::new(12.0, 10.0)),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        // Capsule area = diameter * length + pi * (diameter/2)^2
        // = 2.0 * 4.0 + pi * 1.0^2 = ~8.0 + 3.14 = ~11.14 mm^2
        let capsule_area = 2.0 * 4.0 + std::f64::consts::PI * 1.0 * 1.0;
        let expected = 1200.0 * 1.6 - capsule_area;
        assert!(
            volume(slab) < expected + 8.0,
            "slot not cut: {}",
            volume(slab)
        );
        assert!(
            volume(slab) > expected - 8.0,
            "slot over-cut: {}",
            volume(slab)
        );
        Ok(())
    }

    #[test]
    fn a_hole_zero_point_two_mm_inside_the_outline_is_cut() -> Check {
        let mut p = base();
        // Board is 30x40, so edge is at x=30. Place hole at x=29.8 (0.2mm inside).
        p.board.holes.push(Hole {
            id: 102,
            position: Point::new(29.8, 20.0),
            diameter: 0.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        let slab = part(&mesh, PartKind::Board)?;
        let expected = 1200.0 * 1.6 - std::f64::consts::PI * 0.1 * 0.1;
        assert!(
            volume(slab) < expected + 0.01,
            "edge hole not cut: {}",
            volume(slab)
        );
        Ok(())
    }

    #[test]
    fn a_hole_that_cannot_be_cut_adds_a_warning_line_naming_the_count() -> Check {
        let mut p = base();
        p.board.holes.push(Hole {
            id: 103,
            position: Point::new(100.0, 100.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.holes.push(Hole {
            id: 104,
            position: Point::new(200.0, 200.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mesh = board_mesh(&p, slab_only())?;
        assert!(
            mesh.warnings.iter().any(|w| w.contains("2 holes")),
            "missing warning for 2 uncut holes: {:?}",
            mesh.warnings
        );
        Ok(())
    }

    #[test]
    fn showcase_example_holes_show_in_3d_and_the_test_counts_the_cut_rings() -> Check {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/showcase.pcbcraft");
        let p = crate::load(&path)?;
        assert!(!p.board.holes.is_empty(), "the showcase has mounting holes");
        let with_holes = board_mesh(&p, slab_only())?;
        let mut bare = p.clone();
        bare.board.holes.clear();
        let without = board_mesh(&bare, slab_only())?;
        assert!(
            part(&with_holes, PartKind::Board)?.positions.len()
                > part(&without, PartKind::Board)?.positions.len(),
            "the showcase mounting holes are cut into the 3D slab"
        );
        for hole in &p.board.holes {
            let slab = part(&with_holes, PartKind::Board)?;
            // Slightly off centre, so the point does not sit on a triangle edge.
            let at = Point::new(hole.position.x + 0.013, hole.position.y + 0.017);
            assert!(!covered(slab, at), "hole {} is covered", hole.id);
            assert!(
                covered(part(&without, PartKind::Board)?, at),
                "without its hole the board is solid at {}",
                hole.id
            );
        }
        Ok(())
    }

    #[test]
    fn part_marking_letter_l_bar_sits_lowest_after_local_ring() -> Check {
        let rings = decal_rings("L", 0.0, 0.0, 12.0, 6.0);
        assert_eq!(
            rings.len(),
            5,
            "L is two stem dots and three bar dots in footprint space"
        );
        let mut centroids: Vec<f64> = Vec::new();
        let mut bar_centroids: Vec<f64> = Vec::new();
        for (i, ring) in rings.iter().enumerate() {
            let mapped = local_ring(ring, false);
            let cy = mapped.iter().map(|p| p.y).sum::<f64>() / mapped.len() as f64;
            centroids.push(cy);
            if i >= rings.len() - 3 {
                bar_centroids.push(cy);
            }
        }
        let min_y = centroids.iter().copied().fold(f64::INFINITY, f64::min);
        for y in bar_centroids {
            assert!(
                (y - min_y).abs() < 1e-6,
                "the three dot bar should share the lowest y after local_ring: {y} vs {min_y}"
            );
        }
        Ok(())
    }
}
