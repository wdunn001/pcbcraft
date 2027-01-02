//! Reads `.PcbLib` footprint library files into [`FootprintDefinition`]s.
//!
//! # Rules
//! - Pads keep their number, shape, size, hole, turn and side. Vias inside a footprint have
//!   no pad number, so they are left out and counted in the notes.
//! - A mechanical layer becomes a courtyard or assembly drawing only when the file says what
//!   the layer is for, or the caller does ([`PcbLibOptions::mechanical`]).
//! - Mask and paste margins become footprint margins when all pads agree. A pad the file
//!   keeps free of paste loses its paste layer.
//! - The first 3D body that carries a STEP file is returned with its placement.
//!
//! # Dependencies
//! - crates/library/src/compound.rs
//! - crates/library/src/binary_library.rs
//! - crates/library/src/validation.rs (every footprint is validated before it is returned)
//!
//! # Do not
//! - Guess what an unnamed mechanical layer means; it goes to the drawings layer.
use crate::binary_library::{
    Cursor, Fields, RAW_MM, WithNotes, bad, block_text, inflate, raw_mm, tidy,
};
use crate::compound::{CompoundFile, u16_at, u32_at};
use crate::model_transform::normalize_degrees;
use crate::validation::custom_polygon_error;
use crate::{
    ChamferCorners, Drill, Error, FootprintDefinition, FootprintPad, FootprintRules, Graphic,
    Model3D, PadChamfer,
};
use pcbcraft_geom::{Point, point_in_polygon};
use std::collections::{BTreeMap, BTreeSet};

/// Most bytes one unpacked STEP model may hold.
pub const MAX_STEP_BYTES: usize = 64 * 1024 * 1024;
/// Most drawn items in one footprint.
const MAX_ITEMS: usize = 100_000;
/// Most vertices in one filled shape.
const MAX_VERTICES: usize = 10_000;
/// An octagonal pad cuts each corner by this share of its shorter side.
const OCTAGON_CUT: f64 = 0.25;
/// Per-layer entries in the pad shape block, and copper layers in its size tables.
const PAD_LAYERS: usize = 32;
const PAD_MID_LAYERS: usize = 29;
/// Where unnamed drawing layers go.
const DRAWINGS: &str = "Dwgs.User";

const LAYER_TOP: u8 = 1;
const LAYER_BOTTOM: u8 = 32;
const LAYER_KEEPOUT: u8 = 56;
const LAYER_MECHANICAL_1: u8 = 57;
const LAYER_MECHANICAL_16: u8 = 72;
const LAYER_MULTI: u8 = 74;
/// The long layer number of mechanical layer `n` is this plus `n`.
const LONG_MECHANICAL: u32 = 0x0102_0000;

/// How to read a `.PcbLib` file.
///
/// # Rules
/// - `mechanical` maps a mechanical layer number to a layer name, for libraries whose
///   layer use is known but not written in every file. What a file states itself wins.
///
/// # Dependencies
/// - crates/library/src/binary_library.rs
///
/// # Do not
/// - Fill `mechanical` in for a file of unknown origin.
#[derive(Clone, Copy, Debug, Default)]
pub struct PcbLibOptions {
    /// Mechanical layer number to layer name.
    pub mechanical: &'static [(u32, &'static str)],
    /// Unpack the STEP model of each footprint too.
    pub models: bool,
}

/// One footprint, and the STEP model it carries when one was asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct PcbLibFootprint {
    /// The footprint and what did not come across.
    pub read: WithNotes<FootprintDefinition>,
    /// STEP text of the 3D body `read.definition.model` places.
    pub step: Option<Vec<u8>>,
}

fn i32_at(b: &[u8], at: usize) -> Option<i32> {
    u32_at(b, at).map(|v| v as i32)
}
fn f64_at(b: &[u8], at: usize) -> Option<f64> {
    let end = at.checked_add(8)?;
    let v = f64::from_le_bytes(b.get(at..end)?.try_into().ok()?);
    v.is_finite().then_some(v)
}
fn mm_at(b: &[u8], at: usize) -> Result<f64, Error> {
    i32_at(b, at)
        .map(raw_mm)
        .ok_or_else(|| bad("a footprint item is cut short"))
}
/// A stored y-up point as a y-down point.
fn point_at(b: &[u8], at: usize) -> Result<Point, Error> {
    Ok(Point::new(mm_at(b, at)?, tidy(-mm_at(b, at + 4)?)))
}
fn angle_at(b: &[u8], at: usize) -> Result<f64, Error> {
    f64_at(b, at)
        .map(tidy)
        .ok_or_else(|| bad("a footprint item is cut short"))
}
fn byte_at(b: &[u8], at: usize) -> u8 {
    b.get(at).copied().unwrap_or(0)
}

/// The layer a purpose name stands for.
fn purpose_layer(kind: &str) -> &'static str {
    match kind {
        "AssemblyTop" | "ComponentOutlineTop" => "F.Fab",
        "AssemblyBottom" | "ComponentOutlineBottom" => "B.Fab",
        "CourtyardTop" => "F.CrtYd",
        "CourtyardBottom" => "B.CrtYd",
        "GluePointsTop" => "F.Adhes",
        "GluePointsBottom" => "B.Adhes",
        _ => DRAWINGS,
    }
}

