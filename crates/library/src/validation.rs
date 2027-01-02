//! Validation for library definitions before insert or adapter return.
//!
//! # Rules
//! - Text at most 256 KB, no NUL. Coordinates finite, at most 100 000 mm.
//! - Non-negative sizes and drills. Counts at most 20 000.
//! - Unique pin numbers per unit and body style. Simple pad polygons contain the anchor.
//!
//! # Dependencies
//! - crates/library/src/validation.rs (`crate::*`, library types)
//! - crates/geom/src/lib.rs (polygon and segment helpers)
//!
//! # Do not
//! - Add behavioral side effects to validation.
//! - Change error message strings without updating callers that match on them.

use crate::*;
use std::collections::BTreeSet;
fn bad(message: &str) -> Error {
    Error::Invalid(message.to_owned())
}
fn text(s: &str) -> Result<(), Error> {
    if s.len() > 256 * 1024 || s.contains('\0') {
        Err(bad("text exceeds bounds or contains NUL"))
    } else {
        Ok(())
    }
}
fn scalar(v: f64) -> bool {
    v.is_finite() && v.abs() <= 100_000.0
}
fn dimension(v: f64) -> bool {
    scalar(v) && v >= 0.0
}
fn positive_size(p: Point) -> bool {
    p.valid() && p.x > 0.0 && p.y > 0.0
}
fn metadata(raw: &str, unsupported: &[String]) -> Result<(), Error> {
    if raw.len() > 8 * 1024 * 1024 || unsupported.len() > 10_000 {
        return Err(Error::Limit("definition metadata"));
    }
    for s in unsupported {
        text(s)?;
    }
    Ok(())
}
fn retained_nodes(retained: &[String]) -> Result<(), Error> {
    if retained.len() > 256 {
        return Err(Error::Limit("retained source nodes"));
    }
    for s in retained {
        if s.len() > 256 * 1024 {
            return Err(bad("retained node exceeds size limit"));
        }
        text(s)?;
    }
    Ok(())
}
impl Graphic {
    /// Validate that all geometry values are finite and within bounds.
    ///
    /// Checks coordinate ranges, non-negative widths and radii, and text
    /// field limits for every graphic variant.
    ///
    /// # Rules
    /// - Coordinates must be finite and at most 100 000 mm in magnitude.
    /// - Widths and radii must be non-negative.
    /// - Polylines must have between 2 and 10 000 points.
    /// - Text fields are at most 256 KB.
    ///
    /// # Do not
    /// - Call on partially constructed graphics.
    pub fn validate(&self) -> Result<(), Error> {
        let valid = match self {
            Self::Line {
                start,
                end,
                width,
                layer,
            } => {
                text(layer)?;
                start.valid() && end.valid() && dimension(*width)
            }
            Self::Rectangle {
                start,
                end,
                width,
                fill,
                layer,
            } => {
                text(fill)?;
                text(layer)?;
                start.valid() && end.valid() && dimension(*width)
            }
            Self::Circle {
                center,
                radius,
                width,
                fill,
                layer,
            } => {
                text(fill)?;
                text(layer)?;
                center.valid() && *radius > 0.0 && dimension(*radius) && dimension(*width)
            }
            Self::Arc {
                start,
                mid,
                end,
                width,
                layer,
            } => {
                text(layer)?;
                start.valid() && mid.valid() && end.valid() && dimension(*width)
            }
            Self::Polyline {
                points,
                width,
                fill,
                layer,
            } => {
                text(fill)?;
                text(layer)?;
                points.len() >= 2
                    && points.len() <= 10_000
                    && points.iter().all(|p| p.valid())
                    && dimension(*width)
            }
            Self::Text {
                position,
                angle,
                text: content,
                size,
                layer,
            } => {
                text(content)?;
                text(layer)?;
                position.valid() && scalar(*angle) && positive_size(*size)
            }
        };
        if valid {
            Ok(())
        } else {
            Err(bad("invalid library graphic geometry"))
        }
    }
}
impl SymbolDefinition {
    /// The unsupported-feature notes that mean something would be lost, which
    /// excludes the ones the reader says are kept whole in the raw source.
    ///
    /// # Rules
    /// - A note ending "preserved in raw source" (pin alternate functions, pin
    ///   graphical style) is not a loss: the raw source is re-emitted on export.
    /// - Every other note counts, so a part with real losses is still refused.
    ///
    /// # Do not
    /// - Use this to hide a note from the person; `unsupported` still lists all of them.
    pub fn lossy_unsupported(&self) -> Vec<&String> {
        self.unsupported
            .iter()
            .filter(|note| !note.ends_with("preserved in raw source"))
            .collect()
    }

