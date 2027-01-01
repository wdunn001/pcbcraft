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
use crate::builtin_part::parse::{CitedHole, CitedPad, LandStyle, PackageVariant};
use crate::footprint_generate::{
    LandPatternDensity, base_footprint, bounds_from_pads, expand_courtyard_to_fit, smd_roundrect,
    th_pad, th_pad_sized,
};
use crate::{FootprintDefinition, FootprintPad, Graphic};
use pcbcraft_geom::Point;

const KEEP_OUT_LAYER: &str = "pcbcraft.courtyard";
const CORNER: f64 = 0.25;
const MARK_GAP: f64 = 0.45;

/// Fabrication rectangle axes after [`upright`], matching `leaded.rs`.
fn outline_body(style: LandStyle, length: f64, width: f64) -> (f64, f64) {
    match style {
        LandStyle::Dip
        | LandStyle::Dual
        | LandStyle::Sot223
        | LandStyle::Sot25
        | LandStyle::CornerQuad
        | LandStyle::ModuleU
        | LandStyle::Explicit => (width, length),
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
    if pkg.body_offset_y_mm != 0.0 {
        shift_body(&mut footprint, pkg.body_offset_y_mm, body_w);
    }
    mark_pin_one(&mut footprint, pkg.land.style, body_l, body_w);
    if let Some(ko) = &pkg.antenna_keepout {
        footprint.graphics.push(Graphic::Rectangle {
            start: Point::new(ko.x_min_mm, ko.y_min_mm),
            end: Point::new(ko.x_max_mm, ko.y_max_mm),
            width: 0.12,
            fill: String::new(),
            layer: KEEP_OUT_LAYER.to_owned(),
        });
    }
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
    let corner_quad = land.style == LandStyle::CornerQuad;
    if land.style != LandStyle::Cited {
        let size_ok = positive(pitch) && positive(wide);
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
    }
    // Position of slot `i` in a row of `n` pads centred on zero.
    let at = |i: usize, n: usize| (i as f64 - (n as f64 - 1.0) / 2.0) * pitch;
    let smd = |number: usize, x: f64, y: f64, w: f64, h: f64| {
        smd_roundrect(&number.to_string(), x, y, w, h, CORNER)
    };
    let wrong_count = || Err(format!("package {} has the wrong pin count", pkg.id));
    let mut pads = Vec::with_capacity(count);
    match land.style {
        LandStyle::Cited => {
            for cited in &land.pad {
                pads.push(pad_from_cited(cited)?);
            }
            for hole in &land.hole {
                pads.push(hole_from_cited(hole));
            }
        }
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
            // `thermal_size_mm` names the exposed pad `EP`; the tab sizes give it the last number.
            let square = land.thermal_size_mm;
            let tab = positive(land.tab_width_mm) && positive(land.tab_length_mm);
            if square != 0.0 && (tab || !positive(square)) {
                return Err(format!(
                    "package {} has an invalid thermal pad size",
                    pkg.id
                ));
            }
            let exposed = if square > 0.0 {
                Some(("EP".to_owned(), square, square))
            } else if tab {
                Some((count.to_string(), land.tab_width_mm, land.tab_length_mm))
            } else {
                None
            };
            let perimeter = if exposed.is_some() {
                if count < 5 || count % 4 != 1 {
                    return wrong_count();
                }
                count - 1
            } else if !count.is_multiple_of(4) {
                return wrong_count();
            } else {
                count
            };
            let side = perimeter / 4;
            for i in 0..perimeter {
                let along = at(i % side, side);
                pads.push(match i / side {
                    0 => smd(i + 1, -off, along, long, wide),
                    1 => smd(i + 1, along, off, wide, long),
                    2 => smd(i + 1, off, -along, long, wide),
                    _ => smd(i + 1, -along, -off, wide, long),
                });
            }
            if let Some((number, w, h)) = exposed {
                pads.push(smd_roundrect(&number, 0.0, 0.0, w, h, CORNER));
            }
        }
        LandStyle::ModuleU => {
            let left = land.module_left as usize;
            let bottom = land.module_bottom as usize;
            let right = land.module_right as usize;
            let perimeter = left + bottom + right;
            let thermal = positive(land.tab_width_mm) && positive(land.tab_length_mm);
            if perimeter == 0 || count != perimeter + usize::from(thermal) {
                return wrong_count();
            }
            let off_x = off;
            let y_left_start = -(left.saturating_sub(1) as f64) * pitch / 2.0;
            let row_y = if positive(land.module_bottom_row_y_mm) {
                land.module_bottom_row_y_mm
            } else {
                y_left_start + left as f64 * pitch
            };
            let mut number = 1_usize;
            for i in 0..left {
                pads.push(smd(
                    number,
                    -off_x,
                    y_left_start + i as f64 * pitch,
                    long,
                    wide,
                ));
                number += 1;
            }
            for j in 0..bottom {
                pads.push(smd(number, at(j, bottom), row_y, wide, long));
                number += 1;
            }
            // The right column starts level with the last pad of the left one.
            let y_right_start = -y_left_start;
            for k in 0..right {
                pads.push(smd(
                    number,
                    off_x,
                    y_right_start - k as f64 * pitch,
                    long,
                    wide,
                ));
                number += 1;
            }
            if thermal {
                pads.push(smd(
                    number,
                    land.tab_x_mm,
                    land.tab_y_mm,
                    land.tab_width_mm,
                    land.tab_length_mm,
                ));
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
            let hy = off;
            pads.push(smd(1, -hx, -hy, wide, long));
            pads.push(smd(2, -hx, hy, wide, long));
            pads.push(smd(3, hx, hy, wide, long));
            pads.push(smd(4, hx, -hy, wide, long));
        }
        LandStyle::Explicit => return explicit_pads(pkg),
    }
    Ok(pads)
}

fn pad_from_cited(cited: &CitedPad) -> Result<FootprintPad, String> {
    let kind = cited.pad_type.trim().to_ascii_lowercase();
    let height = if cited.height_mm.is_finite() && cited.height_mm > 0.0 {
        cited.height_mm
    } else {
        cited.width_mm
    };
    let mut pad = match kind.as_str() {
        "smd" => smd_roundrect(
            &cited.number,
            cited.x_mm,
            cited.y_mm,
            cited.width_mm,
            height,
            CORNER,
        ),
        "tht" | "npth" => {
            let drill_w = if cited.drill_mm.is_finite() && cited.drill_mm > 0.0 {
                cited.drill_mm
            } else {
                return Err(format!(
                    "cited pad {} needs a drill diameter for through-hole",
                    cited.number
                ));
            };
            let drill_h = if cited.drill_height_mm.is_finite() && cited.drill_height_mm > 0.0 {
                cited.drill_height_mm
            } else {
                drill_w
            };
            let mut pad = th_pad_sized(
                &cited.number,
                cited.x_mm,
                cited.y_mm,
                cited.width_mm,
                height,
                drill_w,
                drill_h,
            );
            if kind == "npth" {
                pad.pad_type = "unplated".into();
                pad.layers = vec!["*.Mask".into()];
            }
            pad
        }
        _ => {
            return Err(format!(
                "cited pad {} has unknown pad_type {}",
                cited.number, cited.pad_type
            ));
        }
    };
    let shape = cited.shape.trim().to_ascii_lowercase();
    if shape == "oval" || shape == "circle" {
        pad.shape = if shape == "circle" {
            "circle".into()
        } else {
            "oval".into()
        };
        pad.roundrect_ratio = None;
    }
    Ok(pad)
}

fn hole_from_cited(hole: &CitedHole) -> FootprintPad {
    let drill = hole.drill_mm;
    FootprintPad {
        number: String::new(),
        pad_type: "unplated".into(),
        shape: "circle".into(),
        position: Point::new(hole.x_mm, hole.y_mm),
        rotation: 0.0,
        // A bare hole has no land. A size here would read as a pad the drill has to fit inside.
        size: Point::default(),
        layers: vec!["*.Mask".into()],
        drill: Some(crate::Drill {
            size: Point::new(drill, drill),
            offset: Point::default(),
        }),
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn explicit_pads(pkg: &PackageVariant) -> Result<Vec<FootprintPad>, String> {
    let mut pads = Vec::with_capacity(pkg.land_pad.len());
    for lp in &pkg.land_pad {
        let number = lp
            .number
            .parse::<usize>()
            .map_err(|_| format!("package {} has a non-numeric explicit pad number", pkg.id))?;
        pads.push(smd_roundrect(
            &number.to_string(),
            lp.x_mm,
            lp.y_mm,
            lp.width_mm,
            lp.length_mm,
            CORNER,
        ));
    }
    Ok(pads)
}

/// Move the body artwork of a module whose body is not centred on its pads.
///
/// # Rules
/// - The outline, its courtyard and the name move by `offset`; pads stay where they are.
/// - The two silk lines stay outside the moved body.
/// - The courtyard then grows where needed to enclose the pads and silk.
fn shift_body(footprint: &mut FootprintDefinition, offset: f64, body_w: f64) {
    let above = offset - body_w / 2.0 - MARK_GAP;
    let below = offset + body_w / 2.0 + MARK_GAP;
    for graphic in &mut footprint.graphics {
        match graphic {
            Graphic::Rectangle { start, end, .. } => {
                start.y += offset;
                end.y += offset;
            }
            Graphic::Text { position, .. } => position.y += offset,
            Graphic::Line { start, end, .. } => {
                let y = if start.y < 0.0 {
                    start.y.min(above)
                } else {
                    start.y.max(below)
                };
                start.y = y;
                end.y = y;
            }
            _ => {}
        }
    }
    expand_courtyard_to_fit(footprint);
}

/// Move the silk dot next to pad 1 without covering the body.
fn mark_pin_one(footprint: &mut FootprintDefinition, style: LandStyle, body_l: f64, body_w: f64) {
    let Some(first) = footprint.pads.first() else {
        return;
    };
    let mark = match style {
        LandStyle::Quad | LandStyle::ModuleU | LandStyle::Explicit => {
            let at = first.position;
            let size = first.size;
            Point::new(at.x - size.x / 2.0 - MARK_GAP, at.y)
        }
        LandStyle::Dip
        | LandStyle::Dual
        | LandStyle::CornerQuad
        | LandStyle::Cited
        | LandStyle::Single => {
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