/// What each mechanical layer is for: the caller's list, then what the file says.
fn mechanical_layers(library: &Fields, options: &PcbLibOptions) -> BTreeMap<u32, &'static str> {
    let mut out: BTreeMap<u32, &'static str> = options.mechanical.iter().copied().collect();
    for (key, value) in library.iter() {
        let Some(prefix) = key.strip_suffix("MECHKIND") else {
            continue;
        };
        // `LAYER57MECHKIND` counts in short layer numbers; the longer lists pair each entry
        // with a long layer number beside it.
        let number = match prefix
            .strip_prefix("LAYER")
            .and_then(|n| n.parse::<u32>().ok())
        {
            Some(short) => short.checked_sub(u32::from(LAYER_MECHANICAL_1) - 1),
            None => u32::try_from(library.int(&format!("{prefix}LAYERID")))
                .ok()
                .and_then(|id| id.checked_sub(LONG_MECHANICAL)),
        };
        if let Some(n) = number.filter(|n| (1..=u32::from(u16::MAX)).contains(n))
            && !value.is_empty()
        {
            out.insert(n, purpose_layer(value));
        }
    }
    out
}

struct Reader<'a> {
    mechanical: &'a BTreeMap<u32, &'static str>,
    graphics: Vec<Graphic>,
    pads: Vec<PadRead>,
    /// Pad index by position in the item list, counted from one.
    pad_items: BTreeMap<usize, usize>,
    /// Copper outlines that belong to the pad at an item position.
    outlines: Vec<(usize, Vec<Point>)>,
    bodies: Vec<Fields>,
    vias: usize,
    keepouts: usize,
    holes_in_shapes: usize,
    unsupported: Vec<String>,
    notes: BTreeSet<String>,
}

#[derive(Clone)]
struct PadRead {
    pad: FootprintPad,
    /// Margins the pad sets for itself.
    mask: Option<f64>,
    paste: Option<f64>,
}

impl<'a> Reader<'a> {
    fn new(mechanical: &'a BTreeMap<u32, &'static str>) -> Self {
        Self {
            mechanical,
            graphics: Vec::new(),
            pads: Vec::new(),
            pad_items: BTreeMap::new(),
            outlines: Vec::new(),
            bodies: Vec::new(),
            vias: 0,
            keepouts: 0,
            holes_in_shapes: 0,
            unsupported: Vec::new(),
            notes: BTreeSet::new(),
        }
    }

    fn layer(&self, short: u8, long: Option<u32>) -> Option<String> {
        let mechanical = |n: u32| {
            self.mechanical
                .get(&n)
                .copied()
                .unwrap_or(DRAWINGS)
                .to_owned()
        };
        if let Some(n) = long
            .and_then(|l| l.checked_sub(LONG_MECHANICAL))
            .filter(|n| (1..=u32::from(u16::MAX)).contains(n))
        {
            return Some(mechanical(n));
        }
        Some(match short {
            LAYER_TOP => "F.Cu".into(),
            LAYER_BOTTOM => "B.Cu".into(),
            2..=31 => format!("In{}.Cu", short - 1),
            33 => "F.SilkS".into(),
            34 => "B.SilkS".into(),
            35 => "F.Paste".into(),
            36 => "B.Paste".into(),
            37 => "F.Mask".into(),
            38 => "B.Mask".into(),
            LAYER_KEEPOUT => return None,
            LAYER_MECHANICAL_1..=LAYER_MECHANICAL_16 => {
                mechanical(u32::from(short - LAYER_MECHANICAL_1) + 1)
            }
            LAYER_MULTI => "*.Cu".into(),
            _ => DRAWINGS.into(),
        })
    }

    /// The layer of a drawn item, or `None` for a keepout, which is only counted.
    fn drawn_layer(&mut self, b: &[u8], long_at: usize) -> Option<String> {
        const KEEPOUT_FLAG: u16 = 0x0200;
        let layer = self.layer(byte_at(b, 0), u32_at(b, long_at));
        if layer.is_none() || u16_at(b, 1).unwrap_or(0) & KEEPOUT_FLAG != 0 {
            self.keepouts += 1;
            return None;
        }
        layer
    }

    fn arc(&mut self, b: &[u8]) -> Result<(), Error> {
        let Some(layer) = self.drawn_layer(b, usize::MAX) else {
            return Ok(());
        };
        let center = point_at(b, 13)?;
        let radius = mm_at(b, 21)?;
        let (start, end) = (angle_at(b, 25)?, angle_at(b, 33)?);
        let width = mm_at(b, 41)?;
        if radius <= 0.0 {
            return Ok(());
        }
        let sweep = (end - start).rem_euclid(360.0);
        if !(1e-6..=360.0 - 1e-6).contains(&sweep) {
            self.graphics.push(Graphic::Circle {
                center,
                radius,
                width,
                fill: "none".into(),
                layer,
            });
            return Ok(());
        }
        let on = |a: f64| {
            let a = a.to_radians();
            Point::new(
                tidy(center.x + radius * a.cos()),
                tidy(center.y - radius * a.sin()),
            )
        };
        self.graphics.push(Graphic::Arc {
            start: on(start),
            mid: on(start + sweep / 2.0),
            end: on(start + sweep),
            width,
            layer,
        });
        Ok(())
    }

