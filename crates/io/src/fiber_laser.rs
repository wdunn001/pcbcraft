//! The fiber laser job package: a galvo fiber laser making the whole board.
//! It removes the copper, drills the holes and cuts the board out, in an
//! ordered run of setups the operator can reorder.
//!
//! The package holds a `.lcproj` job (one page per setup), a DXF per setup for
//! other laser programs, test grids for copper removal, drilling and cutting,
//! and plain notes.
//!
//! # Rules
//! - Coordinates are millimetres at true size, y up, as seen by the laser, with
//!   the board centred in the lens field.
//! - Bottom setups are mirrored left to right about the board centre, for a
//!   board turned over on that axis.
//! - Settings are written only from a profile row that names its `source`.
//!   Every other operation is written with power 0, to be set from a test grid.
//!   Stencil kerf for opening geometry is read from the `stencil-cut` row even
//!   when that row has no `source`.
//! - Vias are joined with rivets when the design says so: each via is drilled at
//!   the rivet hole size and checked against the picked rivet.
//! - Filled layers are read even-odd: a ring inside a ring is left alone.
//!
//! # Dependencies
//! - crates/geom/src/poly.rs (region booleans)
//! - crates/io/src/gerber.rs (pad sides, mask margins, silk strokes)
//! - crates/io/src/stencil.rs (paste openings)
//! - crates/doc/src/machine_profile.rs (`MachineProfile`, `LaserOperation`)
//!
//! # Do not
//! - Make up settings or a rivet size.
//! - Talk to a machine. This module only writes text.
use crate::{DxfWriter, gerber, stencil};
use pcbcraft_doc::{
    CUTOUT_CHORD_ERROR, DEFAULT_RIVET_CLEARANCE_MM, LaserOperation, Layer, LayerConnectionMethod,
    MachineProfile, Project, ViaRivet,
};
use pcbcraft_geom::Point;
use pcbcraft_geom::poly::{self, Region, Ring};
use serde_json::{Value, json};

/// The setups of a job in their usual order: alignment holes first, copper,
/// the finishing passes, the remaining drills, and the cuts that free the board
/// last so the stock stays fixtured. Paste stencils are separate stock.
pub const FIBER_LASER_STEPS: [&str; 9] = [
    "align-holes",
    "top-copper",
    "bottom-copper",
    "top-finish",
    "bottom-finish",
    "drills",
    "outline",
    "stencil-top",
    "stencil-bottom",
];

/// Gap between the board and an alignment hole, in millimetres.
const ALIGN_GAP_MM: f64 = 3.0;
/// Radius of an alignment hole, in millimetres.
const ALIGN_RADIUS_MM: f64 = 1.0;
/// Test grid pass counts for copper removal. They are points to try.
const COPPER_PASSES: [u32; 4] = [1, 2, 4, 8];
/// Test grid speeds for copper removal, mm/s. They are points to try.
const COPPER_SPEEDS: [f64; 4] = [250.0, 500.0, 1000.0, 2000.0];
/// Test grid pass counts for drilling and cutting. They are points to try.
const CUT_PASSES: [u32; 4] = [5, 10, 20, 40];
/// Test grid speeds for drilling and cutting, mm/s. They are points to try.
const CUT_SPEEDS: [f64; 4] = [100.0, 250.0, 500.0, 1000.0];
/// Spacing of test grid cells, in millimetres.
const GRID_PITCH_MM: f64 = 12.0;

/// What the drilling and cutting operations ask the operator to watch.
pub const FIBER_CUT_NOTE: &str = "Drilling and cutting at this wavelength: glass epoxy tends to char and leave conductive edges, and gives off harmful fumes. Use extraction and check continuity across cut edges. Results depend on material and thickness.";

/// What the operator chooses for one export.
#[derive(Clone, Debug, PartialEq)]
pub struct FiberLaserOptions {
    /// Width of the band cleared around copper, in millimetres.
    pub isolation_width_mm: f64,
    /// Clear all unused copper, not only the band around each conductor.
    pub full_clearing: bool,
    /// Copper weight of the blank, in ounces per square foot.
    pub copper_oz: f64,
    /// How much each paste opening is shrunk, in percent.
    pub stencil_reduction_pct: f64,
    /// Setups to run first, in this order; the rest follow in the usual order.
    pub order: Vec<String>,
}

impl Default for FiberLaserOptions {
    fn default() -> Self {
        Self {
            isolation_width_mm: 0.2,
            full_clearing: true,
            copper_oz: 1.0,
            stencil_reduction_pct: 10.0,
            order: Vec::new(),
        }
    }
}

/// The files of one package and what the operator has to know about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FiberLaserPackage {
    /// File name and text.
    pub files: Vec<(String, String)>,
    /// The setups in the order they are written.
    pub steps: Vec<String>,
    /// Vias that do not fit the rivet, each with the reason.
    pub checks: Vec<String>,
    /// What the job does not do for this design, each with the reason.
    pub not_done: Vec<String>,
}

/// One run of points.
struct Path {
    points: Vec<Point>,
    closed: bool,
}

/// One operation of a setup.
struct Operation {
    /// Layer name in the job and the DXF.
    name: &'static str,
    /// Profile row whose settings apply.
    setting: &'static str,
    fill: bool,
    paths: Vec<Path>,
}

struct Setup {
    step: &'static str,
    title: &'static str,
    operations: Vec<Operation>,
}

/// Where the board sits in the lens field.
#[derive(Clone, Copy)]
struct Frame {
    centre: Point,
    half_field: f64,
    mirrored: bool,
}

impl Frame {
    fn place(&self, p: Point) -> Point {
        let dx = p.x - self.centre.x;
        let dx = if self.mirrored { -dx } else { dx };
        Point::new(self.half_field + dx, self.half_field + p.y - self.centre.y)
    }
}

fn closed_ring(mut points: Vec<Point>) -> Ring {
    if let Some(first) = points.first().copied()
        && points.last() != Some(&first)
    {
        points.push(first);
    }
    points
}

fn pad_ring(fp: &pcbcraft_doc::Footprint, pad: &pcbcraft_doc::Pad) -> Ring {
    closed_ring(
        pad.outline_points()
            .into_iter()
            .map(|v| fp.place(v))
            .collect(),
    )
}

/// All copper on one outer side, pours as they are really filled.
fn copper(p: &Project, side: Layer) -> Result<Region, String> {
    let mut pieces: Region = Vec::new();
    for fp in &p.board.footprints {
        for pad in &fp.pads {
            if gerber::pad_on_side(fp, pad, side) {
                pieces.push(vec![pad_ring(fp, pad)]);
            }
        }
    }
    for via in &p.board.vias {
        if p.via_span_layers(via).contains(&side) {
            pieces.push(poly::circle(via.position, via.diameter / 2.0));
        }
    }
    for track in p.board.tracks.iter().filter(|t| t.layer == side) {
        let line = match track.curve() {
            Some(arc) => pcbcraft_doc::arc_polyline(&arc, crate::DEFAULT_MAX_DEVIATION_MM),
            None => vec![track.start, track.end],
        };
        for pair in line.windows(2) {
            if let [a, b] = pair {
                pieces.push(poly::capsule(*a, *b, track.width / 2.0));
            }
        }
    }
    for fiducial in p.board.fiducials.iter().filter(|f| f.layer == side) {
        pieces.push(poly::circle(fiducial.position, fiducial.diameter / 2.0));
    }
    if side == Layer::Front {
        for tie in &p.board.netties {
            let (s, c) = tie.rotation.to_radians().sin_cos();
            let r = tie.diameter / 2.0;
            for sign in [-1.0, 1.0] {
                let at = Point::new(tie.position.x + sign * r * c, tie.position.y + sign * r * s);
                pieces.push(poly::circle(at, r));
            }
        }
    }
    for zone in p.board.zones.iter().filter(|z| z.layer == side) {
        pieces.extend(pcbcraft_doc::zone_fill(p, zone)?.pieces);
    }
    Ok(poly::union(&pieces, &[]))
}

/// The openings to clear in the solder mask on one side.
fn mask_openings(p: &Project, side: Layer) -> Result<Region, String> {
    let mut pieces: Region = Vec::new();
    for fp in &p.board.footprints {
        let margin = gerber::footprint_margin(p, fp, true).unwrap_or(gerber::DEFAULT_MASK_MARGIN);
        for pad in &fp.pads {
            if !gerber::pad_on_side(fp, pad, side) {
                continue;
            }
            let shape = [vec![pad_ring(fp, pad)]];
            let grown = poly::offset(&shape, margin)
                .ok_or_else(|| "a mask opening is out of range".to_string())?;
            pieces.extend(grown);
        }
    }
    for via in &p.board.vias {
        if p.via_span_layers(via).contains(&side)
            && crate::fab_export::via_mask_opening_on_face(via, &p.board, side == Layer::Front)
        {
            pieces.push(poly::circle(
                via.position,
                via.diameter / 2.0 + gerber::DEFAULT_MASK_MARGIN,
            ));
        }
    }
    Ok(poly::union(&pieces, &[]))
}

/// Silkscreen lines as areas to mark, and how many texts could not be drawn.
fn legend(p: &Project, side: Layer) -> (Region, usize) {
    let (strokes, dropped) = gerber::silk_strokes(p, side);
    let pieces: Region = strokes
        .iter()
        .map(|s| poly::capsule(s.start, s.end, s.width.max(0.05) / 2.0))
        .collect();
    (poly::union(&pieces, &[]), dropped)
}

/// True when the board has at least one SMD pad on `side` that would get a paste opening.
fn side_has_paste_openings(p: &Project, side: Layer) -> bool {
    p.board.footprints.iter().any(|fp| {
        fp.pads
            .iter()
            .any(|pad| gerber::pad_on_side(fp, pad, side) && gerber::pad_is_smd(pad))
    })
}

/// Paste stencil openings of one side, shrunk about each pad's own centre and
/// pulled in by half the stencil cut kerf from the machine profile.
fn paste(p: &Project, side: Layer, reduction_pct: f64, kerf_mm: f64) -> Result<Vec<Ring>, String> {
    let mut rings = Vec::new();
    for fp in &p.board.footprints {
        let margin = gerber::footprint_margin(p, fp, false).unwrap_or(gerber::DEFAULT_PASTE_MARGIN);
        for pad in &fp.pads {
            if !gerber::pad_on_side(fp, pad, side) || !gerber::pad_is_smd(pad) {
                continue;
            }
            rings.extend(
                stencil::opening_rings(fp, pad, margin, reduction_pct, kerf_mm)
                    .ok_or_else(|| "a paste opening is out of range".to_string())?,
            );
        }
    }
    Ok(rings)
}

