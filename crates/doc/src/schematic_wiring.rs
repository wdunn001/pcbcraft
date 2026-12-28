//! Whether drawn schematic wiring matches the netlist (#1079).
//!
//! # Rules
//! - Every drawn wire end sits on a connection point of its net on its page.
//! - Every pin on a net is visibly joined by a wire end, symbol, label, port or
//!   another pin on that net at the same spot.
//! - Pins on one net that the drawing connects only in separate islands are
//!   reported when [`schematic_wiring_breaks`] runs.
//!
//! # Dependencies
//! - crates/doc/src/schematic_connections.rs (`Drawing`)
//! - crates/rules/src/lib.rs (`erc` lists each break in Findings)
//!
//! # Do not
//! - Repair breaks here; `wire_follow.rs` and `wire_repair.rs` keep wiring sound.

use crate::schematic_connections::{
    ConnectionOwner, Drawing, SAME_SPOT, on_polyline, pin_spots, same_spot,
};
use crate::{Id, PinRef, Project};
use pcbcraft_geom::Point;
use std::collections::BTreeMap;

struct SpotIndex {
    spots: Vec<(Id, Point)>,
}

impl SpotIndex {
    fn new() -> Self {
        Self { spots: vec![] }
    }

    fn index(&mut self, page: Id, at: Point) -> usize {
        for (i, (p, q)) in self.spots.iter().enumerate() {
            if *p == page && same_spot(*q, at) {
                return i;
            }
        }
        self.spots.push((page, at));
        self.spots.len() - 1
    }
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, x: usize) -> usize {
        if self.parent[x] != x {
            self.parent[x] = self.find(self.parent[x]);
        }
        self.parent[x]
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[b] = a;
        }
    }
}

fn spot_grow(spots: &mut SpotIndex, uf: &mut UnionFind, page: Id, at: Point) -> usize {
    let n = spots.spots.len();
    let i = spots.index(page, at);
    if i == n {
        uf.parent.push(i);
    }
    i
}

struct WireUnion<'a> {
    project: &'a Project,
    drawing: &'a Drawing<'a>,
    spots: &'a mut SpotIndex,
    uf: &'a mut UnionFind,
}

impl<'a> WireUnion<'a> {
    fn union_at_vertex(&mut self, net: Id, page: Id, at: Point, i: usize) {
        for (wj, other) in self.project.drawn_wires.iter().enumerate() {
            if other.net != Some(net) || self.drawing.wire_page(wj) != page {
                continue;
            }
            for r in &other.points {
                if same_spot(at, *r) {
                    let j = spot_grow(self.spots, self.uf, page, *r);
                    self.uf.union(i, j);
                }
            }
        }
        for label in &self.project.labels {
            if label.kind != "junction" || label.net != net {
                continue;
            }
            let jpage = self.project.schematic_label_page(label);
            if jpage == page && same_spot(label.position, at) {
                let j = spot_grow(self.spots, self.uf, page, label.position);
                self.uf.union(i, j);
            }
        }
    }

    /// Join a label or port spot to every wire segment of its net that runs through it.
    fn union_at_logical(&mut self, net: Id, page: Id, at: Point, i: usize) {
        self.union_at_vertex(net, page, at, i);
        for (wj, other) in self.project.drawn_wires.iter().enumerate() {
            if other.net != Some(net) || self.drawing.wire_page(wj) != page {
                continue;
            }
            if on_polyline(at, &other.points, SAME_SPOT) {
                for r in &other.points {
                    let j = spot_grow(self.spots, self.uf, page, *r);
                    self.uf.union(i, j);
                }
            }
        }
    }
}