    fn track(&mut self, b: &[u8]) -> Result<(), Error> {
        let Some(layer) = self.drawn_layer(b, usize::MAX) else {
            return Ok(());
        };
        self.graphics.push(Graphic::Line {
            start: point_at(b, 13)?,
            end: point_at(b, 21)?,
            width: mm_at(b, 29)?,
            layer,
        });
        Ok(())
    }

    fn fill(&mut self, b: &[u8]) -> Result<(), Error> {
        let Some(layer) = self.drawn_layer(b, usize::MAX) else {
            return Ok(());
        };
        let (start, end) = (point_at(b, 13)?, point_at(b, 21)?);
        let turn = angle_at(b, 29)?;
        let fill = "solid".to_owned();
        if turn.rem_euclid(180.0) == 0.0 {
            self.graphics.push(Graphic::Rectangle {
                start,
                end,
                width: 0.0,
                fill,
                layer,
            });
            return Ok(());
        }
        let center = Point::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0);
        let points = [
            start,
            Point::new(end.x, start.y),
            end,
            Point::new(start.x, end.y),
            start,
        ]
        .into_iter()
        .map(|p| {
            let q = turned(Point::new(p.x - center.x, p.y - center.y), turn);
            Point::new(tidy(center.x + q.x), tidy(center.y + q.y))
        })
        .collect();
        self.graphics.push(Graphic::Polyline {
            points,
            width: 0.0,
            fill,
            layer,
        });
        Ok(())
    }

    fn text(&mut self, b: &[u8], words: &[u8], wide: &BTreeMap<i64, String>) -> Result<(), Error> {
        let index = i32_at(b, 115).map_or(-1, i64::from);
        let text = wide
            .get(&index)
            .cloned()
            .unwrap_or_else(|| block_text(words));
        // The reference and value are drawn by the board itself.
        if text.is_empty()
            || byte_at(b, 40) != 0
            || byte_at(b, 41) != 0
            || text.eq_ignore_ascii_case(".Designator")
            || text.eq_ignore_ascii_case(".Comment")
        {
            return Ok(());
        }
        let Some(layer) = self.drawn_layer(b, usize::MAX) else {
            return Ok(());
        };
        const LETTER_ASPECT: f64 = 0.8;
        let corner = point_at(b, 13)?;
        let height = mm_at(b, 21)?;
        let turn = angle_at(b, 27)?;
        // The file anchors text at its lower left corner, a label here at its centre.
        let half = turned(
            Point::new(
                height * LETTER_ASPECT * text.chars().count() as f64 / 2.0,
                -height / 2.0,
            ),
            turn,
        );
        self.graphics.push(Graphic::Text {
            position: Point::new(tidy(corner.x + half.x), tidy(corner.y + half.y)),
            angle: turn,
            text,
            size: Point::new(height, height),
            layer,
        });
        Ok(())
    }

    fn region(&mut self, b: &[u8]) -> Result<(), Error> {
        let mut c = Cursor::new(b);
        let head = c.take(18)?;
        let holes = u16_at(head, 14).unwrap_or(0);
        let (_, properties) = c.block()?;
        let f = Fields::parse(properties)?;
        let count = u32_at(c.take(4)?, 0).unwrap_or(0) as usize;
        if count > MAX_VERTICES {
            return Err(Error::Limit("filled shape vertex count"));
        }
        let mut points = Vec::with_capacity(count + 1);
        for _ in 0..count {
            let v = c.take(16)?;
            let part = |at: usize| {
                f64_at(v, at)
                    .map(|v| tidy(v * RAW_MM))
                    .ok_or_else(|| bad("a filled shape has a corner that is not a number"))
            };
            points.push(Point::new(part(0)?, tidy(-part(8)?)));
        }
        if points.len() > 3 && points.first() == points.last() {
            points.pop();
        }
        if points.len() < 3 {
            return Ok(());
        }
        if f.flag("ISBOARDCUTOUT") {
            self.unsupported.push("a board cutout".into());
            return Ok(());
        }
        // Kind 0 is a filled shape; the others cut into pours or mark cavities.
        if f.int("KIND") != 0 {
            self.keepouts += 1;
            return Ok(());
        }
        let Some(layer) = self.drawn_layer(head, usize::MAX) else {
            return Ok(());
        };
        if holes > 0 {
            self.holes_in_shapes += 1;
        }
        let item = usize::try_from(f.int("PADINDEX")).unwrap_or(0);
        if item > 0 && layer.ends_with(".Cu") {
            self.outlines.push((item, points));
            return Ok(());
        }
        points.extend(points.first().copied());
        self.graphics.push(Graphic::Polyline {
            points,
            width: 0.0,
            fill: "solid".into(),
            layer,
        });
        Ok(())
    }

    fn pad(&mut self, item: usize, number: &str, b: &[u8], extra: &[u8]) -> Result<(), Error> {
        const OBLONG: u8 = 1;
        const OCTAGON: u8 = 3;
        const ROUNDED: u8 = 9;
        const HOLE_SQUARE: u8 = 1;
        const HOLE_SLOT: u8 = 2;
        const MANUAL: u8 = 2;
        let side = byte_at(b, 0);
        let size = Point::new(mm_at(b, 21)?, mm_at(b, 25)?);
        let hole = mm_at(b, 45)?;
        let turn = angle_at(b, 52)?;
        let plated = byte_at(b, 60) != 0;
        let mut shape = byte_at(b, 49);
        // The long block follows two size tables and one shape table.
        let at = PAD_MID_LAYERS * 9 + 1;
        let hole_shape = byte_at(extra, at);
        let slot = i32_at(extra, at + 1).map_or(0.0, raw_mm);
        let slot_turn = f64_at(extra, at + 5).unwrap_or(0.0);
        let offset = Point::new(
            i32_at(extra, at + 13).map_or(0.0, raw_mm),
            tidy(-i32_at(extra, at + 13 + PAD_LAYERS * 4).map_or(0.0, raw_mm)),
        );
        let rounded = at + 13 + PAD_LAYERS * 8;
        let mut corner = 0.0;
        if byte_at(extra, rounded) != 0 {
            let own = byte_at(extra, rounded + 1);
            if own != 0 {
                shape = own;
            }
            corner = f64::from(byte_at(extra, rounded + 1 + PAD_LAYERS)) / 200.0;
        }
        let label = if number.is_empty() {
            "without a number"
        } else {
            number
        };
        if byte_at(b, 62) != 0
            && (mm_at(b, 29)? != size.x
                || mm_at(b, 33)? != size.y
                || mm_at(b, 37)? != size.x
                || mm_at(b, 41)? != size.y)
        {
            self.notes.insert(
                "Some pads have a different size on inner or back copper. The front size is used on every layer."
                    .into(),
            );
        }
        let mut pad = FootprintPad {
            number: number.to_owned(),
            position: point_at(b, 13)?,
            rotation: turn,
            size,
            ..FootprintPad::default()
        };
        pad.shape = match shape {
            OBLONG if (size.x - size.y).abs() < 1e-9 => "circle",
            OBLONG => "oval",
            OCTAGON => "chamfered",
            ROUNDED if corner > 0.0 => "roundrect",
            _ => "rect",
        }
        .into();
        if shape == OCTAGON {
            pad.chamfer = Some(PadChamfer {
                ratio: OCTAGON_CUT,
                corners: ChamferCorners::ALL,
            });
        }
        if pad.shape == "roundrect" {
            pad.roundrect_ratio = Some(corner.min(0.5));
        }
        let mask = (byte_at(b, 102) == MANUAL)
            .then(|| mm_at(b, 90))
            .transpose()?;
        let mut paste = (byte_at(b, 101) == MANUAL)
            .then(|| mm_at(b, 86))
            .transpose()?;
        if hole > 0.0 {
            let drill = if hole_shape == HOLE_SLOT && slot > hole {
                // The slot turns with the pad, so only its own turn matters here.
                match slot_turn.rem_euclid(180.0) {
                    t if t.abs() < 1e-6 || (t - 180.0).abs() < 1e-6 => Point::new(tidy(slot), hole),
                    t if (t - 90.0).abs() < 1e-6 => Point::new(hole, tidy(slot)),
                    _ => {
                        return Err(bad(format!(
                            "pad {label} has a slot turned to an angle that cannot be read"
                        )));
                    }
                }
            } else {
                Point::new(hole, hole)
            };
            if hole_shape == HOLE_SQUARE {
                self.notes.insert(format!(
                    "Pad {label} has a square hole. It is drilled round at the same width."
                ));
            }
            pad.drill = Some(Drill {
                size: drill,
                offset,
            });
            if plated {
                pad.pad_type = "thru_hole".into();
                pad.layers = vec!["*.Cu".into(), "*.Mask".into()];
            } else {
                // A hole with no plating joins nothing, so it carries no pad number.
                pad.pad_type = "unplated".into();
                pad.number.clear();
                pad.shape = if drill.x == drill.y { "circle" } else { "oval" }.into();
                pad.chamfer = None;
                pad.roundrect_ratio = None;
                if size.x > drill.x + 1e-6 || size.y > drill.y + 1e-6 {
                    self.notes
                        .insert("Copper rings around holes without plating were left out.".into());
                }
                pad.size = drill;
                pad.layers = vec!["*.Mask".into()];
            }
        } else {
            let front = match side {
                LAYER_TOP => true,
                LAYER_BOTTOM => false,
                LAYER_MULTI => {
                    self.notes.insert(format!(
                        "Pad {label} has no hole but is on every layer. It is placed on the front."
                    ));
                    true
                }
                _ => {
                    self.notes.insert(format!(
                        "Pad {label} is on a layer that carries no pads and was left out."
                    ));
                    return Ok(());
                }
            };
            let prefix = if front { "F" } else { "B" };
            pad.pad_type = "smd".into();
            pad.layers = vec![format!("{prefix}.Cu"), format!("{prefix}.Mask")];
            // A margin that eats the whole pad is how the file says "no paste here".
            if paste.is_some_and(|m| m * 2.0 <= -size.x.min(size.y)) {
                paste = None;
            } else {
                pad.layers.push(format!("{prefix}.Paste"));
            }
        }
        self.pad_items.insert(item, self.pads.len());
        self.pads.push(PadRead { pad, mask, paste });
        Ok(())
    }

    /// Give each pad drawn as a free outline that outline as its shape.
    ///
    /// The pad centre moves into the outline when the file keeps it outside. An outline that
    /// still cannot be used makes the footprint unsupported, because the copper would be wrong.
    fn shape_pads(&mut self) {
        for (item, outline) in std::mem::take(&mut self.outlines) {
            let Some(pad) = self
                .pad_items
                .get(&item)
                .and_then(|i| self.pads.get_mut(*i))
                .map(|p| &mut p.pad)
            else {
                continue;
            };
            let count = outline.len() as f64;
            let middle = Point::new(
                tidy(outline.iter().map(|p| p.x).sum::<f64>() / count),
                tidy(outline.iter().map(|p| p.y).sum::<f64>() / count),
            );
            const ANCHOR_SHARES: [f64; 5] = [1.0, 0.5, 0.25, 0.1, 0.02];
            let shaped = [pad.position, middle].into_iter().find_map(|center| {
                let polygon: Vec<Point> = outline
                    .iter()
                    .map(|p| {
                        let q = turned(Point::new(p.x - center.x, p.y - center.y), -pad.rotation);
                        Point::new(tidy(q.x), tidy(q.y))
                    })
                    .collect();
                let size = ANCHOR_SHARES
                    .iter()
                    .map(|s| Point::new(pad.size.x * s, pad.size.y * s))
                    .find(|a| custom_polygon_error(*a, &polygon).is_none())?;
                Some((center, size, polygon))
            });
            match shaped {
                Some((center, size, polygon)) if pad.drill.is_none() => {
                    pad.position = center;
                    pad.size = size;
                    pad.shape = "custom".into();
                    pad.roundrect_ratio = None;
                    pad.chamfer = None;
                    pad.polygon = polygon;
                }
                _ => self
                    .unsupported
                    .push(format!("the free outline of pad {}", pad.number)),
            }
        }
    }

    /// Give solid copper drawn over the pads of one number to that number.
    ///
    /// A board part's copper has to belong to a pad. A shape on the front becomes one more pad
    /// of the number it covers. On another layer it only does something through the vias under
    /// the part, which are left out, so it is left out with them. A shape that reaches pads of
    /// two numbers, or none, stays a drawing.
    fn join_copper(&mut self) {
        let mut kept = Vec::with_capacity(self.graphics.len());
        for g in std::mem::take(&mut self.graphics) {
            let (outline, layer) = match &g {
                Graphic::Rectangle {
                    start,
                    end,
                    fill,
                    layer,
                    ..
                } if fill == "solid" => (
                    vec![
                        *start,
                        Point::new(end.x, start.y),
                        *end,
                        Point::new(start.x, end.y),
                    ],
                    layer.clone(),
                ),
                Graphic::Polyline {
                    points,
                    fill,
                    layer,
                    ..
                } if fill == "solid" && points.len() > 3 => {
                    (points[..points.len() - 1].to_vec(), layer.clone())
                }
                _ => {
                    kept.push(g);
                    continue;
                }
            };
            let covered = layer
                .ends_with(".Cu")
                .then(|| self.covered_pad(&outline))
                .flatten();
            let Some(PadRead { pad, mask, paste }) = covered else {
                kept.push(g);
                continue;
            };
            let front = pad.layers.contains(&layer);
            if !front {
                self.notes.insert(format!(
                    "Copper on another layer under pad {} was left out.",
                    pad.number
                ));
                continue;
            }
            match copper_pad(&pad, &outline) {
                Some(joined) => self.pads.push(PadRead {
                    pad: joined,
                    mask,
                    paste,
                }),
                None => kept.push(g),
            }
        }
        self.graphics = kept;
    }

    /// A surface pad inside the outline, when every pad the outline reaches has its number.
    fn covered_pad(&self, outline: &[Point]) -> Option<PadRead> {
        let (lo, hi) = extent(outline)?;
        let reached: Vec<&PadRead> = self
            .pads
            .iter()
            .filter(|read| {
                let p = &read.pad;
                let reach = p.size.x.hypot(p.size.y) / 2.0;
                p.position.x + reach > lo.x
                    && p.position.x - reach < hi.x
                    && p.position.y + reach > lo.y
                    && p.position.y - reach < hi.y
            })
            .collect();
        let first = reached
            .iter()
            .find(|p| point_in_polygon(p.pad.position, outline))?;
        let one_number = reached
            .iter()
            .all(|p| p.pad.number == first.pad.number && p.pad.drill.is_none());
        (one_number && !first.pad.number.is_empty()).then(|| (*first).clone())
    }

    /// The one margin all pads share, or a note when they differ.
    fn margin(&mut self, what: &str, of: fn(&PadRead) -> Option<Option<f64>>) -> Option<f64> {
        let found: Vec<Option<f64>> = self.pads.iter().filter_map(of).collect();
        let first = *found.first()?;
        if found.iter().all(|m| *m == first) {
            return first;
        }
        self.notes.insert(format!(
            "Pads have different {what} margins. The board's own {what} margin is used."
        ));
        None
    }
}

