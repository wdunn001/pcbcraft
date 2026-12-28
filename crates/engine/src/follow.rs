//! Running the commands of one edit and settling the schematic wiring after them.
//!
//! # Rules
//! - A run of move commands is one move: the wiring follows once, after the last.
//! - A wire or label added with a `sheet` parameter is recorded on that page.
//! - A command that replaces or imports a design is not followed; ids may be
//!   reused there.
//!
//! # Dependencies
//! - crates/doc/src/wire_follow.rs (`Project::follow_moved_pins`)
//! - crates/engine/src/lib.rs (`run`, `Session::batch`)
//! - crates/engine/src/dry_run.rs (previews through the same pass)
//!
//! # Do not
//! - Run edits through `run` in a loop elsewhere; wires would be left behind.

use super::{Command, Error, Id, Project, allocate, run, user_config};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::BTreeSet;

/// True for a command whose neighbours in a batch belong to the same move.
fn moves(command: &str) -> bool {
    matches!(
        command,
        "component.move"
            | "component.rotate"
            | "component.mirror"
            | "object.nudge"
            | "object.group_translate"
            | "object.snap"
            | "label.move"
            | "schematic.move_component"
            | "schematic.move_port"
            | "wire.move"
    )
}

fn drawn(p: &Project) -> BTreeSet<Id> {
    p.drawn_wires
        .iter()
        .map(|w| w.id)
        .chain(p.labels.iter().map(|l| l.id))
        .collect()
}

/// The page a command that draws something names for it.
fn named_page(p: &Project, command: &Command) -> Result<Option<Id>, Error> {
    let draws = matches!(
        command.command.as_str(),
        "wire.draw" | "wire.place" | "wire.draw_bus" | "label.place"
    );
    let Some(page) = command.params.get("sheet").and_then(Value::as_u64) else {
        return Ok(None);
    };
    if !draws || p.sheets.is_empty() {
        return Ok(None);
    }
    if page != 0 && !p.sheets.iter().any(|s| s.id == page) {
        return Err(Error::Invalid("the page does not exist".into()));
    }
    Ok(Some(page))
}

