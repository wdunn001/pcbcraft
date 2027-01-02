//! Every keepout on a board in one form: the areas drawn on the board, the areas bound
//! to a part, and the areas a placed footprint carries.
//!
//! # Rules
//! - Shapes are computed on demand from the placed part, so they move, turn and flip with it.
//! - Pour, design rules, board export and the canvas read this list; none of them reads
//!   `rule_areas` for copper on its own.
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
    fn place_polygon(
        &self,
        outline: &[Point],
        arcs: &[Option<Point>],
    ) -> (Vec<Point>, Vec<Option<Point>>) {
        let bottom = self.board_side() == Layer::Back;
        let place_pt = |p: Point| self.place(if bottom { Point::new(-p.x, p.y) } else { p });
        let out_pts = outline.iter().copied().map(place_pt).collect();
        let out_arcs = arcs.iter().map(|m| m.map(place_pt)).collect();
        (out_pts, out_arcs)
    }

    fn turned_layers(&self, layers: &[String], copper_count: u8) -> Vec<String> {
        if self.board_side() == Layer::Front {
            return layers.to_vec();
        }
        layers
            .iter()
            .map(|l| turned_layer(l, copper_count))
            .collect()
    }

    /// Board-space corners and optional arc midpoints of a footprint keepout area.
    pub fn keepout_geometry(&self, area: &FootprintKeepout) -> (Vec<Point>, Vec<Option<Point>>) {
        self.place_polygon(&area.outline, &area.arcs)
    }

    /// Board corners of a keepout area this part's footprint carries, with any
    /// curved edges flattened into a polygon.
    ///
    /// # Rules
    /// - Footprints are authored on the top; on the bottom x turns over first, as for pads.
    pub fn keepout_outline(&self, area: &FootprintKeepout) -> Vec<Point> {
        let (outline, arcs) = self.keepout_geometry(area);
        if arcs.is_empty() {
            outline
        } else {
            crate::flatten_outline(&outline, &arcs, crate::VALIDATION_CHORD_ERROR)
        }
    }

    /// Layer names of a keepout area as placed: turned over when the part is on the bottom.
    pub fn keepout_layers(&self, area: &FootprintKeepout, copper_count: u8) -> Vec<String> {
        self.turned_layers(&area.layers, copper_count)
    }

    /// Board-space corners and optional arc midpoints of a footprint copper zone.
    pub fn zone_geometry(&self, zone: &FootprintCopperZone) -> (Vec<Point>, Vec<Option<Point>>) {
        self.place_polygon(&zone.outline, &zone.arcs)
    }

    /// Layer names of a footprint copper zone as placed: turned over when the part is on the bottom.
    pub fn zone_layers(&self, zone: &FootprintCopperZone, copper_count: u8) -> Vec<String> {
        self.turned_layers(&zone.layers, copper_count)
    }
}

fn polygon_to_footprint(
    outline: &mut [Point],
    arcs: &mut [Option<Point>],
    layers: &mut [String],
    position: Point,
    rotation: f64,
    bottom: bool,
    copper_count: u8,
) {
    let to_local = |p: Point| {
        let turned = Point::new(p.x - position.x, p.y - position.y).rotate(-rotation);
        let x = if bottom { -turned.x } else { turned.x };
        Point::new(x, -turned.y)
    };
    for corner in outline {
        *corner = to_local(*corner);
    }
    for mid in arcs.iter_mut().flatten() {
        *mid = to_local(*mid);
    }
    if bottom {
        for layer in layers {
            *layer = turned_layer(layer, copper_count);
        }
    }
}

/// A keepout read in board space brought back to how the footprint is authored; the inverse
/// of [`Footprint::keepout_geometry`] and [`Footprint::keepout_layers`].
pub fn keepout_to_footprint(
    area: &mut FootprintKeepout,
    position: Point,
    rotation: f64,
    bottom: bool,
    copper_count: u8,
) {
    polygon_to_footprint(
        &mut area.outline,
        &mut area.arcs,
        &mut area.layers,
        position,
        rotation,
        bottom,
        copper_count,
    );
}

/// A footprint copper zone read in board space brought back to how the footprint is authored;
/// the inverse of [`Footprint::zone_geometry`] and [`Footprint::zone_layers`].
pub fn copper_zone_to_footprint(
    zone: &mut FootprintCopperZone,
    position: Point,
    rotation: f64,
    bottom: bool,
    copper_count: u8,
) {
    polygon_to_footprint(
        &mut zone.outline,
        &mut zone.arcs,
        &mut zone.layers,
        position,
        rotation,
        bottom,
        copper_count,
    );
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

    #[test]
    fn curved_keepout_and_copper_zone_round_trip_to_footprint_space() {
        for bottom in [false, true] {
            let authored_ko = FootprintKeepout {
                layers: vec!["F.Cu".into()],
                outline: vec![
                    Point::new(-6.0, -7.0),
                    Point::new(6.0, -7.0),
                    Point::new(6.0, -11.0),
                    Point::new(-6.0, -11.0),
                ],
                arcs: vec![None, None, Some(Point::new(0.0, -14.0)), None],
                ..Default::default()
            };
            let authored_zone = FootprintCopperZone {
                name: "shield".into(),
                layers: vec!["F.Cu".into()],
                outline: vec![
                    Point::new(-3.0, -1.0),
                    Point::new(3.0, -1.0),
                    Point::new(3.0, 2.0),
                    Point::new(-3.0, 2.0),
                ],
                arcs: vec![None, Some(Point::new(4.0, 0.5)), None, None],
                filled: true,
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
            assert!(
                footprint.keepout_outline(&authored_ko).len() > 4,
                "curved keepout outline flattens into chord vertices"
            );
            let (ko_outline, ko_arcs) = footprint.keepout_geometry(&authored_ko);
            let mut back_ko = FootprintKeepout {
                layers: footprint.keepout_layers(&authored_ko, 2),
                outline: ko_outline,
                arcs: ko_arcs,
                ..Default::default()
            };
            keepout_to_footprint(&mut back_ko, footprint.position, 90.0, bottom, 2);
            assert_eq!(back_ko.layers, authored_ko.layers);
            for (a, b) in back_ko.outline.iter().zip(&authored_ko.outline) {
                assert!(a.distance(*b) < 1e-9, "{a:?} {b:?}");
            }
            for (a, b) in back_ko.arcs.iter().zip(&authored_ko.arcs) {
                match (a, b) {
                    (Some(p), Some(q)) => assert!(p.distance(*q) < 1e-9, "{p:?} {q:?}"),
                    _ => assert_eq!(a, b),
                }
            }

            let (z_outline, z_arcs) = footprint.zone_geometry(&authored_zone);
            let mut back_zone = FootprintCopperZone {
                layers: footprint.zone_layers(&authored_zone, 2),
                outline: z_outline,
                arcs: z_arcs,
                ..authored_zone.clone()
            };
            copper_zone_to_footprint(&mut back_zone, footprint.position, 90.0, bottom, 2);
            assert_eq!(back_zone.layers, authored_zone.layers);
            for (a, b) in back_zone.outline.iter().zip(&authored_zone.outline) {
                assert!(a.distance(*b) < 1e-9, "{a:?} {b:?}");
            }
            for (a, b) in back_zone.arcs.iter().zip(&authored_zone.arcs) {
                match (a, b) {
                    (Some(p), Some(q)) => assert!(p.distance(*q) < 1e-9, "{p:?} {q:?}"),
                    _ => assert_eq!(a, b),
                }
            }
        }
    }
}