/// The corners of the box around some points.
fn extent(points: &[Point]) -> Option<(Point, Point)> {
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(lo, hi), p| {
        (
            Point::new(lo.x.min(p.x), lo.y.min(p.y)),
            Point::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    }))
}

/// Bare copper with the number of `pad` and the given outline: no mask opening, no paste.
fn copper_pad(pad: &FootprintPad, outline: &[Point]) -> Option<FootprintPad> {
    const ANCHOR_SHARES: [f64; 5] = [1.0, 0.5, 0.25, 0.1, 0.02];
    let polygon: Vec<Point> = outline
        .iter()
        .map(|p| Point::new(tidy(p.x - pad.position.x), tidy(p.y - pad.position.y)))
        .collect();
    let size = ANCHOR_SHARES
        .iter()
        .map(|s| Point::new(pad.size.x * s, pad.size.y * s))
        .find(|a| custom_polygon_error(*a, &polygon).is_none())?;
    Some(FootprintPad {
        number: pad.number.clone(),
        pad_type: pad.pad_type.clone(),
        shape: "custom".into(),
        position: pad.position,
        size,
        polygon,
        layers: pad
            .layers
            .iter()
            .filter(|l| l.ends_with(".Cu"))
            .cloned()
            .collect(),
        ..FootprintPad::default()
    })
}

