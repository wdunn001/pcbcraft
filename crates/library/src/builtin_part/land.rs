//! Footprint pads for a cited package.
//!
//! # Do not
//! - Lay pads out with `generate_footprint`; its pads do not follow these datasheets.
//!
//! # Rules
//! - Footprint coordinates are y down. Pad numbering is counterclockwise seen from the top.
//! - Sizes and spacing come only from the part file.
//!
//! # Dependencies
//! - crates/library/src/builtin_part/parse.rs
//! - crates/library/src/footprint_generate.rs
//! - crates/library/src/footprint_generate/leaded.rs
use crate::builtin_part::parse::{LandStyle, PackageVariant};
use crate::footprint_generate::{
    LandPatternDensity, base_footprint, bounds_from_pads, smd_roundrect, th_pad,
};
use crate::{FootprintDefinition, FootprintPad, Graphic};
use pcbcraft_geom::Point;

const CORNER: f64 = 0.25;
const MARK_GAP: f64 = 0.45;

/// Fabrication rectangle axes after [`upright`], matching `leaded.rs`.
fn outline_body(style: LandStyle, length: f64, width: f64) -> (f64, f64) {
    match style {
        LandStyle::Dip
        | LandStyle::Dual
        | LandStyle::Sot223
        | LandStyle::Sot25
        | LandStyle::CornerQuad => (width, length),
        _ => (length, width),
    }
}

/// Swap axes so two rows that were along x sit on the left and right, as in maker drawings.
fn upright(mut pads: Vec<FootprintPad>) -> Vec<FootprintPad> {
    for pad in &mut pads {
        pad.position = Point::new(pad.position.y, pad.position.x);
        pad.size = Point::new(pad.size.y, pad.size.x);
    }
    pads
}

/// Build the footprint for one package.
pub(crate) fn footprint_for_package(
    name: &str,
    pkg: &PackageVariant,
) -> Result<FootprintDefinition, String> {
    let pads = pads_for_package(pkg)?;
    let density = LandPatternDensity::Nominal;
    let (body_l, body_w) = outline_body(pkg.land.style, pkg.body_length_mm, pkg.body_width_mm);
    let (half_x, half_y) = bounds_from_pads(&pads, MARK_GAP + 0.35);
    let mut footprint = base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        name.to_owned(),
    );
    mark_pin_one(&mut footprint, pkg.land.style, body_l, body_w);
    footprint.name = name.to_owned();
    footprint.validate().map_err(|e| e.to_string())?;
    Ok(footprint)
}

fn pads_for_package(pkg: &PackageVariant) -> Result<Vec<FootprintPad>, String> {
    let land = &pkg.land;
    let count = pkg.pin_count as usize;
    let pitch = land.pitch_mm;
    let off = land.span_mm / 2.0;
    let wide = land.pad_width_mm;
    let long = land.pad_length_mm;
    let through = matches!(land.style, LandStyle::Dip | LandStyle::Single);
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let size_ok = positive(pitch) && positive(wide);
    let corner_quad = land.style == LandStyle::CornerQuad;
    let kind_ok = if through {
        positive(land.drill_mm) && land.drill_mm < wide
    } else {
        positive(long)
    };
    let span_ok = if land.style == LandStyle::Single {
        true
    } else if corner_quad {
        positive(pitch) && positive(off)
    } else {
        positive(off)
    };
    if !size_ok || !kind_ok || !span_ok {
        return Err(format!("package {} has an incomplete land pattern", pkg.id));
    }
    // Position of slot `i` in a row of `n` pads centred on zero.
    let at = |i: usize, n: usize| (i as f64 - (n as f64 - 1.0) / 2.0) * pitch;
    let smd = |number: usize, x: f64, y: f64, w: f64, h: f64| {
        smd_roundrect(&number.to_string(), x, y, w, h, CORNER)
    };
    let wrong_count = || Err(format!("package {} has the wrong pin count", pkg.id));
    let mut pads = Vec::with_capacity(count);
    match land.style {
        LandStyle::Single => {
            for i in 0..count {
                let number = (i + 1).to_string();
                pads.push(th_pad(&number, at(i, count), 0.0, wide, land.drill_mm));
            }
        }
        LandStyle::Dip | LandStyle::Dual => {
            if !count.is_multiple_of(2) {
                return wrong_count();
            }
            let row = count / 2;
            for i in 0..count {
                let column = at(i % row, row);
                let (x, y) = if i < row {
                    (column, -off)
                } else {
                    (-column, off)
                };
                let number = (i + 1).to_string();
                pads.push(if through {
                    th_pad(&number, x, y, wide, land.drill_mm)
                } else {
                    smd(i + 1, x, y, wide, long)
                });
            }
            pads = upright(pads);
        }
        LandStyle::Quad => {
            if !count.is_multiple_of(4) {
                return wrong_count();
            }
            let side = count / 4;
            for i in 0..count {
                let along = at(i % side, side);
                pads.push(match i / side {
                    0 => smd(i + 1, -off, along, long, wide),
                    1 => smd(i + 1, along, off, wide, long),
                    2 => smd(i + 1, off, -along, long, wide),
                    _ => smd(i + 1, -along, -off, wide, long),
                });
            }
        }
        LandStyle::Sot223 => {
            if count != 4 || !positive(land.tab_width_mm) || !positive(land.tab_length_mm) {
                return wrong_count();
            }
            for i in 0..3 {
                pads.push(smd(i + 1, at(i, 3), -off, wide, long));
            }
            pads.push(smd(4, 0.0, off, land.tab_width_mm, land.tab_length_mm));
            pads = upright(pads);
        }
        LandStyle::Sot25 => {
            if count != 5 {
                return wrong_count();
            }
            for i in 0..3 {
                pads.push(smd(i + 1, at(i, 3), -off, wide, long));
            }
            pads.push(smd(4, pitch, off, wide, long));
            pads.push(smd(5, -pitch, off, wide, long));
            pads = upright(pads);
        }
        LandStyle::CornerQuad => {
            if count != 4 {
                return wrong_count();
            }
            let hx = pitch / 2.0;
            let hy = off / 2.0;
            pads.push(smd(1, -hx, -hy, wide, long));
            pads.push(smd(2, -hx, hy, wide, long));
            pads.push(smd(3, hx, hy, wide, long));
            pads.push(smd(4, hx, -hy, wide, long));
        }
    }
    Ok(pads)
}

/// Move the silk dot next to pad 1 without covering the body.
fn mark_pin_one(footprint: &mut FootprintDefinition, style: LandStyle, body_l: f64, body_w: f64) {
    let Some(first) = footprint.pads.first() else {
        return;
    };
    let mark = match style {
        LandStyle::Quad => {
            let at = first.position;
            let size = first.size;
            Point::new(at.x - size.x / 2.0 - MARK_GAP, at.y)
        }
        LandStyle::Dip | LandStyle::Dual | LandStyle::CornerQuad => {
            let top = (first.position.y - first.size.y / 2.0).min(-body_w / 2.0);
            Point::new(-(body_l / 2.0 + MARK_GAP), top - MARK_GAP)
        }
        _ => {
            let at = first.position;
            let size = first.size;
            Point::new(at.x, at.y - size.y / 2.0 - MARK_GAP)
        }
    };
    for graphic in &mut footprint.graphics {
        if let Graphic::Circle { center, .. } = graphic {
            *center = mark;
        }
    }
}
