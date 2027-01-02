//! Every keepout on a board in one form: the areas drawn on the board, the areas bound
//! to a part, and the areas a placed footprint carries.
//!
//! # Rules
//! - Shapes are computed on demand from the placed part, so they move, turn and flip with it.
//! - Pour, design rules, board export and the canvas read this list; none of them reads
//!   `rule_areas` for copper on its own.
//! - Footprint copper zones are listed by [`footprint_copper_shapes`]. Fabrication output and
//!   clearance checks read the copper they become from `footprint_zone_fills`.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`RuleArea`, `Footprint::place`)
//! - crates/library/src/lib.rs (`FootprintKeepout`)
//!
//! # Do not
//! - Store the result on the project; it would go stale on the next move.
use crate::fill::KeepoutKind;
use crate::{Footprint, Id, Keepout, Layer, Project, RuleArea, swap_board_side_layer};
use pcbcraft_geom::Point;
use pcbcraft_library::{FootprintCopperZone, FootprintKeepout};
use serde::Serialize;

/// One keepout as it lies on the board.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct KeepoutShape {
    /// The rule area, or the footprint that carries the area.
    pub id: Id,
    /// The placed footprint the area belongs to. Its own pads may lie inside.
    pub owner: Option<Id>,
    /// True when the area comes with the footprint and is not a rule area.
    pub carried: bool,
    /// Corners in board millimetres, not closed. Rule areas include their clearance.
    pub outline: Vec<Point>,
    /// Copper layers the area applies to.
    pub layers: Vec<Layer>,
    /// A net that may enter anyway.
    pub net: Option<Id>,
    /// What the area forbids.
    pub keepout: Keepout,
}

impl KeepoutShape {
    /// True when the area keeps this kind of copper of this net off the layer.
    pub fn blocks(&self, kind: KeepoutKind, layer: Layer, net: Id) -> bool {
        self.keepout.forbids(kind) && self.net != Some(net) && self.layers.contains(&layer)
    }
}

/// Every keepout on the board, rule areas first.
///
/// # Rules
/// - A rule area bound to a part that is not on the board is left out.
pub fn keepout_shapes(project: &Project) -> Vec<KeepoutShape> {
    let copper = project.copper_layers();
    let mut shapes: Vec<KeepoutShape> = project
        .board
        .rule_areas
        .iter()
        .filter_map(|area| rule_area_shape(project, area, &copper))
        .collect();
    let count = project.copper_layer_count();
    for component in &project.components {
        let keepouts = component
            .library_footprint
            .as_ref()
            .and_then(|l| l.definition.rules.as_ref())
            .map_or(&[][..], |r| r.keepouts.as_slice());
        if keepouts.is_empty() {
            continue;
        }
        let placed = project
            .board
            .footprints
            .iter()
            .filter(|f| f.component == component.id);
        for footprint in placed {
            for area in keepouts {
                let names = footprint.keepout_layers(area, count);
                shapes.push(KeepoutShape {
                    id: footprint.id,
                    owner: Some(footprint.id),
                    carried: true,
                    outline: footprint.keepout_outline(area),
                    layers: copper
                        .iter()
                        .copied()
                        .filter(|l| names.iter().any(|n| names_layer(n, l.index(), count)))
                        .collect(),
                    net: None,
                    keepout: Keepout {
                        tracks: area.tracks,
                        vias: area.vias,
                        pads: area.pads,
                        zones: area.copper_pour,
                    },
                });
            }
        }
    }
    shapes
}

/// One footprint copper zone as it lies on the board.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FootprintCopperShape {
    /// The placed footprint that carries the zone.
    pub id: Id,
    /// Copper layers the zone applies to.
    pub layers: Vec<Layer>,
    /// Drawn outline in board millimetres, arcs chord-flattened, not closed.
    pub outline: Vec<Point>,
    /// Board net when `net_name` matches a project net, else 0.
    pub net: Id,
    /// False when the zone is only an outline for pour knockouts.
    pub filled: bool,
}