/// Run `commands` in order on `candidate`, which starts equal to `original`.
pub(super) fn apply(
    config: &user_config::UserConfig,
    original: &Project,
    candidate: &mut Project,
    next: &mut Id,
    commands: &[Command],
    revision: u64,
) -> Result<Vec<Value>, Error> {
    let mut results = vec![];
    // The design the wiring was last settled against.
    let mut base = Cow::Borrowed(original);
    for (at, command) in commands.iter().enumerate() {
        let page = named_page(candidate, command)?;
        let known = page.map(|_| drawn(candidate));
        let name = command.command.as_str();
        results.push(run(
            config,
            candidate,
            next,
            name,
            &command.params,
            revision,
            true,
        )?);
        if let Some((page, known)) = page.zip(known) {
            for id in drawn(candidate).difference(&known) {
                candidate.schematic_pages.insert(*id, page);
            }
        }
        candidate.prune_object_refs();
        let following = commands.get(at + 1).map(|c| c.command.as_str());
        if !(moves(name) && following.is_some_and(moves)) {
            if !name.starts_with("project.") && !name.contains("import") {
                candidate
                    .follow_moved_pins(&base, || allocate(next).map_err(|e| e.to_string()))
                    .map_err(Error::Invalid)?;
            }
            if following.is_some() {
                base = Cow::Owned(candidate.clone());
            }
        }
        candidate.validate()?;
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use crate::{Command, Error, Id, Session};
    use pcbcraft_doc::PinRef;
    use pcbcraft_geom::Point;
    use serde_json::{Value, json};

    fn missing() -> Error {
        Error::Invalid("missing".into())
    }

    fn run(s: &mut Session, id: &str, params: Value) -> Result<Value, Error> {
        Ok(s.execute(id, params, None)?["result"].clone())
    }

    fn id_of(v: &Value) -> Result<Id, Error> {
        v["id"].as_u64().ok_or_else(missing)
    }

    fn part(s: &mut Session, x: f64, y: f64, sheet: Id) -> Result<Id, Error> {
        let mut params = json!({"kind":"resistor","position":{"x":x,"y":y}});
        if sheet != 0 {
            params["sheet"] = json!(sheet);
        }
        id_of(&run(s, "component.add", params)?)
    }

    fn pin_of(id: Id, number: &str) -> PinRef {
        PinRef {
            component: id,
            pin: number.into(),
            unit: None,
        }
    }

    fn pin_at(s: &Session, id: Id, number: &str) -> Result<Point, Error> {
        s.project
            .pin_position(&pin_of(id, number))
            .ok_or_else(missing)
    }

    fn net_of(s: &Session, label: Id) -> Result<Id, Error> {
        s.project
            .labels
            .iter()
            .find(|l| l.id == label)
            .map(|l| l.net)
            .ok_or_else(missing)
    }

    fn port(s: &mut Session, name: &str, at: Point) -> Result<(Id, Id), Error> {
        let id = id_of(&run(
            s,
            "label.place",
            json!({"kind":"power","name":name,"position":at}),
        )?)?;
        Ok((id, net_of(s, id)?))
    }

    /// A resistor with pin 1 wired by a square run to a 3V3 symbol.
    fn wired(s: &mut Session) -> Result<(Id, Id, Point), Error> {
        let r = part(s, 20.0, 20.0, 0)?;
        let pin = pin_at(s, r, "1")?;
        let at = Point::new(pin.x - 10.0, pin.y - 10.0);
        let (_, net) = port(s, "3V3", at)?;
        let wire = id_of(&run(
            s,
            "wire.place",
            json!({"points":[pin, Point::new(at.x, pin.y), at],
                   "pins":[{"component":r,"pin":"1"}],"net":net}),
        )?)?;
        Ok((r, wire, at))
    }

    fn points(s: &Session, wire: Id) -> Result<Vec<Point>, Error> {
        s.project
            .drawn_wires
            .iter()
            .find(|w| w.id == wire)
            .map(|w| w.points.clone())
            .ok_or_else(missing)
    }

    fn square(points: &[Point]) -> bool {
        points
            .windows(2)
            .all(|s| (s[0].x - s[1].x).abs() < 1e-6 || (s[0].y - s[1].y).abs() < 1e-6)
    }

    fn joins(points: &[Point], a: Point, b: Point) -> bool {
        let ends = [points.first().copied(), points.last().copied()];
        [a, b].iter().all(|q| {
            ends.iter()
                .any(|e| e.is_some_and(|e| e.distance(*q) < 0.05))
        })
    }

    #[test]
    fn every_way_of_moving_a_part_keeps_its_wire_on_the_pin() -> Result<(), Error> {
        for command in [
            "component.move",
            "component.rotate",
            "component.mirror",
            "object.nudge",
            "object.group_translate",
            "align.distribute",
            "object.snap",
        ] {
            let mut s = Session::default();
            let (r, wire, at) = wired(&mut s)?;
            let other = part(&mut s, 47.3, 61.2, 0)?;
            let params = match command {
                "component.move" => json!({"id":r,"position":{"x":33.0,"y":27.0}}),
                "component.rotate" => json!({"id":r,"degrees":90.0}),
                "component.mirror" => json!({"id":r,"axis":"horizontal"}),
                "object.nudge" => json!({"id":r,"dx":0.0,"dy":7.0}),
                "object.group_translate" => {
                    let group = run(&mut s, "object.group", json!({"members":[r, other]}))?;
                    json!({"id":id_of(&group)?,"delta":{"x":3.0,"y":4.0}})
                }
                "align.distribute" => json!({"ids":[r, other],"mode":"bottom"}),
                _ => json!({"ids":[r],"grid":7.0}),
            };
            let was = pin_at(&s, r, "1")?;
            run(&mut s, command, params)?;
            let pin = pin_at(&s, r, "1")?;
            assert_ne!(pin, was, "{command} should move the pin");
            let now = points(&s, wire)?;
            assert!(joins(&now, pin, at), "{command}: {now:?} {pin:?}");
            assert!(square(&now), "{command}: {now:?}");
            s.undo()?;
            assert!(joins(&points(&s, wire)?, was, at), "{command} undo");
        }
        Ok(())
    }

    #[test]
    fn a_symbol_or_pin_sitting_on_a_moved_pin_gets_a_wire() -> Result<(), Error> {
        for kind in ["power", "label", "pin"] {
            let mut s = Session::default();
            let r = part(&mut s, 20.0, 20.0, 0)?;
            let was = pin_at(&s, r, "1")?;
            let net = if kind == "pin" {
                // The second part's pin 2 lands on the first part's pin 1.
                let reach = pin_at(&s, r, "2")?.x - 20.0;
                let other = part(&mut s, was.x - reach, was.y, 0)?;
                assert_eq!(pin_at(&s, other, "2")?, was);
                let net = id_of(&run(&mut s, "net.create", json!({"name":"N"}))?)?;
                run(
                    &mut s,
                    "net.connect",
                    json!({"net":net,"pins":[pin_of(r, "1"), pin_of(other, "2")]}),
                )?;
                net
            } else {
                let id = id_of(&run(
                    &mut s,
                    "label.place",
                    json!({"kind":kind,"name":"3V3","position":was}),
                )?)?;
                let net = net_of(&s, id)?;
                run(
                    &mut s,
                    "net.connect",
                    json!({"net":net,"pins":[pin_of(r, "1")]}),
                )?;
                net
            };
            run(
                &mut s,
                "component.move",
                json!({"id":r,"position":{"x":31.0,"y":33.0}}),
            )?;
            let pin = pin_at(&s, r, "1")?;
            assert_eq!(s.project.drawn_wires.len(), 1, "{kind}");
            let w = &s.project.drawn_wires[0];
            assert_eq!(w.net, Some(net), "{kind}");
            assert!(joins(&w.points, pin, was) && square(&w.points), "{kind}");
            // Moving back onto the symbol takes the added wire away again.
            run(
                &mut s,
                "component.move",
                json!({"id":r,"position":{"x":20.0,"y":20.0}}),
            )?;
            assert!(s.project.drawn_wires.is_empty(), "{kind}");
        }
        Ok(())
    }

    #[test]
    fn moving_a_wired_part_leaves_an_anchor_on_its_pin_in_place() -> Result<(), Error> {
        for kind in ["power", "label", "port"] {
            let mut s = Session::default();
            let (r, wire, _) = wired(&mut s)?;
            let was = pin_at(&s, r, "1")?;
            let net = s
                .project
                .drawn_wires
                .iter()
                .find(|w| w.id == wire)
                .and_then(|w| w.net)
                .ok_or_else(missing)?;
            let anchor_id = match kind {
                "power" | "label" => id_of(&run(
                    &mut s,
                    "label.place",
                    json!({"kind":kind,"name":"3V3","position":was}),
                )?)?,
                _ => id_of(&run(
                    &mut s,
                    "schematic.place_port",
                    json!({"name":"3V3","net":net,"sheet":0,"position":was}),
                )?)?,
            };
            run(&mut s, "object.nudge", json!({"id":r,"dx":0.0,"dy":7.0}))?;
            let anchor_at = match kind {
                "port" => s
                    .project
                    .ports
                    .iter()
                    .find(|p| p.id == anchor_id)
                    .map(|p| p.position)
                    .ok_or_else(missing)?,
                _ => s
                    .project
                    .labels
                    .iter()
                    .find(|l| l.id == anchor_id)
                    .map(|l| l.position)
                    .ok_or_else(missing)?,
            };
            assert!(
                anchor_at.distance(was) < 0.05,
                "{kind}: anchor should stay on the spot the pin left, not follow the wire: {anchor_at:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_group_move_slides_the_wire_between_two_parts() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 40.0, 20.0, 0)?;
        let (from, to) = (pin_at(&s, a, "2")?, pin_at(&s, b, "1")?);
        let bend = Point::new(from.x, to.y);
        let wire = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[from, bend, to],
                   "pins":[pin_of(a, "2"), pin_of(b, "1")]}),
        )?)?;
        s.batch(
            &[a, b].map(|id| Command {
                command: "object.nudge".into(),
                params: json!({"id":id,"dx":5.0,"dy":3.0}),
            }),
            None,
        )?;
        let shifted: Vec<Point> = [from, bend, to]
            .iter()
            .map(|q| Point::new(q.x + 5.0, q.y + 3.0))
            .collect();
        assert_eq!(points(&s, wire)?, shifted);
        Ok(())
    }

    #[test]
    fn a_group_move_slides_a_z_shaped_wire_between_two_parts() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 40.0, 18.0, 0)?;
        let (from, to) = (pin_at(&s, a, "2")?, pin_at(&s, b, "1")?);
        let mid = Point::new((from.x + to.x) / 2.0, from.y);
        let elbow = Point::new(mid.x, to.y);
        let wire = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[from, mid, elbow, to],
                   "pins":[pin_of(a, "2"), pin_of(b, "1")]}),
        )?)?;
        s.batch(
            &[a, b].map(|id| Command {
                command: "object.nudge".into(),
                params: json!({"id":id,"dx":5.0,"dy":0.0}),
            }),
            None,
        )?;
        let shifted: Vec<Point> = [from, mid, elbow, to]
            .iter()
            .map(|q| Point::new(q.x + 5.0, q.y))
            .collect();
        assert_eq!(points(&s, wire)?, shifted);
        Ok(())
    }

    #[test]
    fn a_wire_and_a_symbol_stay_on_the_page_they_were_drawn_on() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        // Main has a part on 3V3 at the very spot the second page will use.
        let main = part(&mut s, 60.0, 60.0, 0)?;
        let (_, net) = port(&mut s, "3V3", Point::new(0.0, 0.0))?;
        run(
            &mut s,
            "net.connect",
            json!({"net":net,"pins":[pin_of(main, "1")]}),
        )?;
        let r = part(&mut s, 20.0, 20.0, page)?;
        let pin = pin_at(&s, r, "1")?;
        let at = pin_at(&s, main, "1")?;
        let symbol = id_of(&run(
            &mut s,
            "label.place",
            json!({"kind":"power","net":net,"position":at,"sheet":page}),
        )?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[pin, Point::new(at.x, pin.y), at],
                   "pins":[pin_of(r, "1")],"net":net,"sheet":page}),
        )?)?;
        run(
            &mut s,
            "component.move",
            json!({"id":r,"position":{"x":200.0,"y":150.0}}),
        )?;
        for id in [wire, symbol] {
            assert!(s.project.on_schematic_page(page, id), "object {id}");
            assert!(!s.project.on_schematic_page(0, id), "object {id}");
        }
        let bus = id_of(&run(
            &mut s,
            "wire.draw",
            json!({"points":[{"x":1.0,"y":1.0},{"x":9.0,"y":1.0}],"sheet":page}),
        )?)?;
        assert!(s.project.on_schematic_page(page, bus), "a wire with no net");
        assert!(
            run(
                &mut s,
                "wire.draw",
                json!({"points":[{"x":1.0,"y":2.0},{"x":9.0,"y":2.0}],"sheet":999}),
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn schematic_pages_round_trip_through_save() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.draw",
            json!({"points":[{"x":50.0,"y":50.0},{"x":60.0,"y":50.0}],"sheet":page}),
        )?)?;
        assert!(s.project.on_schematic_page(page, wire));
        let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
        let path = dir.path().join("pages.pcbcraft");
        pcbcraft_io::save(&s.project, &path).map_err(Error::Invalid)?;
        let loaded = pcbcraft_io::load(&path).map_err(Error::Invalid)?;
        assert!(loaded.on_schematic_page(page, wire));
        Ok(())
    }

    #[test]
    fn moving_a_part_and_a_port_together_slides_both_and_keeps_the_wire() -> Result<(), Error> {
        let mut s = Session::default();
        let r = part(&mut s, 20.0, 20.0, 0)?;
        let pin = pin_at(&s, r, "1")?;
        let at = Point::new(pin.x - 10.0, pin.y - 10.0);
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let port = id_of(&run(
            &mut s,
            "schematic.place_port",
            json!({"name":"SIG","net":net,"sheet":0,"position":at}),
        )?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[pin, Point::new(at.x, pin.y), at],
                   "pins":[pin_of(r, "1")],"net":net}),
        )?)?;
        let component = s.project.component(r).ok_or_else(missing)?;
        let dx = 5.0;
        let dy = 3.0;
        let to = Point::new(component.position.x + dx, component.position.y + dy);
        s.batch(
            &[
                Command {
                    command: "component.move".into(),
                    params: json!({"id":r,"position":to}),
                },
                Command {
                    command: "schematic.move_port".into(),
                    params: json!({"id":port,"position":Point::new(at.x + dx, at.y + dy)}),
                },
            ],
            None,
        )?;
        let port_at = s
            .project
            .ports
            .iter()
            .find(|o| o.id == port)
            .map(|o| o.position)
            .ok_or_else(missing)?;
        let pin_moved = pin_at(&s, r, "1")?;
        assert_eq!(port_at, Point::new(at.x + dx, at.y + dy));
        assert!(
            joins(&points(&s, wire)?, pin_moved, port_at),
            "wire should follow the part and stay on the port: {:?}",
            points(&s, wire)?
        );
        Ok(())
    }

    #[test]
    fn moving_a_net_label_slides_the_wire_leg_to_it() -> Result<(), Error> {
        let mut s = Session::default();
        let r = part(&mut s, 0.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let pin = pin_at(&s, r, "1")?;
        let at = Point::new(pin.x - 12.0, pin.y - 10.0);
        let label = id_of(&run(
            &mut s,
            "label.place",
            json!({"kind":"label","net":net,"position":at}),
        )?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[pin, Point::new(at.x, pin.y), at],
                   "pins":[pin_of(r, "1")],"net":net}),
        )?)?;
        run(
            &mut s,
            "label.move",
            json!({"id":label,"position":Point::new(at.x + 5.0, at.y)}),
        )?;
        let to = Point::new(at.x + 5.0, at.y);
        let pts = points(&s, wire)?;
        assert!(joins(&pts, pin, to), "{pts:?}");
        Ok(())
    }

    #[test]
    fn moving_a_part_with_two_adjacent_net_pins_keeps_each_wire_on_its_pin() -> Result<(), Error> {
        let mut s = Session::default();
        let r = part(&mut s, 0.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"GND"}))?)?;
        let p1 = pin_at(&s, r, "1")?;
        let p2 = pin_at(&s, r, "2")?;
        let leg1 = Point::new(p1.x, p1.y - 10.0);
        let leg2 = Point::new(p2.x, p2.y - 10.0);
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, leg1], "pins":[pin_of(r, "1")], "net": net}),
        )?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[p2, leg2], "pins":[pin_of(r, "2")], "net": net}),
        )?;
        let dx = p2.x - p1.x;
        run(
            &mut s,
            "component.move",
            json!({"id": r, "position": {"x": dx, "y": 0.0}}),
        )?;
        let p1_after = pin_at(&s, r, "1")?;
        let p2_after = pin_at(&s, r, "2")?;
        for wire in &s.project.drawn_wires {
            let start = wire.points[0];
            let end = *wire.points.last().ok_or_else(missing)?;
            assert!(
                start.distance(p1_after) < 0.1 || start.distance(p2_after) < 0.1,
                "each wire should still start on its pin: {start:?}"
            );
            assert!(
                end.distance(p1_after) > 0.1 && end.distance(p2_after) > 0.1,
                "wire ends should stay distinct from the pins they do not use"
            );
        }
        Ok(())
    }
}