/// One hole or slot of the design.
struct Drill {
    start: Point,
    end: Point,
    radius: f64,
    plated: bool,
    via: bool,
}

/// The picked rivet and the hole drilled for it.
struct Rivet<'a> {
    size: &'a ViaRivet,
    hole_mm: f64,
    flare_mm: f64,
}

fn picked_rivet(p: &Project) -> Option<Rivet<'_>> {
    let (size, hole_mm, flare_mm) = p.board.layer_connection.picked_rivet()?;
    Some(Rivet {
        size,
        hole_mm: rounded(hole_mm),
        flare_mm,
    })
}

impl Rivet<'_> {
    fn describe(&self) -> String {
        let head = self.size.head_mm.map_or_else(
            || "head not measured".to_string(),
            |v| format!("head {v} mm"),
        );
        format!(
            "rivet {}, hole {} mm (barrel plus clearance), {head}",
            self.size.name, self.hole_mm
        )
    }
}

/// Every hole in the board: vias, mounting holes and slots, pad drills. With a
/// rivet, a via is drilled at the rivet hole size.
fn drills(p: &Project, rivet: Option<&Rivet<'_>>) -> Vec<Drill> {
    let mut out = Vec::new();
    for via in p.board.vias.iter().filter(|v| v.drill > 0.0) {
        out.push(Drill {
            start: via.position,
            end: via.position,
            radius: rivet.map_or(via.drill, |r| r.hole_mm) / 2.0,
            plated: true,
            via: true,
        });
    }
    for h in &p.board.holes {
        out.push(Drill {
            start: h.position,
            end: h.finish(),
            radius: h.diameter / 2.0,
            plated: false,
            via: false,
        });
    }
    for fp in &p.board.footprints {
        let at = |local: Point| fp.place(local);
        for pad in &fp.pads {
            if let Some(d) = pad.drill_capsule() {
                out.push(Drill {
                    start: at(d.start),
                    end: at(d.end),
                    radius: d.radius,
                    plated: d.plated,
                    via: false,
                });
            }
        }
    }
    out
}

fn drill_region(holes: &[Drill]) -> Region {
    let mut pieces: Region = Vec::new();
    for h in holes {
        pieces.push(if h.start.distance(h.end) < 1e-9 {
            poly::circle(h.start, h.radius)
        } else {
            poly::capsule(h.start, h.end, h.radius)
        });
    }
    poly::union(&pieces, &[])
}

/// Why each via does not take the rivet: length against board thickness, hole
/// and head against the pad, surface pads and the next via. Until the head is
/// measured only the hole is checked.
fn rivet_checks(p: &Project, rivet: &Rivet<'_>, clearance_mm: f64) -> Vec<String> {
    let mut out = Vec::new();
    if p.board.vias.is_empty() {
        return out;
    }
    let left = rounded(rivet.size.length_mm - p.board.thickness);
    if left < rivet.flare_mm {
        out.push(format!(
            "Rivet {} is {} mm long and the board is {} mm: {left} mm is left and flaring needs {} mm.",
            rivet.size.name, rivet.size.length_mm, p.board.thickness, rivet.flare_mm
        ));
    }
    let extent = rivet.size.head_mm.unwrap_or(rivet.hole_mm);
    let surface: Region = p
        .board
        .footprints
        .iter()
        .flat_map(|fp| {
            fp.pads
                .iter()
                .filter(|pad| gerber::pad_is_smd(pad))
                .map(move |pad| vec![pad_ring(fp, pad)])
        })
        .collect();
    for (index, via) in p.board.vias.iter().enumerate() {
        let name = format!(
            "Via {} at ({}, {})",
            index + 1,
            rounded(via.position.x),
            rounded(via.position.y)
        );
        if rivet.hole_mm >= via.diameter {
            out.push(format!(
                "{name}: the {} mm rivet hole removes the whole {} mm pad.",
                rivet.hole_mm, via.diameter
            ));
        } else if let Some(head) = rivet.size.head_mm
            && head > via.diameter
        {
            out.push(format!(
                "{name}: the {head} mm rivet head overhangs the {} mm pad.",
                via.diameter
            ));
        }
        let footprint = [poly::circle(via.position, extent / 2.0)];
        if !poly::intersect(&footprint, &surface).is_empty() {
            out.push(format!(
                "{name}: the via is in a surface pad, where a rivet does not work. Move the via off the pad."
            ));
        }
        for (other_index, other) in p.board.vias.iter().enumerate().skip(index + 1) {
            let gap = via.position.distance(other.position) - extent;
            if gap < 0.0 || (via.net != other.net && gap < clearance_mm) {
                out.push(format!(
                    "{name}: {} mm between its rivet and the one in via {}.",
                    rounded(gap.max(0.0)),
                    other_index + 1
                ));
            }
        }
    }
    out
}

/// Every via with its position and the rivet that goes in it.
fn via_list(p: &Project, rivet: Option<&Rivet<'_>>) -> String {
    if p.board.vias.is_empty() {
        return String::new();
    }
    let mut out = match rivet {
        Some(r) => format!(
            "\nVias, {}: {} (board millimetres)\n",
            p.board.vias.len(),
            r.describe()
        ),
        None => {
            let summary = if p.board.layer_connection.method == LayerConnectionMethod::Rivet {
                "no rivet is picked, so each is drilled at its design size"
            } else {
                "the design does not use rivets, so each is drilled at its design size"
            };
            format!(
                "\nVias, {}: {summary} (board millimetres)\n",
                p.board.vias.len()
            )
        }
    };
    for (index, via) in p.board.vias.iter().enumerate() {
        out.push_str(&format!(
            "  {}. ({}, {}), pad {} mm, design drill {} mm\n",
            index + 1,
            rounded(via.position.x),
            rounded(via.position.y),
            via.diameter,
            via.drill
        ));
    }
    out
}

fn placed(rings: impl IntoIterator<Item = Ring>, frame: &Frame) -> Vec<Path> {
    rings
        .into_iter()
        .map(|ring| Path {
            points: ring.into_iter().map(|p| frame.place(p)).collect(),
            closed: true,
        })
        .collect()
}

fn operation(
    name: &'static str,
    setting: &'static str,
    fill: bool,
    region: Region,
    frame: &Frame,
) -> Operation {
    Operation {
        name,
        setting,
        fill,
        paths: placed(region.into_iter().flatten(), frame),
    }
}

/// The settings row of an operation, only when it says where it came from.
fn sourced<'a>(machine: &'a MachineProfile, name: &str) -> Option<&'a LaserOperation> {
    machine
        .laser
        .operation
        .iter()
        .find(|o| o.name == name && !o.source.is_empty())
}

fn rounded(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn job_shape(path: &Path, layer: usize) -> Value {
    let mut points: Vec<Value> = path
        .points
        .iter()
        .map(|p| json!({"x": rounded(p.x), "y": rounded(p.y)}))
        .collect();
    if path.closed && path.points.first() == path.points.last() {
        points.pop();
    }
    json!({
        "kind": "Path",
        "cut_index": layer,
        "geometry": {"Polyline": {"points": points, "closed": path.closed}},
    })
}

/// One job layer. Without settings the power is 0, so nothing is marked.
/// `job_kerf_mm`, when set, is written instead of the profile kerf offset.
fn job_layer(
    index: usize,
    name: &str,
    fill: bool,
    settings: Option<&LaserOperation>,
    job_kerf_mm: Option<f64>,
) -> Value {
    let (speed, power, passes, frequency, pulse) =
        settings.map_or((500.0, 0.0, 1, 30.0, 200.0), |s| {
            (
                s.speed_mm_s,
                s.power_percent,
                s.passes,
                s.frequency_khz,
                s.pulse_width_ns,
            )
        });
    json!({
        "index": index,
        "name": name,
        "speed_mm_s": speed,
        "power_min": 0,
        "power_max": power,
        "num_passes": passes,
        "air_assist": false,
        "mode": if fill { "Fill" } else { "Line" },
        "interval": settings.and_then(|s| s.line_interval_mm).unwrap_or(0.05),
        "angle": settings.and_then(|s| s.hatch_angle_deg).unwrap_or(0.0),
        "angleInc": settings.and_then(|s| s.angle_increment_deg).unwrap_or(0.0),
        "kerf": job_kerf_mm.unwrap_or_else(|| settings.and_then(|s| s.kerf_offset_mm).unwrap_or(0.0)),
        "freq": frequency,
        "qpulse": pulse,
        "output": true,
        "on_us": -300,
        "off_us": 100,
        "poly_us": 100,
    })
}

fn job_page(name: &str, shapes: Vec<Value>, layers: Vec<Value>) -> Value {
    json!({
        "name": name,
        "activeLayer": 0,
        "view": {"s": 3.2, "x": 40, "y": 40},
        "doc": {"shapes": shapes, "layers": layers},
    })
}

fn job_text(pages: Vec<Value>) -> Result<String, String> {
    serde_json::to_string_pretty(&json!({
        "format": "lasercraft-project",
        "version": 1,
        "pageIdx": 0,
        "pages": pages,
    }))
    .map_err(|e| e.to_string())
}

fn dxf_text(setup: &Setup) -> Result<String, String> {
    let mut w = DxfWriter::new();
    for op in &setup.operations {
        for path in &op.paths {
            let mut points: Vec<(f64, f64)> = path.points.iter().map(|p| (p.x, p.y)).collect();
            if path.closed && path.points.first() == path.points.last() {
                points.pop();
            }
            w.polyline(op.name, &points, path.closed)?;
        }
    }
    Ok(w.finish())
}

/// What one test grid tries.
struct Grid<'a> {
    name: &'a str,
    speeds: [f64; 4],
    passes: [u32; 4],
    fill: bool,
    cell: fn(Point) -> Vec<Path>,
}

fn square_cell(at: Point) -> Vec<Path> {
    vec![Path {
        points: closed_ring(vec![
            at,
            Point::new(at.x + 6.0, at.y),
            Point::new(at.x + 6.0, at.y + 6.0),
            Point::new(at.x, at.y + 6.0),
        ]),
        closed: true,
    }]
}

