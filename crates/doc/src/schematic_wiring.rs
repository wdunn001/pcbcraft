//! Whether drawn schematic wiring matches the netlist (#1079).
//!
//! # Rules
//! - Every drawn wire end sits on a connection point of its net on its page.
//! - Every pin on a net is visibly joined by a wire end, symbol, label, port or
//!   another pin on that net at the same spot.
//!
//! # Dependencies
//! - crates/doc/src/schematic_connections.rs (`Drawing`)
//! - crates/rules/src/lib.rs (`erc` lists each break in Findings)
//!
//! # Do not
//! - Repair breaks here; `wire_follow.rs` and `wire_repair.rs` keep wiring sound.

use crate::schematic_connections::{Drawing, pin_spots};
use crate::{Id, Project};
use pcbcraft_geom::Point;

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
    if !loose && !unjoined {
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
                if drawing.held(page, net, *end, wire.id, true) {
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
    if !unjoined {
        return out;
    }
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Component, DrawnWire, Label, Net, Pin};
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
}
