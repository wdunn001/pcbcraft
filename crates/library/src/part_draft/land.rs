//! Pads and outline of a drafted package.
//!
//! The maker's recommended pattern is used when the datasheet gives one. Otherwise the pads are
//! worked out from the lead sizes and their tolerances by the standard land pattern method.
//!
//! # Rules
//! - Footprint coordinates are y down, pin 1 at the top left, numbers counterclockwise.
//! - A package that cannot be drawn is an error with a reason, never a guess.
//!
//! # Dependencies
//! - crates/library/src/footprint_generate.rs
//! - crates/library/src/part_draft/draft.rs
use super::draft::{DraftFamily, PackageField as F, PartDraft};
use crate::footprint_generate::{bounds_from_pads, smd_roundrect, th_pad};
use crate::{FootprintDefinition, FootprintPad, Graphic};
use pcbcraft_geom::Point;

const CORNER: f64 = 0.25;
const COURTYARD_EXCESS: f64 = 0.25;
const SILK_WIDTH: f64 = 0.12;
/// Bare board between silk and copper.
const SILK_GAP: f64 = 0.25;
/// Fabrication tolerance of the board and placement tolerance of the part.
const FAB: f64 = 0.1;
const PLACE: f64 = 0.05;
/// Smallest gap to an exposed pad and, on coarse pitches, between neighbours.
const PAD_GAP: f64 = 0.2;
/// Clearance of a drilled hole around the widest lead.
const HOLE_SLACK: f64 = 0.25;
/// Copper ring added to the hole, both sides together.
const RING: f64 = 0.6;
/// Longest single part side the drawing accepts.
const MAX_SIDE_MM: f64 = 200.0;

/// Where one lead sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSlot {
    /// 0 left, 1 bottom, 2 right, 3 top.
    pub side: usize,
    /// Pitches from the middle of the side, down or to the right.
    pub steps: f64,
}

/// Solder fillet goals in millimetres.
struct Fillet {
    toe: f64,
    heel: f64,
    side: f64,
}

/// The size of one row of pads.
#[derive(Clone, Copy)]
struct Row {
    /// Middle of the package to the pad centre.
    off: f64,
    length: f64,
    width: f64,
}

fn missing(field: F) -> String {
    format!("the {} is not known", field.label())
}

/// Leads per side: left, bottom, right, top.
pub(super) fn sides(draft: &PartDraft) -> Result<[u32; 4], String> {
    use DraftFamily as D;
    let package = &draft.package;
    let family = *package
        .family
        .found()
        .ok_or("the package shape is not known")?;
    let count = *package
        .pin_count
        .found()
        .ok_or("the number of leads is not known")?;
    if count == 0 || count as usize > super::MAX_DRAFT_PINS {
        return Err(format!("{count} leads cannot be drawn"));
    }
    if let Some(sides) = package.sides.found() {
        let sum: u32 = sides.iter().copied().fold(0, u32::saturating_add);
        if sum != count {
            return Err(format!("the sides hold {sum} leads, the package {count}"));
        }
        return Ok(*sides);
    }
    let even = |by: u32| {
        if count.is_multiple_of(by) {
            Ok(count / by)
        } else {
            Err(format!("{count} leads do not divide over {by} sides"))
        }
    };
    match family {
        D::Sot => match count {
            3 => Ok([2, 0, 1, 0]),
            5 => Ok([3, 0, 2, 0]),
            6 | 8 => Ok([count / 2, 0, count / 2, 0]),
            _ => Err(format!("a SOT package with {count} leads is not known")),
        },
        D::DualLead | D::DualFlat | D::Dip => even(2).map(|n| [n, 0, n, 0]),
        D::QuadLead | D::QuadFlat => even(4).map(|n| [n; 4]),
        D::Module => Err("the number of pads on each side is not known".into()),
    }
}

/// The place of every lead, in pin order.
pub fn pad_slots(draft: &PartDraft) -> Result<Vec<GridSlot>, String> {
    let sides = sides(draft)?;
    let family = draft.package.family.found().copied();
    let mut slots = Vec::new();
    for (side, count) in sides.into_iter().enumerate() {
        // The first two sides run down and to the right, the last two back again.
        let sign = if side < 2 { 1.0 } else { -1.0 };
        for i in 0..count {
            let middle = (f64::from(count) - 1.0) / 2.0;
            // Three and five lead SOT packages leave the middle place empty.
            let skipped = family == Some(DraftFamily::Sot) && count == 2;
            let steps = (f64::from(i) - middle) * if skipped { 2.0 } else { 1.0 };
            slots.push(GridSlot {
                side,
                steps: steps * sign,
            });
        }
    }
    Ok(slots)
}

