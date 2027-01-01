//! Board cut-out commands: add a circle, a preset shape or a freehand outline,
//! turn drawn shapes into a cut-out, and move, resize and edit one.
//!
//! Each command edits a copy of the cut-out, checks it with the document rule
//! `Cutout::check`, and only then writes it back, so a refused edit leaves the
//! design untouched. `Session::execute` makes each call one undo step. Editing
//! the points of a circle turns it into a shape of four quarter arcs.
//!
//! # Dependencies
//! - crates/doc/src/cutout.rs
//! - crates/engine/src/outline.rs
//! - crates/engine/src/outline/shapes.rs

use super::*;
use pcbcraft_doc::{Cutout, CutoutShape, MAX_CUTOUT_POINTS, refine_outline_arcs};
use pcbcraft_geom::arc_through;

/// Largest radius a round cut-out may be given, in millimetres.
const MAX_RADIUS: f64 = 1000.0;
/// How close two drawn ends must be to join into one loop, in millimetres.
const JOIN_TOLERANCE: f64 = 0.01;

fn points_schema() -> Value {
    json!({"type":"array","items":point_schema(),"minItems":3,"maxItems":MAX_CUTOUT_POINTS})
}

fn arcs_schema() -> Value {
    json!({"type":"array","maxItems":MAX_CUTOUT_POINTS,"description":"optional, one entry per segment: a point the arc passes through, or null for a straight segment","items":{"oneOf":[point_schema(),{"type":"null"}]}})
}

