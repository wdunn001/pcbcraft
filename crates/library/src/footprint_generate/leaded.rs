//! Pads for packages with leads or terminals: SOT, two row and four side packages, DIP.
//!
//! # Rules
//! - Footprint coordinates are y down. Seen from the top, pins count counterclockwise from pin 1,
//!   and pin 1 is in the top left quadrant.
//! - `dip`, `sot`, `soic`, `tssop`, `ssop` and `msop` have their rows left and right, along y.
//! - `qfp`, `qfn` and `dfn` have pin 1 at the top of the left side.
//! - Surface mount pads lie along the lead. `row_spacing` is the lead span, tip to tip; 0 picks a typical one.
//! - Pad sizes do not change with density.
//! - Each constant names the maker drawing it reproduces.
//!
//! # Dependencies
//! - crates/library/src/footprint_generate.rs
use super::{
    LandPatternDensity, LandPatternParams, base_footprint, bounds_from_pads, optional_lead_width,
    optional_pad_length, pitch_mils, require_finite_positive, require_pin_count, smd_rect,
    smd_roundrect, th_pad,
};
use crate::{FootprintDefinition, FootprintPad, Graphic};
use pcbcraft_geom::Point;

/// Corner radius ratio of the surface mount pads.
const CORNER: f64 = 0.25;
/// Gap from the body to the centre of the silk dot, millimetres.
const MARK_GAP: f64 = 0.35;
/// Smallest copper left between a corner pad and the next side.
const CORNER_CLEARANCE: f64 = 0.1;

/// Pad length along the lead, and how far the row centres sit from the lead span.
#[derive(Clone, Copy)]
struct Toe {
    length: f64,
    shift: f64,
}

/// SOIC: TI D0008A, 1.55 mm pads on 5.4 mm centres for a 6.0 mm span.
const SOIC: Toe = Toe {
    length: 1.55,
    shift: -0.6,
};
/// TSSOP: TI PW0014A, 1.5 mm pads on 5.8 mm centres for a 6.4 mm span.
const TSSOP: Toe = Toe {
    length: 1.5,
    shift: -0.6,
};
/// MSOP: TI DGK0008A, 1.4 mm pads on 4.4 mm centres for a 4.9 mm span.
const MSOP: Toe = Toe {
    length: 1.4,
    shift: -0.5,
};
/// SSOP with a 5.3 mm body: TI DB0014A, 1.85 mm pads on 7.0 mm centres for a 7.8 mm span.
const SSOP_WIDE: Toe = Toe {
    length: 1.85,
    shift: -0.8,
};
/// LQFP: ST LQFP48 footprint example, 1.2 mm pads on 8.5 mm centres for a 9.0 mm span.
const QFP: Toe = Toe {
    length: 1.2,
    shift: -0.5,
};
/// QFN: TI RHB0032E, 0.6 mm pads on 4.8 mm centres for a 5.0 mm body.
const QFN: Toe = Toe {
    length: 0.6,
    shift: -0.2,
};
/// DFN: TI DSG0008A, 0.5 mm pads on 1.9 mm centres for a 2.0 mm body.
const DFN: Toe = Toe {
    length: 0.5,
    shift: -0.1,
};
/// SOT-23-5 and SOT-23-6: TI DBV0005A and DBV0006A.
const SOT23_WIDE: Toe = Toe {
    length: 1.1,
    shift: -0.2,
};
/// SOT-23: TI DBZ0003A.
const SOT23: Toe = Toe {
    length: 1.3,
    shift: -0.3,
};
/// SC-70 size packages at 0.65 mm pitch: TI DCK0005A.
const SC70: Toe = Toe {
    length: 0.95,
    shift: 0.1,
};

/// Width of a gull wing pad: D0008A and DBV0005A use 0.6, PW0014A 0.45, LQFP48 0.3 at 0.5 pitch.
fn gull_width(pitch: f64) -> f64 {
    if pitch >= 0.95 {
        0.6
    } else if pitch >= 0.635 {
        0.45
    } else {
        pitch * 0.6
    }
}

