//! Running the commands of one edit and settling the schematic wiring after them.
//!
//! # Rules
//! - A run of move commands is one move: the wiring follows once, after the last.
//! - A wire or label added with a `sheet` parameter is recorded on that page.
//! - A command that replaces or imports a design is not followed; ids may be
//!   reused there.
//! - Deletes in a row are settled together, so a part and its wire can be
//!   deleted in one batch.
//! - `wire.set_point`, `wire.add_point` and `wire.split` cut back a netted end
//!   that would sit in empty space.
//! - `net.connect` and netlist import label any pin left without a visible join.
//!
//! # Dependencies
//! - crates/doc/src/wire_follow.rs (`Project::follow_moved_pins`)
//! - crates/doc/src/wire_repair.rs (`Project::repair_schematic_wiring`)
//! - crates/engine/src/track_follow.rs (board copper after moves)
//! - crates/engine/src/lib.rs (`run`, `Session::batch`)
//! - crates/engine/src/dry_run.rs (previews through the same pass)
//!
//! # Do not
//! - Run edits through `run` in a loop elsewhere; wires would be left behind.

use super::{
    Command, CommandDispatch, Error, Id, Project, allocate, run, track_follow, user_config,
};
use pcbcraft_doc::WiringRepair;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::BTreeSet;
/// True for a command whose neighbours in a batch belong to the same move.
fn moves(command: &str) -> bool {
    matches!(
        command,
        "component.move"
            | "component.rotate"
            | "component.mirror"
            | "footprint.move"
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

/// How the wiring is repaired after `command`, when it needs to be.
fn repair_of(command: &str, before: &Project, after: &Project) -> Option<WiringRepair> {
    match command {
        "object.delete" | "wire.remove_point" | "wire.set_point" | "wire.add_point"
        | "wire.split" => Some(WiringRepair::Deleted),
        "net.connect"
        | "netlist.import"
        | "netlist.import_session"
        | "selection.paste"
        | "object.duplicate"
        | "schematic.import_sheet"
        | "schematic.import_design_block"
        | "schematic.instance_add" => Some(WiringRepair::Added),
        "net.disconnect" => Some(WiringRepair::Deleted),
        _ => after
            .components
            .iter()
            .any(|c| {
                before
                    .component(c.id)
                    .is_some_and(|was| was.sheet != c.sheet)
            })
            .then_some(WiringRepair::Added),
    }
}

/// True while the next command belongs to the same move or delete batch.
fn defer_wiring_settle(name: &str, following: Option<&str>) -> bool {
    following.is_some_and(|after| {
        (moves(name) && moves(after)) || (name == "object.delete" && after == name)
    })
}

/// Record the page of the wires and labels this command added.
fn record_new(p: &mut Project, params: &Value, known: &BTreeSet<Id>) -> Result<(), Error> {
    if p.sheets.is_empty() {
        return Ok(());
    }
    let added: Vec<Id> = drawn(p).difference(known).copied().collect();
    if added.is_empty() {
        return Ok(());
    }
    let page_of_part = |v: Option<&Value>| {
        let id = v?.get("component")?.as_u64()?;
        p.component(id).map(|c| c.sheet)
    };
    let page_of_wire = |v: Option<&Value>| {
        let id = v?.as_u64()?;
        p.schematic_pages.get(&id).copied()
    };
    let page = match params.get("sheet").and_then(Value::as_u64) {
        Some(page) if page == 0 || p.sheets.iter().any(|s| s.id == page) => Some(page),
        Some(_) => return Err(Error::Invalid("the page does not exist".into())),
        None => page_of_part(params.get("pins").and_then(|v| v.get(0)))
            .or_else(|| page_of_part(params.get("pin")))
            .or_else(|| page_of_wire(params.pointer("/tee/wire")))
            .or_else(|| page_of_wire(params.get("id"))),
    };
    if let Some(page) = page {
        for id in added {
            p.schematic_pages.insert(id, page);
        }
    }
    Ok(())
}

pub(super) fn apply(
    config: &user_config::UserConfig,
    original: &Project,
    candidate: &mut Project,
    next: &mut Id,
    commands: &[Command],
    revision: u64,
    actor: super::SessionActor,
) -> Result<Vec<Value>, Error> {
    let mut results = vec![];
    // The design the wiring was last settled against.
    let mut base = Cow::Borrowed(original);
    let mut copper = track_follow::Follow::start(candidate);
    for (at, command) in commands.iter().enumerate() {
        let page = named_page(candidate, command)?;
        let known = page.map(|_| drawn(candidate));
        let known_before = drawn(candidate);
        let name = command.command.as_str();
        let mut dispatch = CommandDispatch {
            config,
            p: candidate,
            next,
            record_revision: revision,
            mutating: true,
            actor,
        };
        results.push(run(&mut dispatch, name, &command.params)?);
        if let Some((page, known)) = page.zip(known) {
            for id in drawn(candidate).difference(&known) {
                candidate.schematic_pages.insert(*id, page);
            }
        }
        candidate.prune_object_refs();
        record_new(candidate, &command.params, &known_before)?;
        let following = commands.get(at + 1).map(|c| c.command.as_str());
        if !defer_wiring_settle(name, following) {
            if !name.starts_with("project.") && !name.contains("import") {
                candidate
                    .follow_moved_pins(&base, || allocate(next).map_err(|e| e.to_string()))
                    .map_err(Error::Invalid)?;
            }
            if !name.starts_with("project.")
                && let Some(repair) = repair_of(name, &base, candidate)
            {
                candidate
                    .repair_schematic_wiring(&base, repair, || {
                        allocate(next).map_err(|e| e.to_string())
                    })
                    .map_err(Error::Invalid)?;
            }
            if following.is_some() {
                base = Cow::Owned(candidate.clone());
            }
        }
        let left = copper.after(candidate, next, name, following)?;
        if !left.is_empty()
            && let Some(Value::Object(result)) = results.last_mut()
        {
            result.insert("unfollowed".into(), json!(left));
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

    // `symbol.refresh` is covered by `symbol_refresh_keeps_attached_wiring_sound`.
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

    fn breaks(s: &Session) -> usize {
        pcbcraft_doc::schematic_wiring_breaks(&s.project).len()
    }

    fn net_on(s: &Session, id: Id, number: &str) -> Option<Id> {
        s.project.pin(&pin_of(id, number)).and_then(|p| p.net)
    }

    #[test]
    fn deleting_a_part_or_symbol_or_wire_leaves_nothing_loose() -> Result<(), Error> {
        for victim in ["part", "symbol", "wire"] {
            let mut s = Session::default();
            let (r, wire, at) = wired(&mut s)?;
            let symbol = s.project.labels.first().ok_or_else(missing)?.id;
            assert_eq!(breaks(&s), 0, "{victim}");
            let was = net_on(&s, r, "1");
            assert!(was.is_some(), "{victim}");
            let id = match victim {
                "part" => r,
                "symbol" => symbol,
                _ => wire,
            };
            run(&mut s, "object.delete", json!({"id":id}))?;
            assert_eq!(breaks(&s), 0, "{victim}");
            match victim {
                // The wire had only the deleted thing to stand on.
                "part" => assert!(s.project.drawn_wires.is_empty()),
                "wire" => assert_eq!(net_on(&s, r, "1"), None),
                _ => {
                    assert!(s.project.drawn_wires.is_empty());
                    assert_eq!(net_on(&s, r, "1"), None);
                }
            }
            s.undo()?;
            assert_eq!(net_on(&s, r, "1"), was, "{victim} undo");
            assert!(
                joins(&points(&s, wire)?, pin_at(&s, r, "1")?, at),
                "{victim}"
            );
            assert_eq!(breaks(&s), 0, "{victim} undo");
        }
        Ok(())
    }

    #[test]
    fn deleting_a_part_and_its_wire_in_one_batch_works() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, _) = wired(&mut s)?;
        s.batch(
            &[r, wire].map(|id| Command {
                command: "object.delete".into(),
                params: json!({"id":id}),
            }),
            None,
        )?;
        assert!(s.project.drawn_wires.is_empty());
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn a_duplicate_or_paste_shows_what_it_is_connected_to() -> Result<(), Error> {
        for command in ["object.duplicate", "selection.paste"] {
            let mut s = Session::default();
            let (r, _, _) = wired(&mut s)?;
            if command == "object.duplicate" {
                run(
                    &mut s,
                    command,
                    json!({"ids":[r],"offset":{"x":30.0,"y":30.0}}),
                )?;
            } else {
                let copied = run(&mut s, "selection.copy_text", json!({"ids":[r]}))?;
                run(
                    &mut s,
                    command,
                    json!({"text":copied["text"],"offset":{"x":30.0,"y":30.0}}),
                )?;
            }
            assert_eq!(s.project.components.len(), 2, "{command}");
            assert_eq!(breaks(&s), 0, "{command}");
            let copy = s.project.components.last().ok_or_else(missing)?.id;
            assert_eq!(net_on(&s, copy, "1"), net_on(&s, r, "1"), "{command}");
        }
        Ok(())
    }

    #[test]
    fn moving_a_part_to_another_page_leaves_both_pages_sound() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let (r, _, _) = wired(&mut s)?;
        run(
            &mut s,
            "schematic.move_component",
            json!({"id":r,"sheet":page}),
        )?;
        assert_eq!(breaks(&s), 0, "{:?}", s.project.drawn_wires);
        assert!(net_on(&s, r, "1").is_some());
        Ok(())
    }

    /// Every netted pin as reference, pin number and net name.
    fn netted(s: &Session) -> Vec<(String, String, String)> {
        let p = &s.project;
        p.components
            .iter()
            .flat_map(|c| {
                c.pins.iter().filter_map(move |pin| {
                    let net = p.net_name(pin.net?);
                    Some((c.reference.clone(), pin.number.clone(), net.to_owned()))
                })
            })
            .collect()
    }

    fn scratch(name: &str) -> String {
        std::env::temp_dir()
            .join(format!("pcbcraft-follow-{}-{name}", std::process::id()))
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn an_imported_design_block_arrives_with_its_wiring_sound() -> Result<(), Error> {
        let mut source = Session::default();
        let page = id_of(&run(
            &mut source,
            "schematic.new_sheet",
            json!({"name":"Two"}),
        )?)?;
        let r = part(&mut source, 20.0, 20.0, page)?;
        let pin = pin_at(&source, r, "1")?;
        let at = Point::new(pin.x - 10.0, pin.y - 10.0);
        let net = id_of(&run(&mut source, "net.create", json!({"name":"SIG"}))?)?;
        run(
            &mut source,
            "label.place",
            json!({"kind":"label","net":net,"position":at,"sheet":page}),
        )?;
        run(
            &mut source,
            "wire.place",
            json!({"points":[pin, Point::new(at.x, pin.y), at],
                   "pins":[pin_of(r, "1")],"net":net,"sheet":page}),
        )?;
        // Pin 2 carries a net that nothing on the page draws.
        let other = id_of(&run(&mut source, "net.create", json!({"name":"OUT"}))?)?;
        run(
            &mut source,
            "net.connect",
            json!({"net":other,"pins":[pin_of(r, "2")]}),
        )?;
        let path = scratch("block.zip");
        run(
            &mut source,
            "schematic.export_design_block",
            json!({"sheet":page,"path":path}),
        )?;
        let mut s = Session::default();
        run(
            &mut s,
            "schematic.import_design_block",
            json!({"path":path,"parent":0,"entry":{"x":100.0,"y":0.0},"name":"a"}),
        )?;
        let _ = std::fs::remove_file(&path);
        assert_eq!(breaks(&s), 0);
        // The template part and its placed copy keep both connections.
        let nets = netted(&s);
        assert_eq!(nets.len(), 4, "{nets:?}");
        for (_, number, name) in &nets {
            let wanted = if number == "1" { "SIG" } else { "OUT" };
            assert!(name.starts_with(wanted), "{nets:?}");
        }
        s.undo()?;
        assert!(s.project.components.is_empty());
        assert!(s.project.labels.is_empty());
        assert!(s.project.drawn_wires.is_empty());
        Ok(())
    }

    #[test]
    fn an_imported_sheet_leaves_the_wiring_sound() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, _, _) = wired(&mut s)?;
        let was = netted(&s);
        let path = scratch("sheet.json");
        std::fs::write(
            &path,
            r#"{"components":[{"kind":"resistor","reference":"R9","position":{"x":10,"y":20}}],
                "ports":[{"name":"VIN","position":{"x":0,"y":0},"net":"3V3"}]}"#,
        )
        .map_err(|e| Error::Invalid(e.to_string()))?;
        run(
            &mut s,
            "schematic.import_sheet",
            json!({"path":path,"name":"in"}),
        )?;
        let _ = std::fs::remove_file(&path);
        assert_eq!(breaks(&s), 0);
        assert_eq!(netted(&s), was);
        s.undo()?;
        assert_eq!(s.project.components.len(), 1);
        assert_eq!(netted(&s), was);
        assert_eq!(s.project.components.first().map(|c| c.id), Some(r));
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn removing_the_end_of_a_wire_releases_its_pin() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, _) = wired(&mut s)?;
        run(&mut s, "wire.remove_point", json!({"id":wire,"index":0}))?;
        assert_eq!(breaks(&s), 0);
        assert_eq!(net_on(&s, r, "1"), None);
        s.undo()?;
        assert!(net_on(&s, r, "1").is_some());
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn moving_a_wire_end_into_empty_space_leaves_nothing_loose() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, _) = wired(&mut s)?;
        let last = points(&s, wire)?.len() - 1;
        run(
            &mut s,
            "wire.set_point",
            json!({"id":wire,"index":last,"position":{"x":99.0,"y":99.0}}),
        )?;
        assert_eq!(breaks(&s), 0);
        assert!(s.project.drawn_wires.is_empty());
        assert_eq!(net_on(&s, r, "1"), None);
        Ok(())
    }

    #[test]
    fn adding_a_wire_vertex_in_empty_space_is_cut_back() -> Result<(), Error> {
        let mut s = Session::default();
        let (_, wire, _) = wired(&mut s)?;
        let len = points(&s, wire)?.len();
        run(
            &mut s,
            "wire.add_point",
            json!({"id":wire,"index":len,"position":{"x":99.0,"y":99.0}}),
        )?;
        assert_eq!(breaks(&s), 0);
        assert_eq!(s.project.drawn_wires.len(), 1);
        assert_eq!(points(&s, wire)?.len(), len);
        Ok(())
    }

    #[test]
    fn splitting_a_sound_wire_stays_sound() -> Result<(), Error> {
        let mut s = Session::default();
        let (_, wire, _) = wired(&mut s)?;
        let bend = points(&s, wire)?[1];
        run(&mut s, "wire.split", json!({"id":wire,"at":bend}))?;
        assert_eq!(breaks(&s), 0);
        assert_eq!(s.project.drawn_wires.len(), 2);
        Ok(())
    }

    #[test]
    fn net_connect_without_drawing_adds_a_visible_join() -> Result<(), Error> {
        let mut s = Session::default();
        let r = part(&mut s, 20.0, 20.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        run(
            &mut s,
            "net.connect",
            json!({"net":net,"pins":[pin_of(r, "2")]}),
        )?;
        assert_eq!(breaks(&s), 0);
        assert_eq!(net_on(&s, r, "2"), Some(net));
        Ok(())
    }

    #[test]
    fn netlist_import_without_drawing_adds_a_visible_join() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 20.0, 20.0, 0)?;
        let b = part(&mut s, 60.0, 20.0, 0)?;
        let refs: Vec<String> = [a, b]
            .iter()
            .filter_map(|id| s.project.component(*id).map(|c| c.reference.clone()))
            .collect();
        run(
            &mut s,
            "netlist.import",
            json!({"nets":[{"name":"PWR","pins":[
                {"reference":refs.first(),"pin":"1"},
                {"reference":refs.last(),"pin":"1"}
            ]}]}),
        )?;
        assert_eq!(breaks(&s), 0);
        assert!(net_on(&s, a, "1").is_some());
        assert_eq!(net_on(&s, a, "1"), net_on(&s, b, "1"));
        s.undo()?;
        assert!(s.project.labels.is_empty(), "one undo takes the labels too");
        Ok(())
    }

    #[test]
    fn symbol_refresh_keeps_attached_wiring_sound() -> Result<(), Error> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        fn fixture(name: &str) -> String {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../library/tests/fixtures")
                .join(name)
                .to_string_lossy()
                .into_owned()
        }
        let folder = std::env::temp_dir().join(format!(
            "pcbcraft-follow-refresh-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&folder).map_err(|e| Error::Invalid(e.to_string()))?;
        let file = folder.join("amps.kicad_sym");
        std::fs::copy(fixture("lm358.kicad_sym"), &file)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let mut s = Session::default();
        let lib = "amps";
        let lib_path = folder.to_string_lossy().to_string();
        run(&mut s, "library.link", json!({"name":lib,"path":lib_path}))?;
        let sym_path = format!("{lib}/amps.kicad_sym");
        let chip = id_of(&run(
            &mut s,
            "component.place_library",
            json!({"path":sym_path.clone(),"symbol":"LM358","position":{"x":20.0,"y":40.0}}),
        )?)?;
        let pin = pin_at(&s, chip, "1")?;
        let at = Point::new(pin.x - 10.0, pin.y);
        let (_, net) = port(&mut s, "3V3", at)?;
        run(
            &mut s,
            "net.connect",
            json!({"net":net,"pins":[pin_of(chip, "1")]}),
        )?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[pin, at],"pins":[pin_of(chip, "1")],"net":net}),
        )?;
        assert_eq!(breaks(&s), 0);
        let text = std::fs::read_to_string(&file).map_err(|e| Error::Invalid(e.to_string()))?;
        std::fs::write(&file, text.replace("(xy 5.08 0)", "(xy 6.08 0)"))
            .map_err(|e| Error::Invalid(e.to_string()))?;
        run(
            &mut s,
            "symbol.refresh",
            json!({"path":sym_path,"symbol":"LM358"}),
        )?;
        assert_eq!(breaks(&s), 0);
        let pin_after = pin_at(&s, chip, "1")?;
        assert!(s.project.drawn_wires.iter().any(|w| {
            w.net == Some(net)
                && [w.points.first(), w.points.last()]
                    .into_iter()
                    .flatten()
                    .any(|q| q.distance(pin_after) < 0.05)
        }));
        let _ = std::fs::remove_dir_all(&folder);
        Ok(())
    }
}