fn fillet(family: DraftFamily, pitch: f64) -> Fillet {
    match family {
        DraftFamily::DualFlat | DraftFamily::QuadFlat => Fillet {
            toe: 0.30,
            heel: 0.0,
            side: -0.04,
        },
        _ => Fillet {
            toe: 0.35,
            heel: 0.35,
            side: if pitch > 0.625 { 0.03 } else { -0.02 },
        },
    }
}

/// True when the pads come from the maker's pattern and not from the calculation.
pub fn uses_maker_land(draft: &PartDraft) -> bool {
    let Some(family) = draft.package.family.found().copied() else {
        return false;
    };
    let has = |f: F| draft.size(f).is_some();
    let sizes = has(F::PadLength) && has(F::PadWidth);
    match family {
        DraftFamily::Module => sizes,
        DraftFamily::Dip => false,
        DraftFamily::QuadLead | DraftFamily::QuadFlat => {
            sizes && has(F::LandSpanX) && has(F::LandSpanY)
        }
        _ => sizes && has(F::LandSpanX),
    }
}

/// One row worked out from lead tolerances; `span` is lead tip to lead tip.
pub(super) fn computed_row(
    draft: &PartDraft,
    family: DraftFamily,
    span: F,
    exposed: F,
) -> Result<(f64, f64, f64), String> {
    let get = |field: F| {
        draft
            .field(field)
            .found()
            .and_then(|s| Some((s.least()?, s.most()?)))
            .ok_or_else(|| missing(field))
    };
    let pitch = draft.size(F::Pitch).ok_or_else(|| missing(F::Pitch))?;
    let (l_min, l_max) = get(span)?;
    let (t_min, t_max) = get(F::LeadLength)?;
    let (w_min, w_max) = get(F::LeadWidth)?;
    let goal = fillet(family, pitch);
    let rms = |tolerance: f64| (tolerance.powi(2) + FAB.powi(2) + PLACE.powi(2)).sqrt();
    let (c_l, c_t) = (l_max - l_min, t_max - t_min);
    // Inner distance between the leads, with its tolerance taken as a root of squares.
    let s_all = c_l + 2.0 * c_t;
    let s_rms = (c_l.powi(2) + 2.0 * c_t.powi(2)).sqrt();
    let s_max = l_max - 2.0 * t_min - (s_all - s_rms) / 2.0;
    let outer = l_min + 2.0 * goal.toe + rms(c_l);
    let mut inner = s_max - 2.0 * goal.heel - rms(s_rms);
    if let Some(pad) = draft.size(exposed).filter(|_| exposed.applies(family)) {
        inner = inner.max(pad + 2.0 * PAD_GAP);
    }
    inner = inner.max(PAD_GAP);
    let widest = pitch - PAD_GAP.min(0.4 * pitch);
    let width = (w_min + 2.0 * goal.side + rms(w_max - w_min)).min(widest);
    if outer <= inner || width <= 0.0 {
        return Err("the lead sizes leave no room for a pad".into());
    }
    Ok((outer, inner, width))
}

fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn row(draft: &PartDraft, family: DraftFamily, vertical: bool) -> Result<Row, String> {
    let flat = matches!(family, DraftFamily::DualFlat | DraftFamily::QuadFlat);
    let (land, span, exposed) = match (vertical, flat) {
        (false, true) => (F::LandSpanX, F::BodyX, F::ExposedX),
        (false, false) => (F::LandSpanX, F::LeadSpanX, F::ExposedX),
        (true, true) => (F::LandSpanY, F::BodyY, F::ExposedY),
        (true, false) => (F::LandSpanY, F::LeadSpanY, F::ExposedY),
    };
    if uses_maker_land(draft) {
        let size = |f: F| draft.size(f).ok_or_else(|| missing(f));
        return Ok(Row {
            off: size(land)? / 2.0,
            length: size(F::PadLength)?,
            width: size(F::PadWidth)?,
        });
    }
    let (outer, inner, width) = computed_row(draft, family, span, exposed)?;
    Ok(Row {
        off: round((outer + inner) / 4.0),
        length: round((outer - inner) / 2.0),
        width: round(width),
    })
}