/// QFP pad width across the lead: ST 5V_FP_V2 uses 0.50 at 0.8 mm pitch; other pitches reuse `gull_width`.
fn qfp_pad_width(pitch: f64) -> f64 {
    if (pitch - 0.8).abs() < 0.001 {
        0.5
    } else {
        gull_width(pitch)
    }
}

/// The lead span the person typed, or `typical` when they typed none.
fn lead_span(params: &LandPatternParams, body: f64, typical: f64) -> Result<f64, String> {
    if params.row_spacing <= 0.0 {
        return Ok(typical);
    }
    let span = require_finite_positive(params.row_spacing, "lead span")?;
    if span <= body {
        return Err("lead span must be wider than the body".into());
    }
    Ok(span)
}

fn smd(number: u32, x: f64, y: f64, w: f64, h: f64) -> FootprintPad {
    smd_roundrect(&number.to_string(), x, y, w, h, CORNER)
}

/// Offset of slot `i` in a row of `n` pads centred on zero.
fn slot(i: u32, n: u32, pitch: f64) -> f64 {
    (f64::from(i) - (f64::from(n) - 1.0) / 2.0) * pitch
}

/// Turn a layout whose rows run along x into one whose rows run along y.
///
/// Swapping the axes takes the first row to the left side and the second to the right, both with
/// pin order running the way the maker drawings show it.
fn upright(mut pads: Vec<FootprintPad>) -> Vec<FootprintPad> {
    for pad in &mut pads {
        pad.position = Point::new(pad.position.y, pad.position.x);
        pad.size = Point::new(pad.size.y, pad.size.x);
    }
    pads
}

/// Two rows along x, the first at negative y, the second counting back. See [`upright`].
fn two_rows(per_side: u32, pitch: f64, centres: f64, width: f64, length: f64) -> Vec<FootprintPad> {
    let y = centres / 2.0;
    let bottom = (0..per_side).map(|i| smd(i + 1, slot(i, per_side, pitch), -y, width, length));
    let top = (0..per_side).map(|i| {
        smd(
            per_side + i + 1,
            -slot(i, per_side, pitch),
            y,
            width,
            length,
        )
    });
    bottom.chain(top).collect()
}

/// Put the silk dot outside the body corner by pad 1, for packages whose pin 1 is on the left side.
///
/// The dot stays clear of the body outline, so the placed part does not hide it.
fn mark_left_pin_one(footprint: &mut FootprintDefinition, body_l: f64, body_w: f64) {
    let Some(first) = footprint.pads.first() else {
        return;
    };
    let top = (first.position.y - first.size.y / 2.0).min(-body_w / 2.0);
    let mark = Point::new(-(body_l / 2.0 + MARK_GAP), top - MARK_GAP);
    for graphic in &mut footprint.graphics {
        if let Graphic::Circle { center, .. } = graphic {
            *center = mark;
        }
    }
}

fn finish(
    density: LandPatternDensity,
    pads: Vec<FootprintPad>,
    body_l: f64,
    body_w: f64,
    name: String,
) -> FootprintDefinition {
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    base_footprint(density, pads, body_l, body_w, half_x, half_y, name)
}