    /// Validate symbol structure, pin uniqueness, and graphic references.
    ///
    /// Checks name, pin numbers, electrical types, graphical styles,
    /// object counts, text field limits, and validates every graphic.
    ///
    /// # Rules
    /// - Name must be non-empty.
    /// - Pin numbers must be unique within each unit and body style.
    /// - Graphical styles must be supported.
    /// - Object counts are capped at 20 000.
    ///
    /// # Do not
    /// - Call on symbols that have not finished loading.
    pub fn validate(&self) -> Result<(), Error> {
        if self.name.is_empty() || self.pins.len() > 20_000 || self.graphics.len() > 20_000 {
            return Err(bad("invalid symbol name or object count"));
        }
        for s in [
            &self.name,
            &self.reference,
            &self.value,
            &self.description,
            &self.keywords,
            &self.footprint,
            &self.set,
        ] {
            text(s)?;
        }
        if let Some(parent) = &self.extends {
            text(parent)?;
        }
        metadata(&self.raw_source, &self.unsupported)?;
        retained_nodes(&self.retained)?;
        let mut keys = BTreeSet::new();
        for p in &self.pins {
            text(&p.number)?;
            text(&p.name)?;
            text(&p.electrical_type)?;
            text(&p.graphical_style)?;
            if !SymbolPin::graphical_style_supported(&p.graphical_style) {
                return Err(bad("invalid pin graphical style"));
            }
            if p.number.is_empty()
                || p.electrical_type.is_empty()
                || !p.position.valid()
                || !scalar(p.angle)
                || !dimension(p.length)
                || p.unit > 1024
                || p.body_style > 32
                || !keys.insert((p.unit, p.body_style, &p.number))
            {
                return Err(bad("invalid or duplicate symbol pin"));
            }
        }
        for g in &self.graphics {
            if g.unit > 1024 || g.body_style > 32 {
                return Err(bad("invalid graphic unit"));
            }
            g.primitive.validate()?;
        }
        Ok(())
    }
}
impl FootprintDefinition {
    /// Validate footprint structure, pads, rule overrides and graphics.
    ///
    /// # Rules
    /// - Name is non-empty. Positions are finite and within bounds.
    /// - Drill values are positive except on unplated pads.
    /// - Chamfer ratios are in (0, 0.5]. Roundrect ratios are in [0, 0.5].
    /// - Custom pad polygons are simple and contain the anchor.
    /// - Pad and graphic counts are at most 20 000. Text fields meet file limits.
    ///
    /// # Do not
    /// - Call on footprints that have not finished loading.
    pub fn validate(&self) -> Result<(), Error> {
        if let Some(rules) = &self.rules {
            for value in [rules.clearance, rules.mask_margin, rules.paste_margin]
                .into_iter()
                .flatten()
            {
                if !scalar(value) || value.abs() > 100.0 {
                    return Err(bad(
                        "footprint rule override must be finite, at most 100 mm",
                    ));
                }
            }
            if rules.keepouts.len() > crate::MAX_FOOTPRINT_KEEPOUTS {
                return Err(bad("a footprint carries at most 64 keepout areas"));
            }
            for keepout in &rules.keepouts {
                text(&keepout.name)?;
                for layer in &keepout.layers {
                    text(layer)?;
                }
                if keepout.layers.is_empty() || keepout.layers.len() > 64 {
                    return Err(bad("a footprint keepout needs 1 to 64 layers"));
                }
                if let Some(problem) = zone_outline_error(&keepout.outline, &keepout.arcs) {
                    return Err(bad(problem));
                }
            }
            if rules.zones.len() > crate::MAX_FOOTPRINT_ZONES {
                return Err(bad("a footprint carries at most 64 copper zones"));
            }
            for zone in &rules.zones {
                text(&zone.name)?;
                text(&zone.net_name)?;
                for layer in &zone.layers {
                    text(layer)?;
                }
                if zone.layers.is_empty() || zone.layers.len() > 64 {
                    return Err(bad("a footprint copper zone needs 1 to 64 layers"));
                }
                if let Some(problem) = zone_outline_error(&zone.outline, &zone.arcs) {
                    return Err(bad(problem));
                }
                for value in [
                    zone.min_thickness,
                    zone.clearance,
                    zone.thermal_gap,
                    zone.thermal_bridge_width,
                ]
                .into_iter()
                .flatten()
                {
                    if !dimension(value) || value > 100.0 {
                        return Err(bad(
                            "footprint zone dimension must be non-negative and at most 100 mm",
                        ));
                    }
                }
                if !matches!(
                    zone.connect_pads.as_str(),
                    "" | "yes" | "no" | "thru_hole_only"
                ) {
                    return Err(bad("invalid footprint zone pad connection mode"));
                }
            }
        }
        if let Some(body) = &self.box_body {
            for value in [body.width, body.depth, body.height] {
                if !scalar(value) || !(0.05..=100.0).contains(&value) {
                    return Err(bad(
                        "footprint box body size must be finite and between 0.05 and 100 mm",
                    ));
                }
            }
        }
        if let Some(source) = &self.source {
            text(&source.document)?;
            if let Some(page) = source.page
                && !(1..=10_000).contains(&page)
            {
                return Err(bad("footprint source page must be from 1 to 10000"));
            }
        }
        if self.name.is_empty() || self.pads.len() > 20_000 || self.graphics.len() > 20_000 {
            return Err(bad("invalid footprint name or object count"));
        }
        for s in [&self.name, &self.description, &self.keywords] {
            text(s)?;
        }
        metadata(&self.raw_source, &self.unsupported)?;
        retained_nodes(&self.retained)?;
        if let Some(m) = &self.model {
            text(&m.path)?;
            metadata(&m.raw_source, &[])?;
            if m.path.is_empty()
                || m.path.len() > 1024
                || !m.offset.iter().all(|v| scalar(*v))
                || !m.rotate.iter().all(|v| scalar(*v))
                || !m.scale.iter().all(|v| scalar(*v) && *v != 0.0)
                || m.cad_part
                    .as_ref()
                    .is_some_and(|s| s.is_empty() || s.len() > 128)
                || m.body_id
                    .as_ref()
                    .is_some_and(|s| s.is_empty() || s.len() > 128)
            {
                return Err(bad("invalid 3D model reference"));
            }
        }
        for p in &self.pads {
            for s in [&p.number, &p.pad_type, &p.shape] {
                text(s)?;
            }
            metadata(&p.raw_source, &[])?;
            if !p.position.valid()
                || !scalar(p.rotation)
                || (!positive_size(p.size) && p.pad_type != "unplated")
                || (p.layers.is_empty() && p.pad_type != "unplated")
                || p.layers.len() > 64
                || p.shape.is_empty()
                || p.pad_type.is_empty()
            {
                return Err(bad("invalid footprint pad"));
            }
            for layer in &p.layers {
                text(layer)?;
            }
            if p.pad_type == "unplated" {
                if p.drill.is_none() {
                    return Err(bad("unplated pad needs a drill"));
                }
                if p.layers.iter().any(|l| {
                    l.ends_with(".Cu") || l.as_str() == "*.Cu" || l == "F.Cu" || l == "B.Cu"
                }) {
                    return Err(bad("unplated pad must not include copper layers"));
                }
                continue;
            }
            if p.roundrect_ratio
                .is_some_and(|r| !r.is_finite() || !(0.0..=0.5).contains(&r))
            {
                return Err(bad("invalid roundrect ratio"));
            }
            if p.drill
                .as_ref()
                .is_some_and(|d| !positive_size(d.size) || !d.offset.valid())
            {
                return Err(bad("invalid pad drill"));
            }
            #[allow(clippy::collapsible_match)]
            match (p.shape.as_str(), &p.chamfer) {
                ("chamfered", Some(c)) => {
                    #[allow(clippy::collapsible_match)]
                    if !c.ratio.is_finite()
                        || c.ratio <= 0.0
                        || c.ratio > 0.5
                        || !c.corners.any()
                        || p.roundrect_ratio.is_some()
                    {
                        return Err(bad(
                            "chamfered pad needs a ratio in (0, 0.5], at least one corner and no corner rounding",
                        ));
                    }
                }
                ("chamfered", None) => return Err(bad("chamfered pad is missing its chamfer")),
                (shape, Some(_)) if shape != "chamfered" => {
                    return Err(bad("chamfer is only valid on a chamfered pad"));
                }
                _ => {}
            }
            if !p.polygon.is_empty() {
                if p.shape != "custom" || p.roundrect_ratio.is_some() {
                    return Err(bad("pad polygon is only valid on a custom pad"));
                }
                if let Some(message) = custom_polygon_error(p.size, &p.polygon) {
                    return Err(bad(message));
                }
            }
        }
        for g in &self.graphics {
            g.validate()?;
        }
        Ok(())
    }
}