fn hole_cell(at: Point) -> Vec<Path> {
    [(2.0, 0.25), (6.0, 0.5)]
        .into_iter()
        .flat_map(|(x, radius)| poly::circle(Point::new(at.x + x, at.y + 3.0), radius))
        .map(|points| Path {
            points,
            closed: true,
        })
        .collect()
}

fn line_cell(at: Point) -> Vec<Path> {
    vec![Path {
        points: vec![
            Point::new(at.x, at.y + 3.0),
            Point::new(at.x + 8.0, at.y + 3.0),
        ],
        closed: false,
    }]
}

/// One test grid page: a cell per speed and pass count, each on its own layer.
fn grid_page(grid: &Grid<'_>, half_field: f64, base: Option<&LaserOperation>) -> Value {
    let mut shapes = Vec::new();
    let mut layers = Vec::new();
    let origin = half_field - GRID_PITCH_MM * 2.0;
    for (row, speed) in grid.speeds.iter().enumerate() {
        for (column, passes) in grid.passes.iter().enumerate() {
            let index = layers.len();
            let at = Point::new(
                origin + GRID_PITCH_MM * column as f64,
                origin + GRID_PITCH_MM * row as f64,
            );
            let mut settings = base.cloned().unwrap_or_else(|| LaserOperation {
                frequency_khz: 30.0,
                pulse_width_ns: 200.0,
                ..Default::default()
            });
            settings.speed_mm_s = *speed;
            settings.passes = *passes;
            settings.power_percent = 100.0;
            layers.push(job_layer(
                index,
                &format!("{speed} mm/s x {passes} passes"),
                grid.fill,
                Some(&settings),
                None,
            ));
            shapes.extend((grid.cell)(at).iter().map(|path| job_shape(path, index)));
        }
    }
    job_page(grid.name, shapes, layers)
}

fn test_grids(half_field: f64, machine: &MachineProfile, copper_oz: f64) -> Result<String, String> {
    let base = sourced(machine, "legend");
    let copper_name = format!("Copper removal test grid, {copper_oz} oz");
    let grids = [
        Grid {
            name: &copper_name,
            speeds: COPPER_SPEEDS,
            passes: COPPER_PASSES,
            fill: true,
            cell: square_cell,
        },
        Grid {
            name: "Drill test grid, 0.5 and 1 mm",
            speeds: CUT_SPEEDS,
            passes: CUT_PASSES,
            fill: true,
            cell: hole_cell,
        },
        Grid {
            name: "Cut test grid",
            speeds: CUT_SPEEDS,
            passes: CUT_PASSES,
            fill: false,
            cell: line_cell,
        },
    ];
    job_text(
        grids
            .iter()
            .map(|g| grid_page(g, half_field, base))
            .collect(),
    )
}

/// What the notes say of a row confirmed on a unit, naming the unit by the
/// power and lens its profile records.
fn in_use(machine: &MachineProfile) -> String {
    match (
        machine.laser.source_watts,
        machine.laser.lens_options_mm.first(),
    ) {
        (Some(watts), Some(lens)) => {
            format!("confirmed in use on a {watts} W unit with the {lens} mm lens, started from")
        }
        _ => "confirmed in use, started from".to_string(),
    }
}

fn settings_line(machine: &MachineProfile, setting: &str) -> String {
    match sourced(machine, setting) {
        Some(r) => format!(
            "power {}%, {} mm/s, {} kHz, {} ns, {} passes{}; {} {}",
            r.power_percent,
            r.speed_mm_s,
            r.frequency_khz,
            r.pulse_width_ns,
            r.passes,
            r.line_interval_mm
                .map_or(String::new(), |v| format!(", line spacing {v} mm")),
            if r.verified {
                in_use(machine)
            } else {
                "starting settings from".to_string()
            },
            r.source
        ),
        None if setting == "drill-cut" || setting == "outline-cut" => {
            "exported at power 0 until you run the test grid and enter values under Manufacture, Machines"
                .to_string()
        }
        None => "needs a test grid; power is 0 until you set it".to_string(),
    }
}

fn layer_name(machine: &MachineProfile, op: &Operation) -> String {
    if sourced(machine, op.setting).is_some() {
        op.name.to_string()
    } else {
        format!("{} (set from test grid)", op.name)
    }
}

fn notes(
    p: &Project,
    machine: &MachineProfile,
    options: &FiberLaserOptions,
    setups: &[Setup],
    checks: &[String],
    not_done: &[String],
    two_sided: bool,
) -> String {
    let stock = if two_sided {
        "Put the stock on pins through the alignment holes and keep it there until the outline is cut."
    } else {
        "Keep the stock fixed on the bed until drilling and the outline are done; alignment pins are not in this job."
    };
    let mut out = format!(
        "Laser job for {}\nMachine: {}\nBlank copper: {} oz. Settings proven on one copper weight do not carry over to another.\nIsolation width: {} mm, {}.\n\n{}\n\nOpen laser-job.lcproj. Each page is one setup; run the pages and their layers in order.\nThe DXF files carry the same geometry with one layer per operation.\nAll sizes are true size in millimetres. Bottom pages are mirrored: turn the board over left to right.\n{stock}\n",
        p.name,
        machine.name,
        options.copper_oz,
        options.isolation_width_mm,
        if options.full_clearing {
            "all unused copper cleared"
        } else {
            "isolation only"
        },
        machine.notes
    );
    for (number, setup) in setups.iter().enumerate() {
        out.push_str(&format!("\n{}. {}\n", number + 1, setup.title));
        for op in &setup.operations {
            out.push_str(&format!(
                "  {}: {}\n",
                op.name,
                settings_line(machine, op.setting)
            ));
        }
    }
    out.push_str(&format!(
        "\n{FIBER_CUT_NOTE}\nlaser-test-grid.lcproj has test grids for copper removal, drilling and cutting.\n"
    ));
    out.push_str(&via_list(p, picked_rivet(p).as_ref()));
    if !checks.is_empty() {
        out.push_str("\nRivet fit\n");
        for line in checks {
            out.push_str(&format!("  - {line}\n"));
        }
    }
    out.push_str("\nNot done by this laser\n");
    for line in not_done {
        out.push_str(&format!("  - {line}\n"));
    }
    out
}

fn limits(p: &Project, holes: &[Drill], dropped_text: usize) -> Vec<String> {
    let mut out = Vec::new();
    let vias = holes.iter().filter(|h| h.via).count();
    let plated = holes.iter().filter(|h| h.plated && !h.via).count();
    if vias + plated > 0 {
        out.push(format!(
            "Plating: {vias} vias and {plated} plated holes are only drilled. Fit a rivet or a wire in each via, solder each plated lead on both sides, or order plated boards."
        ));
    }
    let inner = p
        .board
        .tracks
        .iter()
        .map(|t| t.layer)
        .chain(p.board.zones.iter().map(|z| z.layer))
        .any(|l| l != Layer::Front && l != Layer::Back);
    if inner {
        out.push(
            "Inner copper layers: the laser only reaches the two outer faces of a blank."
                .to_string(),
        );
    }
    out.push(
        "Applying solder mask and white legend ink: the laser marks and clears, it deposits nothing."
            .to_string(),
    );
    out.push(
        "Opening solder mask is in the job, but many mask inks absorb this wavelength poorly; try a corner first."
            .to_string(),
    );
    if dropped_text > 0 {
        out.push(format!(
            "{dropped_text} silkscreen texts could not be drawn as lines and are not marked."
        ));
    }
    out
}

/// The setups in the order asked for, the unnamed ones after in the usual order.
fn ordered(mut setups: Vec<Setup>, order: &[String]) -> Vec<Setup> {
    let rank = |step: &str| {
        order
            .iter()
            .position(|s| s == step)
            .or_else(|| {
                FIBER_LASER_STEPS
                    .iter()
                    .position(|s| *s == step)
                    .map(|i| i + order.len())
            })
            .unwrap_or(usize::MAX)
    };
    setups.sort_by_key(|s| rank(s.step));
    setups
}