pub(super) fn sot(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 3, 6, "pin count")?;
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    // Column of each pin, in pitches: the bottom row left to right, then the top row right to left.
    let (bottom, top): (&[f64], &[f64]) = match count {
        3 => (&[-1.0, 1.0], &[0.0]),
        5 => (&[-1.0, 0.0, 1.0], &[1.0, -1.0]),
        6 => (&[-1.0, 0.0, 1.0], &[1.0, 0.0, -1.0]),
        _ => return Err("SOT pin count must be 3, 5, or 6".into()),
    };
    let narrow = body_w < 1.5;
    let (toe, width, typical) = if pitch < 0.8 {
        (SC70, 0.4, body_w + 0.85)
    } else if count == 3 && narrow {
        (SOT23, 0.6, body_w + 1.1)
    } else {
        (SOT23_WIDE, 0.6, body_w + if narrow { 1.1 } else { 1.2 })
    };
    let width = optional_lead_width(params, width)?;
    let y = (lead_span(params, body_w, typical)? + toe.shift) / 2.0;
    let pads = bottom
        .iter()
        .map(|column| (column * pitch, -y))
        .chain(top.iter().map(|column| (column * pitch, y)))
        .zip(1..)
        .map(|((x, y), number)| smd(number, x, y, width, toe.length))
        .collect();
    let name = format!("SOT{count}P{}{}", pitch_mils(pitch), density.suffix());
    Ok(finish(density, upright(pads), body_w, body_l, name))
}

/// Gull wing packages with two rows.
fn small_outline(
    density: LandPatternDensity,
    params: &LandPatternParams,
    toe: Toe,
    typical_span: f64,
    max_pins: u32,
    prefix: &str,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 4, max_pins, "pin count")?;
    if !count.is_multiple_of(2) {
        return Err(format!("{prefix} pin count must be even"));
    }
    let per_side = count / 2;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let span = lead_span(params, body_w, typical_span)?;
    let width = optional_lead_width(params, gull_width(pitch))?;
    let length = optional_pad_length(params, toe.length)?;
    let pads = two_rows(per_side, pitch, span + toe.shift, width, length);
    let name = format!(
        "{prefix}{}P{}-{count}{}",
        pitch_mils(pitch),
        (body_w * 100.0).round() as u32,
        density.suffix()
    );
    let body_l = f64::from(per_side) * pitch;
    Ok(finish(density, upright(pads), body_w, body_l, name))
}

pub(super) fn soic(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let typical = body_w + if body_w >= 6.0 { 2.8 } else { 2.1 };
    small_outline(density, params, SOIC, typical, 32, "SOIC")
}

pub(super) fn tssop(
    family: &str,
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let (toe, typical) = match family {
        "msop" => (MSOP, body_w + 1.9),
        "ssop" if body_w >= 5.0 => (SSOP_WIDE, body_w + 2.5),
        "ssop" => (TSSOP, body_w + 2.1),
        _ => (TSSOP, body_w + 2.0),
    };
    small_outline(density, params, toe, typical, 48, "TSSOP")
}

/// Four sides, pin 1 at the top of the left side.
///
/// A pad is shortened at its inner end when it would meet a pad of the next side.
fn four_sides(
    per_side: u32,
    pitch: f64,
    centres: (f64, f64),
    width: f64,
    length: f64,
) -> Result<Vec<FootprintPad>, String> {
    let row_end = slot(per_side - 1, per_side, pitch) + width / 2.0;
    let fit = |centre: f64| -> Result<(f64, f64), String> {
        let outer = centre / 2.0 + length / 2.0;
        let inner = (centre / 2.0 - length / 2.0).max(row_end + CORNER_CLEARANCE);
        if outer - inner < 0.2 {
            return Err("these pins do not fit around a body of this size".into());
        }
        Ok(((outer + inner) / 2.0, outer - inner))
    };
    let (x, long_x) = fit(centres.0)?;
    let (y, long_y) = fit(centres.1)?;
    let mut pads = Vec::new();
    for number in 0..per_side * 4 {
        let along = slot(number % per_side, per_side, pitch);
        pads.push(match number / per_side {
            0 => smd(number + 1, -x, along, long_x, width),
            1 => smd(number + 1, along, y, width, long_y),
            2 => smd(number + 1, x, -along, long_x, width),
            _ => smd(number + 1, -along, -y, width, long_y),
        });
    }
    Ok(pads)
}