fn module_rows(draft: &PartDraft, body: Point) -> Result<[Row; 2], String> {
    let size = |f: F| draft.size(f).ok_or_else(|| missing(f));
    let (length, width, over) = (size(F::PadLength)?, size(F::PadWidth)?, size(F::Overhang)?);
    let off = |half: f64| half + over - length / 2.0;
    Ok([off(body.x / 2.0), off(body.y / 2.0)].map(|off| Row { off, length, width }))
}

fn pads(draft: &PartDraft, family: DraftFamily, body: Point) -> Result<Vec<FootprintPad>, String> {
    let pitch = draft.size(F::Pitch).ok_or_else(|| missing(F::Pitch))?;
    let slots = pad_slots(draft)?;
    if family == DraftFamily::Dip {
        let off = draft
            .size(F::LeadSpanX)
            .ok_or_else(|| missing(F::LeadSpanX))?
            / 2.0;
        let lead = draft
            .field(F::LeadWidth)
            .found()
            .and_then(super::Span::most)
            .ok_or_else(|| missing(F::LeadWidth))?;
        let drill = ((lead + HOLE_SLACK) * 20.0).ceil() / 20.0;
        return Ok(slots
            .iter()
            .enumerate()
            .map(|(i, slot)| {
                let x = if slot.side == 0 { -off } else { off };
                th_pad(
                    &(i + 1).to_string(),
                    x,
                    slot.steps * pitch,
                    round(drill + RING),
                    drill,
                )
            })
            .collect());
    }
    let four = slots.iter().any(|s| s.side % 2 == 1);
    let (across, along) = if family == DraftFamily::Module {
        let [x, y] = module_rows(draft, body)?;
        (x, y)
    } else {
        let x = row(draft, family, false)?;
        (x, if four { row(draft, family, true)? } else { x })
    };
    // Module columns hang from the top edge, because the antenna end carries no pads.
    let drop = if family == DraftFamily::Module {
        let first = draft
            .size(F::FirstPad)
            .ok_or_else(|| missing(F::FirstPad))?;
        Some(first - body.y / 2.0)
    } else {
        None
    };
    let highest = |side: usize| {
        slots
            .iter()
            .filter(|s| s.side == side)
            .map(|s| s.steps)
            .fold(f64::MAX, f64::min)
    };
    let tops = [highest(0), 0.0, highest(2), 0.0];
    Ok(slots
        .iter()
        .enumerate()
        .map(|(i, slot)| {
            let number = (i + 1).to_string();
            let at = slot.steps * pitch;
            let down = drop.map_or(at, |top| top + (slot.steps - tops[slot.side]) * pitch);
            match slot.side {
                0 => smd_roundrect(
                    &number,
                    -across.off,
                    down,
                    across.length,
                    across.width,
                    CORNER,
                ),
                1 => smd_roundrect(&number, at, along.off, along.width, along.length, CORNER),
                2 => smd_roundrect(
                    &number,
                    across.off,
                    down,
                    across.length,
                    across.width,
                    CORNER,
                ),
                _ => smd_roundrect(&number, at, -along.off, along.width, along.length, CORNER),
            }
        })
        .collect())
}

fn exposed_pad(
    draft: &PartDraft,
    family: DraftFamily,
    body: Point,
) -> Result<Option<FootprintPad>, String> {
    if !F::ExposedX.applies(family) {
        return Ok(None);
    }
    let size = |land: F, part: F| draft.size(land).or_else(|| draft.size(part));
    let (x, y) = match (
        size(F::LandExposedX, F::ExposedX),
        size(F::LandExposedY, F::ExposedY),
    ) {
        (None, None) => return Ok(None),
        (Some(x), Some(y)) => (x, y),
        _ => return Err("only one side of the exposed pad is known".into()),
    };
    let at = if family == DraftFamily::Module {
        let need = |f: F| draft.size(f).ok_or_else(|| missing(f));
        Point::new(
            need(F::ExposedLeft)? - body.x / 2.0,
            body.y / 2.0 - need(F::ExposedBottom)?,
        )
    } else {
        Point::default()
    };
    let number = draft
        .exposed_pin()
        .map_or("EP", |pin| pin.number.as_str())
        .to_owned();
    Ok(Some(smd_roundrect(&number, at.x, at.y, x, y, 0.02)))
}