/// Why a footprint keepout outline is unusable, or `None` when it is a bounded
/// simple polygon.
pub fn keepout_outline_error(outline: &[Point]) -> Option<&'static str> {
    if outline.len() < 3 || outline.len() > crate::MAX_KEEPOUT_VERTICES {
        return Some("a footprint keepout needs 3 to 1024 corners");
    }
    if !outline.iter().all(|p| p.valid()) {
        return Some("footprint keepout corners must be finite and in range");
    }
    if !pcbcraft_geom::polygon_is_simple(outline) {
        return Some("a footprint keepout outline must not cross itself and needs an area");
    }
    None
}

/// Flatten a zone outline with optional circular arc midpoints per edge.
fn flatten_zone_outline(outline: &[Point], arcs: &[Option<Point>], max_error: f64) -> Vec<Point> {
    let mut ring = Vec::with_capacity(outline.len());
    for (i, &p) in outline.iter().enumerate() {
        ring.push(p);
        if let Some(mid) = arcs.get(i).copied().flatten()
            && let Some(arc) = pcbcraft_geom::arc_through(p, mid, outline[(i + 1) % outline.len()])
        {
            let pts = pcbcraft_geom::track_corner::flatten_arc(&arc, max_error);
            if pts.len() > 2 {
                ring.extend_from_slice(&pts[1..pts.len() - 1]);
            }
        }
    }
    ring
}