/// A y-down vector turned counter-clockwise by `degrees` as seen on screen.
fn turned(p: Point, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Point::new(p.x * cos + p.y * sin, p.y * cos - p.x * sin)
}

fn wide_strings(stream: Option<Vec<u8>>) -> Result<BTreeMap<i64, String>, Error> {
    let Some(raw) = stream.filter(|s| s.len() >= 4) else {
        return Ok(BTreeMap::new());
    };
    let f = Fields::parse(Cursor::new(&raw).block()?.1)?;
    Ok(f.iter()
        .filter_map(|(k, v)| {
            let index = k.strip_prefix("ENCODEDTEXT")?.parse().ok()?;
            let units: Vec<u16> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            Some((index, String::from_utf16_lossy(&units)))
        })
        .collect())
}

/// Embedded STEP files by model id: the number of the stream that holds each.
fn model_streams(file: &CompoundFile<'_>) -> Result<BTreeMap<String, usize>, Error> {
    let mut out = BTreeMap::new();
    let Some(raw) = file.stream(&["Library", "Models", "Data"])? else {
        return Ok(out);
    };
    let mut c = Cursor::new(&raw);
    let mut index = 0;
    while !c.done() {
        let f = Fields::parse(c.block()?.1)?;
        if f.flag("EMBED") {
            out.insert(f.text("ID").to_owned(), index);
        }
        index += 1;
    }
    Ok(out)
}