fn union_pin_pair_spots(
    project: &Project,
    spots: &mut SpotIndex,
    uf: &mut UnionFind,
    from: &PinRef,
    to: &PinRef,
) {
    let Some(fc) = project.components.iter().find(|c| c.id == from.component) else {
        return;
    };
    let Some(tc) = project.components.iter().find(|c| c.id == to.component) else {
        return;
    };
    let Some(fp) = fc.pins.iter().find(|p| p.number == from.pin) else {
        return;
    };
    let Some(tp) = tc.pins.iter().find(|p| p.number == to.pin) else {
        return;
    };
    let mut indices = vec![];
    for (_, at) in pin_spots(fc, fp) {
        indices.push(spot_grow(spots, uf, fc.sheet, at));
    }
    for (_, at) in pin_spots(tc, tp) {
        indices.push(spot_grow(spots, uf, tc.sheet, at));
    }
    let Some(&head) = indices.first() else {
        return;
    };
    for &i in &indices[1..] {
        uf.union(head, i);
    }
}

fn union_bus_member_taps(
    project: &Project,
    drawing: &Drawing,
    spots: &mut SpotIndex,
    uf: &mut UnionFind,
    net: Id,
) {
    for &bus_idx in drawing.bus_wire_indices() {
        let bus_wire = &project.drawn_wires[bus_idx];
        if !drawing.net_on_bus_wire(bus_wire, net) {
            continue;
        }
        let page = drawing.wire_page(bus_idx);
        let mut taps = vec![];
        for (wi, stub) in project.drawn_wires.iter().enumerate() {
            if stub.net != Some(net) || drawing.wire_page(wi) != page {
                continue;
            }
            let Some(tap) = stub.points.first() else {
                continue;
            };
            if on_polyline(*tap, &bus_wire.points, SAME_SPOT) {
                taps.push(spot_grow(spots, uf, page, *tap));
            }
        }
        let Some(&head) = taps.first() else {
            continue;
        };
        for &t in &taps[1..] {
            uf.union(head, t);
        }
    }
}

