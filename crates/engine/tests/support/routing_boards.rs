//! Fixed boards that routing methods are measured on, built from fixed numbers.
//!
//! # Rules
//! - A board never changes once a baseline is committed for it; add a new one.
//! - Object ids start high so routing never collides with them.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs
use pcbcraft_doc::{Footprint, Net, Pad, Project, component_template};
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use serde_json::json;

/// One two pad connection: where each end sits, in millimetres.
type Pair = ((f64, f64), (f64, f64));

const FIRST_ID: u64 = 100_000;

/// A board of the given size with one net per pair and one single pad part per end.
fn board(width: f64, height: f64, pairs: &[Pair]) -> Result<Session, String> {
    let mut s = Session::default();
    s.execute("board.resize", json!({"width":width,"height":height}), None)
        .map_err(|e| e.to_string())?;
    let mut p: Project = s.project.clone();
    p.auto_sync = false;
    let mut id = FIRST_ID;
    for (n, &(a, b)) in pairs.iter().enumerate() {
        id += 1;
        let net = id;
        p.nets.push(Net {
            id: net,
            name: format!("N{n}"),
            ..Default::default()
        });
        for (x, y) in [a, b] {
            let part = id + 1;
            id += 2;
            let at = Point::new(x, y);
            let mut component =
                component_template("resistor", part, format!("P{part}"), at).ok_or("template")?;
            component.pins.truncate(1);
            for pin in &mut component.pins {
                pin.net = Some(net);
            }
            p.components.push(component);
            p.board.footprints.push(Footprint {
                id,
                component: part,
                position: at,
                rotation: 0.0,
                locked: None,
                side: None,
                pads: vec![Pad {
                    number: "1".into(),
                    offset: Point::default(),
                    diameter: 1.0,
                    net: Some(net),
                    castellated: None,
                    geometry: None,
                }],
                preserved: Default::default(),
            });
        }
    }
    s.replace(p).map_err(|e| e.to_string())?;
    Ok(s)
}

/// Sixteen connections that arrive in the reverse of the order they leave.
fn crossing_bus() -> Result<Session, String> {
    let row = |i: u32| 5.0 + 2.0 * f64::from(i);
    let pairs: Vec<Pair> = (0..16)
        .map(|i| ((8.0, row(i)), (42.0, row(15 - i))))
        .collect();
    board(50.0, 40.0, &pairs)
}

/// Thirty two connections from a dense row to a wide arc of pads.
fn fan() -> Result<Session, String> {
    let pairs: Vec<Pair> = (0..32)
        .map(|i| {
            let angle = (160.0 - f64::from(i) * 140.0 / 31.0).to_radians();
            (
                (13.0 + 1.8 * f64::from(i), 5.0),
                (40.0 + 35.0 * angle.cos(), 8.0 + 35.0 * angle.sin()),
            )
        })
        .collect();
    board(80.0, 48.0, &pairs)
}

/// An eight by eight pad array escaping to sixty four pads around the edge.
fn area_array() -> Result<Session, String> {
    let centre = 30.0;
    let angle = |(x, y): (f64, f64)| (y - centre).atan2(x - centre);
    let mut inner: Vec<(f64, f64)> = (0..64)
        .map(|i| {
            (
                centre + 2.54 * (f64::from(i % 8) - 3.5),
                centre + 2.54 * (f64::from(i / 8) - 3.5),
            )
        })
        .collect();
    let mut outer: Vec<(f64, f64)> = (0..16)
        .flat_map(|i| {
            let t = 6.0 + 3.0 * f64::from(i);
            [(t, 3.0), (57.0, t), (60.0 - t, 57.0), (3.0, 60.0 - t)]
        })
        .collect();
    inner.sort_by(|a, b| angle(*a).total_cmp(&angle(*b)));
    outer.sort_by(|a, b| angle(*a).total_cmp(&angle(*b)));
    let pairs: Vec<Pair> = inner.into_iter().zip(outer).collect();
    board(60.0, 60.0, &pairs)
}

/// Sixty nets between cells of a grid, picked by a fixed generator.
fn random() -> Result<Session, String> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut cells: Vec<u32> = (0..361).collect();
    let mut picked = Vec::new();
    while picked.len() < 120 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let at = usize::try_from(state % cells.len() as u64).map_err(|e| e.to_string())?;
        let cell = cells.swap_remove(at);
        picked.push((
            3.0 + 3.0 * f64::from(cell % 19),
            3.0 + 3.0 * f64::from(cell / 19),
        ));
    }
    let pairs: Vec<Pair> = picked
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| (a, b))
        .collect();
    board(60.0, 60.0, &pairs)
}

/// Twenty connections past three round cut-outs.
fn obstacles() -> Result<Session, String> {
    let pairs: Vec<Pair> = (0..20)
        .map(|i| {
            let y = 5.0 + 2.5 * f64::from(i);
            ((5.0, y), (75.0, y))
        })
        .collect();
    let mut s = board(80.0, 58.0, &pairs)?;
    for (x, y, radius) in [(25.0, 18.0, 6.0), (45.0, 40.0, 8.0), (60.0, 15.0, 5.0)] {
        s.execute(
            "board.cutout.add",
            json!({"center":{"x":x,"y":y},"radius":radius}),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(s)
}

/// The showcase example with its tracks, vias and copper zones removed. A pour
/// is filled after routing, and the walkaround router reads an old fill as solid.
fn showcase() -> Result<Session, String> {
    let mut p = pcbcraft_io::load(std::path::Path::new("../../examples/showcase.pcbcraft"))?;
    p.auto_sync = false;
    p.board.tracks.clear();
    p.board.vias.clear();
    p.board.zones.clear();
    let mut s = Session::default();
    s.replace(p).map_err(|e| e.to_string())?;
    Ok(s)
}

/// Builds one benchmark board.
pub type Build = fn() -> Result<Session, String>;

/// Every benchmark board by name.
pub const BOARDS: [(&str, Build); 6] = [
    ("crossing-bus", crossing_bus),
    ("fan", fan),
    ("area-array", area_array),
    ("random", random),
    ("obstacles", obstacles),
    ("showcase", showcase),
];