/// The placement of a 3D body in the footprint's own frame.
fn model_of(body: &Fields, name: &str) -> Model3D {
    // Models here turn the other way round, so each stored angle changes sign.
    let back = |key: &str| tidy(normalize_degrees(-body.number(key)));
    Model3D {
        path: format!("{name}.step"),
        offset: [
            tidy(body.mil("MODEL.2D.X")),
            tidy(body.mil("MODEL.2D.Y")),
            tidy(body.mil("MODEL.3D.DZ")),
        ],
        scale: [1.0; 3],
        rotate: [
            back("MODEL.3D.ROTX"),
            back("MODEL.3D.ROTY"),
            tidy(normalize_degrees(
                -body.number("MODEL.3D.ROTZ") - body.number("MODEL.2D.ROTATION"),
            )),
        ],
        cad_part: None,
        body_id: None,
        embedded: String::new(),
        raw_source: String::new(),
    }
}

fn read_items(
    data: &[u8],
    wide: &BTreeMap<i64, String>,
    reader: &mut Reader<'_>,
) -> Result<String, Error> {
    let mut c = Cursor::new(data);
    let name = block_text(c.block()?.1);
    let mut item = 0;
    while !c.done() {
        item += 1;
        if item > MAX_ITEMS {
            return Err(Error::Limit("footprint item count"));
        }
        match c.byte()? {
            1 => reader.arc(c.block()?.1)?,
            2 => {
                let number = block_text(c.block()?.1);
                for _ in 0..3 {
                    c.block()?;
                }
                let main = c.block()?.1;
                let extra = c.block()?.1;
                reader.pad(item, number.trim(), main, extra)?;
            }
            3 => {
                c.block()?;
                reader.vias += 1;
            }
            4 => reader.track(c.block()?.1)?,
            5 => {
                let main = c.block()?.1;
                let words = c.block()?.1;
                reader.text(main, words, wide)?;
            }
            6 => reader.fill(c.block()?.1)?,
            11 => reader.region(c.block()?.1)?,
            12 => {
                let mut b = Cursor::new(c.block()?.1);
                b.take(18)?;
                reader.bodies.push(Fields::parse(b.block()?.1)?);
            }
            other => {
                return Err(bad(format!(
                    "footprint {name} holds an item of unknown type {other}"
                )));
            }
        }
    }
    Ok(name)
}