fn net_drawn_split_breaks(project: &Project, drawing: &Drawing<'_>) -> Vec<SchematicWiringBreak> {
    let mut out = vec![];
    for net in &project.nets {
        let mut spots = SpotIndex::new();
        let mut uf = UnionFind::new(0);
        for (wi, wire) in project.drawn_wires.iter().enumerate() {
            if wire.net != Some(net.id) {
                continue;
            }
            let page = drawing.wire_page(wi);
            let indices: Vec<usize> = wire
                .points
                .iter()
                .map(|q| spot_grow(&mut spots, &mut uf, page, *q))
                .collect();
            for pair in indices.windows(2) {
                uf.union(pair[0], pair[1]);
            }
        }
        let mut vertices: Vec<(Id, Point, usize)> = vec![];
        for (wi, wire) in project.drawn_wires.iter().enumerate() {
            if wire.net != Some(net.id) {
                continue;
            }
            let page = drawing.wire_page(wi);
            for q in &wire.points {
                let i = spot_grow(&mut spots, &mut uf, page, *q);
                vertices.push((page, *q, i));
            }
        }
        {
            let mut join = WireUnion {
                project,
                drawing,
                spots: &mut spots,
                uf: &mut uf,
            };
            for (page, q, i) in vertices {
                join.union_at_vertex(net.id, page, q, i);
            }
        }
        let mut logical: Vec<usize> = vec![];
        let mut connection_joins: Vec<(Id, Point, usize, bool)> = vec![];
        for cp in drawing.connection_points() {
            if cp.net != Some(net.id) {
                continue;
            }
            let ci = spot_grow(&mut spots, &mut uf, cp.page, cp.at);
            let is_logical = matches!(
                cp.owner,
                ConnectionOwner::Label(_) | ConnectionOwner::Port(_)
            );
            if is_logical {
                logical.push(ci);
            }
            connection_joins.push((cp.page, cp.at, ci, is_logical));
        }
        {
            let mut join = WireUnion {
                project,
                drawing,
                spots: &mut spots,
                uf: &mut uf,
            };
            for (page, at, ci, is_logical) in connection_joins {
                if is_logical {
                    join.union_at_logical(net.id, page, at, ci);
                } else {
                    join.union_at_vertex(net.id, page, at, ci);
                }
            }
        }
        if logical.len() > 1 {
            let head = logical[0];
            for rest in &logical[1..] {
                uf.union(head, *rest);
            }
        }
        for w in &project.wires {
            if w.net == net.id {
                union_pin_pair_spots(project, &mut spots, &mut uf, &w.from, &w.to);
            }
        }
        union_bus_member_taps(project, drawing, &mut spots, &mut uf, net.id);
        if spots.spots.is_empty() {
            continue;
        }
        let mut pin_roots: BTreeMap<usize, BTreeMap<Id, ()>> = BTreeMap::new();
        let mut joined = 0usize;
        for c in &project.components {
            for pin in &c.pins {
                if pin.net != Some(net.id) || pin_flagged_no_connect(project, c.id, &pin.number) {
                    continue;
                }
                let pin_spots = pin_spots(c, pin);
                let spot_indices: Vec<usize> = pin_spots
                    .iter()
                    .map(|(_, at)| spot_grow(&mut spots, &mut uf, c.sheet, *at))
                    .collect();
                let Some(&head) = spot_indices.first() else {
                    continue;
                };
                for &i in &spot_indices[1..] {
                    uf.union(head, i);
                }
                let on_drawing = pin_spots
                    .iter()
                    .any(|(_, at)| drawing.pin_joined(c.sheet, net.id, *at, c.id, &pin.number));
                if on_drawing {
                    joined += 1;
                    let root = uf.find(head);
                    pin_roots.entry(root).or_default().insert(c.id, ());
                }
            }
        }
        if joined < 2 || pin_roots.len() < 2 {
            continue;
        }
        let mut parts: Vec<String> = pin_roots
            .values()
            .map(|ids| {
                ids.keys()
                    .map(|id| {
                        project
                            .components
                            .iter()
                            .find(|c| c.id == *id)
                            .map(|c| c.reference.as_str())
                            .unwrap_or("?")
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .collect();
        parts.sort();
        out.push(SchematicWiringBreak {
            code: "net_drawn_split",
            message: format!(
                "{} schematic shows separate wiring groups ({}) that do not connect",
                net.name,
                parts.join(" | ")
            ),
            objects: vec![net.id],
            hint: Some(
                "Draw one continuous wire or label between the groups, or split the net.".into(),
            ),
        });
    }
    out
}

/// One schematic drawing versus netlist mismatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchematicWiringBreak {
    /// Rule code, for example `wire_loose_end`.
    pub code: &'static str,
    /// Plain sentence for the user.
    pub message: String,
    /// Schematic object ids involved in the break.
    pub objects: Vec<Id>,
    /// Optional fix hint shown in the UI.
    pub hint: Option<String>,
}

fn net_name(p: &Project, net: Id) -> String {
    p.nets
        .iter()
        .find(|n| n.id == net)
        .map(|n| n.name.clone())
        .unwrap_or_else(|| format!("net {net}"))
}

fn pin_flagged_no_connect(p: &Project, component: Id, pin: &str) -> bool {
    p.no_connects
        .iter()
        .any(|f| f.pin.component == component && f.pin.pin == pin)
}

/// The words naming the pin of `net` closest to `at` on `page`.
fn nearest_pin(p: &Project, page: Id, net: Id, at: Point) -> Option<String> {
    p.components
        .iter()
        .filter(|c| c.sheet == page)
        .flat_map(|c| c.pins.iter().map(move |pin| (c, pin)))
        .filter(|(_, pin)| pin.net == Some(net))
        .filter_map(|(c, pin)| {
            let spot = c.pin_world_position(&pin.number, Some(pin.unit))?;
            Some((spot.distance(at), c, pin))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c, pin)| format!("{} pin {}", c.reference, pin.number))
}

/// Every break of the schematic wiring rules in `project`.
pub fn schematic_wiring_breaks(project: &Project) -> Vec<SchematicWiringBreak> {
    let mut out = vec![];
    let loose = !project.rule_disabled("wire_loose_end");
    let unjoined = !project.rule_disabled("pin_not_joined");
    let split = !project.rule_disabled("net_drawn_split");
    if !loose && !unjoined && !split {
        return out;
    }
    let drawing = Drawing::new(project);
    if loose {
        for (index, wire) in project.drawn_wires.iter().enumerate() {
            // A wire with no net is plain drawing and connects nothing.
            let Some(net) = wire.net else {
                continue;
            };
            let page = drawing.wire_page(index);
            for end in [wire.points.first(), wire.points.last()]
                .into_iter()
                .flatten()
            {
                if drawing.held(page, net, *end, wire.id, true, &[]) {
                    continue;
                }
                let near = nearest_pin(project, page, net, *end)
                    .map(|pin| format!(" near {pin}"))
                    .unwrap_or_default();
                out.push(SchematicWiringBreak {
                    code: "wire_loose_end",
                    message: format!(
                        "A {} wire ends in empty space{near}",
                        net_name(project, net)
                    ),
                    objects: vec![wire.id],
                    hint: Some(
                        "Move the wire end onto the pin or symbol, or redraw the connection."
                            .into(),
                    ),
                });
            }
        }
    }
    if unjoined {
        for c in &project.components {
            for pin in &c.pins {
                let Some(net) = pin.net else {
                    continue;
                };
                if pin_flagged_no_connect(project, c.id, &pin.number) {
                    continue;
                }
                let spots = pin_spots(c, pin);
                if spots.is_empty()
                    || spots
                        .iter()
                        .any(|(_, at)| drawing.pin_joined(c.sheet, net, *at, c.id, &pin.number))
                {
                    continue;
                }
                out.push(SchematicWiringBreak {
                    code: "pin_not_joined",
                    message: format!(
                        "{} pin {} on {} has no wire or symbol joining it on the schematic",
                        c.reference,
                        pin.number,
                        net_name(project, net)
                    ),
                    objects: vec![c.id],
                    hint: Some(
                        "Draw a wire to the pin, or place a power symbol or label on it.".into(),
                    ),
                });
            }
        }
    }
    if split {
        out.extend(net_drawn_split_breaks(project, &drawing));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Component, DrawnWire, Label, Net, Pin, PinRef, Wire};
    use pcbcraft_geom::Point;

    fn wire_endpoints(project: &Project, id: Id) -> Option<(Point, Point)> {
        let wire = project.drawn_wires.iter().find(|w| w.id == id)?;
        Some((*wire.points.first()?, *wire.points.last()?))
    }

    fn resistor(id: Id, reference: &str, x: f64, y: f64, nets: [Option<Id>; 2]) -> Component {
        Component {
            id,
            reference: reference.into(),
            kind: "resistor".into(),
            position: Point::new(x, y),
            pins: vec![
                Pin {
                    number: "1".into(),
                    net: nets[0],
                    offset: Point::new(-5.08, 0.0),
                    unit: 1,
                    ..Default::default()
                },
                Pin {
                    number: "2".into(),
                    net: nets[1],
                    offset: Point::new(5.08, 0.0),
                    unit: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn a_loose_wire_end_and_an_unjoined_pin_are_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "3V3".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 11,
            name: "GND".into(),
            ..Default::default()
        });
        p.components
            .push(resistor(1, "R1", 26.58, 1.0, [Some(10), Some(11)]));
        p.labels.push(Label {
            id: 2,
            kind: "power".into(),
            net: 10,
            position: Point::new(-4.5, -4.0),
            rotation: 0.0,
            text: String::new(),
            style: String::new(),
        });
        p.labels.push(Label {
            id: 3,
            kind: "power".into(),
            net: 11,
            position: Point::new(61.0, -5.5),
            rotation: 0.0,
            text: String::new(),
            style: "ground".into(),
        });
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![
                Point::new(22.0, 0.5),
                Point::new(-4.5, 0.5),
                Point::new(-4.5, 4.5),
            ],
        });
        p.drawn_wires.push(DrawnWire {
            id: 21,
            net: Some(11),
            points: vec![
                Point::new(32.0, -8.0),
                Point::new(61.0, -8.0),
                Point::new(61.0, -5.5),
            ],
        });
        p.validate()?;
        assert_eq!(
            wire_endpoints(&p, 20),
            Some((Point::new(22.0, 0.5), Point::new(-4.5, 4.5)))
        );
        let breaks = schematic_wiring_breaks(&p);
        assert!(
            breaks
                .iter()
                .any(|b| b.code == "wire_loose_end" && b.objects == vec![20]),
            "3V3 wire start is loose: {breaks:?}"
        );
        assert!(
            breaks.iter().any(|b| b.code == "pin_not_joined"),
            "R1 pins are not visibly joined: {breaks:?}"
        );
        Ok(())
    }

    #[test]
    fn a_wire_with_a_symbol_on_one_end_and_open_on_the_other_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "GND".into(),
            ..Default::default()
        });
        let sym = Point::new(0.0, 0.0);
        let open = Point::new(15.0, 0.0);
        p.labels.push(Label {
            id: 2,
            kind: "power".into(),
            net: 10,
            position: sym,
            rotation: 0.0,
            text: String::new(),
            style: "ground".into(),
        });
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![sym, open],
        });
        p.validate()?;
        let breaks = schematic_wiring_breaks(&p);
        assert!(
            breaks
                .iter()
                .any(|b| b.code == "wire_loose_end" && b.objects == vec![20]),
            "a symbol on one end must not hide a loose end on the other: {breaks:?}"
        );
        Ok(())
    }

    #[test]
    fn a_junction_dot_on_a_loose_wire_end_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "SIG".into(),
            ..Default::default()
        });
        let loose = Point::new(40.0, 0.0);
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![Point::new(10.0, 0.0), loose],
        });
        p.labels.push(Label {
            id: 2,
            kind: "junction".into(),
            net: 10,
            position: loose,
            rotation: 0.0,
            text: String::new(),
            style: String::new(),
        });
        p.validate()?;
        let breaks = schematic_wiring_breaks(&p);
        assert!(
            breaks
                .iter()
                .any(|b| b.code == "wire_loose_end" && b.objects == vec![20]),
            "a dot alone does not hold a loose end: {breaks:?}"
        );
        Ok(())
    }

    #[test]
    fn a_wire_on_a_disconnected_pin_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "SIG".into(),
            ..Default::default()
        });
        let pin = Point::new(21.5, 1.0);
        p.components
            .push(resistor(1, "R1", 26.58, 1.0, [None, None]));
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![Point::new(10.0, 1.0), pin],
        });
        p.validate()?;
        let breaks = schematic_wiring_breaks(&p);
        assert!(
            breaks
                .iter()
                .any(|b| b.code == "wire_loose_end" && b.objects == vec![20]),
            "netted wire on a pin with no net: {breaks:?}"
        );
        Ok(())
    }

    #[test]
    fn a_square_wire_to_pin_and_symbol_passes() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "3V3".into(),
            ..Default::default()
        });
        let pin = Point::new(21.5, 1.0);
        let sym = Point::new(-4.5, 4.5);
        p.components
            .push(resistor(1, "R1", 26.58, 1.0, [Some(10), None]));
        p.labels.push(Label {
            id: 2,
            kind: "power".into(),
            net: 10,
            position: sym,
            rotation: 0.0,
            text: String::new(),
            style: String::new(),
        });
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![pin, Point::new(sym.x, pin.y), sym],
        });
        p.validate()?;
        assert_eq!(
            wire_endpoints(&p, 20),
            Some((pin, sym)),
            "wire ends on pin and symbol"
        );
        assert!(
            schematic_wiring_breaks(&p).is_empty(),
            "joined pin and symbol: {:?}",
            schematic_wiring_breaks(&p)
        );
        Ok(())
    }

    #[test]
    fn two_drawn_islands_on_one_net_are_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "SIG".into(),
            ..Default::default()
        });
        p.components
            .push(resistor(1, "R1", 0.0, 0.0, [Some(10), None]));
        p.components
            .push(resistor(2, "R2", 30.0, 0.0, [Some(10), None]));
        p.components
            .push(resistor(3, "R3", 0.0, 30.0, [Some(10), None]));
        p.components
            .push(resistor(4, "R4", 30.0, 30.0, [Some(10), None]));
        let r1 = Point::new(-5.08, 0.0);
        let r2 = Point::new(24.92, 0.0);
        let r3 = Point::new(-5.08, 30.0);
        let r4 = Point::new(24.92, 30.0);
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![r1, Point::new((r1.x + r2.x) / 2.0, r1.y), r2],
        });
        p.drawn_wires.push(DrawnWire {
            id: 21,
            net: Some(10),
            points: vec![r3, Point::new((r3.x + r4.x) / 2.0, r3.y), r4],
        });
        p.validate()?;
        let breaks = schematic_wiring_breaks(&p);
        assert!(
            breaks.iter().any(|b| b.code == "net_drawn_split"),
            "two separate wires on one net should split the drawing: {breaks:?}"
        );
        Ok(())
    }

    #[test]
    fn separate_power_symbol_stubs_on_one_net_are_not_split() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "GND".into(),
            ..Default::default()
        });
        let sym1 = Point::new(-4.5, 4.5);
        let sym2 = Point::new(35.5, 4.5);
        p.components
            .push(resistor(1, "R1", 0.0, 0.0, [Some(10), None]));
        p.components
            .push(resistor(2, "R2", 40.0, 0.0, [Some(10), None]));
        let r1 = Point::new(-5.08, 0.0);
        let r2 = Point::new(34.92, 0.0);
        p.labels.push(Label {
            id: 3,
            kind: "power".into(),
            net: 10,
            position: sym1,
            rotation: 0.0,
            text: String::new(),
            style: "ground".into(),
        });
        p.labels.push(Label {
            id: 4,
            kind: "power".into(),
            net: 10,
            position: sym2,
            rotation: 0.0,
            text: String::new(),
            style: "ground".into(),
        });
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![r1, Point::new(sym1.x, r1.y), sym1],
        });
        p.drawn_wires.push(DrawnWire {
            id: 21,
            net: Some(10),
            points: vec![r2, Point::new(sym2.x, r2.y), sym2],
        });
        p.validate()?;
        assert!(
            schematic_wiring_breaks(&p)
                .iter()
                .all(|b| b.code != "net_drawn_split"),
            "power symbols join the net: {:?}",
            schematic_wiring_breaks(&p)
        );
        Ok(())
    }

    #[test]
    fn a_net_label_mid_wire_joins_pins_on_that_wire() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "SIG".into(),
            ..Default::default()
        });
        let mid = Point::new(12.5, 0.0);
        p.components
            .push(resistor(1, "R1", 0.0, 0.0, [Some(10), None]));
        p.components
            .push(resistor(2, "R2", 25.0, 0.0, [Some(10), None]));
        p.components
            .push(resistor(3, "R3", 0.0, 30.0, [Some(10), None]));
        let r1 = Point::new(-5.08, 0.0);
        let r2 = Point::new(19.92, 0.0);
        let r3 = Point::new(-5.08, 30.0);
        let stub = Point::new(10.0, 30.0);
        p.labels.push(Label {
            id: 5,
            kind: "label".into(),
            net: 10,
            position: mid,
            rotation: 0.0,
            text: "SIG".into(),
            style: String::new(),
        });
        p.labels.push(Label {
            id: 6,
            kind: "label".into(),
            net: 10,
            position: stub,
            rotation: 0.0,
            text: "SIG".into(),
            style: String::new(),
        });
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![r1, r2],
        });
        p.drawn_wires.push(DrawnWire {
            id: 21,
            net: Some(10),
            points: vec![r3, stub],
        });
        p.validate()?;
        assert!(
            schematic_wiring_breaks(&p)
                .iter()
                .all(|b| b.code != "net_drawn_split"),
            "mid-wire and stub labels should join one net: {:?}",
            schematic_wiring_breaks(&p)
        );
        Ok(())
    }

    #[test]
    fn separate_net_labels_on_one_net_are_not_split() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "I2C_SCL".into(),
            ..Default::default()
        });
        let lbl1 = Point::new(12.0, 6.0);
        let lbl2 = Point::new(52.0, 6.0);
        p.components
            .push(resistor(1, "R1", 0.0, 0.0, [Some(10), None]));
        p.components
            .push(resistor(2, "R2", 40.0, 0.0, [Some(10), None]));
        let r1 = Point::new(-5.08, 0.0);
        let r2 = Point::new(34.92, 0.0);
        p.labels.push(Label {
            id: 3,
            kind: "global".into(),
            net: 10,
            position: lbl1,
            rotation: 0.0,
            text: "I2C_SCL".into(),
            style: String::new(),
        });
        p.labels.push(Label {
            id: 4,
            kind: "global".into(),
            net: 10,
            position: lbl2,
            rotation: 0.0,
            text: "I2C_SCL".into(),
            style: String::new(),
        });
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![r1, Point::new(lbl1.x, r1.y), lbl1],
        });
        p.drawn_wires.push(DrawnWire {
            id: 21,
            net: Some(10),
            points: vec![r2, Point::new(lbl2.x, r2.y), lbl2],
        });
        p.validate()?;
        assert!(
            schematic_wiring_breaks(&p)
                .iter()
                .all(|b| b.code != "net_drawn_split"),
            "net labels join the net: {:?}",
            schematic_wiring_breaks(&p)
        );
        Ok(())
    }

    #[test]
    fn a_pin_to_pin_wire_record_is_not_reported_as_split() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 10,
            name: "SIG".into(),
            ..Default::default()
        });
        p.components
            .push(resistor(1, "R1", 0.0, 0.0, [Some(10), None]));
        p.components
            .push(resistor(2, "R2", 25.0, 0.0, [Some(10), None]));
        p.wires.push(Wire {
            id: 30,
            net: 10,
            from: PinRef {
                component: 1,
                pin: "1".into(),
                unit: None,
            },
            to: PinRef {
                component: 2,
                pin: "1".into(),
                unit: None,
            },
        });
        p.validate()?;
        assert!(
            schematic_wiring_breaks(&p)
                .iter()
                .all(|b| b.code != "net_drawn_split"),
            "pin-to-pin records join the net for split checks: {:?}",
            schematic_wiring_breaks(&p)
        );
        Ok(())
    }

    #[test]
    fn ports_on_two_pages_for_one_net_are_not_split() -> Result<(), String> {
        use crate::{Port, Sheet};
        let mut p = Project::default();
        p.sheets.push(Sheet {
            id: 1,
            name: "Page Two".into(),
            parent: Some(0),
            entry: None,
            interchange_uuid: None,
        });
        p.nets.push(Net {
            id: 10,
            name: "SIG".into(),
            ..Default::default()
        });
        let mut c1 = resistor(1, "R1", 0.0, 0.0, [Some(10), None]);
        c1.sheet = 0;
        let mut c2 = resistor(2, "R2", 80.0, 0.0, [Some(10), None]);
        c2.sheet = 1;
        p.components.push(c1);
        p.components.push(c2);
        let p0 = Point::new(20.0, 0.0);
        let p1 = Point::new(100.0, 0.0);
        p.ports.push(Port {
            id: 5,
            name: "SIG_IN".into(),
            net: 10,
            sheet: 0,
            position: p0,
            direction: "bidirectional".into(),
            interchange_uuid: None,
        });
        p.ports.push(Port {
            id: 6,
            name: "SIG_OUT".into(),
            net: 10,
            sheet: 1,
            position: p1,
            direction: "bidirectional".into(),
            interchange_uuid: None,
        });
        let r1 = Point::new(-5.08, 0.0);
        let r2 = Point::new(74.92, 0.0);
        p.drawn_wires.push(DrawnWire {
            id: 20,
            net: Some(10),
            points: vec![r1, Point::new(p0.x, r1.y), p0],
        });
        p.drawn_wires.push(DrawnWire {
            id: 21,
            net: Some(10),
            points: vec![r2, Point::new(p1.x, r2.y), p1],
        });
        p.schematic_pages.insert(21, 1);
        p.validate()?;
        assert!(
            schematic_wiring_breaks(&p)
                .iter()
                .all(|b| b.code != "net_drawn_split"),
            "hierarchy ports join the net: {:?}",
            schematic_wiring_breaks(&p)
        );
        Ok(())
    }
}