/// Every footprint copper zone on the board as drawn, poured or not.
///
/// # Rules
/// - Only placed parts contribute; the outline moves and turns with the footprint.
pub fn footprint_copper_shapes(project: &Project) -> Vec<FootprintCopperShape> {
    let copper = project.copper_layers();
    let count = project.copper_layer_count();
    let mut shapes = Vec::new();
    for component in &project.components {
        let zones = component
            .library_footprint
            .as_ref()
            .and_then(|l| l.definition.rules.as_ref())
            .map_or(&[][..], |r| r.copper_zones.as_slice());
        if zones.is_empty() {
            continue;
        }
        for footprint in project
            .board
            .footprints
            .iter()
            .filter(|f| f.component == component.id)
        {
            for zone in zones {
                let stub = FootprintKeepout {
                    layers: zone.layers.clone(),
                    ..Default::default()
                };
                let names = footprint.keepout_layers(&stub, count);
                let layers: Vec<Layer> = copper
                    .iter()
                    .copied()
                    .filter(|l| names.iter().any(|n| names_layer(n, l.index(), count)))
                    .collect();
                if layers.is_empty() {
                    continue;
                }
                let net = if zone.net_name.is_empty() {
                    0
                } else {
                    project
                        .nets
                        .iter()
                        .find(|n| n.name == zone.net_name)
                        .map(|n| n.id)
                        .unwrap_or(0)
                };
                shapes.push(FootprintCopperShape {
                    id: footprint.id,
                    layers,
                    outline: footprint.footprint_copper_outline(zone),
                    net,
                    filled: zone.filled,
                });
            }
        }
    }
    shapes
}

fn rule_area_shape(project: &Project, area: &RuleArea, copper: &[Layer]) -> Option<KeepoutShape> {
    let keepout = area.active_keepout()?;
    let grown = RuleArea {
        region: area.keepout_rect(),
        ..area.clone()
    };
    let owner = area
        .footprint_ref
        .as_deref()
        .and_then(|reference| project.component_by_reference(reference))
        .and_then(|c| {
            project
                .board
                .footprints
                .iter()
                .find(|f| f.component == c.id)
        })
        .map(|f| f.id);
    Some(KeepoutShape {
        id: area.id,
        owner,
        carried: false,
        outline: project.rule_area_board_corners(&grown)?,
        layers: area.layer.map_or_else(|| copper.to_vec(), |l| vec![l]),
        net: area.net,
        keepout,
    })
}

impl Footprint {
    /// Board corners of a keepout area this part's footprint carries.
    ///
    /// # Rules
    /// - Footprints are authored on the top; on the bottom x turns over first, as for pads.
    pub fn keepout_outline(&self, area: &FootprintKeepout) -> Vec<Point> {
        let (points, arcs) = self.keepout_board_ring(area);
        if arcs.is_empty() {
            return points;
        }
        crate::flatten_outline(&points, &arcs, 0.01)
    }

    /// Vertices and arc midpoints of a carried keepout, in board space.
    pub fn keepout_board_ring(&self, area: &FootprintKeepout) -> (Vec<Point>, Vec<Option<Point>>) {
        let bottom = self.board_side() == Layer::Back;
        let place = |p: Point| self.place(if bottom { Point::new(-p.x, p.y) } else { p });
        let outline: Vec<Point> = area.outline.iter().map(|p| place(*p)).collect();
        let arcs: Vec<Option<Point>> = area.outline_arcs.iter().map(|mid| mid.map(place)).collect();
        (outline, arcs)
    }

    /// Board corners of a copper zone this part's footprint carries.
    pub fn footprint_copper_outline(&self, zone: &FootprintCopperZone) -> Vec<Point> {
        let (points, arcs) = self.copper_zone_board_ring(zone);
        if arcs.is_empty() {
            return points;
        }
        crate::flatten_outline(&points, &arcs, 0.01)
    }

    /// Vertices and arc midpoints of a carried copper zone, in board space.
    pub fn copper_zone_board_ring(
        &self,
        zone: &FootprintCopperZone,
    ) -> (Vec<Point>, Vec<Option<Point>>) {
        let bottom = self.board_side() == Layer::Back;
        let place = |p: Point| self.place(if bottom { Point::new(-p.x, p.y) } else { p });
        let outline: Vec<Point> = zone.outline.iter().map(|p| place(*p)).collect();
        let arcs: Vec<Option<Point>> = zone.outline_arcs.iter().map(|mid| mid.map(place)).collect();
        (outline, arcs)
    }

    /// Layer names of a keepout area as placed: turned over when the part is on the bottom.
    pub fn keepout_layers(&self, area: &FootprintKeepout, copper_count: u8) -> Vec<String> {
        if self.board_side() == Layer::Front {
            return area.layers.clone();
        }
        area.layers
            .iter()
            .map(|l| turned_layer(l, copper_count))
            .collect()
    }
}