/// Read every footprint of a `.PcbLib` file.
///
/// # Rules
/// - Footprints come back in file order, each one validated.
/// - The model path of a footprint is only a name; `step` holds the file itself when
///   [`PcbLibOptions::models`] is set.
/// - One unreadable footprint fails the whole file, so nothing goes missing unnoticed.
///
/// # Dependencies
/// - crates/library/src/compound.rs
///
/// # Do not
/// - Write the STEP text anywhere here; the caller decides where it is kept.
pub fn read_pcblib(bytes: &[u8], options: &PcbLibOptions) -> Result<Vec<PcbLibFootprint>, Error> {
    let file = CompoundFile::open(bytes)?;
    let library = file
        .stream(&["Library", "Data"])?
        .ok_or_else(|| bad("this is not a footprint library file"))?;
    let library = Fields::parse(Cursor::new(&library).block()?.1)?;
    let mechanical = mechanical_layers(&library, options);
    let models = model_streams(&file)?;
    let mut out = Vec::new();
    for storage in file.storages() {
        const NOT_FOOTPRINTS: [&str; 2] = ["Library", "FileVersionInfo"];
        if NOT_FOOTPRINTS
            .iter()
            .any(|n| n.eq_ignore_ascii_case(storage))
        {
            continue;
        }
        let Some(data) = file.stream(&[storage, "Data"])? else {
            continue;
        };
        let wide = wide_strings(file.stream(&[storage, "WideStrings"])?)?;
        let mut r = Reader::new(&mechanical);
        let stored = read_items(&data, &wide, &mut r)?;
        let facts = match file.stream(&[storage, "Parameters"])? {
            Some(raw) => Fields::parse(Cursor::new(&raw).block()?.1)?,
            None => Fields::default(),
        };
        let name = match facts.text("PATTERN").trim() {
            "" => stored.trim().to_owned(),
            pattern => pattern.to_owned(),
        };
        r.shape_pads();
        r.join_copper();
        let mask = r.margin("solder mask", |p| Some(p.mask));
        let paste = r.margin("solder paste", |p| {
            p.pad
                .layers
                .iter()
                .any(|l| l.ends_with(".Paste"))
                .then_some(p.paste)
        });
        if r.vias > 0 {
            r.notes.insert(format!(
                "Vias under the part were left out: {}. Add them on the board if the part needs them.",
                r.vias
            ));
        }
        if r.keepouts > 0 {
            r.notes
                .insert(format!("Keepout shapes left out: {}.", r.keepouts));
        }
        if r.holes_in_shapes > 0 {
            r.notes.insert(format!(
                "Filled shapes with openings, drawn without them: {}.",
                r.holes_in_shapes
            ));
        }
        let placed: Vec<(&Fields, usize)> = r
            .bodies
            .iter()
            .filter_map(|b| Some((b, *models.get(b.text("MODELID"))?)))
            .collect();
        if placed.len() > 1 {
            r.notes.insert(format!(
                "The part has {} 3D models. The first one is used.",
                placed.len()
            ));
        }
        let mut step = None;
        let model = placed.first().map(|(b, _)| model_of(b, &name));
        if let Some((_, stream)) = placed.first().filter(|_| options.models) {
            let packed = file
                .stream(&["Library", "Models", &stream.to_string()])?
                .ok_or_else(|| bad("the 3D model the footprint names is missing"))?;
            step = Some(inflate(&packed, MAX_STEP_BYTES)?);
        }
        let definition = FootprintDefinition {
            description: facts.text("DESCRIPTION").to_owned(),
            name: name.clone(),
            keywords: String::new(),
            pads: r.pads.into_iter().map(|p| p.pad).collect(),
            graphics: r.graphics,
            model,
            rules: (mask.is_some() || paste.is_some()).then_some(FootprintRules {
                clearance: None,
                mask_margin: mask,
                paste_margin: paste,
                // Keepout shapes are not read; the notes above count them.
                keepouts: Vec::new(),
            }),
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: r.unsupported,
            retained: Vec::new(),
        };
        definition
            .validate()
            .map_err(|e| bad(format!("footprint {name}: {e}")))?;
        out.push(PcbLibFootprint {
            read: WithNotes {
                definition,
                notes: r.notes.into_iter().collect(),
            },
            step,
        });
    }
    if out.is_empty() {
        return Err(bad("the library file defines no footprints"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARGINS_LIB: &[u8] =
        include_bytes!("../tests/fixtures/binary_library/PAD_RULES_MARGINS.PcbLib");
    const NO_RULES_LIB: &[u8] =
        include_bytes!("../tests/fixtures/binary_library/PAD_RULES_NONE.PcbLib");

    fn one_footprint(bytes: &[u8]) -> Result<FootprintDefinition, String> {
        let options = PcbLibOptions::default();
        let mut all = read_pcblib(bytes, &options).map_err(|e| e.to_string())?;
        if all.len() != 1 {
            return Err(format!("expected one footprint, got {}", all.len()));
        }
        Ok(all.remove(0).read.definition)
    }

    #[test]
    fn read_pcblib_sets_mask_and_paste_margins_in_rules_when_pads_agree() -> Result<(), String> {
        let definition = one_footprint(MARGINS_LIB)?;
        let rules = definition
            .rules
            .ok_or("agreeing pad margins should become rules")?;
        assert_eq!(rules.mask_margin, Some(0.08));
        assert_eq!(rules.paste_margin, Some(-0.03));
        Ok(())
    }

    #[test]
    fn read_pcblib_leaves_rules_unset_when_pads_have_no_manual_margins() -> Result<(), String> {
        let definition = one_footprint(NO_RULES_LIB)?;
        assert!(
            definition.rules.is_none(),
            "expected no rules, got {:?}",
            definition.rules
        );
        Ok(())
    }

    #[test]
    fn copper_over_one_pad_number_joins_it_and_other_copper_stays() -> Result<(), String> {
        let none = BTreeMap::new();
        let pad = |number: &str, x: f64| PadRead {
            pad: FootprintPad {
                number: number.into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: Point::new(x, 0.0),
                size: Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
                ..FootprintPad::default()
            },
            mask: Some(0.05),
            paste: None,
        };
        let copper = |from: f64, to: f64, layer: &str| Graphic::Rectangle {
            start: Point::new(from, -1.0),
            end: Point::new(to, 1.0),
            width: 0.0,
            fill: "solid".into(),
            layer: layer.into(),
        };
        let mut r = Reader::new(&none);
        r.pads = vec![pad("9", 0.0), pad("9", 2.0), pad("1", 10.0)];
        r.graphics = vec![
            copper(-1.0, 3.0, "F.Cu"),
            copper(-1.0, 3.0, "B.Cu"),
            // This one would join pads 9 and 1.
            copper(-1.0, 11.0, "F.Cu"),
        ];
        r.join_copper();
        assert_eq!(r.graphics, vec![copper(-1.0, 11.0, "F.Cu")]);
        assert_eq!(r.pads.len(), 4);
        let joined = r.pads.last().ok_or("nothing joined")?;
        assert_eq!(joined.pad.number, "9");
        assert_eq!(joined.pad.layers, vec!["F.Cu".to_owned()]);
        assert_eq!(joined.pad.polygon.len(), 4);
        assert_eq!(joined.mask, Some(0.05));
        assert_eq!(r.notes.len(), 1, "{:?}", r.notes);
        Ok(())
    }

    fn mm_raw(mm: f64) -> i32 {
        (mm / RAW_MM).round() as i32
    }

    fn write_i32_at(buf: &mut [u8], at: usize, value: i32) {
        buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn write_f64_at(buf: &mut [u8], at: usize, value: f64) {
        buf[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }

    fn read_one_pad_drill_offset(x_mm: f64, y_up_mm: f64) -> Result<Point, String> {
        let at = PAD_MID_LAYERS * 9 + 1;
        let mut b = vec![0u8; 103];
        let mut extra = vec![0u8; at + 13 + PAD_LAYERS * 8 + 2];
        b[0] = LAYER_TOP;
        write_i32_at(&mut b, 21, mm_raw(1.6));
        write_i32_at(&mut b, 25, mm_raw(1.6));
        write_i32_at(&mut b, 45, mm_raw(0.8));
        write_f64_at(&mut b, 52, 0.0);
        b[60] = 1;
        write_i32_at(&mut extra, at + 13, mm_raw(x_mm));
        write_i32_at(&mut extra, at + 13 + PAD_LAYERS * 4, mm_raw(y_up_mm));
        let mechanical = BTreeMap::new();
        let mut r = Reader::new(&mechanical);
        r.pad(1, "1", &b, &extra).map_err(|e| e.to_string())?;
        r.pads
            .first()
            .and_then(|p| p.pad.drill.as_ref())
            .map(|d| d.offset)
            .ok_or_else(|| "expected one drilled pad".into())
    }

    #[test]
    fn zero_drill_offset_y_is_positive_not_negative_zero() -> Result<(), String> {
        let offset = read_one_pad_drill_offset(0.0, 0.0)?;
        assert_eq!(offset.x, 0.0);
        assert_eq!(offset.y.to_bits(), 0.0f64.to_bits());
        assert!(offset.y.signum() >= 0.0);
        Ok(())
    }

    #[test]
    fn non_zero_drill_offset_keeps_value_and_direction() -> Result<(), String> {
        let offset = read_one_pad_drill_offset(0.1, 0.2)?;
        assert!((offset.x - 0.1).abs() < 1e-6, "x was {}", offset.x);
        assert!((offset.y - (-0.2)).abs() < 1e-6, "y was {}", offset.y);
        Ok(())
    }
}
