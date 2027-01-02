//! Readers for symbol, footprint and design-session library files.
//! Parsers bound output and record unsupported features in `unsupported`.
//! # Rules
//! - Coordinates are finite and bounded. Inheritance is depth-limited and cycle-checked.
//! - Duplicate symbol names are errors. Unsupported features stay in `raw_source`.
//!
//! # Dependencies
//! - crates/library/src/lib.rs (definition types)
//! - crates/library/src/sexpr.rs (S-expression parser)
//! - crates/geom/src/lib.rs (`Point`)
//!
//! # Do not
//! - Change coordinate system handling (y-flip for symbol pins).
//! - Add support for features without explicit design approval.
//! - Remove unsupported-feature tracking.

use crate::{
    sexpr::{self, Node},
    *,
};
use pcbcraft_geom::Point;
use std::collections::{BTreeMap, BTreeSet};

/// The legacy model `at` form is in inches.
const MM_PER_INCH: f64 = 25.4;

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
const MAX_RETAINED_NODES: usize = 256;
const MAX_RETAINED_NODE_BYTES: usize = 256 * 1024;
const MAX_SESSION_ROUTES_BYTES: usize = 4 * 1024 * 1024;
const MAX_SESSION_ROUTE_NETS: usize = 256;
const MAX_SESSION_ROUTE_WIRES: usize = 8_192;
const MAX_SESSION_ROUTE_POINTS: usize = 256;
const MAX_SESSION_ROUTE_VIAS: usize = 4_096;
const MAX_SESSION_LAYER_BYTES: usize = 64;
const MAX_SESSION_VIA_NAME_BYTES: usize = 128;

fn push_retained(retained: &mut Vec<String>, source: &str, node: &Node) {
    if retained.len() >= MAX_RETAINED_NODES {
        return;
    }
    let snippet = source[node.span.clone()].to_owned();
    if snippet.len() <= MAX_RETAINED_NODE_BYTES && !snippet.is_empty() {
        retained.push(snippet);
    }
}

fn note_symbol_unknown(
    symbol: &mut SymbolDefinition,
    source: &str,
    node: Option<&Node>,
    message: String,
) {
    symbol.unsupported.push(message);
    if let Some(node) = node {
        push_retained(&mut symbol.retained, source, node);
    }
}

fn note_footprint_unknown(
    footprint: &mut FootprintDefinition,
    source: &str,
    node: Option<&Node>,
    message: String,
) {
    footprint.unsupported.push(message);
    if let Some(node) = node {
        push_retained(&mut footprint.retained, source, node);
    }
}
fn num(s: &str) -> Result<f64, Error> {
    let n = s
        .parse::<f64>()
        .map_err(|_| invalid(format!("invalid number {s:?}")))?;
    if !n.is_finite() || n.abs() > 100_000.0 {
        return Err(invalid("number outside finite geometry bounds"));
    }
    Ok(n)
}