pub(super) fn qfp(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 16, 208, "pin count")?;
    if !count.is_multiple_of(4) {
        return Err("QFP pin count must be a multiple of four".into());
    }
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let span_y = lead_span(params, body_w, body_w + 2.0)?;
    let span_x = span_y + body_l - body_w;
    let width = optional_lead_width(params, qfp_pad_width(pitch))?;
    let centres = (span_x + QFP.shift, span_y + QFP.shift);
    let pads = four_sides(count / 4, pitch, centres, width, QFP.length)?;
    let name = format!("QFP{}-{count}{}", pitch_mils(pitch), density.suffix());
    let mut footprint = finish(density, pads, body_l, body_w, name);
    mark_left_pin_one(&mut footprint, body_l, body_w);
    Ok(footprint)
}

pub(super) fn qfn(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 8, 128, "pin count")?;
    if !count.is_multiple_of(4) {
        return Err("QFN pin count must be a multiple of four".into());
    }
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let width = optional_lead_width(params, pitch * 0.5)?;
    let centres = (body_l + QFN.shift, body_w + QFN.shift);
    let mut pads = four_sides(count / 4, pitch, centres, width, QFN.length)?;
    let thermal = if params.thermal_size > 0.0 {
        require_finite_positive(params.thermal_size, "thermal pad size")?
    } else {
        body_l.min(body_w) * 0.5
    };
    pads.push(smd_rect("EP", 0.0, 0.0, thermal, thermal));
    let name = format!(
        "QFN{}X{}X{}-{count}{}",
        pitch_mils(pitch),
        (body_l * 100.0).round() as u32,
        (body_w * 100.0).round() as u32,
        density.suffix()
    );
    let mut footprint = finish(density, pads, body_l, body_w, name);
    mark_left_pin_one(&mut footprint, body_l, body_w);
    Ok(footprint)
}

pub(super) fn dfn(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 4, 32, "pin count")?;
    if !count.is_multiple_of(2) {
        return Err("DFN pin count must be even".into());
    }
    let per_side = count / 2;
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let width = optional_lead_width(params, pitch * 0.5)?;
    let x = (body_l + DFN.shift) / 2.0;
    let left = (0..per_side).map(|i| smd(i + 1, -x, slot(i, per_side, pitch), DFN.length, width));
    let right = (0..per_side).map(|i| {
        smd(
            per_side + i + 1,
            x,
            -slot(i, per_side, pitch),
            DFN.length,
            width,
        )
    });
    let name = format!(
        "DFN{}X{}X{}-{count}{}",
        pitch_mils(pitch),
        (body_l * 100.0).round() as u32,
        (body_w * 100.0).round() as u32,
        density.suffix()
    );
    let mut footprint = finish(density, left.chain(right).collect(), body_l, body_w, name);
    mark_left_pin_one(&mut footprint, body_l, body_w);
    Ok(footprint)
}

/// Through hole dual in line, pin order as Microchip drawing C04-018B shows it.
pub(super) fn dip(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 4, 64, "pin count")?;
    if !count.is_multiple_of(2) {
        return Err("DIP pin count must be even".into());
    }
    let row_spacing = if params.row_spacing > 0.0 {
        require_finite_positive(params.row_spacing, "row spacing")?
    } else {
        7.62
    };
    let per_row = count / 2;
    let drill = if params.lead_diameter > 0.0 {
        require_finite_positive(params.lead_diameter, "lead diameter")?
    } else {
        0.8
    };
    let y = row_spacing / 2.0;
    let pads = (0..count)
        .map(|i| {
            let column = slot(i % per_row, per_row, pitch);
            let (x, y) = if i < per_row {
                (column, -y)
            } else {
                (-column, y)
            };
            th_pad(&(i + 1).to_string(), x, y, 1.6, drill)
        })
        .collect();
    let name = format!(
        "DIP-{count}_W{}{}",
        (row_spacing * 100.0).round() as u32,
        density.suffix()
    );
    let body_l = f64::from(per_row) * pitch;
    Ok(finish(density, upright(pads), row_spacing, body_l, name))
}