/// Build the whole package for `machine`, which must be a galvo laser.
///
/// # Rules
/// - Refuses a board that does not fit the lens field, saying both sizes.
/// - Refuses stencil kerf on the profile outside 0 to 0.5 mm when the board has
///   paste openings on either side, naming the profile and the `stencil-cut`
///   row plus the allowed range.
///
/// # Do not
/// - Write to disk; the caller owns the files.
pub fn fiber_laser_package(
    p: &Project,
    machine: &MachineProfile,
    options: &FiberLaserOptions,
) -> Result<FiberLaserPackage, String> {
    p.validate()?;
    machine.validate()?;
    if machine.kind != "laser_galvo" {
        return Err(format!("\"{}\" is not a galvo laser", machine.name));
    }
    if !(0.01..=2.0).contains(&options.isolation_width_mm) {
        return Err("isolation width must be 0.01 to 2 millimetres".into());
    }
    if !(0.25..=6.0).contains(&options.copper_oz) {
        return Err("copper weight must be 0.25 to 6 oz".into());
    }
    if !(0.0..=50.0).contains(&options.stencil_reduction_pct) {
        return Err("stencil reduction must be 0 to 50 percent".into());
    }
    if let Some(unknown) = options
        .order
        .iter()
        .find(|s| !FIBER_LASER_STEPS.contains(&s.as_str()))
    {
        return Err(format!("unknown setup \"{unknown}\""));
    }
    let field = machine
        .laser
        .field_x_mm
        .ok_or_else(|| format!("\"{}\" has no field size", machine.name))?;
    let outline = closed_ring(crate::board_edge::flat_ring(
        p,
        pcbcraft_doc::VALIDATION_CHORD_ERROR,
    ));
    let mut low = Point::new(f64::MAX, f64::MAX);
    let mut high = Point::new(f64::MIN, f64::MIN);
    for v in &outline {
        low = Point::new(low.x.min(v.x), low.y.min(v.y));
        high = Point::new(high.x.max(v.x), high.y.max(v.y));
    }
    let cutouts: Region = p
        .board
        .cutouts
        .iter()
        .map(|c| {
            if let Some((center, radius)) = c.as_circle() {
                poly::circle(center, radius)
            } else {
                vec![closed_ring(c.ring(CUTOUT_CHORD_ERROR))]
            }
        })
        .collect();
    let board = poly::difference(&[vec![outline]], &cutouts);
    let top = Frame {
        centre: Point::new((low.x + high.x) / 2.0, (low.y + high.y) / 2.0),
        half_field: field / 2.0,
        mirrored: false,
    };
    let bottom = Frame {
        mirrored: true,
        ..top
    };

    let mut setups = Vec::new();
    let mut dropped_text = 0;
    let mut sides = [false, false];
    for (index, (side, frame, copper_step, copper_title, finish_step, finish_title)) in [
        (
            Layer::Front,
            top,
            "top-copper",
            "Top copper",
            "top-finish",
            "Top finish, after the mask is on",
        ),
        (
            Layer::Back,
            bottom,
            "bottom-copper",
            "Bottom copper (mirrored)",
            "bottom-finish",
            "Bottom finish, after the mask is on (mirrored)",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let copper = copper(p, side)?;
        if !copper.is_empty() {
            if let Some(has) = sides.get_mut(index) {
                *has = true;
            }
            let grown = poly::offset(&copper, options.isolation_width_mm)
                .ok_or_else(|| "the isolation band is out of range".to_string())?;
            let band = poly::intersect(&poly::difference(&grown, &copper), &board);
            let mut operations = vec![operation(
                "isolation-cut",
                "isolation-cut",
                true,
                band,
                &frame,
            )];
            if options.full_clearing {
                operations.push(operation(
                    "copper-rubout",
                    "copper-rubout",
                    true,
                    poly::difference(&board, &grown),
                    &frame,
                ));
            }
            setups.push(Setup {
                step: copper_step,
                title: copper_title,
                operations,
            });
        }
        let (silk, dropped) = legend(p, side);
        dropped_text += dropped;
        let operations = vec![
            operation(
                "mask-open",
                "mask-open",
                true,
                mask_openings(p, side)?,
                &frame,
            ),
            operation("marking", "legend", true, silk, &frame),
            operation("cleaning", "cleaning", true, copper, &frame),
        ];
        setups.push(Setup {
            step: finish_step,
            title: finish_title,
            operations,
        });
    }

    let two_sided = sides == [true, true];
    // A board with copper only underneath is drilled and cut from underneath.
    let through = if sides == [false, true] { bottom } else { top };
    let reach = if two_sided {
        ALIGN_GAP_MM + ALIGN_RADIUS_MM
    } else {
        0.0
    };
    let (width, height) = (high.x - low.x, high.y - low.y + 2.0 * reach);
    if width > field || height > field {
        return Err(format!(
            "the job needs {width:.1} by {height:.1} mm and the lens field of \"{}\" is {field} mm",
            machine.name
        ));
    }
    if two_sided {
        // Both holes lie on the mirror axis, so turning the blank over left to
        // right puts each back on its own pin.
        let holes = [low.y - ALIGN_GAP_MM, high.y + ALIGN_GAP_MM].map(|y| Drill {
            start: Point::new(top.centre.x, y),
            end: Point::new(top.centre.x, y),
            radius: ALIGN_RADIUS_MM,
            plated: false,
            via: false,
        });
        setups.push(Setup {
            step: "align-holes",
            title: "Alignment holes",
            operations: vec![operation(
                "align-holes",
                "drill-cut",
                true,
                drill_region(&holes),
                &top,
            )],
        });
    }
    let rivet = picked_rivet(p);
    let holes = drills(p, rivet.as_ref());
    setups.push(Setup {
        step: "drills",
        title: "Drills",
        operations: vec![operation(
            "drill-cut",
            "drill-cut",
            true,
            drill_region(&holes),
            &through,
        )],
    });
    setups.push(Setup {
        step: "outline",
        title: "Outline and cut-outs",
        operations: vec![operation(
            "outline-cut",
            "outline-cut",
            false,
            board,
            &through,
        )],
    });
    let stencil_kerf_mm = machine
        .laser
        .operation
        .iter()
        .find(|op| op.name == "stencil-cut")
        .and_then(|op| op.kerf_offset_mm)
        .unwrap_or(0.0);
    if side_has_paste_openings(p, Layer::Front) || side_has_paste_openings(p, Layer::Back) {
        stencil::validate_stencil_kerf_on_profile_row(
            &machine.name,
            "stencil-cut",
            stencil_kerf_mm,
        )?;
    }
    for (step, title, side, frame) in [
        ("stencil-top", "Paste stencil, top", Layer::Front, top),
        (
            "stencil-bottom",
            "Paste stencil, bottom (mirrored)",
            Layer::Back,
            bottom,
        ),
    ] {
        let rings = paste(p, side, options.stencil_reduction_pct, stencil_kerf_mm)?;
        setups.push(Setup {
            step,
            title,
            operations: vec![Operation {
                name: "stencil-cut",
                setting: "stencil-cut",
                fill: false,
                paths: placed(rings, &frame),
            }],
        });
    }
    for setup in &mut setups {
        setup.operations.retain(|o| !o.paths.is_empty());
    }
    setups.retain(|s| !s.operations.is_empty());
    let setups = ordered(setups, &options.order);

    let rivet_clearance_mm = p
        .board
        .layer_connection
        .rivet_clearance_mm
        .unwrap_or(DEFAULT_RIVET_CLEARANCE_MM);
    let checks = rivet
        .as_ref()
        .map_or_else(Vec::new, |r| rivet_checks(p, r, rivet_clearance_mm));
    let not_done = limits(p, &holes, dropped_text);
    let pages = setups
        .iter()
        .enumerate()
        .map(|(number, setup)| {
            let mut shapes = Vec::new();
            let mut layers = Vec::new();
            for (index, op) in setup.operations.iter().enumerate() {
                let job_kerf_mm = if op.setting == "stencil-cut" {
                    Some(0.0)
                } else {
                    None
                };
                layers.push(job_layer(
                    index,
                    &layer_name(machine, op),
                    op.fill,
                    sourced(machine, op.setting),
                    job_kerf_mm,
                ));
                shapes.extend(op.paths.iter().map(|path| job_shape(path, index)));
            }
            job_page(&format!("{}. {}", number + 1, setup.title), shapes, layers)
        })
        .collect();
    let mut files = vec![("laser-job.lcproj".to_string(), job_text(pages)?)];
    for (number, setup) in setups.iter().enumerate() {
        files.push((
            format!("laser-{:02}-{}.dxf", number + 1, setup.step),
            dxf_text(setup)?,
        ));
    }
    files.push((
        "laser-test-grid.lcproj".to_string(),
        test_grids(field / 2.0, machine, options.copper_oz)?,
    ));
    files.push((
        "laser-notes.txt".to_string(),
        notes(p, machine, options, &setups, &checks, &not_done, two_sided),
    ));
    Ok(FiberLaserPackage {
        files,
        steps: setups.iter().map(|s| s.step.to_string()).collect(),
        checks,
        not_done,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{Component, Footprint, Id, Layer, Net, Pad, Pin, Track, Via};

    /// Kerf shrink comparisons in laser stencil tests. Stays below the fixture
    /// kerf so applying full kerf per side is rejected.
    const STENCIL_KERF_COMPARE_TOLERANCE_MM: f64 = 0.001;

    fn sample_component(id: Id, reference: &str) -> Component {
        Component {
            sourcing: Default::default(),
            id,
            reference: reference.into(),
            value: reference.into(),
            kind: "resistor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point::default(),
                net: Some(401),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: vec![],
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            include_in_bom: true,
            include_in_placement: true,
            sheet: 0,
            compliance: Default::default(),
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
        }
    }

    fn laser_job_two_pad_one_track_project() -> Project {
        let mut project = Project {
            name: "laser-fixture".into(),
            ..Project::default()
        };
        project.board.width = 20.0;
        project.board.height = 15.0;
        const FP_A: Id = 101;
        const FP_B: Id = 102;
        const COMP_A: Id = 201;
        const COMP_B: Id = 202;
        const TRACK: Id = 301;
        const NET: Id = 401;
        project.board.footprints = vec![
            Footprint {
                preserved: pcbcraft_doc::PreservedSource::default(),
                id: FP_A,
                component: COMP_A,
                position: Point::new(5.0, 7.5),
                rotation: 0.0,
                locked: None,
                side: None,
                pads: vec![Pad {
                    number: "1".into(),
                    offset: Point::default(),
                    diameter: 1.6,
                    net: Some(NET),
                    castellated: None,
                    geometry: None,
                }],
            },
            Footprint {
                preserved: pcbcraft_doc::PreservedSource::default(),
                id: FP_B,
                component: COMP_B,
                position: Point::new(15.0, 7.5),
                rotation: 0.0,
                locked: None,
                side: None,
                pads: vec![Pad {
                    number: "1".into(),
                    offset: Point::default(),
                    diameter: 1.6,
                    net: Some(NET),
                    castellated: None,
                    geometry: None,
                }],
            },
        ];
        project.board.tracks = vec![Track {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: TRACK,
            net: NET,
            start: Point::new(5.0, 7.5),
            end: Point::new(15.0, 7.5),
            width: 0.2,
            layer: Layer::Front,
            arc: None,
        }];
        project.components = vec![
            sample_component(COMP_A, "P1"),
            sample_component(COMP_B, "P2"),
        ];
        project.nets = vec![Net {
            id: NET,
            name: "SIG".into(),
            ..Default::default()
        }];
        project
    }

    fn machine() -> Result<MachineProfile, String> {
        crate::builtin_machine_profile("commarker-b6-mopa")
    }

    fn rivets_on_board(p: &mut Project, head_mm: Option<f64>) {
        use pcbcraft_doc::{LayerConnection, LayerConnectionMethod};
        p.board.layer_connection = LayerConnection {
            method: LayerConnectionMethod::Rivet,
            via_rivet: Some("M0.9x2.5".into()),
            rivet: vec![ViaRivet {
                name: "M0.9x2.5".into(),
                barrel_mm: 0.9,
                length_mm: 2.5,
                head_mm,
                pad_mm: Some(1.8),
            }],
            ..LayerConnection::default()
        };
    }

    /// Two pads and a track on top; a back track and two vias, one in a pad.
    fn two_sided() -> Project {
        let mut p = laser_job_two_pad_one_track_project();
        if let Some(front) = p.board.tracks.first().cloned() {
            p.board.tracks.push(Track {
                id: 302,
                layer: Layer::Back,
                start: Point::new(3.0, 3.0),
                end: Point::new(8.0, 3.0),
                ..front
            });
        }
        for (id, at) in [(501, Point::new(8.0, 3.0)), (502, Point::new(5.0, 7.5))] {
            p.board.vias.push(Via {
                id,
                net: 401,
                position: at,
                diameter: 1.2,
                drill: 0.6,
                preserved: Default::default(),
                from_layer: None,
                to_layer: None,
                covering: None,
                covering_bottom: None,
                backdrill: None,
            });
        }
        p
    }

    /// The two sided job with paste pads so stencil setups export.
    fn two_sided_with_paste() -> Result<Project, String> {
        use pcbcraft_library::FootprintPad;

        let mut p = two_sided();
        let smd = |number: &str| FootprintPad {
            number: number.into(),
            pad_type: "smd".into(),
            shape: "circle".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::new(1.6, 1.6),
            layers: vec!["F.Cu".into(), "F.Paste".into(), "F.Mask".into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        };
        for fp in &mut p.board.footprints {
            for pad in &mut fp.pads {
                pad.geometry = Some(smd(&pad.number));
            }
        }
        const COMP_BACK: Id = 103;
        p.board.footprints.push(Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: 104,
            component: COMP_BACK,
            position: Point::new(12.0, 4.0),
            rotation: 0.0,
            locked: None,
            side: Some(Layer::Back),
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: Some(401),
                castellated: None,
                geometry: Some(FootprintPad {
                    number: "1".into(),
                    pad_type: "smd".into(),
                    shape: "rect".into(),
                    position: Point::default(),
                    rotation: 0.0,
                    size: Point::new(1.0, 1.0),
                    layers: vec!["F.Cu".into(), "F.Paste".into(), "F.Mask".into()],
                    drill: None,
                    roundrect_ratio: None,
                    chamfer: None,
                    polygon: vec![],
                    raw_source: String::new(),
                }),
            }],
        });
        p.components.push(sample_component(COMP_BACK, "P3"));
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;
        Ok(p)
    }

    /// Two sided job with SMD paste openings on the front only.
    fn front_only_with_paste() -> Result<Project, String> {
        use pcbcraft_library::FootprintPad;

        let mut p = two_sided();
        let smd = |number: &str| FootprintPad {
            number: number.into(),
            pad_type: "smd".into(),
            shape: "circle".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::new(1.6, 1.6),
            layers: vec!["F.Cu".into(), "F.Paste".into(), "F.Mask".into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        };
        for fp in &mut p.board.footprints {
            for pad in &mut fp.pads {
                pad.geometry = Some(smd(&pad.number));
            }
        }
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;
        if !side_has_paste_openings(&p, Layer::Front) {
            return Err("front-only fixture must have front paste".into());
        }
        if side_has_paste_openings(&p, Layer::Back) {
            return Err("front-only fixture must not have back paste".into());
        }
        Ok(p)
    }

    /// Two sided job with SMD paste openings on the back only.
    fn back_only_with_paste() -> Result<Project, String> {
        use pcbcraft_library::FootprintPad;

        let mut p = two_sided();
        const COMP_BACK: Id = 103;
        p.board.footprints.push(Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: 104,
            component: COMP_BACK,
            position: Point::new(12.0, 4.0),
            rotation: 0.0,
            locked: None,
            side: Some(Layer::Back),
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: Some(401),
                castellated: None,
                geometry: Some(FootprintPad {
                    number: "1".into(),
                    pad_type: "smd".into(),
                    shape: "rect".into(),
                    position: Point::default(),
                    rotation: 0.0,
                    size: Point::new(1.0, 1.0),
                    layers: vec!["F.Cu".into(), "F.Paste".into(), "F.Mask".into()],
                    drill: None,
                    roundrect_ratio: None,
                    chamfer: None,
                    polygon: vec![],
                    raw_source: String::new(),
                }),
            }],
        });
        p.components.push(sample_component(COMP_BACK, "P3"));
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;
        if side_has_paste_openings(&p, Layer::Front) {
            return Err("back-only fixture must not have front paste".into());
        }
        if !side_has_paste_openings(&p, Layer::Back) {
            return Err("back-only fixture must have back paste".into());
        }
        Ok(p)
    }

    fn file<'a>(package: &'a FiberLaserPackage, name: &str) -> Result<&'a str, String> {
        package
            .files
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, text)| text.as_str())
            .ok_or_else(|| format!("no file {name}"))
    }

    fn pages(package: &FiberLaserPackage) -> Result<Vec<Value>, String> {
        let job: Value =
            serde_json::from_str(file(package, "laser-job.lcproj")?).map_err(|e| e.to_string())?;
        job["pages"]
            .as_array()
            .cloned()
            .ok_or_else(|| "no pages".into())
    }

    fn layer<'a>(page: &'a Value, starts: &str) -> Result<&'a Value, String> {
        page["doc"]["layers"]
            .as_array()
            .and_then(|all| {
                all.iter()
                    .find(|l| l["name"].as_str().is_some_and(|n| n.starts_with(starts)))
            })
            .ok_or_else(|| format!("no layer {starts}"))
    }

    fn layer_x_bounds(page: &Value, layer_prefix: &str) -> Result<(f64, f64), String> {
        let index = layer(page, layer_prefix)?["index"].clone();
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for s in page["doc"]["shapes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["cut_index"] == index)
        {
            let Some(points) = s["geometry"]["Polyline"]["points"].as_array() else {
                continue;
            };
            for p in points {
                if let Some(x) = p["x"].as_f64() {
                    low = low.min(x);
                    high = high.max(x);
                }
            }
        }
        if low == f64::MAX {
            return Err(format!("no geometry on layer {layer_prefix}"));
        }
        Ok((low, high))
    }

    #[test]
    fn the_job_runs_alignment_copper_drills_then_the_outline() -> Result<(), String> {
        let options = FiberLaserOptions::default();
        let package = fiber_laser_package(&two_sided(), &machine()?, &options)?;
        assert_eq!(
            package.steps,
            [
                "align-holes",
                "top-copper",
                "bottom-copper",
                "top-finish",
                "bottom-finish",
                "drills",
                "outline"
            ]
        );
        let moved = FiberLaserOptions {
            order: vec!["drills".into()],
            ..options
        };
        let package = fiber_laser_package(&two_sided(), &machine()?, &moved)?;
        assert_eq!(package.steps.first().map(String::as_str), Some("drills"));
        assert_eq!(package.steps.last().map(String::as_str), Some("outline"));
        Ok(())
    }

    #[test]
    fn only_sourced_settings_are_written() -> Result<(), String> {
        let package =
            fiber_laser_package(&two_sided(), &machine()?, &FiberLaserOptions::default())?;
        let pages = pages(&package)?;
        for page in &pages {
            for l in page["doc"]["layers"].as_array().into_iter().flatten() {
                let name = l["name"].as_str().unwrap_or_default();
                let power = l["power_max"]
                    .as_f64()
                    .ok_or_else(|| format!("layer {name} has no power_max"))?;
                let supplied = name == "marking" || name == "cleaning";
                if supplied {
                    if power == 0.0 {
                        return Err(format!(
                            "{name} is sourced on the preset and must not be at power 0"
                        ));
                    }
                } else if power != 0.0 {
                    return Err(format!(
                        "{name} is not supplied and must stay at power 0, not {power}"
                    ));
                }
            }
        }
        let finish = pages.get(3).ok_or("no top finish page")?;
        let cleaning = layer(finish, "cleaning")?;
        assert_eq!(cleaning["freq"], 100.0);
        assert_eq!(cleaning["num_passes"], 2);
        assert_eq!(cleaning["qpulse"], 200.0);
        assert_eq!(cleaning["interval"], 0.01);
        let notes = file(&package, "laser-notes.txt")?;
        let mut confirmed = 0;
        // The indented lines are the settings of each layer.
        for line in notes.lines().filter(|l| l.starts_with("  ")) {
            let pass = line.starts_with("  marking:") || line.starts_with("  cleaning:");
            assert_eq!(
                line.contains("confirmed in use on a 60 W unit with the 150 mm lens"),
                pass,
                "{line}"
            );
            confirmed += usize::from(pass);
        }
        // At least the cleaning pass of each face.
        assert!(confirmed >= 2);
        assert!(notes.contains(
            "drill-cut: exported at power 0 until you run the test grid and enter values under Manufacture, Machines"
        ));
        assert!(notes.contains(
            "outline-cut: exported at power 0 until you run the test grid and enter values under Manufacture, Machines"
        ));
        Ok(())
    }

    #[test]
    fn drill_and_outline_cut_layers_stay_at_power_zero_until_sourced() -> Result<(), String> {
        let package =
            fiber_laser_package(&two_sided(), &machine()?, &FiberLaserOptions::default())?;
        for page in pages(&package)? {
            for layer in page["doc"]["layers"].as_array().into_iter().flatten() {
                let name = layer["name"].as_str().unwrap_or_default();
                if name.starts_with("drill-cut") || name.starts_with("outline-cut") {
                    let power = layer["power_max"]
                        .as_f64()
                        .ok_or_else(|| format!("layer {name} has no power_max"))?;
                    if power != 0.0 {
                        return Err(format!(
                            "{name} must stay at power 0 before tuning, not {power}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether a job point is burnt by one layer of a page. Filled layers are
    /// read even-odd, so this counts the rings around the point.
    fn burnt(page: &Value, layer_name: &str, at: Point) -> Result<bool, String> {
        let index = layer(page, layer_name)?["index"].clone();
        let mut inside = false;
        for shape in page["doc"]["shapes"].as_array().into_iter().flatten() {
            if shape["cut_index"] != index {
                continue;
            }
            let ring: Vec<Point> = shape["geometry"]["Polyline"]["points"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| Some(Point::new(p["x"].as_f64()?, p["y"].as_f64()?)))
                .collect();
            inside ^= pcbcraft_geom::point_in_polygon(at, &ring);
        }
        Ok(inside)
    }

    /// Where a board point lands in the field: the 20 by 15 mm board centred in
    /// 150 mm, mirrored left to right for the underside.
    fn in_field(p: Point, mirrored: bool) -> Point {
        let dx = if mirrored { 10.0 - p.x } else { p.x - 10.0 };
        Point::new(75.0 + dx, 75.0 + p.y - 7.5)
    }

    /// Points well inside a straight track, along it and across its width.
    fn along(start: Point, end: Point, width: f64) -> Vec<Point> {
        let length = start.distance(end);
        let (ux, uy) = ((end.x - start.x) / length, (end.y - start.y) / length);
        let mut out = Vec::new();
        for step in 0..=40 {
            let t = length * f64::from(step) / 40.0;
            for across in [-0.45, 0.0, 0.45] {
                out.push(Point::new(
                    start.x + ux * t - uy * across * width,
                    start.y + uy * t + ux * across * width,
                ));
            }
        }
        out
    }

    #[test]
    fn no_kept_copper_is_inside_a_removal_area() -> Result<(), String> {
        let mut p = two_sided();
        // A second net runs round the first pad, and a third crosses the space
        // between: one hull per net would burn straight through it.
        p.nets.push(Net {
            id: 402,
            name: "ROUND".into(),
            ..Default::default()
        });
        let Some(template) = p.board.tracks.first().cloned() else {
            return Err("fixture has no track".into());
        };
        let mut extra = Vec::new();
        for (id, net, a, b) in [
            (310, 402, (2.0, 2.0), (18.0, 2.0)),
            (311, 402, (18.0, 2.0), (18.0, 13.0)),
            (312, 402, (18.0, 13.0), (2.0, 13.0)),
            (313, 401, (5.0, 4.0), (15.0, 4.0)),
        ] {
            extra.push(Track {
                id,
                net,
                start: Point::new(a.0, a.1),
                end: Point::new(b.0, b.1),
                ..template.clone()
            });
        }
        p.board.tracks.extend(extra);
        // Turn one part and set its pad off centre: 2 mm below the origin
        // before the turn, so 2 mm to the left of it after.
        if let Some(fp) = p.board.footprints.first_mut() {
            fp.rotation = 90.0;
            for pad in &mut fp.pads {
                pad.offset = Point::new(0.0, -2.0);
            }
        }
        p.validate()?;
        let package = fiber_laser_package(&p, &machine()?, &FiberLaserOptions::default())?;
        let pages = pages(&package)?;
        for (number, side, mirrored) in [(1, Layer::Front, false), (2, Layer::Back, true)] {
            let page = pages.get(number).ok_or("no copper page")?;
            let mut kept = Vec::new();
            for t in p.board.tracks.iter().filter(|t| t.layer == side) {
                kept.extend(along(t.start, t.end, t.width));
            }
            for via in &p.board.vias {
                for step in 0..16 {
                    let angle = std::f64::consts::TAU * f64::from(step) / 16.0;
                    let r = via.diameter * 0.48;
                    kept.push(Point::new(
                        via.position.x + r * angle.cos(),
                        via.position.y + r * angle.sin(),
                    ));
                }
            }
            for fp in &p.board.footprints {
                for pad in &fp.pads {
                    if gerber::pad_on_side(fp, pad, side) {
                        let centre = fp.pad_world_position(pad);
                        for (dx, dy) in
                            [(0.0, 0.0), (0.7, 0.0), (-0.7, 0.0), (0.0, 0.7), (0.0, -0.7)]
                        {
                            kept.push(Point::new(centre.x + dx, centre.y + dy));
                        }
                    }
                }
            }
            assert!(!kept.is_empty());
            for point in kept {
                let at = in_field(point, mirrored);
                for removal in ["isolation-cut", "copper-rubout"] {
                    assert!(
                        !burnt(page, removal, at)?,
                        "{removal} burns kept copper at {point:?} on {side:?}"
                    );
                }
            }
        }
        // And the copper that is not wanted does go.
        let top = pages.get(1).ok_or("no top copper page")?;
        let beside = in_field(Point::new(10.0, 4.2), false);
        assert!(burnt(top, "isolation-cut", beside)?);
        let empty = in_field(Point::new(10.0, 11.0), false);
        assert!(burnt(top, "copper-rubout", empty)?);
        Ok(())
    }

    #[test]
    fn isolation_only_leaves_the_rest_of_the_copper() -> Result<(), String> {
        let options = FiberLaserOptions {
            full_clearing: false,
            ..Default::default()
        };
        let package = fiber_laser_package(&two_sided(), &machine()?, &options)?;
        let pages = pages(&package)?;
        let top = pages
            .iter()
            .find(|page| {
                page["name"]
                    .as_str()
                    .is_some_and(|name| name.contains("Top copper"))
            })
            .ok_or("no top copper page")?;
        let layers = top["doc"]["layers"]
            .as_array()
            .ok_or("top copper page has no layers")?;
        let mut has_isolation = false;
        for layer in layers {
            let name = layer["name"]
                .as_str()
                .ok_or_else(|| format!("layer has no name: {layer}"))?;
            if name.starts_with("copper-rubout") {
                return Err(format!(
                    "isolation-only export must not include a copper rubout layer ({name})"
                ));
            }
            has_isolation |= name.starts_with("isolation-cut");
        }
        if !has_isolation {
            return Err("top copper page has no isolation-cut layer".into());
        }
        let quiet = in_field(Point::new(10.0, 11.0), false);
        if burnt(top, "isolation-cut", quiet)? {
            return Err("isolation-only export must not clear copper away from the traces".into());
        }
        Ok(())
    }

    fn opening_diameter(
        fp: &Footprint,
        pad: &Pad,
        margin: f64,
        reduction_pct: f64,
        kerf_mm: f64,
    ) -> Result<f64, String> {
        let ring = stencil::opening_rings(fp, pad, margin, reduction_pct, kerf_mm)
            .and_then(|mut rings| rings.pop())
            .ok_or("expected a paste opening ring")?;
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for p in ring.iter().take(ring.len().saturating_sub(1)) {
            low = low.min(p.x);
            high = high.max(p.x);
        }
        if !low.is_finite() {
            return Err("opening ring had no points".into());
        }
        Ok(high - low)
    }

    fn first_stencil_shape_width(page: &Value) -> Result<f64, String> {
        let index = layer(page, "stencil-cut")?["index"].clone();
        let shape = page["doc"]["shapes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["cut_index"] == index)
            .ok_or("stencil page has no cut geometry")?;
        let points = shape["geometry"]["Polyline"]["points"]
            .as_array()
            .ok_or("stencil shape has no points")?;
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for p in points {
            if let Some(x) = p["x"].as_f64() {
                low = low.min(x);
                high = high.max(x);
            }
        }
        Ok(high - low)
    }

    #[test]
    fn stencil_kerf_shrinks_fiber_laser_openings_like_stencil_cut() -> Result<(), String> {
        let p = two_sided_with_paste()?;
        let machine = machine()?;
        let kerf = machine
            .laser
            .operation
            .iter()
            .find(|op| op.name == "stencil-cut")
            .and_then(|op| op.kerf_offset_mm)
            .filter(|k| *k > 0.0)
            .ok_or("fixture preset must carry a stencil kerf")?;
        let options = FiberLaserOptions::default();
        let mut no_kerf = machine.clone();
        for op in &mut no_kerf.laser.operation {
            if op.name == "stencil-cut" {
                op.kerf_offset_mm = Some(0.0);
            }
        }
        let with_kerf = fiber_laser_package(&p, &machine, &options)?;
        let without_kerf = fiber_laser_package(&p, &no_kerf, &options)?;
        let kerf_page = pages(&with_kerf)?
            .into_iter()
            .find(|page| {
                page["name"]
                    .as_str()
                    .is_some_and(|name| name.contains("Paste stencil, top"))
            })
            .ok_or("no top stencil page with kerf")?;
        let plain_page = pages(&without_kerf)?
            .into_iter()
            .find(|page| {
                page["name"]
                    .as_str()
                    .is_some_and(|name| name.contains("Paste stencil, top"))
            })
            .ok_or("no top stencil page without kerf")?;
        let export_width = first_stencil_shape_width(&kerf_page)?;
        let plain_width = first_stencil_shape_width(&plain_page)?;
        if export_width >= plain_width {
            return Err(format!(
                "kerf {kerf} mm should shrink laser openings ({export_width} >= {plain_width})"
            ));
        }
        let fp = p
            .board
            .footprints
            .first()
            .ok_or("fixture footprint missing")?;
        let pad = fp.pads.first().ok_or("fixture pad missing")?;
        let margin =
            gerber::footprint_margin(&p, fp, false).unwrap_or(gerber::DEFAULT_PASTE_MARGIN);
        let cut_with = opening_diameter(fp, pad, margin, options.stencil_reduction_pct, kerf)?;
        let cut_without = opening_diameter(fp, pad, margin, options.stencil_reduction_pct, 0.0)?;
        let cut_delta = cut_without - cut_with;
        let export_delta = plain_width - export_width;
        if (cut_delta - export_delta).abs() > STENCIL_KERF_COMPARE_TOLERANCE_MM {
            return Err(format!(
                "laser opening shrink {export_delta} should match stencil cut {cut_delta}"
            ));
        }
        Ok(())
    }

    #[test]
    fn sourced_stencil_cut_writes_zero_job_kerf_when_openings_are_precompensated()
    -> Result<(), String> {
        let p = two_sided_with_paste()?;
        let mut machine = machine()?;
        let kerf = machine
            .laser
            .operation
            .iter()
            .find(|op| op.name == "stencil-cut")
            .and_then(|op| op.kerf_offset_mm)
            .filter(|k| *k > 0.0)
            .ok_or("fixture preset must carry a stencil kerf")?;
        for op in &mut machine.laser.operation {
            if op.name == "stencil-cut" {
                op.source = "confirmed on test grid".into();
            }
        }
        let options = FiberLaserOptions::default();
        let package = fiber_laser_package(&p, &machine, &options)?;
        let stencil_page = pages(&package)?
            .into_iter()
            .find(|page| {
                page["name"]
                    .as_str()
                    .is_some_and(|name| name.contains("Paste stencil, top"))
            })
            .ok_or("no top stencil page")?;
        let stencil_layer = layer(&stencil_page, "stencil-cut")?;
        let layer_kerf = stencil_layer["kerf"]
            .as_f64()
            .ok_or("stencil-cut layer has no kerf")?;
        if layer_kerf != 0.0 {
            return Err(format!(
                "precompensated stencil-cut must export job kerf 0, not {layer_kerf} (profile kerf {kerf})"
            ));
        }
        let power = stencil_layer["power_max"]
            .as_f64()
            .ok_or("stencil-cut layer has no power_max")?;
        if power == 0.0 {
            return Err("sourced stencil-cut must export cut power".into());
        }
        let export_width = first_stencil_shape_width(&stencil_page)?;
        let fp = p
            .board
            .footprints
            .first()
            .ok_or("fixture footprint missing")?;
        let pad = fp.pads.first().ok_or("fixture pad missing")?;
        let margin =
            gerber::footprint_margin(&p, fp, false).unwrap_or(gerber::DEFAULT_PASTE_MARGIN);
        let cut_width = opening_diameter(fp, pad, margin, options.stencil_reduction_pct, kerf)?;
        if (export_width - cut_width).abs() > STENCIL_KERF_COMPARE_TOLERANCE_MM {
            return Err(format!(
                "laser opening width {export_width} should match stencil cut {cut_width}"
            ));
        }
        Ok(())
    }

    #[test]
    fn a_newcomer_gets_half_the_kerf_taken_off_each_opening() -> Result<(), String> {
        let p = two_sided_with_paste()?;
        let machine = machine()?;
        let kerf = machine
            .laser
            .operation
            .iter()
            .find(|op| op.name == "stencil-cut")
            .and_then(|op| op.kerf_offset_mm)
            .filter(|k| *k > 0.0)
            .ok_or("fixture preset must carry a stencil kerf")?;
        let options = FiberLaserOptions::default();
        let mut no_kerf = machine.clone();
        for op in &mut no_kerf.laser.operation {
            if op.name == "stencil-cut" {
                op.kerf_offset_mm = Some(0.0);
            }
        }
        let with_kerf = fiber_laser_package(&p, &machine, &options)?;
        let without_kerf = fiber_laser_package(&p, &no_kerf, &options)?;
        let kerf_page = pages(&with_kerf)?
            .into_iter()
            .find(|page| {
                page["name"]
                    .as_str()
                    .is_some_and(|name| name.contains("Paste stencil, top"))
            })
            .ok_or("no top stencil page with kerf")?;
        let plain_page = pages(&without_kerf)?
            .into_iter()
            .find(|page| {
                page["name"]
                    .as_str()
                    .is_some_and(|name| name.contains("Paste stencil, top"))
            })
            .ok_or("no top stencil page without kerf")?;
        let export_width = first_stencil_shape_width(&kerf_page)?;
        let plain_width = first_stencil_shape_width(&plain_page)?;
        let export_delta = plain_width - export_width;
        if (export_delta - kerf).abs() > STENCIL_KERF_COMPARE_TOLERANCE_MM {
            return Err(format!(
                "half kerf {kerf} mm should shrink the opening by {kerf} mm, not {export_delta}"
            ));
        }
        Ok(())
    }

    fn machine_with_stencil_kerf(kerf_mm: f64) -> Result<MachineProfile, String> {
        let mut machine = machine()?;
        let op = machine
            .laser
            .operation
            .iter_mut()
            .find(|op| op.name == "stencil-cut")
            .ok_or("fixture preset has no stencil-cut row")?;
        op.kerf_offset_mm = Some(kerf_mm);
        Ok(machine)
    }

    fn fiber_laser_stencil_kerf_refusal(profile_name: &str) -> String {
        format!("\"{profile_name}\", row stencil-cut: stencil kerf must be 0 to 0.5 mm")
    }

    fn fiber_laser_stencil_kerf_error(kerf_mm: f64) -> Result<String, String> {
        let p = two_sided_with_paste()?;
        let machine = machine_with_stencil_kerf(kerf_mm)?;
        match fiber_laser_package(&p, &machine, &FiberLaserOptions::default()) {
            Err(e) => Ok(e),
            Ok(_) => Err(format!("kerf {kerf_mm} should be refused")),
        }
    }

    fn fiber_laser_and_stencil_cut_both_refuse_invalid_stencil_kerf(
        kerf_mm: f64,
    ) -> Result<(), String> {
        const STENCIL_CUT_MSG: &str = "stencil kerf must be 0 to 0.5 mm";
        let p = two_sided_with_paste()?;
        let machine = machine_with_stencil_kerf(kerf_mm)?;
        let laser_msg = fiber_laser_stencil_kerf_refusal(&machine.name);
        let laser = fiber_laser_package(&p, &machine, &FiberLaserOptions::default());
        if !laser.as_ref().is_err_and(|e| *e == laser_msg) {
            return Err(format!(
                "fiber laser export must refuse kerf {kerf_mm} with {laser_msg:?}, got {laser:?}"
            ));
        }
        let opts = stencil::StencilOptions {
            kerf_mm,
            ..stencil::StencilOptions::default()
        };
        let cut = stencil::stencil_cut_svg(&p, Layer::Front, &opts);
        if !cut.as_ref().is_err_and(|e| e == STENCIL_CUT_MSG) {
            return Err(format!(
                "stencil cut must refuse kerf {kerf_mm} with {STENCIL_CUT_MSG:?}, got {cut:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn stencil_kerf_error_names_machine_profile() -> Result<(), String> {
        let msg = fiber_laser_stencil_kerf_error(0.51)?;
        let profile = machine()?.name;
        if !msg.contains(&profile) {
            return Err(format!("error must name profile {profile:?}, got {msg:?}"));
        }
        Ok(())
    }

    #[test]
    fn stencil_kerf_error_names_stencil_cut_row() -> Result<(), String> {
        let msg = fiber_laser_stencil_kerf_error(-0.01)?;
        if !msg.contains("stencil-cut") {
            return Err(format!("error must name stencil-cut row, got {msg:?}"));
        }
        Ok(())
    }

    #[test]
    fn stencil_kerf_error_states_zero_to_half_mm_range() -> Result<(), String> {
        let msg = fiber_laser_stencil_kerf_error(0.51)?;
        if !msg.contains("0 to 0.5 mm") {
            return Err(format!("error must state 0 to 0.5 mm range, got {msg:?}"));
        }
        Ok(())
    }

    #[test]
    fn stencil_kerf_error_contains_profile_name_and_row_name() -> Result<(), String> {
        let machine = machine_with_stencil_kerf(0.51)?;
        let expected = fiber_laser_stencil_kerf_refusal(&machine.name);
        let msg = fiber_laser_stencil_kerf_error(0.51)?;
        if msg != expected {
            return Err(format!("expected {expected:?}, got {msg:?}"));
        }
        Ok(())
    }

    #[test]
    fn nan_stencil_kerf_fiber_laser_export_errors() -> Result<(), String> {
        fiber_laser_and_stencil_cut_both_refuse_invalid_stencil_kerf(f64::NAN)
    }

    #[test]
    fn positive_infinite_stencil_kerf_fiber_laser_export_errors() -> Result<(), String> {
        fiber_laser_and_stencil_cut_both_refuse_invalid_stencil_kerf(f64::INFINITY)
    }

    #[test]
    fn negative_infinite_stencil_kerf_fiber_laser_export_errors() -> Result<(), String> {
        fiber_laser_and_stencil_cut_both_refuse_invalid_stencil_kerf(f64::NEG_INFINITY)
    }

    #[test]
    fn missing_stencil_kerf_fiber_laser_export_uses_zero() -> Result<(), String> {
        let p = two_sided_with_paste()?;
        let mut machine = machine()?;
        let op = machine
            .laser
            .operation
            .iter_mut()
            .find(|op| op.name == "stencil-cut")
            .ok_or("fixture preset has no stencil-cut row")?;
        op.kerf_offset_mm = None;
        let package = fiber_laser_package(&p, &machine, &FiberLaserOptions::default())?;
        let stencil_page = pages(&package)?
            .into_iter()
            .find(|page| {
                page["name"]
                    .as_str()
                    .is_some_and(|name| name.contains("Paste stencil, top"))
            })
            .ok_or("no top stencil page")?;
        let stencil_layer = layer(&stencil_page, "stencil-cut")?;
        let layer_kerf = stencil_layer["kerf"]
            .as_f64()
            .ok_or("stencil-cut layer has no kerf")?;
        if layer_kerf != 0.0 {
            return Err(format!(
                "missing profile kerf must export as 0.0, got {layer_kerf}"
            ));
        }
        Ok(())
    }

    #[test]
    fn no_paste_on_either_side_exports_with_out_of_range_stencil_kerf() -> Result<(), String> {
        let machine = machine_with_stencil_kerf(0.51)?;
        let package = fiber_laser_package(&two_sided(), &machine, &FiberLaserOptions::default())?;
        for step in ["top-copper", "drills", "outline"] {
            if !package.steps.iter().any(|s| s == step) {
                return Err(format!(
                    "export without paste must still include {step} when stencil kerf is bad"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn paste_on_either_side_refuses_export_with_out_of_range_stencil_kerf() -> Result<(), String> {
        let p = two_sided_with_paste()?;
        let machine = machine_with_stencil_kerf(0.51)?;
        let laser_msg = fiber_laser_stencil_kerf_refusal(&machine.name);
        let laser = fiber_laser_package(&p, &machine, &FiberLaserOptions::default());
        if !laser.as_ref().is_err_and(|e| *e == laser_msg) {
            return Err(format!(
                "fiber laser export with paste must refuse bad kerf with {laser_msg:?}, got {laser:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn front_only_paste_rejects_stencil_kerf_above_half_mm() -> Result<(), String> {
        let p = front_only_with_paste()?;
        let machine = machine_with_stencil_kerf(0.51)?;
        let laser_msg = fiber_laser_stencil_kerf_refusal(&machine.name);
        let laser = fiber_laser_package(&p, &machine, &FiberLaserOptions::default());
        if !laser.as_ref().is_err_and(|e| *e == laser_msg) {
            return Err(format!(
                "front-only paste must refuse bad kerf with {laser_msg:?}, got {laser:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn back_only_paste_rejects_stencil_kerf_above_half_mm() -> Result<(), String> {
        let p = back_only_with_paste()?;
        let machine = machine_with_stencil_kerf(0.51)?;
        let laser_msg = fiber_laser_stencil_kerf_refusal(&machine.name);
        let laser = fiber_laser_package(&p, &machine, &FiberLaserOptions::default());
        if !laser.as_ref().is_err_and(|e| *e == laser_msg) {
            return Err(format!(
                "back-only paste must refuse bad kerf with {laser_msg:?}, got {laser:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn a_newcomer_is_refused_a_negative_stencil_kerf() -> Result<(), String> {
        const MSG: &str = "stencil kerf must be 0 to 0.5 mm";
        let p = two_sided_with_paste()?;
        let machine = machine_with_stencil_kerf(-0.01)?;
        let laser_msg = fiber_laser_stencil_kerf_refusal(&machine.name);
        let laser = fiber_laser_package(&p, &machine, &FiberLaserOptions::default());
        if !laser.as_ref().is_err_and(|e| *e == laser_msg) {
            return Err(format!(
                "fiber laser export must refuse negative kerf with {laser_msg:?}, got {laser:?}"
            ));
        }
        let opts = stencil::StencilOptions {
            kerf_mm: -0.01,
            ..stencil::StencilOptions::default()
        };
        let cut = stencil::stencil_cut_svg(&p, Layer::Front, &opts);
        if !cut.as_ref().is_err_and(|e| e == MSG) {
            return Err(format!(
                "stencil cut must refuse negative kerf with {MSG:?}, got {cut:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn a_newcomer_is_refused_a_stencil_kerf_over_half_a_millimetre() -> Result<(), String> {
        const MSG: &str = "stencil kerf must be 0 to 0.5 mm";
        let p = two_sided_with_paste()?;
        let machine = machine_with_stencil_kerf(0.51)?;
        let laser_msg = fiber_laser_stencil_kerf_refusal(&machine.name);
        let laser = fiber_laser_package(&p, &machine, &FiberLaserOptions::default());
        if !laser.as_ref().is_err_and(|e| *e == laser_msg) {
            return Err(format!(
                "fiber laser export must refuse oversized kerf with {laser_msg:?}, got {laser:?}"
            ));
        }
        let opts = stencil::StencilOptions {
            kerf_mm: 0.51,
            ..stencil::StencilOptions::default()
        };
        let cut = stencil::stencil_cut_svg(&p, Layer::Front, &opts);
        if !cut.as_ref().is_err_and(|e| e == MSG) {
            return Err(format!(
                "stencil cut must refuse oversized kerf with {MSG:?}, got {cut:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn one_sided_copper_omits_alignment_pin_instructions() -> Result<(), String> {
        let package = fiber_laser_package(
            &laser_job_two_pad_one_track_project(),
            &machine()?,
            &FiberLaserOptions::default(),
        )?;
        let notes = file(&package, "laser-notes.txt")?;
        if notes.contains("pins through the alignment holes") {
            return Err(
                "single-sided copper must not tell the operator to use alignment pins".into(),
            );
        }
        if package.steps.iter().any(|step| step == "align-holes") {
            return Err("single-sided copper must not include an alignment setup".into());
        }
        Ok(())
    }

    #[test]
    fn bottom_copper_is_mirrored_about_the_board_centre() -> Result<(), String> {
        let machine = machine()?;
        let package = fiber_laser_package(&two_sided(), &machine, &FiberLaserOptions::default())?;
        let pages = pages(&package)?;
        let top_copper = pages.get(1).ok_or("no top copper page")?;
        let bottom_copper = pages.get(2).ok_or("no bottom copper page")?;
        let (top_min, _) = layer_x_bounds(top_copper, "isolation-cut")?;
        let (_, bottom_max) = layer_x_bounds(bottom_copper, "isolation-cut")?;
        let half = machine.laser.field_x_mm.ok_or("no field")? / 2.0;
        const BOARD_CENTRE_X: f64 = 10.0;
        // Top leftmost copper is the pad at board x = 5. Bottom leftmost is the back
        // track start at x = 3 (0.2 mm wide). Mirroring maps that left edge to the
        // right side of the field, not the via at the track end.
        const EPS: f64 = 0.05;
        const PAD_RADIUS: f64 = 0.8;
        const BACK_TRACK_START_X: f64 = 3.0;
        const TRACK_HALF_WIDTH: f64 = 0.1;
        let isolation = FiberLaserOptions::default().isolation_width_mm;
        let expect_top = half + (5.0 - PAD_RADIUS - isolation - BOARD_CENTRE_X);
        let expect_bottom_max =
            half - (BACK_TRACK_START_X - TRACK_HALF_WIDTH - isolation - BOARD_CENTRE_X);
        if (top_min - expect_top).abs() > EPS {
            return Err(format!(
                "top isolation min x {top_min}, expected {expect_top}"
            ));
        }
        if (bottom_max - expect_bottom_max).abs() > EPS {
            return Err(format!(
                "bottom isolation max x {bottom_max}, expected mirrored {expect_bottom_max} (top min is {top_min})"
            ));
        }
        Ok(())
    }

    #[test]
    fn vias_are_drilled_and_checked_for_the_rivet() -> Result<(), String> {
        let plain = fiber_laser_package(&two_sided(), &machine()?, &FiberLaserOptions::default())?;
        assert!(plain.checks.is_empty());
        assert!(file(&plain, "laser-notes.txt")?.contains("does not use rivets"));
        // Give the pad under the second via surface mount geometry: a pad with
        // none is read as through hole, where a rivet does no harm.
        let mut mounted = two_sided();
        if let Some(pad) = mounted
            .board
            .footprints
            .first_mut()
            .and_then(|fp| fp.pads.first_mut())
        {
            pad.geometry = Some(pcbcraft_library::FootprintPad {
                number: pad.number.clone(),
                pad_type: "smd".into(),
                shape: "circle".into(),
                position: pad.offset,
                rotation: 0.0,
                size: Point::new(1.6, 1.6),
                layers: vec!["F.Cu".into(), "F.Paste".into()],
                drill: None,
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            });
        }
        crate::test_support::embed_pad_geometry(&mut mounted);
        rivets_on_board(&mut mounted, Some(1.5));
        let package = fiber_laser_package(&mounted, &machine()?, &FiberLaserOptions::default())?;
        let notes = file(&package, "laser-notes.txt")?;
        assert!(notes.contains("rivet M0.9x2.5, hole 0.95 mm"));
        assert!(notes.contains("1. (8, 3), pad 1.2 mm"));
        let checks = package.checks.join("\n");
        assert!(checks.contains("Via 1 at (8, 3): the 1.5 mm rivet head overhangs"));
        assert!(checks.contains("Via 2 at (5, 7.5): the via is in a surface pad"));
        assert_ne!(
            file(&plain, "laser-job.lcproj")?,
            file(&package, "laser-job.lcproj")?
        );
        let mut thick = two_sided();
        thick.board.thickness = 2.4;
        rivets_on_board(&mut thick, Some(1.5));
        let package = fiber_laser_package(&thick, &machine()?, &FiberLaserOptions::default())?;
        assert!(package.checks.iter().any(|c| c.contains("flaring needs")));
        Ok(())
    }

    #[test]
    fn rivet_sizes_come_from_board_rules_not_the_laser_profile() -> Result<(), String> {
        let mut p = two_sided();
        assert_eq!(p.rivet_via_size(), None);
        rivets_on_board(&mut p, None);
        assert_eq!(p.rivet_via_size(), Some((1.8, 0.95)));
        p.machine_profiles.push(machine()?);
        assert_eq!(p.rivet_via_size(), Some((1.8, 0.95)));
        Ok(())
    }

    #[test]
    fn laser_notes_mention_rivets_only_when_the_design_uses_them() -> Result<(), String> {
        let plated = fiber_laser_package(&two_sided(), &machine()?, &FiberLaserOptions::default())?;
        let plated_notes = file(&plated, "laser-notes.txt")?;
        assert!(!plated_notes.contains("rivet M0.9x2.5"));
        let mut riveted = two_sided();
        rivets_on_board(&mut riveted, Some(1.5));
        let riveted = fiber_laser_package(&riveted, &machine()?, &FiberLaserOptions::default())?;
        assert!(file(&riveted, "laser-notes.txt")?.contains("rivet M0.9x2.5"));
        Ok(())
    }

    #[test]
    fn laser_notes_say_no_rivet_is_picked_when_the_method_is_rivet_but_none_is_chosen()
    -> Result<(), String> {
        use pcbcraft_doc::LayerConnection;
        let mut p = two_sided();
        p.board.layer_connection = LayerConnection {
            method: LayerConnectionMethod::Rivet,
            rivet: vec![ViaRivet {
                name: "rivet 1".into(),
                barrel_mm: 0.9,
                length_mm: 2.5,
                head_mm: None,
                pad_mm: Some(1.8),
            }],
            ..LayerConnection::default()
        };
        let package = fiber_laser_package(&p, &machine()?, &FiberLaserOptions::default())?;
        let notes = file(&package, "laser-notes.txt")?;
        assert!(notes.contains("no rivet is picked"));
        assert!(!notes.contains("does not use rivets"));
        Ok(())
    }

    #[test]
    fn a_job_larger_than_the_field_is_refused() -> Result<(), String> {
        let mut p = two_sided();
        p.board.width = 160.0;
        let refused = fiber_laser_package(&p, &machine()?, &FiberLaserOptions::default());
        assert!(refused.is_err_and(|e| e.contains("lens field")));
        Ok(())
    }

    #[test]
    fn a_board_that_needs_a_larger_lens_field_is_accepted() -> Result<(), String> {
        let mut p = two_sided();
        p.board.width = 160.0;
        p.board.height = 160.0;
        let mut profile = machine()?;
        profile.laser.field_x_mm = Some(300.0);
        profile.laser.field_y_mm = Some(300.0);
        fiber_laser_package(&p, &profile, &FiberLaserOptions::default())?;
        Ok(())
    }

    fn golden_package_file(name: &str) -> bool {
        name == "laser-job.lcproj"
            || name == "laser-notes.txt"
            || [
                "top-copper.dxf",
                "bottom-copper.dxf",
                "top-finish.dxf",
                "bottom-finish.dxf",
                "stencil-top.dxf",
                "stencil-bottom.dxf",
                "drills.dxf",
                "outline.dxf",
            ]
            .iter()
            .any(|end| name.ends_with(end))
    }

    #[test]
    fn the_package_matches_its_golden_file() -> Result<(), String> {
        let mut p = two_sided_with_paste()?;
        rivets_on_board(&mut p, Some(1.5));
        let package = fiber_laser_package(&p, &machine()?, &FiberLaserOptions::default())?;
        let mut parts: Vec<_> = package
            .files
            .iter()
            .filter(|(name, _)| golden_package_file(name))
            .collect();
        parts.sort_by(|a, b| a.0.cmp(&b.0));
        let actual: String = parts
            .into_iter()
            .map(|(name, text)| format!("=== {name}\n{text}"))
            .collect();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/fiber_laser_two_sided.golden");
        if let Err(err) = pcbcraft_testkit::check_golden(&path, &actual) {
            return Err(format!(
                "{err}\nactual output for review\n<<<GOLDEN\n{actual}GOLDEN>>>"
            ));
        }
        Ok(())
    }
}