fn line(start: Point, end: Point) -> Graphic {
    Graphic::Line {
        start,
        end,
        width: SILK_WIDTH,
        layer: "F.SilkS".into(),
    }
}

fn artwork(name: &str, pads: &[FootprintPad], body: Point) -> Vec<Graphic> {
    let (reach_x, reach_y) = bounds_from_pads(pads, 0.0);
    let half = Point::new(body.x / 2.0, body.y / 2.0);
    let silk = Point::new(half.x + SILK_GAP, half.y + SILK_GAP);
    // Lines across the ends of the body, beyond any pad that would touch them.
    let line_y = if reach_y > half.y {
        reach_y + SILK_GAP
    } else {
        silk.y
    };
    let mut graphics = vec![
        Graphic::Rectangle {
            start: Point::new(-half.x, -half.y),
            end: half,
            width: 0.1,
            fill: String::new(),
            layer: "F.Fab".into(),
        },
        line(Point::new(-half.x, -line_y), Point::new(half.x, -line_y)),
        line(Point::new(-half.x, line_y), Point::new(half.x, line_y)),
    ];
    if let Some(first) = pads.first() {
        graphics.push(Graphic::Circle {
            center: Point::new(
                first.position.x - first.size.x / 2.0 - SILK_GAP - 0.2,
                first.position.y,
            ),
            radius: 0.15,
            width: SILK_WIDTH,
            fill: String::new(),
            layer: "F.SilkS".into(),
        });
    }
    graphics.push(Graphic::Text {
        position: Point::default(),
        angle: 0.0,
        text: name.to_owned(),
        size: Point::new(0.5, 0.5),
        layer: "F.Fab".into(),
    });
    let snap = |v: f64| ((v + COURTYARD_EXCESS) * 100.0).ceil() / 100.0;
    let edge = Point::new(
        snap((reach_x + SILK_GAP + 0.45).max(half.x)),
        snap(reach_y.max(line_y + SILK_WIDTH / 2.0)),
    );
    graphics.push(Graphic::Rectangle {
        start: Point::new(-edge.x, -edge.y),
        end: edge,
        width: 0.1,
        fill: String::new(),
        layer: "pcbcraft.courtyard".into(),
    });
    graphics
}

/// Letters that are safe in a library name.
pub(super) fn safe_name(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || "-_.+".contains(c) => c,
            _ => '_',
        })
        .take(120)
        .collect()
}

/// Draw the footprint of a draft.
///
/// # Rules
/// - The error is a plain sentence that names what is missing or impossible.
pub fn draft_footprint(draft: &PartDraft) -> Result<FootprintDefinition, String> {
    let family = *draft
        .package
        .family
        .found()
        .ok_or("the package shape is not known")?;
    let side = |field: F| {
        let size = draft.size(field).ok_or_else(|| missing(field))?;
        if size.is_finite() && size > 0.0 && size <= MAX_SIDE_MM {
            Ok(size)
        } else {
            Err(format!("the {} cannot be {size} mm", field.label()))
        }
    };
    let body = Point::new(side(F::BodyX)?, side(F::BodyY)?);
    let mut pads = pads(draft, family, body)?;
    pads.extend(exposed_pad(draft, family, body)?);
    let sound = |v: f64| v.is_finite() && v.abs() <= MAX_SIDE_MM;
    if pads.iter().any(|p| {
        !(sound(p.position.x) && sound(p.position.y) && sound(p.size.x) && sound(p.size.y))
            || p.size.x <= 0.0
            || p.size.y <= 0.0
    }) {
        return Err("a pad has an impossible size or place".into());
    }
    let name = safe_name(&format!("{}_{}", draft.mpn, draft.package.label));
    let origin = if family == DraftFamily::Dip || !uses_maker_land(draft) {
        "Land pattern worked out from the package drawing"
    } else {
        "Land pattern recommended by the maker"
    };
    let footprint = FootprintDefinition {
        graphics: artwork(&name, &pads, body),
        name,
        description: format!("{origin}. {}", draft.package.label),
        keywords: draft.mpn.clone(),
        pads,
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    footprint.validate().map_err(|e| e.to_string())?;
    Ok(footprint)
}