fn session_num(s: &str) -> Result<f64, Error> {
    let n = s
        .parse::<f64>()
        .map_err(|_| invalid(format!("invalid number {s:?}")))?;
    if !n.is_finite() {
        return Err(invalid("session number is not finite"));
    }
    Ok(n)
}
fn point(node: &Node, field: &str, flip: bool) -> Result<Point, Error> {
    let p = node
        .child(field)
        .ok_or_else(|| invalid(format!("missing {field}")))?;
    Ok(Point::new(
        num(p.value(1))?,
        num(p.value(2))? * if flip { -1.0 } else { 1.0 },
    ))
}
fn pin_visible(node: &Node) -> bool {
    for child in &node.children {
        if child.name() != "hide" {
            continue;
        }
        if child.children.len() <= 1 {
            return false;
        }
        if child.field("yes") == "yes" || child.value(1) == "yes" {
            return false;
        }
    }
    true
}
fn pin_graphical_style(part: &Node) -> (String, bool) {
    let token = part.value(2);
    let style = if token.is_empty() { "line" } else { token };
    if SymbolPin::graphical_style_supported(style) {
        (style.to_owned(), false)
    } else {
        ("line".to_owned(), true)
    }
}
fn angle(node: &Node) -> Result<f64, Error> {
    node.child("at")
        .map(|a| {
            if a.value(3).is_empty() {
                Ok(0.0)
            } else {
                num(a.value(3))
            }
        })
        .unwrap_or(Ok(0.0))
}
fn prop(node: &Node, name: &str) -> Option<String> {
    node.children
        .iter()
        .find(|x| x.name() == "property" && x.value(1) == name)
        .map(|x| x.value(2).to_owned())
}
fn graphic(node: &Node, flip: bool) -> Result<Option<Graphic>, Error> {
    let width = match node
        .child("stroke")
        .and_then(|x| x.child("width"))
        .or_else(|| node.child("width"))
    {
        Some(w) => num(w.value(1))?,
        None => 0.0,
    };
    let layer = node.field("layer").to_owned();
    let fill = node
        .child("fill")
        .map(|x| {
            if x.field("type").is_empty() {
                x.value(1)
            } else {
                x.field("type")
            }
        })
        .unwrap_or("none")
        .to_owned();
    let fill = match fill.as_str() {
        "no" => "none".to_owned(),
        "yes" => "solid".to_owned(),
        _ => fill,
    };
    Ok(Some(match node.name() {
        "polyline" | "fp_poly" => {
            let pts = node
                .child("pts")
                .ok_or_else(|| invalid("missing polygon points"))?;
            let points = pts
                .children
                .iter()
                .filter(|x| x.name() == "xy")
                .map(|x| {
                    Ok(Point::new(
                        num(x.value(1))?,
                        num(x.value(2))? * if flip { -1.0 } else { 1.0 },
                    ))
                })
                .collect::<Result<Vec<_>, Error>>()?;
            Graphic::Polyline {
                points,
                width,
                fill,
                layer,
            }
        }
        "rectangle" | "fp_rect" => Graphic::Rectangle {
            start: point(node, "start", flip)?,
            end: point(node, "end", flip)?,
            width,
            fill,
            layer,
        },
        "fp_line" => Graphic::Line {
            start: point(node, "start", flip)?,
            end: point(node, "end", flip)?,
            width,
            layer,
        },
        "circle" => Graphic::Circle {
            center: point(node, "center", flip)?,
            radius: num(node.field("radius"))?,
            width,
            fill,
            layer,
        },
        "fp_circle" => {
            let center = point(node, "center", flip)?;
            Graphic::Circle {
                center,
                radius: center.distance(point(node, "end", flip)?),
                width,
                fill,
                layer,
            }
        }
        "arc" | "fp_arc" => Graphic::Arc {
            start: point(node, "start", flip)?,
            mid: point(node, "mid", flip)?,
            end: point(node, "end", flip)?,
            width,
            layer,
        },
        "text" | "fp_text" => {
            let size = node
                .child("effects")
                .and_then(|x| x.child("font"))
                .map(|x| point(x, "size", false))
                .transpose()?
                .unwrap_or(Point::new(1.27, 1.27));
            Graphic::Text {
                position: point(node, "at", flip)?,
                angle: angle(node)?,
                text: node
                    .value(if node.name() == "fp_text" { 2 } else { 1 })
                    .to_owned(),
                size,
                layer,
            }
        }
        _ => return Ok(None),
    }))
}
fn unit(name: &str) -> Result<(u32, u32), Error> {
    let mut parts = name.rsplit('_');
    let style = parts
        .next()
        .and_then(|x| x.parse().ok())
        .ok_or_else(|| invalid("invalid symbol body style"))?;
    let unit = parts
        .next()
        .and_then(|x| x.parse().ok())
        .ok_or_else(|| invalid("invalid symbol unit"))?;
    Ok((unit, style))
}
fn resolve(
    name: &str,
    nodes: &BTreeMap<String, &Node>,
    source: &str,
    resolved: &mut BTreeMap<String, SymbolDefinition>,
    stack: &mut BTreeSet<String>,
    output_bytes: &mut usize,
) -> Result<SymbolDefinition, Error> {
    if let Some(s) = resolved.get(name) {
        return Ok(s.clone());
    }
    if stack.len() >= 64 {
        return Err(Error::Limit("inheritance depth"));
    }
    if !stack.insert(name.to_owned()) {
        return Err(invalid(format!("cyclic symbol inheritance at {name}")));
    }
    let node = nodes
        .get(name)
        .ok_or_else(|| invalid(format!("missing inherited symbol {name}")))?;
    let parent = node.child("extends").map(|x| x.value(1).to_owned());
    let mut s = if let Some(parent) = &parent {
        resolve(parent, nodes, source, resolved, stack, output_bytes)?
    } else {
        SymbolDefinition {
            name: name.to_owned(),
            reference: String::new(),
            value: name.to_owned(),
            description: String::new(),
            keywords: String::new(),
            footprint: String::new(),
            set: String::new(),
            pins: Vec::new(),
            graphics: Vec::new(),
            extends: None,
            raw_source: String::new(),
            unsupported: Vec::new(),
            retained: Vec::new(),
        }
    };
    s.name = name.to_owned();
    s.extends = parent;
    s.raw_source = source[node.span.clone()].to_owned();
    for (key, target) in [
        ("Reference", &mut s.reference),
        ("Value", &mut s.value),
        ("Description", &mut s.description),
        ("ki_keywords", &mut s.keywords),
        ("Footprint", &mut s.footprint),
    ] {
        if let Some(value) = prop(node, key) {
            *target = value;
        }
    }
    if let Some(value) = prop(node, "ki_description") {
        s.description = value;
    }
    let mut local_units = BTreeSet::new();
    for child in &node.children {
        if child.name() == "symbol" {
            let (u, b) = unit(child.value(1))?;
            if !local_units.insert((u, b)) {
                return Err(invalid("duplicate symbol unit/body definition"));
            }
            // A derived local unit replaces that unit's inherited drawing/pins.
            s.pins.retain(|p| p.unit != u || p.body_style != b);
            s.graphics.retain(|g| g.unit != u || g.body_style != b);
            for part in &child.children {
                if part.name() == "pin" {
                    let (graphical_style, unknown_style) = pin_graphical_style(part);
                    if unknown_style {
                        s.unsupported.push(format!(
                            "pin {} graphical style {} is preserved in raw source",
                            part.field("number"),
                            part.value(2)
                        ));
                    }
                    s.pins.push(SymbolPin {
                        number: part.field("number").to_owned(),
                        name: part.field("name").to_owned(),
                        position: point(part, "at", true)?,
                        angle: angle(part)?,
                        length: num(part.field("length"))?,
                        electrical_type: part.value(1).to_owned(),
                        unit: u,
                        body_style: b,
                        graphical_style,
                        visible: pin_visible(part),
                    });
                    if part.child("alternate").is_some() {
                        s.unsupported.push(format!(
                            "pin {} alternate functions preserved in raw source",
                            part.field("number")
                        ));
                    }
                } else if let Some(primitive) = graphic(part, true)? {
                    s.graphics.push(UnitGraphic {
                        unit: u,
                        body_style: b,
                        primitive,
                    });
                } else if part.atom.is_none() {
                    note_symbol_unknown(
                        &mut s,
                        source,
                        Some(part),
                        format!("symbol unit expression {}", part.name()),
                    );
                }
            }
        } else if child.atom.is_none()
            && !matches!(
                child.name(),
                "property"
                    | "extends"
                    | "pin_names"
                    | "pin_numbers"
                    | "in_bom"
                    | "on_board"
                    | "exclude_from_sim"
                    | "in_pos_files"
                    | "duplicate_pin_numbers_are_jumpers"
                    | "embedded_fonts"
            )
        {
            note_symbol_unknown(
                &mut s,
                source,
                Some(child),
                format!("symbol expression {}", child.name()),
            );
        }
    }
    if node.field("embedded_fonts") == "yes" {
        s.unsupported
            .push("embedded fonts require unsupported font decoding".into());
    }
    s.validate()?;
    // Inheritance can expand a tiny source into many large copies. Bound the
    // resulting definitions as well as the input AST, before adding each copy.
    let bytes = s.raw_source.len()
        + s.name.len()
        + s.reference.len()
        + s.value.len()
        + s.description.len()
        + s.keywords.len()
        + s.footprint.len()
        + s.pins
            .iter()
            .map(|p| 256 + p.number.len() + p.name.len() + p.electrical_type.len())
            .sum::<usize>()
        + s.graphics
            .iter()
            .map(|g| {
                512 + match &g.primitive {
                    Graphic::Polyline { points, .. } => points.len() * 32,
                    Graphic::Text { text, .. } => text.len(),
                    _ => 0,
                }
            })
            .sum::<usize>()
        + s.unsupported.iter().map(|x| 64 + x.len()).sum::<usize>();
    *output_bytes = output_bytes
        .checked_add(bytes)
        .ok_or(Error::Limit("resolved library bytes"))?;
    if *output_bytes > 128 * 1024 * 1024 {
        return Err(Error::Limit("resolved library bytes"));
    }
    stack.remove(name);
    resolved.insert(name.to_owned(), s.clone());
    Ok(s)
}
pub fn read_symbols(source: &str) -> Result<Vec<SymbolDefinition>, Error> {
    let root = sexpr::parse(source)?;
    if root.name() != "kicad_symbol_lib" {
        return Err(invalid("expected kicad_symbol_lib"));
    }
    let mut nodes = BTreeMap::new();
    for node in root.children.iter().filter(|x| x.name() == "symbol") {
        if nodes.insert(node.value(1).to_owned(), node).is_some() {
            return Err(invalid("duplicate symbol name"));
        }
    }
    if nodes.len() > 20_000 {
        return Err(Error::Limit("symbol count"));
    }
    let mut result = BTreeMap::new();
    let mut output_bytes = 0;
    for name in nodes.keys() {
        resolve(
            name,
            &nodes,
            source,
            &mut result,
            &mut BTreeSet::new(),
            &mut output_bytes,
        )?;
    }
    Ok(result.into_values().collect())
}
pub fn read_footprint(source: &str) -> Result<FootprintDefinition, Error> {
    let node = sexpr::parse(source)?;
    if !matches!(node.name(), "footprint" | "module") {
        return Err(invalid("expected footprint"));
    }
    let mut s = FootprintDefinition {
        name: node.value(1).to_owned(),
        description: node.field("descr").to_owned(),
        keywords: node.field("tags").to_owned(),
        pads: Vec::new(),
        graphics: Vec::new(),
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: source[node.span.clone()].to_owned(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    for child in &node.children {
        if child.name() == "point" {
            // KiCad PCB_POINT is a non-fabricated reference/snapping marker.
            // Retain its exact expression in raw_source, not copper/artwork.
            point(child, "at", false)?;
            if num(child.field("size"))? <= 0.0 {
                return Err(invalid("invalid reference point size"));
            }
        } else if child.name() == "pad" {
            // A drill record with an offset but no diameter drills nothing.
            let drill = child
                .child("drill")
                .filter(|d| !d.value(1).is_empty())
                .map(|d| {
                    let oval = d.value(1) == "oval";
                    let x = num(d.value(if oval { 2 } else { 1 }))?;
                    let y = if oval { num(d.value(3))? } else { x };
                    Ok(Drill {
                        size: Point::new(x, y),
                        offset: if d.child("offset").is_some() {
                            point(d, "offset", false)?
                        } else {
                            Point::default()
                        },
                    })
                })
                .transpose()?;
            let layers: Vec<String> = child
                .child("layers")
                .ok_or_else(|| invalid("missing pad layers"))?
                .children
                .iter()
                .skip(1)
                .filter_map(|x| x.atom.clone())
                .collect();
            let mut shape = child.value(3).to_owned();
            let number = child.value(1).to_owned();
            let size = point(child, "size", false)?;
            let mut roundrect_ratio = child
                .child("roundrect_rratio")
                .map(|r| num(r.value(1)))
                .transpose()?;
            let chamfer = pad_chamfer(child, &number, &mut s.unsupported)?;
            if let Some(c) = chamfer {
                if shape == "rect"
                    || (shape == "roundrect" && roundrect_ratio.unwrap_or(0.0) <= 0.0)
                {
                    shape = "chamfered".into();
                    roundrect_ratio = None;
                } else {
                    s.unsupported.push(format!(
                        "pad {number} chamfer on {shape} geometry (ratio {})",
                        c.ratio
                    ));
                }
            }
            let chamfer = chamfer.filter(|_| shape == "chamfered");
            let polygon = if shape == "custom" {
                custom_pad_polygon(child, size, &number, &mut s.unsupported)?
            } else {
                if child.child("primitives").is_some() {
                    s.unsupported
                        .push(format!("pad {number} primitives on a {shape} pad"));
                }
                Vec::new()
            };
            if !matches!(
                shape.as_str(),
                "circle" | "rect" | "oval" | "roundrect" | "chamfered" | "custom"
            ) {
                s.unsupported.push(format!(
                    "pad {number} shape {shape} requires unsupported geometry"
                ));
            }
            let pad_type = match child.value(2) {
                "np_thru_hole" => "unplated".into(),
                token => token.to_owned(),
            };
            // A mounting hole lists copper layers in some files; it has none.
            let layers: Vec<String> = if pad_type == "unplated" {
                layers.into_iter().filter(|l| !l.ends_with(".Cu")).collect()
            } else {
                layers
            };
            s.pads.push(FootprintPad {
                number,
                pad_type,
                shape,
                position: point(child, "at", false)?,
                rotation: angle(child)?,
                size,
                layers,
                drill,
                roundrect_ratio,
                chamfer,
                polygon,
                raw_source: source[child.span.clone()].to_owned(),
            });
        } else if child.name() == "model" {
            if s.model.is_some() {
                s.unsupported.push("more than one 3D model attached".into());
            } else {
                let triple =
                    |holder: Option<&Node>, fallback: [f64; 3]| -> Result<[f64; 3], Error> {
                        let Some(holder) = holder else {
                            return Ok(fallback);
                        };
                        let Some(xyz) = holder.child("xyz") else {
                            return Err(invalid("model transform needs an xyz triple"));
                        };
                        Ok([num(xyz.value(1))?, num(xyz.value(2))?, num(xyz.value(3))?])
                    };
                // Files from before the `offset` form place the model with
                // `at`, in inches. `offset` is millimetres and wins when both
                // are present.
                let offset = if child.child("offset").is_some() {
                    triple(child.child("offset"), [0.0; 3])?
                } else {
                    let inches = triple(child.child("at"), [0.0; 3])?;
                    // Round away binary noise so 3 inches reads as 76.2 mm.
                    let to_mm = |inches: f64| (inches * MM_PER_INCH * 1e9).round() / 1e9;
                    let mm = [to_mm(inches[0]), to_mm(inches[1]), to_mm(inches[2])];
                    if mm.iter().any(|v| v.abs() > 100_000.0) {
                        return Err(invalid("model offset outside finite geometry bounds"));
                    }
                    mm
                };
                let scale = triple(child.child("scale"), [1.0; 3])?;
                let rotate = triple(child.child("rotate"), [0.0; 3])?;
                let cad_part = child
                    .child("cad_part")
                    .map(|n| n.value(1).to_owned())
                    .filter(|s| !s.is_empty());
                s.model = Some(Model3D {
                    path: child.value(1).to_owned(),
                    offset,
                    scale,
                    rotate,
                    cad_part,
                    body_id: None,
                    embedded: String::new(),
                    raw_source: source[child.span.clone()].to_owned(),
                });
            }
        } else if matches!(
            child.name(),
            "clearance" | "solder_mask_margin" | "solder_paste_margin"
        ) {
            let value = num(child.value(1))?;
            let rules = s.rules.get_or_insert_default();
            let (slot, label) = match child.name() {
                "clearance" => (&mut rules.clearance, "local clearance"),
                "solder_mask_margin" => (&mut rules.mask_margin, "solder mask margin"),
                _ => (&mut rules.paste_margin, "solder paste margin"),
            };
            if slot.is_some() {
                s.unsupported.push(format!("duplicate {label} override"));
            } else {
                *slot = Some(value);
            }
        } else if let Some(keepout) = footprint_keepout(child)? {
            s.rules.get_or_insert_default().keepouts.push(keepout);
        } else if let Some(zone) = footprint_copper_zone(child)? {
            s.rules.get_or_insert_default().zones.push(zone);
        } else if let Some(g) = graphic(child, false)? {
            s.graphics.push(g);
        } else if child.atom.is_none()
            && !matches!(
                child.name(),
                "version"
                    | "generator"
                    | "generator_version"
                    | "layer"
                    | "descr"
                    | "tags"
                    | "property"
                    | "attr"
                    | "duplicate_pad_numbers_are_jumpers"
                    | "embedded_fonts"
            )
        {
            note_footprint_unknown(
                &mut s,
                source,
                Some(child),
                format!("footprint expression {}", child.name()),
            );
        }
    }
    s.validate()?;
    Ok(s)
}

/// Read the net map of a Specctra design session: every named net with its
/// pins split from the `REF-PIN` entries. Nets without pins are skipped.
pub fn read_specctra_session(source: &str) -> Result<Vec<SessionNet>, Error> {
    let node = sexpr::parse(source)?;
    if node.name() != "session" {
        return Err(invalid("expected a design session"));
    }
    let map = node
        .child("net_map_out")
        .ok_or_else(|| invalid("session has no net map"))?;
    let mut nets = Vec::new();
    for net in map.children.iter().filter(|c| c.name() == "net") {
        let name = net
            .child("name")
            .map(|n| n.value(1).to_owned())
            .unwrap_or_default();
        if name.is_empty() || name.len() > 128 {
            return Err(invalid("session net name must be 1 to 128 bytes"));
        }
        let Some(pins) = net.child("pins") else {
            continue;
        };
        let mut list = Vec::new();
        for pin in pins.children.iter().filter(|c| c.name() == "pin") {
            let token = pin.value(1);
            let Some((reference, number)) = token.rsplit_once('-') else {
                return Err(invalid("session pin entries need the REF-PIN form"));
            };
            if reference.is_empty()
                || reference.len() > 64
                || number.is_empty()
                || number.len() > 64
            {
                return Err(invalid("session pin entry is out of bounds"));
            }
            list.push((reference.to_owned(), number.to_owned()));
        }
        if list.len() > 128 {
            return Err(invalid("a session net lists at most 128 pins"));
        }
        nets.push(SessionNet { name, pins: list });
        if nets.len() > 256 {
            return Err(invalid("a session holds at most 256 nets"));
        }
    }
    let total: usize = nets.iter().map(|n| n.pins.len()).sum();
    if total > 4096 {
        return Err(invalid("a session lists at most 4096 pins"));
    }
    Ok(nets)
}

/// Read routed wires and vias from a design session file in memory.
pub fn read_session_routes(source: &[u8]) -> Result<SessionRoutes, Error> {
    if source.is_empty() || source.len() > MAX_SESSION_ROUTES_BYTES {
        return Err(Error::Limit("session file size"));
    }
    let text =
        std::str::from_utf8(source).map_err(|_| invalid("session file is not valid utf-8"))?;
    let limits = sexpr::Limits {
        bytes: MAX_SESSION_ROUTES_BYTES,
        nodes: 500_000,
        depth: 64,
        atom_bytes: 256 * 1024,
    };
    let node = sexpr::parse_limits(text, limits)?;
    read_session_routes_node(&node)
}

fn read_session_routes_node(node: &Node) -> Result<SessionRoutes, Error> {
    if node.name() != "session" {
        return Err(invalid("expected a design session"));
    }
    let routes = node
        .child("routes")
        .ok_or_else(|| invalid("session has no routes section"))?;
    let resolution = routes
        .child("resolution")
        .map(parse_session_resolution)
        .transpose()?
        .ok_or_else(|| invalid("session routes have no resolution"))?;
    let mut wires = Vec::new();
    let mut vias = Vec::new();
    let network = routes
        .child("network_out")
        .ok_or_else(|| invalid("session routes have no network output"))?;
    let mut net_blocks = 0usize;
    for child in &network.children {
        if !node_is_named(child, "net") {
            continue;
        }
        net_blocks += 1;
        if net_blocks > MAX_SESSION_ROUTE_NETS {
            return Err(invalid("a session holds at most 256 routed nets"));
        }
        let net_name = child.value(1);
        if net_name.is_empty() || net_name.len() > 128 {
            return Err(invalid("session net name must be 1 to 128 bytes"));
        }
        for item in &child.children {
            if node_is_named(item, "wire") {
                let wire = parse_session_wire(item, &resolution, net_name)?;
                wires.push(wire);
                if wires.len() > MAX_SESSION_ROUTE_WIRES {
                    return Err(invalid("a session holds at most 8192 wires"));
                }
            } else if node_is_named(item, "via") {
                let via = parse_session_via(item, &resolution, net_name)?;
                vias.push(via);
                if vias.len() > MAX_SESSION_ROUTE_VIAS {
                    return Err(invalid("a session holds at most 4096 vias"));
                }
            }
        }
    }
    Ok(SessionRoutes { wires, vias })
}

struct SessionResolution {
    unit: &'static str,
    value: f64,
}

fn parse_session_resolution(node: &Node) -> Result<SessionResolution, Error> {
    let unit = match node.value(1) {
        "inch" => "inch",
        "mil" => "mil",
        "cm" => "cm",
        "mm" => "mm",
        "um" => "um",
        _ => return Err(invalid("resolution unit must be inch, mil, cm, mm or um")),
    };
    let value = session_num(node.value(2))?;
    if value <= 0.0 || value > 1_000_000_000.0 {
        return Err(invalid("resolution value is out of bounds"));
    }
    Ok(SessionResolution { unit, value })
}

fn session_to_mm(distance: f64, res: &SessionResolution) -> Result<f64, Error> {
    let factor_nm = match res.unit {
        "inch" => 25.4e6,
        "mil" => 25.4e3,
        "cm" => 1e7,
        "mm" => 1e6,
        "um" => 1e3,
        _ => return Err(invalid("unknown resolution unit")),
    };
    let nm = factor_nm * distance / res.value;
    let mm = nm / 1e6;
    if !mm.is_finite() || mm.abs() > 100_000.0 {
        return Err(invalid("coordinate outside geometry bounds"));
    }
    Ok(mm)
}

fn session_point(x: f64, y: f64, res: &SessionResolution) -> Result<Point, Error> {
    Ok(Point::new(session_to_mm(x, res)?, session_to_mm(y, res)?))
}

fn node_is_named(node: &Node, name: &str) -> bool {
    node.name().eq_ignore_ascii_case(name)
}

fn check_session_name(value: &str, max: usize, what: &str) -> Result<(), Error> {
    if value.is_empty() || value.len() > max {
        return Err(invalid(format!("{what} must be 1 to {max} bytes")));
    }
    Ok(())
}

fn push_session_path_point(
    points: &mut Vec<Point>,
    x: f64,
    y: f64,
    res: &SessionResolution,
) -> Result<(), Error> {
    if points.len() >= MAX_SESSION_ROUTE_POINTS {
        return Err(invalid("a wire lists at most 256 points"));
    }
    points.push(session_point(x, y, res)?);
    Ok(())
}

fn parse_session_path(
    path: &Node,
    res: &SessionResolution,
) -> Result<(String, f64, Vec<Point>), Error> {
    if path.child("layer").is_some() {
        let layer = path.field("layer");
        check_session_name(layer, MAX_SESSION_LAYER_BYTES, "session layer name")?;
        let width = session_num(path.field("width"))?;
        let mut numbers = Vec::new();
        for child in path.children.iter().skip(1) {
            if child.atom.is_some()
                && let Ok(n) = child.atom.as_deref().unwrap_or("").parse::<f64>()
                && n.is_finite()
            {
                numbers.push(n);
            }
        }
        if numbers.len() % 2 != 0 {
            return Err(invalid("path point list has an odd count"));
        }
        let mut points = Vec::new();
        for pair in numbers.chunks(2) {
            push_session_path_point(&mut points, pair[0], pair[1], res)?;
        }
        return finish_session_path(layer, width, points, res);
    }
    let layer = path.value(1);
    check_session_name(layer, MAX_SESSION_LAYER_BYTES, "session layer name")?;
    let width = session_num(path.value(2))?;
    let mut points = Vec::new();
    let mut idx = 3usize;
    while idx + 1 < path.children.len() {
        if path.children[idx].atom.is_none() {
            idx += 1;
            continue;
        }
        let x = session_num(path.value(idx))?;
        let y = session_num(path.value(idx + 1))?;
        push_session_path_point(&mut points, x, y, res)?;
        idx += 2;
    }
    finish_session_path(layer, width, points, res)
}

fn finish_session_path(
    layer: &str,
    width: f64,
    points: Vec<Point>,
    res: &SessionResolution,
) -> Result<(String, f64, Vec<Point>), Error> {
    if points.len() < 2 {
        return Err(invalid("a wire path needs at least two points"));
    }
    let width_mm = session_to_mm(width, res)?;
    if width_mm <= 0.0 {
        return Err(invalid("wire width must be positive"));
    }
    Ok((layer.to_owned(), width_mm, points))
}

fn parse_session_wire(
    wire: &Node,
    res: &SessionResolution,
    net_from_block: &str,
) -> Result<SessionRouteWire, Error> {
    if wire
        .children
        .iter()
        .any(|c| node_is_named(c, "polyline_path"))
    {
        return Err(invalid("polyline_path is not supported"));
    }
    let path = wire
        .children
        .iter()
        .find(|c| node_is_named(c, "path"))
        .ok_or_else(|| invalid("wire has no path shape"))?;
    let (layer, width_mm, points) = parse_session_path(path, res)?;
    let net = {
        let from_wire = wire.field("net");
        if from_wire.is_empty() {
            net_from_block.to_owned()
        } else if from_wire.len() > 128 {
            return Err(invalid("session net name must be 1 to 128 bytes"));
        } else {
            from_wire.to_owned()
        }
    };
    Ok(SessionRouteWire {
        net,
        layer,
        width_mm,
        points,
    })
}

fn parse_session_via(
    via: &Node,
    res: &SessionResolution,
    net_from_block: &str,
) -> Result<SessionRouteVia, Error> {
    let name = via.value(1);
    check_session_name(name, MAX_SESSION_VIA_NAME_BYTES, "session via name")?;
    let x = session_num(via.value(2))?;
    let y = session_num(via.value(3))?;
    let net = {
        let from_via = via.field("net");
        if from_via.is_empty() {
            net_from_block.to_owned()
        } else if from_via.len() > 128 {
            return Err(invalid("session net name must be 1 to 128 bytes"));
        } else {
            from_via.to_owned()
        }
    };
    Ok(SessionRouteVia {
        name: name.to_owned(),
        net,
        position: session_point(x, y, res)?,
    })
}

/// KiCad expresses chamfers as `(chamfer_ratio r) (chamfer corner...)` on a
/// rect or roundrect pad. Returns `None` when no corner is cut.
fn pad_chamfer(
    pad: &Node,
    number: &str,
    unsupported: &mut Vec<String>,
) -> Result<Option<PadChamfer>, Error> {
    let Some(names) = pad.child("chamfer") else {
        return Ok(None);
    };
    let mut corners = ChamferCorners::default();
    for name in names
        .children
        .iter()
        .skip(1)
        .filter_map(|x| x.atom.as_deref())
    {
        match name {
            "top_left" => corners.top_left = true,
            "top_right" => corners.top_right = true,
            "bottom_left" => corners.bottom_left = true,
            "bottom_right" => corners.bottom_right = true,
            other => {
                unsupported.push(format!("pad {number} chamfer corner {other}"));
                return Ok(None);
            }
        }
    }
    let ratio = pad
        .child("chamfer_ratio")
        .map(|r| num(r.value(1)))
        .transpose()?
        .unwrap_or(0.0);
    if !corners.any() || ratio <= 0.0 {
        return Ok(None);
    }
    if ratio > 0.5 {
        unsupported.push(format!("pad {number} chamfer ratio {ratio} exceeds 0.5"));
        return Ok(None);
    }
    Ok(Some(PadChamfer { ratio, corners }))
}

/// Copper layer names from a footprint `zone` node.
fn zone_layers(node: &Node) -> Vec<String> {
    let mut layers: Vec<String> = Vec::new();
    for holder in node
        .children
        .iter()
        .filter(|c| matches!(c.name(), "layer" | "layers"))
    {
        layers.extend(
            holder
                .children
                .iter()
                .skip(1)
                .filter_map(|c| c.atom.clone()),
        );
    }
    layers
}

type ZonePolygon = (Vec<Point>, Vec<Option<Point>>);

/// Polygon corners and optional arc midpoints from a footprint `zone` node.
///
/// # Rules
/// - `None` when the node has missing/multiple polygons, non-`xy`/`arc` points,
///   degenerate arcs, or an invalid outline.
fn zone_polygon(node: &Node) -> Result<Option<ZonePolygon>, Error> {
    let polygons: Vec<&Node> = node
        .children
        .iter()
        .filter(|c| c.name() == "polygon")
        .collect();
    let [polygon] = polygons[..] else {
        return Ok(None);
    };
    let Some(pts) = polygon.child("pts") else {
        return Ok(None);
    };
    let mut outline: Vec<Point> = Vec::new();
    let mut arcs: Vec<Option<Point>> = Vec::new();
    for corner in pts.children.iter().skip(1) {
        match corner.name() {
            "xy" => {
                let at = Point::new(num(corner.value(1))?, num(corner.value(2))?);
                if outline.last() != Some(&at) {
                    outline.push(at);
                    arcs.push(None);
                }
            }
            "arc" => {
                let (Some(sn), Some(mn), Some(en)) = (
                    corner.child("start"),
                    corner.child("mid"),
                    corner.child("end"),
                ) else {
                    return Ok(None);
                };
                let start = Point::new(num(sn.value(1))?, num(sn.value(2))?);
                let mid = Point::new(num(mn.value(1))?, num(mn.value(2))?);
                let end = Point::new(num(en.value(1))?, num(en.value(2))?);
                if pcbcraft_geom::arc_through(start, mid, end).is_none() {
                    return Ok(None);
                }
                if outline.last() != Some(&start) {
                    outline.push(start);
                    arcs.push(None);
                }
                let idx = outline.len() - 1;
                if outline.len() >= 2 && outline[0] == end {
                    arcs[idx] = Some(mid);
                } else {
                    arcs[idx] = Some(mid);
                    outline.push(end);
                    arcs.push(None);
                }
            }
            _ => return Ok(None),
        }
    }
    if outline.len() > 1 && outline.first() == outline.last() {
        outline.pop();
        arcs.pop();
    }
    if arcs.iter().all(Option::is_none) {
        arcs.clear();
    }
    if crate::validation::zone_outline_error(&outline, &arcs).is_some() {
        return Ok(None);
    }
    Ok(Some((outline, arcs)))
}

/// The keepout area a footprint `zone` node states.
///
/// # Rules
/// - `None` when the node is not a zone, pours copper, or has a shape that cannot be kept
///   exactly. The caller then reports the node as unsupported.
/// - Only `not_allowed` forbids: older files leave out the kinds they did not know.
fn footprint_keepout(node: &Node) -> Result<Option<crate::FootprintKeepout>, Error> {
    if node.name() != "zone" {
        return Ok(None);
    }
    let Some(flags) = node.child("keepout") else {
        return Ok(None);
    };
    let layers = zone_layers(node);
    if layers.is_empty() || layers.len() > 64 {
        return Ok(None);
    }
    let Some((outline, arcs)) = zone_polygon(node)? else {
        return Ok(None);
    };
    let forbidden = |kind: &str| flags.field(kind) == "not_allowed";
    Ok(Some(crate::FootprintKeepout {
        name: node.field("name").to_owned(),
        layers,
        outline,
        arcs,
        tracks: forbidden("tracks"),
        vias: forbidden("vias"),
        pads: forbidden("pads"),
        copper_pour: forbidden("copperpour"),
        footprints: forbidden("footprints"),
    }))
}

/// The copper zone a footprint `zone` node without a `keepout` block states.
///
/// # Rules
/// - `None` when the node is not a copper zone or has an invalid outline or settings.
///   The caller then reports the node as unsupported.
fn footprint_copper_zone(node: &Node) -> Result<Option<crate::FootprintCopperZone>, Error> {
    if node.name() != "zone" || node.child("keepout").is_some() {
        return Ok(None);
    }
    let layers = zone_layers(node);
    if layers.is_empty() || layers.len() > 64 {
        return Ok(None);
    }
    let Some((outline, arcs)) = zone_polygon(node)? else {
        return Ok(None);
    };
    let bounded_dim = |v: f64| v.is_finite() && (0.0..=100.0).contains(&v);
    let min_thickness = node
        .child("min_thickness")
        .map(|n| num(n.value(1)))
        .transpose()?;
    let connect = node.child("connect_pads");
    let clearance = connect
        .and_then(|c| c.child("clearance"))
        .map(|n| num(n.value(1)))
        .transpose()?;
    let connect_pads = connect
        .and_then(|c| c.children.get(1).and_then(|a| a.atom.as_deref()))
        .filter(|s| matches!(*s, "yes" | "no" | "thru_hole_only"))
        .unwrap_or("")
        .to_owned();
    let fill = node.child("fill");
    let filled = fill.is_some_and(|f| f.value(1) == "yes")
        || node.child("filled_polygon").is_some()
        || node.field("filled") == "yes";
    let thermal_gap = fill
        .and_then(|f| f.child("thermal_gap"))
        .map(|n| num(n.value(1)))
        .transpose()?;
    let thermal_bridge_width = fill
        .and_then(|f| f.child("thermal_bridge_width"))
        .map(|n| num(n.value(1)))
        .transpose()?;
    if [min_thickness, clearance, thermal_gap, thermal_bridge_width]
        .into_iter()
        .flatten()
        .any(|v| !bounded_dim(v))
    {
        return Ok(None);
    }
    let net = node
        .child("net")
        .and_then(|n| n.value(1).parse::<u32>().ok())
        .unwrap_or(0);
    Ok(Some(crate::FootprintCopperZone {
        name: node.field("name").to_owned(),
        net,
        net_name: node.field("net_name").to_owned(),
        layers,
        outline,
        arcs,
        filled,
        min_thickness,
        clearance,
        thermal_gap,
        thermal_bridge_width,
        connect_pads,
    }))
}

/// A custom pad is supported when its primitives are exactly one filled,
/// zero-width polygon that contains the pad's anchor. Its copper is then that
/// polygon alone. Anything else is recorded as unsupported.
fn custom_pad_polygon(
    pad: &Node,
    anchor: Point,
    number: &str,
    unsupported: &mut Vec<String>,
) -> Result<Vec<Point>, Error> {
    let primitives: Vec<&Node> = pad
        .child("primitives")
        .map(|p| p.children.iter().filter(|x| x.atom.is_none()).collect())
        .unwrap_or_default();
    let [poly] = primitives[..] else {
        unsupported.push(format!(
            "pad {number} custom geometry needs exactly one polygon primitive"
        ));
        return Ok(Vec::new());
    };
    let width = poly.child("width").map(|w| num(w.value(1))).transpose()?;
    let filled = poly
        .child("fill")
        .is_none_or(|f| matches!(f.value(1), "yes" | "solid"));
    if poly.name() != "gr_poly" || width.unwrap_or(0.0) != 0.0 || !filled {
        unsupported.push(format!(
            "pad {number} custom primitive {} is not a filled zero-width polygon",
            poly.name()
        ));
        return Ok(Vec::new());
    }
    let Some(pts) = poly.child("pts") else {
        unsupported.push(format!("pad {number}: custom pad polygon has no points"));
        return Ok(Vec::new());
    };
    let points = pts
        .children
        .iter()
        .filter(|x| x.name() == "xy")
        .take(crate::MAX_PAD_POLYGON_VERTICES + 1)
        .map(|xy| Ok(Point::new(num(xy.value(1))?, num(xy.value(2))?)))
        .collect::<Result<Vec<_>, Error>>()?;
    if let Some(problem) = crate::custom_polygon_error(anchor, &points) {
        unsupported.push(format!("pad {number}: {problem}"));
        return Ok(Vec::new());
    }
    Ok(points)
}