pub(super) fn commands() -> Vec<CommandSpec> {
    let size = json!({"type":"number","exclusiveMinimum":0,"maximum":2000});
    let index = json!({"type":"integer","minimum":0,"maximum":63});
    vec![
        CommandSpec {
            id: "board.cutout.add",
            description: "Cut an opening through the board: give center and radius for a circle, points (with optional arcs) for a freehand shape, or a preset kind with its sizes and the point at its centre",
            input_schema: schema(
                json!({"center":point_schema(),"radius":size,"points":points_schema(),"arcs":arcs_schema(),"kind":{"type":"string","enum":["rectangle","rounded_rectangle","circle","ellipse","polygon","l_shape","chamfered_rectangle"]},"at":point_schema(),"width":size,"height":size,"diameter":size,"sides":{"type":"integer","minimum":3,"maximum":60},"notch_width":size,"notch_height":size,"chamfer":size}),
                &[],
            ),
        },
        CommandSpec {
            id: "board.cutout.from_shape",
            description: "Turn selected drawn board shapes into one cut-out: a rectangle, circle or polygon, or lines and arcs that join into a closed loop; the drawn shapes are removed",
            input_schema: schema(
                json!({"ids":{"type":"array","items":id_schema(),"minItems":1,"maxItems":MAX_CUTOUT_POINTS}}),
                &["ids"],
            ),
        },
        CommandSpec {
            id: "board.cutout.move",
            description: "Move an existing board cutout so its centre is at the given point, keeping it inside the board",
            input_schema: schema(
                json!({"id":id_schema(),"center":point_schema()}),
                &["id", "center"],
            ),
        },
        CommandSpec {
            id: "board.cutout.resize",
            description: "Resize an existing board cutout about its centre: radius for a circle, width and height for any shape",
            input_schema: schema(
                json!({"id":id_schema(),"radius":size,"width":size,"height":size}),
                &["id"],
            ),
        },
        CommandSpec {
            id: "board.cutout.set_point",
            description: "Move one corner of a board cutout; arcs on the two segments touching it keep their radius when they still fit",
            input_schema: schema(
                json!({"id":id_schema(),"index":index,"at":point_schema()}),
                &["id", "index", "at"],
            ),
        },
        CommandSpec {
            id: "board.cutout.insert_point",
            description: "Add a corner to a board cutout before the given index; the split segment becomes straight",
            input_schema: schema(
                json!({"id":id_schema(),"index":index,"at":point_schema()}),
                &["id", "index", "at"],
            ),
        },
        CommandSpec {
            id: "board.cutout.remove_point",
            description: "Remove one corner of a board cutout; at least three corners remain",
            input_schema: schema(json!({"id":id_schema(),"index":index}), &["id", "index"]),
        },
        CommandSpec {
            id: "board.cutout.set_points",
            description: "Replace the corners and arcs of a board cutout in one step",
            input_schema: schema(
                json!({"id":id_schema(),"points":points_schema(),"arcs":arcs_schema()}),
                &["id", "points"],
            ),
        },
        CommandSpec {
            id: "graphic.set_points",
            description: "Replace the corners of a drawn polygon in one step; it may not cross itself",
            input_schema: schema(
                json!({"id":id_schema(),"points":points_schema()}),
                &["id", "points"],
            ),
        },
        CommandSpec {
            id: "board.cutout.set_arc",
            description: "Bend one segment of a board cutout into an arc through a point, or make it straight again when no point is given",
            input_schema: schema(
                json!({"id":id_schema(),"segment":index,"mid":point_schema()}),
                &["id", "segment"],
            ),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    center: Option<Point>,
    radius: Option<f64>,
    points: Option<Vec<Point>>,
    #[serde(default)]
    arcs: Vec<Option<Point>>,
    kind: Option<String>,
    at: Option<Point>,
    width: Option<f64>,
    height: Option<f64>,
    diameter: Option<f64>,
    sides: Option<usize>,
    notch_width: Option<f64>,
    notch_height: Option<f64>,
    chamfer: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FromShape {
    ids: Vec<Id>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveTo {
    id: Id,
    center: Point,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Resize {
    id: Id,
    radius: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PointAt {
    id: Id,
    index: usize,
    at: Point,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PointIndex {
    id: Id,
    index: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetArc {
    id: Id,
    segment: usize,
    mid: Option<Point>,
}

/// Dispatch for the cut-out commands; `None` when `command` is not one.
pub(super) fn run(
    p: &mut Project,
    next: &mut Id,
    command: &str,
    params: &Value,
) -> Option<Result<Value, Error>> {
    Some(match command {
        "board.cutout.add" => add(p, next, params),
        "board.cutout.from_shape" => from_shape(p, next, params),
        "board.cutout.move" => move_to(p, params),
        "board.cutout.resize" => resize(p, params),
        "board.cutout.set_point" => set_point(p, params),
        "board.cutout.insert_point" => insert_point(p, params),
        "board.cutout.remove_point" => remove_point(p, params),
        "board.cutout.set_arc" => set_arc(p, params),
        "board.cutout.set_points" => set_points(p, params),
        "graphic.set_points" => polygon_points(p, params),
        _ => return None,
    })
}

fn bad(text: &str) -> Error {
    Error::Invalid(text.into())
}

fn find(p: &Project, id: Id) -> Result<Cutout, Error> {
    p.board
        .cutouts
        .iter()
        .find(|c| c.id == id)
        .cloned()
        .ok_or_else(missing)
}

/// Check the edited cut-out and write it over the one with its id.
fn commit(p: &mut Project, cut: Cutout) -> Result<Value, Error> {
    cut.check(p.board.width, p.board.height)
        .map_err(Error::Invalid)?;
    let id = cut.id;
    let slot = p
        .board
        .cutouts
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(missing)?;
    *slot = cut;
    Ok(json!({"id":id}))
}

/// Check a new cut-out, give it an id and add it.
fn push(p: &mut Project, next: &mut Id, shape: CutoutShape) -> Result<Value, Error> {
    let mut cut = Cutout { id: 0, shape };
    cut.check(p.board.width, p.board.height)
        .map_err(Error::Invalid)?;
    cut.id = allocate(next)?;
    let id = cut.id;
    p.board.cutouts.push(cut);
    Ok(json!({"id":id}))
}

fn path(points: Vec<Point>, mut arcs: Vec<Option<Point>>) -> CutoutShape {
    if arcs.iter().all(Option::is_none) {
        arcs.clear();
    }
    CutoutShape::Path { points, arcs }
}

fn add(p: &mut Project, next: &mut Id, params: &Value) -> Result<Value, Error> {
    push(p, next, cutout_shape(params)?)
}

/// The cut-out `board.cutout.add` would make from `params`, without adding it
/// or checking that it fits the board.
///
/// Why: a tool previews the same shape the command cuts.
///
/// # Rules
/// - Pure: nothing is changed.
///
/// # Errors
/// Refuses parameters that name no shape, or sizes the shape cannot take.
pub fn cutout_shape(params: &Value) -> Result<CutoutShape, Error> {
    let a: Add = parse(params)?;
    let shape = match (&a.kind, a.points, a.center) {
        (None, None, Some(center)) => CutoutShape::Circle {
            center,
            radius: a.radius.ok_or_else(|| bad("a circle needs a radius"))?,
        },
        (None, Some(points), None) => path(points, a.arcs),
        (Some(kind), None, None) => {
            let at =
                a.at.ok_or_else(|| bad("a preset shape needs the point at its centre"))?;
            let sizes = outline::shapes::Sizes {
                width: a.width,
                height: a.height,
                diameter: a.diameter,
                radius: a.radius,
                sides: a.sides,
                notch_width: a.notch_width,
                notch_height: a.notch_height,
                chamfer: a.chamfer,
            };
            if kind == "circle" {
                let diameter = a.diameter.ok_or_else(|| bad("a circle needs a diameter"))?;
                CutoutShape::Circle {
                    center: at,
                    radius: diameter / 2.0,
                }
            } else {
                let (points, arcs) =
                    outline::shapes::build(kind, &sizes).map_err(Error::Invalid)?;
                let mut cut = Cutout::path(0, points, arcs);
                let centre = cut.center();
                cut.translate(at.x - centre.x, at.y - centre.y);
                cut.shape
            }
        }
        _ => {
            return Err(bad(
                "give a center and radius, or points, or a preset kind and where it goes",
            ));
        }
    };
    Ok(shape)
}

/// One drawn segment: its ends and, for an arc, the point it passes through.
#[derive(Clone, Copy)]
struct Edge {
    from: Point,
    to: Point,
    mid: Option<Point>,
}

/// Join drawn segments end to end into one closed loop.
///
/// # Rules
/// - Every segment is used, and the last one ends where the first began.
fn join(mut edges: Vec<Edge>) -> Result<CutoutShape, Error> {
    let open = || bad("the selected lines and arcs do not join into one closed loop");
    if edges.is_empty() {
        return Err(open());
    }
    let first = edges.remove(0);
    let mut points = vec![first.from];
    let mut arcs = vec![first.mid];
    let mut end = first.to;
    while !edges.is_empty() {
        let found = edges.iter().position(|e| {
            e.from.distance(end) <= JOIN_TOLERANCE || e.to.distance(end) <= JOIN_TOLERANCE
        });
        let edge = edges.remove(found.ok_or_else(open)?);
        let forward = edge.from.distance(end) <= JOIN_TOLERANCE;
        let next = if forward { edge.to } else { edge.from };
        points.push(end);
        let mid = edge.mid.filter(|m| arc_through(end, *m, next).is_some());
        arcs.push(mid);
        end = next;
    }
    if end.distance(first.from) > JOIN_TOLERANCE {
        return Err(open());
    }
    let (points, arcs) = refine_outline_arcs(points, arcs);
    if points.len() > MAX_CUTOUT_POINTS {
        return Err(bad("the cutout shape has too many corners"));
    }
    Ok(path(points, arcs))
}

/// The cut-out shape that the drawn graphics outline.
fn shape_of(chosen: &[pcbcraft_doc::Graphic]) -> Result<CutoutShape, Error> {
    if let [only] = chosen {
        match (only.shape.as_str(), only.points.as_slice()) {
            ("circle", [center, ..]) => {
                return Ok(CutoutShape::Circle {
                    center: *center,
                    radius: only.width,
                });
            }
            ("rect", _) => {
                let mut ring = only
                    .outline()
                    .ok_or_else(|| bad("a rectangle outline is missing"))?;
                if ring.len() > 3 && ring.first() == ring.last() {
                    ring.pop();
                }
                return Ok(path(ring, vec![]));
            }
            ("polygon", points) => {
                let mut points = points.to_vec();
                if points.len() > 3 && points.first() == points.last() {
                    points.pop();
                }
                if points.len() < 3 {
                    return Err(bad("a drawn polygon needs at least three corners"));
                }
                return Ok(path(points, vec![]));
            }
            _ => {}
        }
    }
    let mut edges = Vec::new();
    for graphic in chosen {
        match (graphic.shape.as_str(), graphic.points.as_slice()) {
            ("arc", [from, mid, to]) => edges.push(Edge {
                from: *from,
                to: *to,
                mid: Some(*mid),
            }),
            ("line", points) => edges.extend(points.windows(2).map(|w| Edge {
                from: w[0],
                to: w[1],
                mid: None,
            })),
            _ => {
                return Err(bad(
                    "only a rectangle, circle or polygon, or lines and arcs that close a loop, can become a cutout",
                ));
            }
        }
    }
    join(edges)
}

fn from_shape(p: &mut Project, next: &mut Id, params: &Value) -> Result<Value, Error> {
    let a: FromShape = parse(params)?;
    let unique: BTreeSet<Id> = a.ids.iter().copied().collect();
    let chosen: Vec<pcbcraft_doc::Graphic> = p
        .graphics
        .iter()
        .filter(|g| unique.contains(&g.id) && g.layer == "board")
        .cloned()
        .collect();
    if chosen.is_empty() || chosen.len() != unique.len() {
        return Err(bad("choose drawn board shapes"));
    }
    if unique.iter().any(|id| p.is_locked(*id)) {
        return Err(bad("the object is locked"));
    }
    let result = push(p, next, shape_of(&chosen)?)?;
    p.graphics.retain(|g| !unique.contains(&g.id));
    for group in &mut p.graphic_groups {
        group.graphics.retain(|id| !unique.contains(id));
    }
    p.graphic_groups.retain(|g| g.graphics.len() >= 2);
    Ok(result)
}

fn move_to(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: MoveTo = parse(params)?;
    if !a.center.valid() {
        return Err(bad("cutout centre is out of range"));
    }
    let mut cut = find(p, a.id)?;
    let from = cut.center();
    cut.translate(a.center.x - from.x, a.center.y - from.y);
    commit(p, cut)
}

fn resize(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: Resize = parse(params)?;
    let mut cut = find(p, a.id)?;
    let in_range = |v: f64| v.is_finite() && v > 0.0 && v <= MAX_RADIUS * 2.0;
    match (a.radius, a.width, a.height, &mut cut.shape) {
        (Some(r), None, None, CutoutShape::Circle { radius, .. }) => {
            if !in_range(r) || r > MAX_RADIUS {
                return Err(bad("radius must be between 0 and 1000 millimetres"));
            }
            *radius = r;
        }
        (None, Some(w), Some(h), _) => {
            if !in_range(w) || !in_range(h) {
                return Err(bad(
                    "width and height must be between 0 and 2000 millimetres",
                ));
            }
            scale(&mut cut, w, h)?;
        }
        _ => return Err(bad("give a radius for a circle, or a width and a height")),
    }
    commit(p, cut)
}

/// Stretch a cut-out about its centre to the given width and height.
///
/// # Rules
/// - A circle given equal sides stays a circle.
/// - Arcs are circular, so a shape with arcs keeps its proportions.
fn scale(cut: &mut Cutout, width: f64, height: f64) -> Result<(), Error> {
    let (lo, hi) = cut.extent();
    let centre = Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let (sx, sy) = (width / (hi.x - lo.x), height / (hi.y - lo.y));
    let uniform = (sx - sy).abs() <= 1e-9 * sx.abs().max(1.0);
    if let CutoutShape::Circle { radius, .. } = &mut cut.shape
        && uniform
    {
        *radius *= sx;
        return Ok(());
    }
    let (mut points, mut arcs) = cut.edges();
    if !uniform && arcs.iter().any(Option::is_some) {
        return Err(bad(
            "a shape with arcs keeps its proportions; give a width and height in the same ratio",
        ));
    }
    for q in points.iter_mut().chain(arcs.iter_mut().flatten()) {
        *q = Point::new(
            centre.x + (q.x - centre.x) * sx,
            centre.y + (q.y - centre.y) * sy,
        );
    }
    cut.shape = path(points, arcs);
    Ok(())
}

/// The corners and one arc slot per segment of the cut-out with this id.
fn corners(p: &Project, id: Id) -> Result<(Vec<Point>, Vec<Option<Point>>), Error> {
    let (points, mut arcs) = find(p, id)?.edges();
    arcs.resize(points.len(), None);
    Ok((points, arcs))
}

fn check_index(points: &[Point], index: usize) -> Result<(), Error> {
    if index < points.len() {
        Ok(())
    } else {
        Err(bad("the cutout has no corner or segment with that number"))
    }
}

fn store(
    p: &mut Project,
    id: Id,
    points: Vec<Point>,
    arcs: Vec<Option<Point>>,
) -> Result<Value, Error> {
    commit(
        p,
        Cutout {
            id,
            shape: path(points, arcs),
        },
    )
}

fn set_point(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: PointAt = parse(params)?;
    let (mut points, mut arcs) = corners(p, a.id)?;
    check_index(&points, a.index)?;
    let n = points.len();
    let before = points.clone();
    points[a.index] = a.at;
    for segment in [(a.index + n - 1) % n, a.index] {
        arcs[segment] = pcbcraft_doc::arc_after_move(&before, &points, &arcs, segment);
    }
    store(p, a.id, points, arcs)
}

fn insert_point(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: PointAt = parse(params)?;
    let (mut points, mut arcs) = corners(p, a.id)?;
    if a.index > points.len() {
        return Err(bad("the cutout has no corner or segment with that number"));
    }
    let split = (a.index + points.len() - 1) % points.len();
    arcs[split] = None;
    points.insert(a.index, a.at);
    arcs.insert(a.index, None);
    store(p, a.id, points, arcs)
}

fn remove_point(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: PointIndex = parse(params)?;
    let (mut points, mut arcs) = corners(p, a.id)?;
    check_index(&points, a.index)?;
    if points.len() <= 3 {
        return Err(bad("a cutout shape needs at least three corners"));
    }
    let before = (a.index + points.len() - 1) % points.len();
    arcs[before] = None;
    points.remove(a.index);
    arcs.remove(a.index);
    store(p, a.id, points, arcs)
}

fn set_arc(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: SetArc = parse(params)?;
    let (points, mut arcs) = corners(p, a.id)?;
    check_index(&points, a.segment)?;
    arcs[a.segment] = a.mid;
    store(p, a.id, points, arcs)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetPoints {
    id: Id,
    points: Vec<Point>,
    #[serde(default)]
    arcs: Vec<Option<Point>>,
}

fn set_points(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: SetPoints = parse(params)?;
    find(p, a.id)?;
    store(p, a.id, a.points, a.arcs)
}

fn polygon_points(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: SetPoints = parse(params)?;
    if !a.arcs.is_empty() {
        return Err(bad("a drawn polygon has straight sides"));
    }
    if !(3..=256).contains(&a.points.len()) || !a.points.iter().all(|q| q.valid()) {
        return Err(bad("a drawn polygon needs 3 to 256 corners in range"));
    }
    if !pcbcraft_geom::polygon_is_simple(&a.points) {
        return Err(bad("that would make the shape cross itself"));
    }
    if p.is_locked(a.id) {
        return Err(bad("the object is locked"));
    }
    let graphic = p
        .graphics
        .iter_mut()
        .find(|g| g.id == a.id && g.shape == "polygon")
        .ok_or_else(missing)?;
    graphic.points = a.points;
    Ok(json!({"id":a.id}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Result<Session, Error> {
        let mut s = Session::default();
        s.execute(
            "board.set_outline",
            json!({"points":[
                {"x":0.0,"y":0.0},
                {"x":60.0,"y":0.0},
                {"x":60.0,"y":40.0},
                {"x":0.0,"y":40.0}
            ]}),
            None,
        )?;
        Ok(s)
    }

    fn id_of(out: &Value) -> Result<Id, Error> {
        out["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("command returned no id".into()))
    }

    fn extent(s: &Session, id: Id) -> Result<(f64, f64, f64, f64), Error> {
        let cut = find(&s.project, id)?;
        let (lo, hi) = cut.extent();
        Ok((lo.x, lo.y, hi.x, hi.y))
    }

    fn near(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) {
        let gap = (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs() + (a.3 - b.3).abs();
        assert!(gap < 1e-6, "{a:?} is not {b:?}");
    }

    #[test]
    fn every_preset_and_a_freehand_shape_can_be_cut() -> Result<(), Error> {
        let presets = [
            json!({"kind":"rectangle","width":8.0,"height":6.0}),
            json!({"kind":"rounded_rectangle","width":8.0,"height":6.0,"radius":1.0}),
            json!({"kind":"circle","diameter":6.0}),
            json!({"kind":"ellipse","width":8.0,"height":6.0}),
            json!({"kind":"polygon","diameter":8.0,"sides":6}),
            json!({"kind":"l_shape","width":8.0,"height":6.0,"notch_width":3.0,"notch_height":2.0}),
            json!({"kind":"chamfered_rectangle","width":8.0,"height":6.0,"chamfer":1.0}),
        ];
        for mut preset in presets {
            let mut s = board()?;
            preset["at"] = json!({"x":20.0,"y":20.0});
            let out = s.execute("board.cutout.add", preset.clone(), None)?;
            let cut = find(&s.project, id_of(&out)?)?;
            let centre = cut.center();
            assert!(centre.distance(Point::new(20.0, 20.0)) < 1e-6, "{preset}");
            s.undo()?;
            assert!(s.project.board.cutouts.is_empty());
        }
        let mut s = board()?;
        s.execute(
            "board.cutout.add",
            json!({"points":[{"x":10.0,"y":10.0},{"x":20.0,"y":10.0},{"x":15.0,"y":18.0}],"arcs":[{"x":15.0,"y":8.0},null,null]}),
            None,
        )?;
        near(
            extent(&s, s.project.board.cutouts[0].id)?,
            (10.0, 8.0, 20.0, 18.0),
        );
        Ok(())
    }

    #[test]
    fn remove_point_keeps_at_least_three_corners_even_with_arcs() -> Result<(), Error> {
        let mut s = board()?;
        s.execute(
            "board.cutout.add",
            json!({"points":[{"x":10.0,"y":10.0},{"x":20.0,"y":10.0},{"x":15.0,"y":18.0}],"arcs":[{"x":15.0,"y":8.0},null,null]}),
            None,
        )?;
        let id = s.project.board.cutouts[0].id;
        assert!(
            s.execute(
                "board.cutout.remove_point",
                json!({"id":id,"index":2}),
                None
            )
            .is_err(),
            "a three-corner cutout must not shrink further"
        );
        assert_eq!(find(&s.project, id)?.edges().0.len(), 3);
        Ok(())
    }

    #[test]
    fn a_shape_moves_resizes_and_edits_and_refuses_to_leave_the_board() -> Result<(), Error> {
        let mut s = board()?;
        let id = id_of(&s.execute(
            "board.cutout.add",
            json!({"kind":"rectangle","width":10.0,"height":6.0,"at":{"x":20.0,"y":20.0}}),
            None,
        )?)?;
        s.execute(
            "board.cutout.move",
            json!({"id":id,"center":{"x":30.0,"y":20.0}}),
            None,
        )?;
        near(extent(&s, id)?, (25.0, 17.0, 35.0, 23.0));
        s.execute(
            "board.cutout.resize",
            json!({"id":id,"width":4.0,"height":8.0}),
            None,
        )?;
        near(extent(&s, id)?, (28.0, 16.0, 32.0, 24.0));
        s.execute(
            "board.cutout.set_point",
            json!({"id":id,"index":0,"at":{"x":25.0,"y":15.0}}),
            None,
        )?;
        near(extent(&s, id)?, (25.0, 15.0, 32.0, 24.0));
        s.execute(
            "board.cutout.insert_point",
            json!({"id":id,"index":1,"at":{"x":30.0,"y":12.0}}),
            None,
        )?;
        assert_eq!(find(&s.project, id)?.edges().0.len(), 5);
        s.execute(
            "board.cutout.remove_point",
            json!({"id":id,"index":1}),
            None,
        )?;
        assert_eq!(find(&s.project, id)?.edges().0.len(), 4);
        let before = s.project.board.cutouts.clone();
        for (command, params) in [
            (
                "board.cutout.move",
                json!({"id":id,"center":{"x":1.0,"y":20.0}}),
            ),
            (
                "board.cutout.set_point",
                json!({"id":id,"index":0,"at":{"x":70.0,"y":15.0}}),
            ),
            (
                "board.cutout.set_point",
                json!({"id":id,"index":9,"at":{"x":9.0,"y":9.0}}),
            ),
        ] {
            assert!(s.execute(command, params, None).is_err(), "{command}");
        }
        assert_eq!(s.project.board.cutouts, before);
        s.undo()?;
        assert_eq!(find(&s.project, id)?.edges().0.len(), 5);
        Ok(())
    }

    #[test]
    fn a_drawn_rectangle_and_a_drawn_loop_become_cutouts() -> Result<(), Error> {
        let mut s = board()?;
        let draw = |s: &mut Session, shape: &str, points: Value| -> Result<Id, Error> {
            s.execute(
                "graphic.add",
                json!({"layer":"board","shape":shape,"points":points,"width":0.15,"sublayer":"F.SilkS"}),
                None,
            )?;
            s.project
                .graphics
                .last()
                .map(|g| g.id)
                .ok_or_else(|| Error::Invalid("graphic missing after add".into()))
        };
        let rect = draw(
            &mut s,
            "rect",
            json!([{"x":5.0,"y":5.0},{"x":12.0,"y":9.0}]),
        )?;
        let out = s.execute("board.cutout.from_shape", json!({"ids":[rect]}), None)?;
        near(extent(&s, id_of(&out)?)?, (5.0, 5.0, 12.0, 9.0));
        assert!(s.project.graphics.is_empty());
        let a = draw(
            &mut s,
            "line",
            json!([{"x":20.0,"y":10.0},{"x":30.0,"y":10.0}]),
        )?;
        let b = draw(
            &mut s,
            "arc",
            json!([{"x":30.0,"y":10.0},{"x":25.0,"y":18.0},{"x":20.0,"y":10.0}]),
        )?;
        assert!(
            s.execute("board.cutout.from_shape", json!({"ids":[a]}), None)
                .is_err()
        );
        let out = s.execute("board.cutout.from_shape", json!({"ids":[a,b]}), None)?;
        assert!(find(&s.project, id_of(&out)?)?.contains(Point::new(25.0, 14.0)));
        s.undo()?;
        assert_eq!(s.project.graphics.len(), 2);
        assert_eq!(s.project.board.cutouts.len(), 1);
        Ok(())
    }

    #[test]
    fn nudging_a_path_cutout_past_the_board_edge_is_refused() -> Result<(), Error> {
        let mut s = board()?;
        let id = id_of(&s.execute(
            "board.cutout.add",
            json!({"kind":"rectangle","width":10.0,"height":6.0,"at":{"x":8.0,"y":20.0}}),
            None,
        )?)?;
        let before = find(&s.project, id)?;
        assert!(
            s.execute("object.nudge", json!({"id":id,"dx":-5.0,"dy":0.0}), None)
                .is_err(),
            "a nudge that crosses the board edge"
        );
        assert_eq!(find(&s.project, id)?, before);
        Ok(())
    }

    #[test]
    fn a_closed_loop_with_a_reversed_arc_still_joins_correctly() -> Result<(), Error> {
        let mut s = board()?;
        let draw = |s: &mut Session, shape: &str, points: Value| -> Result<Id, Error> {
            s.execute(
                "graphic.add",
                json!({"layer":"board","shape":shape,"points":points,"width":0.15,"sublayer":"F.SilkS"}),
                None,
            )?;
            s.project
                .graphics
                .last()
                .map(|g| g.id)
                .ok_or_else(|| bad("graphic missing"))
        };
        let line = draw(
            &mut s,
            "line",
            json!([{"x":20.0,"y":10.0},{"x":30.0,"y":10.0}]),
        )?;
        let arc = draw(
            &mut s,
            "arc",
            json!([{"x":20.0,"y":10.0},{"x":25.0,"y":18.0},{"x":30.0,"y":10.0}]),
        )?;
        let out = s.execute("board.cutout.from_shape", json!({"ids":[line, arc]}), None)?;
        let cut = find(&s.project, id_of(&out)?)?;
        cut.check(s.project.board.width, s.project.board.height)
            .map_err(Error::Invalid)?;
        assert!(cut.contains(Point::new(25.0, 14.0)));
        Ok(())
    }

    #[test]
    fn set_points_updates_a_cutout_in_one_step() -> Result<(), Error> {
        let mut s = board()?;
        let id = id_of(&s.execute(
            "board.cutout.add",
            json!({"kind":"rectangle","width":10.0,"height":6.0,"at":{"x":20.0,"y":20.0}}),
            None,
        )?)?;
        s.execute(
            "board.cutout.set_points",
            json!({
                "id": id,
                "points": [
                    {"x":18.0,"y":17.0},
                    {"x":28.0,"y":17.0},
                    {"x":28.0,"y":23.0},
                    {"x":18.0,"y":23.0}
                ],
                "arcs": []
            }),
            None,
        )?;
        near(extent(&s, id)?, (18.0, 17.0, 28.0, 23.0));
        Ok(())
    }

    #[test]
    fn set_points_leaves_the_cutout_unchanged_when_check_fails() -> Result<(), Error> {
        let mut s = board()?;
        let id = id_of(&s.execute(
            "board.cutout.add",
            json!({"kind":"rectangle","width":10.0,"height":6.0,"at":{"x":20.0,"y":20.0}}),
            None,
        )?)?;
        let before = find(&s.project, id)?.clone();
        assert!(
            s.execute(
                "board.cutout.set_points",
                json!({
                    "id": id,
                    "points": [
                        {"x":-2.0,"y":17.0},
                        {"x":28.0,"y":17.0},
                        {"x":28.0,"y":23.0},
                        {"x":-2.0,"y":23.0}
                    ],
                    "arcs": []
                }),
                None,
            )
            .is_err()
        );
        assert_eq!(find(&s.project, id)?, before);
        Ok(())
    }

    #[test]
    fn graphic_set_points_updates_a_board_polygon() -> Result<(), Error> {
        let mut s = board()?;
        s.execute(
            "graphic.add",
            json!({
                "layer":"board",
                "shape":"polygon",
                "points":[{"x":10.0,"y":10.0},{"x":20.0,"y":10.0},{"x":20.0,"y":18.0}],
                "width":0.15,
                "sublayer":"F.SilkS"
            }),
            None,
        )?;
        let id = s
            .project
            .graphics
            .last()
            .map(|g| g.id)
            .ok_or_else(|| bad("graphic missing"))?;
        s.execute(
            "graphic.set_points",
            json!({
                "id": id,
                "points": [
                    {"x":10.0,"y":10.0},
                    {"x":24.0,"y":10.0},
                    {"x":24.0,"y":18.0}
                ]
            }),
            None,
        )?;
        let graphic = s
            .project
            .graphics
            .iter()
            .find(|g| g.id == id)
            .ok_or_else(|| bad("graphic missing"))?;
        assert_eq!(graphic.points.len(), 3);
        assert!((graphic.points[1].x - 24.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn graphic_set_points_refuses_too_few_corners_or_a_crossing_ring() -> Result<(), Error> {
        let mut s = board()?;
        s.execute(
            "graphic.add",
            json!({
                "layer":"board",
                "shape":"polygon",
                "points":[{"x":10.0,"y":10.0},{"x":20.0,"y":10.0},{"x":20.0,"y":18.0}],
                "width":0.15,
                "sublayer":"F.SilkS"
            }),
            None,
        )?;
        let id = s
            .project
            .graphics
            .last()
            .map(|g| g.id)
            .ok_or_else(|| bad("graphic missing"))?;
        let before = s.project.graphics.clone();
        for points in [
            json!([{"x":10.0,"y":10.0},{"x":20.0,"y":10.0}]),
            json!([
                {"x":10.0,"y":10.0},
                {"x":20.0,"y":18.0},
                {"x":20.0,"y":10.0},
                {"x":10.0,"y":18.0}
            ]),
        ] {
            assert!(
                s.execute(
                    "graphic.set_points",
                    json!({"id": id, "points": points}),
                    None,
                )
                .is_err()
            );
        }
        assert_eq!(s.project.graphics, before);
        Ok(())
    }
}