/// A keepout read in board space brought back to how the footprint is authored; the inverse
/// of [`Footprint::keepout_outline`] and [`Footprint::keepout_layers`].
pub fn keepout_to_footprint(
    area: &mut FootprintKeepout,
    position: Point,
    rotation: f64,
    bottom: bool,
    copper_count: u8,
) {
    let to_local = |p: Point| -> Point {
        let turned = Point::new(p.x - position.x, p.y - position.y).rotate(-rotation);
        let x = if bottom { -turned.x } else { turned.x };
        Point::new(x, -turned.y)
    };
    for corner in &mut area.outline {
        *corner = to_local(*corner);
    }
    for mid in area.outline_arcs.iter_mut().flatten() {
        *mid = to_local(*mid);
    }
    if bottom {
        for layer in &mut area.layers {
            *layer = turned_layer(layer, copper_count);
        }
    }
}

/// Bring a footprint copper zone from board space back to footprint-local form.
pub fn copper_zone_to_footprint(
    zone: &mut pcbcraft_library::FootprintCopperZone,
    position: Point,
    rotation: f64,
    bottom: bool,
    copper_count: u8,
) {
    let to_local = |p: Point| -> Point {
        let turned = Point::new(p.x - position.x, p.y - position.y).rotate(-rotation);
        let x = if bottom { -turned.x } else { turned.x };
        Point::new(x, -turned.y)
    };
    for corner in &mut zone.outline {
        *corner = to_local(*corner);
    }
    for mid in zone.outline_arcs.iter_mut().flatten() {
        *mid = to_local(*mid);
    }
    if bottom {
        for layer in &mut zone.layers {
            *layer = turned_layer(layer, copper_count);
        }
    }
}

/// Stack index of `In3.Cu`; `None` for any other name.
fn inner_index(name: &str) -> Option<u8> {
    name.strip_prefix("In")?.strip_suffix(".Cu")?.parse().ok()
}

/// The layer that takes this one's place when a part goes to the other side.
fn turned_layer(name: &str, copper_count: u8) -> String {
    match inner_index(name) {
        Some(i) if i > 0 && i < copper_count.saturating_sub(1) => {
            format!("In{}.Cu", copper_count - 1 - i)
        }
        Some(_) => name.to_owned(),
        None => swap_board_side_layer(name),
    }
}

/// True when a source layer name covers the copper layer at `index` of `count`.
fn names_layer(name: &str, index: u8, count: u8) -> bool {
    let bottom = count.saturating_sub(1);
    match name {
        "*.Cu" => true,
        "F&B.Cu" => index == 0 || index == bottom,
        "F.Cu" => index == 0,
        "B.Cu" => index == bottom,
        _ => index > 0 && index < bottom && inner_index(name) == Some(index),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_names_reach_the_right_copper_and_turn_over() {
        let on = |name: &str, count: u8| -> Vec<u8> {
            (0..count)
                .filter(|i| names_layer(name, *i, count))
                .collect()
        };
        assert_eq!(on("*.Cu", 4), [0, 1, 2, 3]);
        assert_eq!(on("F&B.Cu", 4), [0, 3]);
        assert_eq!(on("B.Cu", 4), [3]);
        assert_eq!(on("In1.Cu", 4), [1]);
        assert_eq!(on("In1.Cu", 2), Vec::<u8>::new());
        assert_eq!(on("F.Mask", 4), Vec::<u8>::new());
        assert_eq!(turned_layer("F.Cu", 4), "B.Cu");
        assert_eq!(turned_layer("In1.Cu", 6), "In4.Cu");
        assert_eq!(turned_layer("In9.Cu", 6), "In9.Cu");
        assert_eq!(turned_layer("*.Cu", 6), "*.Cu");
    }

    #[test]
    fn board_corners_come_back_to_the_footprint() {
        for bottom in [false, true] {
            let authored = FootprintKeepout {
                layers: vec!["F.Cu".into()],
                outline: vec![
                    Point::new(1.0, 2.0),
                    Point::new(6.0, 2.0),
                    Point::new(6.0, 5.0),
                ],
                ..Default::default()
            };
            let footprint = Footprint {
                id: 1,
                component: 2,
                position: Point::new(30.0, 40.0),
                rotation: 90.0,
                locked: None,
                side: bottom.then_some(Layer::Back),
                pads: Vec::new(),
                preserved: Default::default(),
            };
            let mut back = FootprintKeepout {
                layers: footprint.keepout_layers(&authored, 2),
                outline: footprint.keepout_outline(&authored),
                ..Default::default()
            };
            keepout_to_footprint(&mut back, footprint.position, 90.0, bottom, 2);
            assert_eq!(back.layers, authored.layers);
            for (a, b) in back.outline.iter().zip(&authored.outline) {
                assert!(a.distance(*b) < 1e-9, "{a:?} {b:?}");
            }
        }
    }
}