/// Why a footprint keepout or copper zone outline (with optional arcs) is unusable,
/// or `None` when its flattened ring is a bounded simple polygon.
pub(crate) fn zone_outline_error(
    outline: &[Point],
    arcs: &[Option<Point>],
) -> Option<&'static str> {
    if arcs.is_empty() || arcs.iter().all(Option::is_none) {
        if !arcs.is_empty() && arcs.len() != outline.len() {
            return Some("footprint zone arc list must match its corner count");
        }
        return keepout_outline_error(outline);
    }
    if arcs.len() != outline.len() {
        return Some("footprint zone arc list must match its corner count");
    }
    if outline.len() < 2 || outline.len() > crate::MAX_KEEPOUT_VERTICES {
        return Some("a footprint keepout needs 3 to 1024 corners");
    }
    if !outline.iter().all(|p| p.valid()) {
        return Some("footprint keepout corners must be finite and in range");
    }
    for (i, mid) in arcs.iter().enumerate() {
        let Some(mid) = mid else { continue };
        if !mid.valid() {
            return Some("footprint zone arc midpoint must be finite and in range");
        }
        let a = outline[i];
        let b = outline[(i + 1) % outline.len()];
        if pcbcraft_geom::arc_through(a, *mid, b).is_none() {
            return Some("footprint zone arc points must not be collinear or repeated");
        }
    }
    let flat = flatten_zone_outline(outline, arcs, 0.02);
    if flat.len() < 3 || !pcbcraft_geom::polygon_is_simple(&flat) {
        return Some("a footprint keepout outline must not cross itself and needs an area");
    }
    None
}

/// Why a custom pad polygon is unusable, or `None` when it is a bounded simple
/// polygon that contains the pad's rectangular anchor of the given size.
pub fn custom_polygon_error(anchor: Point, polygon: &[Point]) -> Option<&'static str> {
    use pcbcraft_geom::{point_in_polygon, polygon_boundary_distance, polygon_edges};
    if polygon.len() < 3 || polygon.len() > MAX_PAD_POLYGON_VERTICES {
        return Some("custom pad polygon needs 3 to 256 vertices");
    }
    if polygon
        .iter()
        .any(|v| !v.x.is_finite() || !v.y.is_finite() || v.x.abs() > 1_000.0 || v.y.abs() > 1_000.0)
    {
        return Some("custom pad vertices must be finite and within 1000 mm of the pad origin");
    }
    if !pcbcraft_geom::polygon_is_simple(polygon) {
        return Some(
            "custom pad polygon must be simple, with non-zero area and no repeated vertices",
        );
    }
    if !positive_size(anchor) {
        return Some("custom pad anchor size must be positive");
    }
    let (hx, hy) = (anchor.x / 2.0, anchor.y / 2.0);
    let corners = [
        Point::new(-hx, -hy),
        Point::new(hx, -hy),
        Point::new(hx, hy),
        Point::new(-hx, hy),
    ];
    let on_or_inside =
        |p: Point| point_in_polygon(p, polygon) || polygon_boundary_distance(p, polygon) < 1e-7;
    let anchor_inside = corners.iter().all(|c| on_or_inside(*c))
        && !polygon_edges(&corners).any(|(a, b)| {
            polygon_edges(polygon).any(|(c, d)| pcbcraft_geom::segments_cross(a, b, c, d))
        })
        && !polygon
            .iter()
            .any(|v| v.x.abs() < hx - 1e-7 && v.y.abs() < hy - 1e-7);
    if !anchor_inside {
        return Some("custom pad anchor rectangle must lie inside the polygon");
    }
    None
}
