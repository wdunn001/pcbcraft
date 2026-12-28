//! Keep the wiring with its parts and on its page across one edit.
//!
//! # Rules
//! - The pass runs inside the edit's own undo step.
//! - Commands that move parts and follow one another are settled together, so
//!   a group move slides its wires instead of bending them part by part.
//! - A new wire or label is recorded on the page the command names, else the
//!   page of the pin or wire it was drawn from.
//! - Deletes in a row are settled together, so a part and its wire can be
//!   deleted in one batch.
//!
//! # Dependencies
//! - crates/doc/src/wire_follow.rs (`Project::follow_moved_pins`)
//! - crates/doc/src/wire_repair.rs (`Project::repair_schematic_wiring`)
//!
//! # Do not
//! - Run the pass over a project import or replace; ids may be reused there.

use super::*;
use pcbcraft_doc::WiringRepair;
use std::cell::RefCell;

thread_local! {
    static CO_MOVING_WIRES: RefCell<Vec<Id>> = const { RefCell::new(Vec::new()) };
}

/// Remember every `wire.move` in the current batch so each move can ignore the
/// others while working out which ends stay put.
pub(super) fn begin_co_moving_wires(commands: &[Command]) {
    let ids: Vec<Id> = commands
        .iter()
        .filter_map(|c| {
            if c.command != "wire.move" {
                return None;
            }
            c.params.get("id").and_then(|v| v.as_u64())
        })
        .collect();
    CO_MOVING_WIRES.with(|cell| *cell.borrow_mut() = ids);
}

/// Drop the remembered `wire.move` list after a batch finishes.
pub(super) fn end_co_moving_wires() {
    CO_MOVING_WIRES.with(|cell| cell.borrow_mut().clear());
}

/// Put back a `wire.move` list saved before a nested pass (for example `selection.translate`).
pub(super) fn restore_co_moving_wires(ids: Vec<Id>) {
    CO_MOVING_WIRES.with(|cell| *cell.borrow_mut() = ids);
}

/// Other drawn wires moving in the same batch as the current `wire.move`.
pub(super) fn co_moving_wires() -> Vec<Id> {
    CO_MOVING_WIRES.with(|cell| cell.borrow().clone())
}

/// True when wiring settle is deferred until a later command in the batch.
pub(super) fn defers_wiring_settle(command: &str, following: Option<&str>) -> bool {
    following.is_some_and(|after| {
        moves_parts(command) && moves_parts(after)
            || command == "object.delete" && after == "object.delete"
    })
}

/// True for a command that moves geometry and should settle wiring with its neighbours.
fn moves_parts(command: &str) -> bool {
    matches!(
        command,
        "component.move"
            | "component.rotate"
            | "component.mirror"
            | "object.nudge"
            | "object.group_translate"
            | "align.distribute"
            | "object.snap"
            | "label.move"
            | "schematic.move_port"
            | "power_port.move"
            | "schematic.move_component"
            | "wire.move"
    )
}

/// True when schematic follow or repair should see a new baseline.
fn wiring_inputs_changed(before: &Project, after: &Project) -> bool {
    before.components != after.components
        || before.ports != after.ports
        || before.drawn_wires != after.drawn_wires
        || before.labels != after.labels
        || before.schematic_pages != after.schematic_pages
}

/// How the wiring is repaired after `command`, when it needs to be.
fn repair_of(command: &str, before: &Project, after: &Project) -> Option<WiringRepair> {
    match command {
        "object.delete"
        | "wire.remove_point"
        | "schematic.remove_port"
        | "schematic.instance_remove" => Some(WiringRepair::Deleted),
        "net.disconnect" => Some(WiringRepair::Added),
        "selection.paste"
        | "schematic.instance_add"
        | "object.duplicate"
        | "schematic.import_sheet"
        | "schematic.import_design_block" => Some(WiringRepair::Added),
        _ => {
            let part_left = after.components.iter().any(|c| {
                before
                    .component(c.id)
                    .is_some_and(|was| was.sheet != c.sheet)
            });
            let port_left = after.ports.iter().any(|q| {
                before
                    .ports
                    .iter()
                    .any(|was| was.id == q.id && was.sheet != q.sheet)
            });
            (part_left || port_left).then_some(WiringRepair::Added)
        }
    }
}

/// The wiring of one batch, watched command by command.
pub(super) struct Follow {
    /// The design the wiring was last settled against.
    base: Project,
}

impl Follow {
    /// Start watching `p`, recording the page of everything already drawn.
    pub(super) fn start(p: &mut Project) -> Self {
        p.record_schematic_pages();
        Self { base: p.clone() }
    }

    /// The ids of the wires and labels present before a command.
    pub(super) fn drawn(p: &Project) -> BTreeSet<Id> {
        p.drawn_wires
            .iter()
            .map(|w| w.id)
            .chain(p.labels.iter().map(|l| l.id))
            .collect()
    }

    /// Settle the wiring after `command`, unless the next one is part of the
    /// same move.
    pub(super) fn after(
        &mut self,
        p: &mut Project,
        next: &mut Id,
        command: &Command,
        known: &BTreeSet<Id>,
        following: Option<&str>,
    ) -> Result<(), Error> {
        if command.command == "selection.translate" {
            self.base = p.clone();
            return Ok(());
        }
        if command.command.starts_with("project.") {
            self.base = p.clone();
            return Ok(());
        }
        record_new(p, command, known)?;
        let name = command.command.as_str();
        if defers_wiring_settle(name, following) {
            return Ok(());
        }
        p.follow_moved_pins(&self.base, || allocate(next).map_err(|e| e.to_string()))
            .map_err(Error::Invalid)?;
        if let Some(repair) = repair_of(name, &self.base, p) {
            p.repair_schematic_wiring(&self.base, repair, || {
                allocate(next).map_err(|e| e.to_string())
            })
            .map_err(Error::Invalid)?;
        }
        if following.is_some() && wiring_inputs_changed(&self.base, p) {
            self.base = p.clone();
        }
        Ok(())
    }
}

/// Record the page of the wires and labels this command added.
fn record_new(p: &mut Project, command: &Command, known: &BTreeSet<Id>) -> Result<(), Error> {
    // An instance names its template in `sheet`; expanding it records the pages.
    if p.sheets.is_empty() || command.command == "schematic.instance_add" {
        return Ok(());
    }
    let added: Vec<Id> = Follow::drawn(p).difference(known).copied().collect();
    if added.is_empty() {
        return Ok(());
    }
    let params = &command.params;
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

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::PinRef;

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
    fn batched_nudge_of_wire_and_part_keeps_the_wire_on_both_ends() -> Result<(), Error> {
        for wire_first in [true, false] {
            let mut s = Session::default();
            let (r, wire, at) = wired(&mut s)?;
            let nudge_wire = Command {
                command: "object.nudge".into(),
                params: json!({"id":wire,"dx":0.0,"dy":7.0}),
            };
            let nudge_part = Command {
                command: "object.nudge".into(),
                params: json!({"id":r,"dx":0.0,"dy":7.0}),
            };
            let cmds = if wire_first {
                vec![nudge_wire, nudge_part]
            } else {
                vec![nudge_part, nudge_wire]
            };
            s.batch(&cmds, None)?;
            let pin = pin_at(&s, r, "1")?;
            let pts = points(&s, wire)?;
            assert!(
                joins(&pts, pin, at),
                "wire_first={wire_first}: the wire should join the pin and the symbol: {pts:?} pin {pin:?} sym {at:?}"
            );
            assert_eq!(
                breaks(&s),
                0,
                "wire_first={wire_first}: the schematic should have no wiring breaks"
            );
        }
        Ok(())
    }

    #[test]
    fn batched_nudge_of_two_parts_and_the_wire_between_the_moves_once() -> Result<(), Error> {
        for wire_first in [true, false] {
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
            let nudge = |id: Id| Command {
                command: "object.nudge".into(),
                params: json!({"id":id,"dx":5.0,"dy":3.0}),
            };
            let cmds = if wire_first {
                vec![nudge(wire), nudge(a), nudge(b)]
            } else {
                vec![nudge(a), nudge(b), nudge(wire)]
            };
            s.batch(&cmds, None)?;
            let pin_a = pin_at(&s, a, "2")?;
            let pin_b = pin_at(&s, b, "1")?;
            let pts = points(&s, wire)?;
            assert!(
                joins(&pts, pin_a, pin_b),
                "wire_first={wire_first}: the wire should stay on both pins: {pts:?} {pin_a:?} {pin_b:?}"
            );
            let shifted: Vec<Point> = [from, bend, to]
                .iter()
                .map(|q| Point::new(q.x + 5.0, q.y + 3.0))
                .collect();
            assert_eq!(
                pts, shifted,
                "wire_first={wire_first}: the wire should move once with the parts"
            );
            assert_eq!(breaks(&s), 0);
        }
        Ok(())
    }

    #[test]
    fn batch_wire_move_before_group_translate_of_parts_keeps_wiring_on_pins() -> Result<(), Error> {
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
        let group = run(&mut s, "object.group", json!({"members":[a, b]}))?;
        let group_id = id_of(&group)?;
        s.batch(
            &[
                Command {
                    command: "wire.move".into(),
                    params: json!({"id":wire,"delta":{"x":2.0,"y":1.0}}),
                },
                Command {
                    command: "object.group_translate".into(),
                    params: json!({"id": group_id, "delta": {"x": 5.0, "y": 3.0}}),
                },
            ],
            None,
        )?;
        let pin_a = pin_at(&s, a, "2")?;
        let pin_b = pin_at(&s, b, "1")?;
        let pts = points(&s, wire)?;
        assert!(
            joins(&pts, pin_a, pin_b),
            "the wire should stay on both pins after an early wire.move: {pts:?} {pin_a:?} {pin_b:?}"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn nudging_a_bus_wire_moves_its_label_with_it() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let label_id = s
            .project
            .labels
            .iter()
            .find(|l| l.kind == "bus")
            .ok_or_else(missing)?
            .id;
        let label_before = s
            .project
            .labels
            .iter()
            .find(|l| l.id == label_id)
            .ok_or_else(missing)?
            .position;
        run(
            &mut s,
            "object.nudge",
            json!({"id": bus_id, "dx": 3.0, "dy": 0.0}),
        )?;
        let label_after = s
            .project
            .labels
            .iter()
            .find(|l| l.id == label_id)
            .ok_or_else(missing)?
            .position;
        let expect = Point::new(label_before.x + 3.0, label_before.y);
        assert!(
            label_after.distance(expect) < 0.1,
            "the bus label should follow the bus: {label_after:?}"
        );
        Ok(())
    }

    #[test]
    fn batched_wire_move_and_label_nudge_with_different_offsets_apply_both() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let label_id = s
            .project
            .labels
            .iter()
            .find(|l| l.kind == "bus")
            .ok_or_else(missing)?
            .id;
        let label_before = s
            .project
            .labels
            .iter()
            .find(|l| l.id == label_id)
            .ok_or_else(missing)?
            .position;
        let results = s.batch(
            &[
                Command {
                    command: "wire.move".into(),
                    params: json!({"id": bus_id, "delta": {"x": 4.0, "y": 0.0}}),
                },
                Command {
                    command: "object.nudge".into(),
                    params: json!({"id": label_id, "dx": 10.0, "dy": 0.0}),
                },
            ],
            None,
        )?;
        let cmds = results["results"].as_array().ok_or_else(missing)?;
        assert_eq!(
            cmds.len(),
            2,
            "each command in the batch should keep its own result"
        );
        let label_after = s
            .project
            .labels
            .iter()
            .find(|l| l.id == label_id)
            .ok_or_else(missing)?
            .position;
        let expect = Point::new(label_before.x + 14.0, label_before.y);
        assert!(
            label_after.distance(expect) < 0.1,
            "wire.move and label nudge should both count: {label_after:?}"
        );
        Ok(())
    }

    #[test]
    fn moving_two_wired_parts_to_another_page_in_one_batch_keeps_the_wire() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let a = part(&mut s, 20.0, 20.0, 0)?;
        let b = part(&mut s, 50.0, 20.0, 0)?;
        let pin_a = pin_at(&s, a, "1")?;
        let pin_b = pin_at(&s, b, "1")?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[pin_a, pin_b],"pins":[pin_of(a,"1"), pin_of(b,"1")],"net":net}),
        )?)?;
        s.batch(
            &[
                Command {
                    command: "schematic.move_component".into(),
                    params: json!({"id": a, "sheet": page}),
                },
                Command {
                    command: "schematic.move_component".into(),
                    params: json!({"id": b, "sheet": page}),
                },
            ],
            None,
        )?;
        assert!(
            s.project.on_schematic_page(page, wire),
            "the wire should repage with both parts"
        );
        assert_eq!(breaks(&s), 0, "{:?}", s.project.drawn_wires);
        Ok(())
    }

    #[test]
    fn a_no_op_wire_move_in_a_batch_does_not_abort_the_batch() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 20.0, 20.0, 0)?;
        let b = part(&mut s, 50.0, 20.0, 0)?;
        let pin_a = pin_at(&s, a, "1")?;
        let pin_b = pin_at(&s, b, "1")?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[pin_a, pin_b],"pins":[pin_of(a,"1"), pin_of(b,"1")],"net":net}),
        )?)?;
        let was_b = pin_at(&s, b, "1")?;
        s.batch(
            &[
                Command {
                    command: "wire.move".into(),
                    params: json!({"id": wire, "delta": {"x": 30.0, "y": 0.0}}),
                },
                Command {
                    command: "object.nudge".into(),
                    params: json!({"id": b, "dx": 10.0, "dy": 0.0}),
                },
            ],
            None,
        )?;
        let now_b = pin_at(&s, b, "1")?;
        assert!(
            (now_b.x - (was_b.x + 10.0)).abs() < 1e-6,
            "the part move in the batch should still run"
        );
        Ok(())
    }

    #[test]
    fn batched_wire_move_then_part_move_keeps_the_wire_move_shape() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, at) = wired(&mut s)?;
        let pin = pin_at(&s, r, "1")?;
        run(
            &mut s,
            "wire.set_point",
            json!({"id": wire, "index": 1, "position": {"x": pin.x, "y": pin.y + 5.0}}),
        )?;
        s.batch(
            &[
                Command {
                    command: "wire.move".into(),
                    params: json!({"id": wire, "delta": {"x": 4.0, "y": 0.0}}),
                },
                Command {
                    command: "component.move".into(),
                    params: json!({"id": r, "position": {"x": 33.0, "y": 27.0}}),
                },
            ],
            None,
        )?;
        let pts = points(&s, wire)?;
        assert!(
            pts.len() >= 3,
            "the bend introduced by wire.move should survive the part move: {pts:?}"
        );
        let pin = pin_at(&s, r, "1")?;
        assert!(
            joins(&pts, pin, at),
            "wire ends should stay joined: {pts:?}"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn wire_move_lists_labels_it_carries_so_group_move_does_not_nudge_them_again()
    -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let label_id = s
            .project
            .labels
            .iter()
            .find(|l| l.kind == "bus")
            .ok_or_else(missing)?
            .id;
        let carried = s.project.label_ids_carried_by_drawn_wire_move(bus_id, &[]);
        assert!(
            carried.contains(&label_id),
            "the bus head label should move with wire.move"
        );
        let label_before = s
            .project
            .labels
            .iter()
            .find(|l| l.id == label_id)
            .ok_or_else(missing)?
            .position;
        run(
            &mut s,
            "wire.move",
            json!({"id": bus_id, "delta": {"x": 4.0, "y": 0.0}}),
        )?;
        let label_after = s
            .project
            .labels
            .iter()
            .find(|l| l.id == label_id)
            .ok_or_else(missing)?
            .position;
        let expect = Point::new(label_before.x + 4.0, label_before.y);
        assert!(
            label_after.distance(expect) < 0.1,
            "wire.move should offset the bus label once: {label_after:?}"
        );
        Ok(())
    }

    #[test]
    fn group_move_at_a_joint_moves_a_selected_power_symbol_with_the_batch() -> Result<(), Error> {
        let mut s = Session::default();
        let sym_at = Point::new(0.0, 0.0);
        let gnd = id_of(&run(
            &mut s,
            "label.place",
            json!({"kind":"power","name":"GND","position":sym_at}),
        )?)?;
        let net = net_of(&s, gnd)?;
        let r = part(&mut s, 10.0, 0.0, 0)?;
        let joint = Point::new(10.0, 0.0);
        let pin = pin_at(&s, r, "1")?;
        let wire_to_symbol = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[sym_at, joint], "net": net}),
        )?)?;
        let wire_to_pin = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[joint, pin],
                   "pins":[pin_of(r, "1")], "net": net}),
        )?)?;
        let symbol_before = s
            .project
            .labels
            .iter()
            .find(|l| l.id == gnd)
            .ok_or_else(missing)?
            .position;
        run(
            &mut s,
            "selection.translate",
            json!({
                "ids": [gnd, r, wire_to_symbol, wire_to_pin],
                "dx": 5.0,
                "dy": 0.0
            }),
        )?;
        let symbol_after = s
            .project
            .labels
            .iter()
            .find(|l| l.id == gnd)
            .ok_or_else(missing)?
            .position;
        let expect = Point::new(symbol_before.x + 5.0, symbol_before.y);
        assert!(
            symbol_after.distance(expect) < 0.05,
            "the power symbol should move with the selection, not stay behind: {symbol_after:?}"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn group_move_of_a_wire_and_port_on_it_nudges_the_port_once() -> Result<(), Error> {
        let mut s = Session::default();
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let a = Point::new(0.0, 0.0);
        let b = Point::new(20.0, 0.0);
        let mid = Point::new(10.0, 0.0);
        let wire = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[a, b], "net": net}),
        )?)?;
        let port = id_of(&run(
            &mut s,
            "schematic.place_port",
            json!({"name":"SIG","net":net,"sheet":0,"position":mid}),
        )?)?;
        run(
            &mut s,
            "selection.translate",
            json!({"ids":[wire, port], "dx": 0.0, "dy": 5.0}),
        )?;
        let port_at = s
            .project
            .ports
            .iter()
            .find(|p| p.id == port)
            .map(|p| p.position)
            .ok_or_else(missing)?;
        assert!(
            port_at.distance(Point::new(10.0, 5.0)) < 0.05,
            "the port should move once with the wire, not twice: {port_at:?}"
        );
        assert_eq!(breaks(&s), 0);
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
            assert_eq!(breaks(&s), 0, "{kind}");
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
    fn dragging_a_wire_keeps_its_connected_ends() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, at) = wired(&mut s)?;
        run(
            &mut s,
            "wire.move",
            json!({"id":wire,"delta":{"x":4.0,"y":9.0}}),
        )?;
        let now = points(&s, wire)?;
        assert!(joins(&now, pin_at(&s, r, "1")?, at), "{now:?}");
        assert!(square(&now), "{now:?}");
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
    fn deleting_teed_wires_with_a_junction_dot_in_one_batch_works() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let c = part(&mut s, 40.0, 20.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let corner = Point::new(40.0, 0.0);
        let bend = Point::new(40.0, 20.0);
        let p3 = pin_at(&s, c, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, corner, bend, p3],
                   "pins":[pin_of(a, "1"), pin_of(c, "1")], "net":net}),
        )?;
        let trunk = s.project.drawn_wires[0].id;
        let b = part(&mut s, corner.x, corner.y + 15.0, 0)?;
        let pin_b = pin_at(&s, b, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[corner, pin_b],
                   "pins":[pin_of(b, "1")], "net":net}),
        )?;
        let branch = s.project.drawn_wires[1].id;
        let tee = Point::new(10.0, 0.0);
        run(
            &mut s,
            "wire.place",
            json!({
                "points":[tee, Point::new(5.0, 0.0)],
                "tee": {"wire": trunk, "at": {"x": tee.x, "y": tee.y}}
            }),
        )?;
        let teed = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != trunk && w.id != branch)
            .ok_or_else(missing)?
            .id;
        run(
            &mut s,
            "label.place",
            json!({"kind":"junction","net":net,"position":tee}),
        )?;
        s.batch(
            &[teed, branch, b].map(|id| Command {
                command: "object.delete".into(),
                params: json!({"id":id}),
            }),
            None,
        )?;
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn a_group_move_slides_a_z_shaped_wire_between_two_parts() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 40.0, 18.0, 0)?;
        let (from, to) = (pin_at(&s, a, "2")?, pin_at(&s, b, "1")?);
        let mid = Point::new(from.x, to.y);
        let elbow = Point::new(to.x, to.y);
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
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn dragging_a_plain_line_does_not_drag_a_netless_bus_on_a_shared_vertex() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        run(
            &mut s,
            "wire.draw",
            json!({"points":[{"x":0.0,"y":0.0},{"x":0.0,"y":10.0}]}),
        )?;
        let line = s.project.drawn_wires[1].id;
        let before = points(&s, bus_id)?;
        run(
            &mut s,
            "wire.move",
            json!({"id": line, "delta": {"x": 3.0, "y": 0.0}}),
        )?;
        assert_eq!(points(&s, bus_id)?, before);
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn a_wire_pasted_on_a_second_page_stays_on_that_page() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.draw",
            json!({"points":[{"x":10.0,"y":10.0},{"x":20.0,"y":10.0}],"sheet":page}),
        )?)?;
        let copied = run(&mut s, "selection.copy_text", json!({"ids":[wire]}))?;
        run(
            &mut s,
            "selection.paste",
            json!({"text":copied["text"],"offset":{"x":5.0,"y":5.0},"sheet":page}),
        )?;
        let pasted = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != wire)
            .ok_or_else(missing)?;
        assert!(s.project.on_schematic_page(page, pasted.id));
        assert!(!s.project.on_schematic_page(0, pasted.id));
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn a_wired_part_pasted_on_another_page_stays_together() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, _) = wired(&mut s)?;
        let symbol = s.project.labels.first().ok_or_else(missing)?.id;
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let copied = run(
            &mut s,
            "selection.copy_text",
            json!({"ids":[r, wire, symbol]}),
        )?;
        run(
            &mut s,
            "selection.paste",
            json!({"text":copied["text"],"offset":{"x":30.0,"y":0.0},"sheet":page}),
        )?;
        let pasted = s
            .project
            .components
            .iter()
            .find(|c| c.id != r)
            .ok_or_else(missing)?;
        assert_eq!(pasted.sheet, page);
        for w in s.project.drawn_wires.iter().filter(|w| w.id != wire) {
            assert!(s.project.on_schematic_page(page, w.id));
        }
        for l in s.project.labels.iter().filter(|l| l.id != symbol) {
            assert!(s.project.on_schematic_page(page, l.id));
        }
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn a_wire_pasted_without_a_sheet_uses_the_clipboard_page() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.draw",
            json!({"points":[{"x":10.0,"y":10.0},{"x":20.0,"y":10.0}],"sheet":page}),
        )?)?;
        let copied = run(&mut s, "selection.copy_text", json!({"ids":[wire]}))?;
        run(
            &mut s,
            "selection.paste",
            json!({"text":copied["text"],"offset":{"x":5.0,"y":5.0}}),
        )?;
        let pasted = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != wire)
            .ok_or_else(missing)?;
        assert!(s.project.on_schematic_page(page, pasted.id));
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn a_wire_pasted_without_page_data_needs_the_target_sheet() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let wire = id_of(&run(
            &mut s,
            "wire.draw",
            json!({"points":[{"x":10.0,"y":10.0},{"x":20.0,"y":10.0}],"sheet":page}),
        )?)?;
        let copied = run(&mut s, "selection.copy_text", json!({"ids":[wire]}))?;
        let text = copied["text"].as_str().ok_or_else(missing)?;
        let (line, body) = text.split_once('\n').ok_or_else(missing)?;
        let mut body_json: Value =
            serde_json::from_str(body).map_err(|_| Error::Invalid("clipboard".into()))?;
        let Some(object) = body_json.as_object_mut() else {
            return Err(missing());
        };
        object.remove("schematic_pages");
        let stripped = format!(
            "{line}\n{}",
            serde_json::to_string(&body_json).map_err(|_| missing())?
        );
        run(
            &mut s,
            "selection.paste",
            json!({"text":stripped,"offset":{"x":5.0,"y":5.0},"sheet":page}),
        )?;
        let pasted = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != wire)
            .ok_or_else(missing)?;
        assert!(s.project.on_schematic_page(page, pasted.id));
        assert_eq!(breaks(&s), 0);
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
        run(
            &mut source,
            "wire.draw",
            json!({"points":[{"x":80.0,"y":80.0},{"x":90.0,"y":80.0}],"sheet":page}),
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
        let block_sheet = s
            .project
            .sheets
            .iter()
            .find(|sh| sh.name.starts_with("Two"))
            .ok_or_else(missing)?
            .id;
        let imported_loose = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.net.is_none())
            .ok_or_else(missing)?;
        assert!(s.project.on_schematic_page(block_sheet, imported_loose.id));
        assert!(!s.project.on_schematic_page(0, imported_loose.id));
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

    /// A sheet file carries no pin nets and no wires, so there is nothing to
    /// repair: this only holds the existing wiring still across the import.
    #[test]
    fn an_imported_sheet_adds_no_wiring_break() -> Result<(), Error> {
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
        assert_eq!(breaks(&s), 0);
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
                    command: "object.nudge".into(),
                    params: json!({"id":port,"dx":dx,"dy":dy}),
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
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn moving_or_removing_a_port_leaves_the_wiring_sound() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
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
        assert_eq!(breaks(&s), 0);
        let to = Point::new(at.x - 5.0, at.y - 5.0);
        run(
            &mut s,
            "schematic.move_port",
            json!({"id":port,"position":to}),
        )?;
        assert!(
            joins(&points(&s, wire)?, pin, to),
            "{:?}",
            points(&s, wire)?
        );
        assert_eq!(breaks(&s), 0);
        run(
            &mut s,
            "schematic.move_port",
            json!({"id":port,"sheet":page}),
        )?;
        assert_eq!(breaks(&s), 0, "{:?}", s.project.drawn_wires);
        assert!(net_on(&s, r, "1").is_some());
        s.undo()?;
        run(&mut s, "schematic.remove_port", json!({"id":port}))?;
        assert_eq!(breaks(&s), 0, "{:?}", s.project.drawn_wires);
        assert_eq!(net_on(&s, r, "1"), None);
        Ok(())
    }

    #[test]
    fn an_instance_of_a_port_wired_page_is_sound_and_leaves_nothing() -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let r = part(&mut s, 20.0, 20.0, page)?;
        let pin = pin_at(&s, r, "1")?;
        let at = Point::new(pin.x - 10.0, pin.y - 10.0);
        for sheet in [0, page] {
            run(
                &mut s,
                "schematic.place_port",
                json!({"name":"SIG","net":net,"sheet":sheet,"position":at}),
            )?;
        }
        run(
            &mut s,
            "wire.place",
            json!({"points":[pin, Point::new(at.x, pin.y), at],
                   "pins":[pin_of(r, "1")],"net":net,"sheet":page}),
        )?;
        assert_eq!(breaks(&s), 0);
        let inst = id_of(&run(
            &mut s,
            "schematic.instance_add",
            json!({"sheet":page,"parent":0,"name":"a","reference_offset":100,
                   "entry":{"x":100.0,"y":0.0}}),
        )?)?;
        assert_eq!(breaks(&s), 0, "{:?}", s.project.drawn_wires);
        assert_eq!(s.project.drawn_wires.len(), 2);
        for w in &s.project.drawn_wires {
            assert_eq!(w.net, Some(net));
        }
        let pages: Vec<Id> = s
            .project
            .drawn_wires
            .iter()
            .map(|w| s.project.schematic_drawn_wire_page(w))
            .collect();
        assert_eq!(pages, [page, 0], "the copy shows on the parent page");
        run(&mut s, "schematic.instance_remove", json!({"id":inst}))?;
        assert_eq!(breaks(&s), 0);
        assert_eq!(s.project.drawn_wires.len(), 1);
        assert!(s.project.labels.is_empty(), "{:?}", s.project.labels);
        Ok(())
    }

    #[test]
    fn removing_a_sheet_instance_does_not_delete_a_netless_line_with_matching_shape()
    -> Result<(), Error> {
        let mut s = Session::default();
        let page = id_of(&run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let a = Point::new(100.0, 0.0);
        let b = Point::new(110.0, 0.0);
        let entry = Point::new(200.0, 0.0);
        for sheet in [0, page] {
            run(
                &mut s,
                "schematic.place_port",
                json!({"name":"SIG","net":net,"sheet":sheet,"position":a}),
            )?;
        }
        run(
            &mut s,
            "wire.place",
            json!({"points":[a, b], "net": net, "sheet": page}),
        )?;
        let plain = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[
                Point::new(entry.x + a.x, a.y),
                Point::new(entry.x + b.x, b.y)
            ]}),
        )?)?;
        let inst = id_of(&run(
            &mut s,
            "schematic.instance_add",
            json!({"sheet":page,"parent":0,"name":"a","reference_offset":50,
                   "entry":entry}),
        )?)?;
        run(&mut s, "schematic.instance_remove", json!({"id":inst}))?;
        assert!(
            s.project.drawn_wires.iter().any(|w| w.id == plain),
            "a netless parent line must not be removed when only the copied netted wire matched its shape"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn deleting_a_part_under_a_junction_dot_works() -> Result<(), Error> {
        let mut s = Session::default();
        let r = part(&mut s, 20.0, 20.0, 0)?;
        let pin = pin_at(&s, r, "1")?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[pin, Point::new(pin.x - 10.0, pin.y),
                             Point::new(pin.x - 10.0, pin.y - 10.0)],
                   "pins":[pin_of(r, "1")],"net":net}),
        )?;
        run(
            &mut s,
            "label.place",
            json!({"kind":"junction","net":net,"position":pin}),
        )?;
        run(&mut s, "object.delete", json!({"id":r}))?;
        assert!(s.project.labels.is_empty(), "{:?}", s.project.labels);
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn copying_after_adding_a_page_keeps_revision_and_redo() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, _, _) = wired(&mut s)?;
        run(&mut s, "schematic.new_sheet", json!({"name":"Two"}))?;
        run(&mut s, "net.create", json!({"name":"SPARE"}))?;
        s.undo()?;
        let revision = s.revision;
        run(&mut s, "selection.copy_text", json!({"ids":[r]}))?;
        assert_eq!(s.revision, revision);
        assert!(s.can_redo());
        Ok(())
    }

    #[test]
    fn a_dry_run_reports_the_wiring_the_edit_would_take() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, _, _) = wired(&mut s)?;
        let delete = [Command {
            command: "object.delete".into(),
            params: json!({"id":r}),
        }];
        let previewed = s.dry_run(&delete, None)?.summary;
        let was = s.project.drawn_wires.len();
        s.batch(&delete, None)?;
        assert_eq!(was - s.project.drawn_wires.len(), 1);
        assert!(
            previewed
                .removed
                .iter()
                .any(|(kind, _)| kind == "drawn wire"),
            "{previewed:?}"
        );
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
    fn dragging_a_bus_carries_its_label_and_member_stubs() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 5.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_id,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        let bus_before = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == bus_id)
            .ok_or_else(missing)?
            .points
            .clone();
        let label_before = s
            .project
            .labels
            .iter()
            .find(|l| l.kind == "bus")
            .ok_or_else(missing)?
            .position;
        let stub_id = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != bus_id && w.net.is_some())
            .ok_or_else(missing)?
            .id;
        let stub_before = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == stub_id)
            .ok_or_else(missing)?
            .points[0];
        run(
            &mut s,
            "wire.move",
            json!({"id": bus_id, "delta": {"x": 3.0, "y": 4.0}}),
        )?;
        let label_after = s
            .project
            .labels
            .iter()
            .find(|l| l.kind == "bus")
            .ok_or_else(missing)?
            .position;
        assert!(label_before.distance(label_after) > 1.0);
        let stub_after = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == stub_id)
            .ok_or_else(missing)?
            .points[0];
        assert!(stub_before.distance(stub_after) > 1.0);
        let bus_after = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == bus_id)
            .ok_or_else(missing)?
            .points
            .clone();
        assert_eq!(
            bus_after.len(),
            bus_before.len(),
            "the bus should not grow legs"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn a_bus_whose_stem_contains_a_digit_accepts_bus_entry() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"I2C_D*4","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 5.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_id,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn dragging_a_bus_member_stub_keeps_its_tap_on_the_bus() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 5.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_id,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        let stub_id = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != bus_id && w.net.is_some())
            .ok_or_else(missing)?
            .id;
        let tap_before = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == stub_id)
            .ok_or_else(missing)?
            .points[0];
        let pin_before = pin_at(&s, r, "1")?;
        run(
            &mut s,
            "wire.move",
            json!({"id": stub_id, "delta": {"x": 1.0, "y": 0.5}}),
        )?;
        let stub = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == stub_id)
            .ok_or_else(missing)?;
        let tap_after = stub.points[0];
        assert!(
            tap_after.distance(tap_before) < 0.1,
            "the tap should stay on the bus: {:?} vs {:?}",
            tap_after,
            tap_before
        );
        let pin_after = pin_at(&s, r, "1")?;
        assert!(
            stub.points
                .last()
                .is_some_and(|p| p.distance(pin_after) < 0.1),
            "the pin end should still reach the pin {:?} vs {:?}",
            stub.points.last(),
            pin_after
        );
        assert!(pin_before.distance(pin_after) < 0.1);
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn deleting_only_the_bus_label_keeps_the_member_stubs() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 0.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_id,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        let label = s
            .project
            .labels
            .iter()
            .find(|l| l.kind == "bus")
            .ok_or_else(missing)?
            .id;
        let stubs = s.project.drawn_wires.len();
        run(&mut s, "object.delete", json!({"id": label}))?;
        assert_eq!(s.project.drawn_wires.len(), stubs);
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn moving_a_part_after_the_bus_label_is_gone_keeps_the_member_stub() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 0.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_id,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        let label = s
            .project
            .labels
            .iter()
            .find(|l| l.kind == "bus")
            .ok_or_else(missing)?
            .id;
        run(&mut s, "object.delete", json!({"id": label}))?;
        run(
            &mut s,
            "component.move",
            json!({"id": r, "position": {"x": 18.0, "y": 3.0}}),
        )?;
        assert_eq!(breaks(&s), 0);
        assert!(
            s.project
                .drawn_wires
                .iter()
                .any(|w| w.id != bus_id && w.net.is_some() && w.points.len() >= 2),
            "the member stub should survive a diagonal part move without the bus label"
        );
        Ok(())
    }

    #[test]
    fn net_disconnect_trims_the_drawn_wire_end() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, _) = wired(&mut s)?;
        let net = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == wire)
            .and_then(|w| w.net)
            .ok_or_else(missing)?;
        run(
            &mut s,
            "net.disconnect",
            json!({"net": net, "pins": [pin_of(r, "1")]}),
        )?;
        assert_eq!(net_on(&s, r, "1"), None);
        assert_eq!(breaks(&s), 0);
        assert!(
            s.project.drawn_wires.iter().all(|w| w.id != wire)
                || s.project
                    .drawn_wires
                    .iter()
                    .find(|w| w.id == wire)
                    .is_some_and(|w| w.points.len() < 2),
            "the wire should be gone or cut back"
        );
        Ok(())
    }

    #[test]
    fn dragging_a_wire_carries_an_end_on_its_bend() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 40.0, 15.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let p2 = pin_at(&s, b, "1")?;
        let bend = Point::new(p1.x, p2.y);
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, bend, p2],
                   "pins":[pin_of(a, "1"), pin_of(b, "1")],"net":net}),
        )?;
        let trunk = s.project.drawn_wires[0].id;
        let c = part(&mut s, bend.x, bend.y + 20.0, 0)?;
        let p3 = pin_at(&s, c, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[bend, p3], "pins":[pin_of(c, "1")], "net":net}),
        )?;
        let branch = s.project.drawn_wires[1].id;
        run(
            &mut s,
            "wire.move",
            json!({"id": trunk, "delta": {"x": 5.0, "y": 0.0}}),
        )?;
        let moved_bend = Point::new(bend.x + 5.0, bend.y);
        let branch_end = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == branch)
            .ok_or_else(missing)?
            .points[0];
        let branch_pts = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == branch)
            .ok_or_else(missing)?
            .points
            .clone();
        assert!(
            branch_end.distance(moved_bend) < 0.1,
            "the branch should follow the bend: {branch_end:?} vs {moved_bend:?}"
        );
        assert!(
            square(&branch_pts),
            "the branch should stay square when the trunk slides: {branch_pts:?}"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn disconnecting_one_end_of_a_two_pin_net_keeps_the_other_on_the_net() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 30.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let p2 = pin_at(&s, b, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, p2], "pins":[pin_of(a, "1"), pin_of(b, "1")], "net": net}),
        )?;
        run(
            &mut s,
            "net.disconnect",
            json!({"net": net, "pins": [pin_of(a, "1")]}),
        )?;
        assert_eq!(net_on(&s, a, "1"), None);
        assert_eq!(net_on(&s, b, "1"), Some(net));
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn dragging_a_plain_drawing_line_does_not_move_a_netted_wire_on_it() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 20.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let p2 = pin_at(&s, b, "1")?;
        run(
            &mut s,
            "wire.draw",
            json!({"points":[{"x":p1.x,"y":p1.y - 5.0},{"x":p2.x,"y":p1.y - 5.0}]}),
        )?;
        let line = s.project.drawn_wires[0].id;
        run(
            &mut s,
            "wire.place",
            json!({
                "points":[p1, Point::new(p1.x, p1.y - 5.0), Point::new(p2.x, p1.y - 5.0), p2],
                "pins":[pin_of(a, "1"), pin_of(b, "1")],
                "net": net
            }),
        )?;
        let signal = s.project.drawn_wires[1].id;
        let before = points(&s, signal)?;
        run(
            &mut s,
            "wire.move",
            json!({"id": line, "delta": {"x": 3.0, "y": 0.0}}),
        )?;
        assert_eq!(points(&s, signal)?, before);
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn dragging_a_bus_on_one_page_does_not_reach_stubs_on_another() -> Result<(), Error> {
        let mut s = Session::default();
        run(&mut s, "schematic.new_sheet", json!({"name":"Other"}))?;
        let other = s.project.sheets.last().ok_or_else(missing)?.id;
        run(
            &mut s,
            "wire.draw_bus",
            json!({"sheet": other, "name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_main = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != bus_id)
            .ok_or_else(missing)?
            .id;
        let r = part(&mut s, 15.0, 0.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_main,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        let stub_main = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.net.is_some())
            .ok_or_else(missing)?
            .id;
        let stub_before = points(&s, stub_main)?;
        let label_at = |s: &Session, page: Id| {
            s.project
                .labels
                .iter()
                .find(|l| l.kind == "bus" && s.project.schematic_label_page(l) == page)
                .map(|l| l.position)
        };
        let label_main_before = label_at(&s, 0).ok_or_else(missing)?;
        run(
            &mut s,
            "wire.move",
            json!({"id": bus_id, "delta": {"x": 0.0, "y": 4.0}}),
        )?;
        assert_eq!(points(&s, stub_main)?, stub_before);
        let label_other_before = label_at(&s, other).ok_or_else(missing)?;
        run(
            &mut s,
            "wire.move",
            json!({"id": bus_main, "delta": {"x": 0.0, "y": 4.0}}),
        )?;
        let label_main_after = label_at(&s, 0).ok_or_else(missing)?;
        assert_eq!(
            label_main_before.y + 4.0,
            label_main_after.y,
            "the moved bus label on Main should follow its bus"
        );
        let stub_after = points(&s, stub_main)?;
        assert_eq!(
            stub_after[0].y,
            stub_before[0].y + 4.0,
            "the Main stub tap should follow its bus"
        );
        let label_other_after = label_at(&s, other).ok_or_else(missing)?;
        assert_eq!(
            label_other_before, label_other_after,
            "the bus label on the other page should stay with its bus"
        );
        Ok(())
    }

    #[test]
    fn dragging_a_bus_does_not_move_a_signal_whose_first_point_lies_on_the_bus() -> Result<(), Error>
    {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let pin = pin_at(&s, r, "1")?;
        let tap = Point::new(5.0, 0.0);
        run(
            &mut s,
            "wire.place",
            json!({
                "points":[tap, pin],
                "pins":[pin_of(r, "1")],
                "net": net
            }),
        )?;
        let signal = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.net == Some(net))
            .ok_or_else(missing)?
            .id;
        let before = points(&s, signal)?;
        run(
            &mut s,
            "wire.move",
            json!({"id": bus_id, "delta": {"x": 0.0, "y": 3.0}}),
        )?;
        assert_eq!(
            points(&s, signal)?,
            before,
            "a non-member signal must not follow the bus drag"
        );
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
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn editing_a_bus_vertex_carries_its_member_stubs() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 5.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_id,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        let stub_id = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != bus_id && w.net.is_some())
            .ok_or_else(missing)?
            .id;
        let stub_before = points(&s, stub_id)?;
        run(
            &mut s,
            "wire.set_point",
            json!({"id": bus_id, "index": 1, "position": {"x": 10.0, "y": 2.0}}),
        )?;
        let stub_after = points(&s, stub_id)?;
        assert_ne!(
            stub_before, stub_after,
            "the stub tap should follow the bus"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn adding_a_bus_vertex_carries_its_member_stubs() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 5.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_id,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        let stub_id = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != bus_id && w.net.is_some())
            .ok_or_else(missing)?
            .id;
        let stub_before = points(&s, stub_id)?;
        run(
            &mut s,
            "wire.add_point",
            json!({"id": bus_id, "index": 1, "position": {"x": 10.0, "y": 3.0}}),
        )?;
        let stub_after = points(&s, stub_id)?;
        assert_ne!(stub_before, stub_after);
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn removing_a_bus_vertex_carries_its_member_stubs() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0},{"x":10.0,"y":5.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let r = part(&mut s, 15.0, 5.0, 0)?;
        run(
            &mut s,
            "wire.bus_entry",
            json!({
                "bus": bus_id,
                "member": 0,
                "at": {"x": 5.0, "y": 0.0},
                "pin": {"component": r, "pin": "1"}
            }),
        )?;
        let stub_id = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id != bus_id && w.net.is_some())
            .ok_or_else(missing)?
            .id;
        let stub_before = points(&s, stub_id)?;
        run(
            &mut s,
            "wire.remove_point",
            json!({"id": bus_id, "index": 1}),
        )?;
        let stub_after = points(&s, stub_id)?;
        assert_ne!(stub_before, stub_after);
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn removing_a_vertex_where_a_branch_ends_is_refused() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let c = part(&mut s, 20.0, 20.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let corner = Point::new(20.0, 0.0);
        let bend = Point::new(20.0, 20.0);
        let p3 = pin_at(&s, c, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, corner, bend, p3],
                   "pins":[pin_of(a, "1"), pin_of(c, "1")], "net":net}),
        )?;
        let trunk = s.project.drawn_wires[0].id;
        let b = part(&mut s, corner.x, corner.y + 15.0, 0)?;
        let p2 = pin_at(&s, b, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[corner, p2], "pins":[pin_of(b, "1")], "net":net}),
        )?;
        let branch = s.project.drawn_wires[1].id;
        let branch_before = points(&s, branch)?;
        assert!(
            matches!(
                s.execute("wire.remove_point", json!({"id": trunk, "index": 1}), None),
                Err(Error::Invalid(ref m)) if m.contains("another wire ends on this vertex")
            ),
            "removing a tee vertex should refuse while a branch ends there"
        );
        assert_eq!(
            points(&s, branch)?,
            branch_before,
            "the branch should be unchanged"
        );
        Ok(())
    }

    #[test]
    fn moving_one_wire_off_a_shared_pin_leaves_the_other_wire_on_the_pin() -> Result<(), Error> {
        let mut s = Session::default();
        let r = part(&mut s, 0.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let pin = pin_at(&s, r, "1")?;
        let away = Point::new(pin.x, pin.y - 15.0);
        let side = Point::new(pin.x - 15.0, pin.y);
        run(
            &mut s,
            "wire.place",
            json!({"points":[pin, away], "pins":[pin_of(r, "1")], "net": net}),
        )?;
        let stay = s.project.drawn_wires[0].id;
        run(
            &mut s,
            "wire.place",
            json!({"points":[pin, side], "pins":[pin_of(r, "1")], "net": net}),
        )?;
        let drag = s.project.drawn_wires[1].id;
        run(
            &mut s,
            "wire.set_point",
            json!({
                "id": drag,
                "index": 0,
                "position": {"x": side.x - 5.0, "y": side.y}
            }),
        )?;
        let pin_after = pin_at(&s, r, "1")?;
        let stay_start = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == stay)
            .ok_or_else(missing)?
            .points[0];
        assert!(
            stay_start.distance(pin_after) < 0.1,
            "the other wire should still end on the pin: {stay_start:?}"
        );
        let loose = pcbcraft_doc::schematic_wiring_breaks(&s.project)
            .iter()
            .filter(|b| b.code == "wire_loose_end")
            .count();
        assert_eq!(
            loose, 2,
            "wire.set_point can leave loose ends; the other wire should stay on the pin"
        );
        Ok(())
    }

    #[test]
    fn deleting_one_end_of_a_mid_wire_label_keeps_the_other_pin_on_its_net() -> Result<(), Error> {
        let mut s = Session::default();
        let r1 = part(&mut s, 0.0, 0.0, 0)?;
        let r2 = part(&mut s, 30.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, r1, "1")?;
        let p2 = pin_at(&s, r2, "1")?;
        let mid = Point::new(12.5, 0.0);
        let label = id_of(&run(
            &mut s,
            "label.place",
            json!({"kind":"label","net":net,"position":mid}),
        )?)?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, p2], "pins":[pin_of(r1, "1"), pin_of(r2, "1")], "net": net}),
        )?;
        run(&mut s, "object.delete", json!({"id": r2}))?;
        let pin1 = pin_at(&s, r1, "1")?;
        assert!(
            s.project
                .components
                .iter()
                .find(|c| c.id == r1)
                .and_then(|c| c.pins.iter().find(|p| p.number == "1"))
                .and_then(|p| p.net)
                == Some(net),
            "pin should stay on SIG after delete trims to the mid-wire label"
        );
        let label_pos = s
            .project
            .labels
            .iter()
            .find(|l| l.id == label)
            .map(|l| l.position)
            .ok_or_else(missing)?;
        assert!(
            s.project.drawn_wires.iter().any(|w| {
                w.net == Some(net)
                    && w.points.first() == Some(&pin1)
                    && w.points.last() == Some(&label_pos)
            }),
            "wire should run from R1 to the mid-wire label"
        );
        assert!(
            s.project
                .labels
                .iter()
                .any(|l| l.id == label && l.net == net),
            "label should remain"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn deleting_the_start_of_a_teed_trunk_trims_at_the_tee_not_the_far_symbol() -> Result<(), Error>
    {
        let mut s = Session::default();
        let r1 = part(&mut s, 0.0, 0.0, 0)?;
        let r3 = part(&mut s, 20.0, 30.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"GND"}))?)?;
        let p1 = pin_at(&s, r1, "1")?;
        let tee = Point::new(20.0, 0.0);
        let p3 = pin_at(&s, r3, "1")?;
        let sym = Point::new(45.0, 0.0);
        run(
            &mut s,
            "label.place",
            json!({"kind":"power","name":"GND","position":sym}),
        )?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, tee, sym],
                   "pins":[pin_of(r1, "1")],"net": net}),
        )?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[tee, p3], "pins":[pin_of(r3, "1")], "net": net}),
        )?;
        assert_eq!(breaks(&s), 0);
        run(&mut s, "object.delete", json!({"id": r1}))?;
        assert_eq!(
            net_on(&s, r3, "1"),
            Some(net),
            "R3 should stay on GND when the trunk is trimmed at the tee"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn nudging_a_net_label_slides_the_wire_leg_to_it() -> Result<(), Error> {
        let mut s = Session::default();
        let r = part(&mut s, 0.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let pin = pin_at(&s, r, "1")?;
        let at = Point::new(pin.x - 12.0, pin.y);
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
            "object.nudge",
            json!({"id":label,"dx":5.0,"dy":0.0}),
        )?;
        let to = Point::new(at.x + 5.0, at.y);
        let pts = points(&s, wire)?;
        assert!(joins(&pts, pin, to), "{pts:?}");
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn teeing_into_a_trunk_leaves_a_branch_at_a_later_vertex() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let c = part(&mut s, 20.0, 20.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let corner = Point::new(20.0, 0.0);
        let bend = Point::new(20.0, 20.0);
        let p3 = pin_at(&s, c, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, corner, bend, p3],
                   "pins":[pin_of(a, "1"), pin_of(c, "1")], "net":net}),
        )?;
        let trunk = s.project.drawn_wires[0].id;
        let b = part(&mut s, corner.x, corner.y + 15.0, 0)?;
        let p2 = pin_at(&s, b, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[corner, p2], "pins":[pin_of(b, "1")], "net":net}),
        )?;
        let branch = s.project.drawn_wires[1].id;
        let tee = Point::new(10.0, 0.0);
        run(
            &mut s,
            "wire.place",
            json!({
                "points":[tee, Point::new(5.0, 0.0)],
                "tee": {"wire": trunk, "at": {"x": tee.x, "y": tee.y}}
            }),
        )?;
        let branch_start = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == branch)
            .ok_or_else(missing)?
            .points[0];
        assert!(
            branch_start.distance(corner) < 0.1,
            "the branch should stay at the corner: {:?} vs {:?}",
            branch_start,
            corner
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn splitting_a_trunk_leaves_a_branch_at_a_later_vertex() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let c = part(&mut s, 20.0, 20.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let corner = Point::new(20.0, 0.0);
        let bend = Point::new(20.0, 20.0);
        let p3 = pin_at(&s, c, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[p1, corner, bend, p3],
                   "pins":[pin_of(a, "1"), pin_of(c, "1")], "net":net}),
        )?;
        let trunk = s.project.drawn_wires[0].id;
        let b = part(&mut s, corner.x, corner.y + 15.0, 0)?;
        let p2 = pin_at(&s, b, "1")?;
        run(
            &mut s,
            "wire.place",
            json!({"points":[corner, p2], "pins":[pin_of(b, "1")], "net":net}),
        )?;
        let branch = s.project.drawn_wires[1].id;
        run(
            &mut s,
            "wire.split",
            json!({"id": trunk, "at": {"x": 10.0, "y": 0.0}}),
        )?;
        let branch_start = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == branch)
            .ok_or_else(missing)?
            .points[0];
        assert!(
            branch_start.distance(corner) < 0.1,
            "the branch should stay at the corner: {:?} vs {:?}",
            branch_start,
            corner
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn a_signal_starting_on_a_plain_line_is_not_held_by_it() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG1"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let on_line = Point::new(p1.x + 10.0, p1.y - 5.0);
        run(
            &mut s,
            "wire.draw",
            json!({"points":[
                {"x":p1.x,"y":p1.y - 5.0},
                {"x":on_line.x + 10.0,"y":on_line.y}
            ]}),
        )?;
        run(
            &mut s,
            "wire.place",
            json!({
                "points":[on_line, p1],
                "pins":[pin_of(a, "1")],
                "net": net
            }),
        )?;
        assert!(
            breaks(&s) > 0,
            "the end on the plain line should count as loose even when the net name looks like a bus member"
        );
        Ok(())
    }

    #[test]
    fn a_chained_paste_does_not_leave_a_loose_netted_end() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 30.0, 0.0, 0)?;
        let c = part(&mut s, 15.0, 12.0, 0)?;
        let net = id_of(&run(&mut s, "net.create", json!({"name":"SIG"}))?)?;
        let p1 = pin_at(&s, a, "1")?;
        let p2 = pin_at(&s, b, "1")?;
        let p3 = pin_at(&s, c, "1")?;
        let mid = Point::new(15.0, 0.0);
        let branch = id_of(&run(
            &mut s,
            "wire.place",
            json!({
                "points":[p2, mid],
                "pins":[pin_of(b, "1")],
                "net": net
            }),
        )?)?;
        run(
            &mut s,
            "wire.place",
            json!({
                "points":[p1, mid],
                "pins":[pin_of(a, "1")],
                "net": net
            }),
        )?;
        let loose = id_of(&run(
            &mut s,
            "wire.place",
            json!({
                "points":[mid, p3],
                "pins":[pin_of(c, "1")],
                "net": net
            }),
        )?)?;
        assert_eq!(breaks(&s), 0);
        let copied = run(
            &mut s,
            "selection.copy_text",
            json!({"ids":[branch, loose]}),
        )?;
        let before = s.project.drawn_wires.len();
        run(
            &mut s,
            "selection.paste",
            json!({"text":copied["text"],"offset":{"x":50.0,"y":0.0}}),
        )?;
        let pasted: Vec<Id> = s
            .project
            .drawn_wires
            .iter()
            .skip(before)
            .map(|w| w.id)
            .collect();
        assert_eq!(pasted.len(), 2, "paste should add the two chained wires");
        let pasted_breaks: usize = pcbcraft_doc::schematic_wiring_breaks(&s.project)
            .into_iter()
            .filter(|b| b.objects.iter().any(|id| pasted.contains(id)))
            .count();
        assert_eq!(
            pasted_breaks,
            0,
            "{:?}",
            pcbcraft_doc::schematic_wiring_breaks(&s.project)
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    fn spot(a: Point, b: Point) -> bool {
        a.distance(b) < 0.05
    }

    #[test]
    fn wire_between_two_power_symbols_merges_their_nets() -> Result<(), Error> {
        let mut s = Session::default();
        let (a, net_a) = port(&mut s, "3V3", Point::new(0.0, 0.0))?;
        let (b, net_b) = port(&mut s, "GND", Point::new(30.0, 0.0))?;
        assert_ne!(
            net_a, net_b,
            "the two symbols should start on different nets"
        );
        run(
            &mut s,
            "wire.place",
            json!({
                "points": [{"x": 0.0, "y": 0.0}, {"x": 30.0, "y": 0.0}],
                "labels": [a, b],
                "net": net_a
            }),
        )?;
        assert_eq!(
            net_of(&s, b)?,
            net_a,
            "the far symbol should join the chosen net"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn more_than_128_moves_carry_wiring_in_one_follow_pass() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, _) = wired(&mut s)?;
        let before = points(&s, wire)?;
        let mut ids = vec![r];
        for i in 0..128_u32 {
            ids.push(part(&mut s, f64::from(i), -80.0, 0)?);
        }
        run(
            &mut s,
            "selection.translate",
            json!({"ids": ids, "dx": 2.54, "dy": 0.0}),
        )?;
        let after = points(&s, wire)?;
        let moved_pin = pin_at(&s, r, "1")?;
        assert!(
            after.first().is_some_and(|p| p.distance(moved_pin) < 0.05),
            "the wire should follow its part across a 129-id translate: pin {:?}, wire {:?} -> {:?}",
            moved_pin,
            before,
            after
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn more_than_128_moves_in_one_batch_is_one_undo_step() -> Result<(), Error> {
        let mut s = Session::default();
        let mut ids = vec![];
        for i in 0..130_u32 {
            ids.push(part(&mut s, f64::from(i), 0.0, 0)?);
        }
        let undo_before = s.undo.len();
        run(
            &mut s,
            "selection.translate",
            json!({"ids": ids, "dx": 1.0, "dy": 0.0}),
        )?;
        assert_eq!(
            s.undo.len(),
            undo_before + 1,
            "a 130-id translate should be one undo step"
        );
        for (i, id) in ids.iter().enumerate() {
            let c = s.project.component(*id).ok_or_else(missing)?;
            let expect = f64::from(i as u32) + 1.0;
            assert!(
                (c.position.x - expect).abs() < 1e-6,
                "part {id} should sit at x={expect}, not {:?}",
                c.position
            );
        }
        Ok(())
    }

    #[test]
    fn moving_two_selected_wires_together_carries_their_joint() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 10.0, 10.0, 0)?;
        let p1 = pin_at(&s, a, "1")?;
        let p2 = pin_at(&s, b, "1")?;
        let joint = Point::new(10.0, 0.0);
        let net = id_of(&run(&mut s, "net.create", json!({"name":"J"}))?)?;
        run(
            &mut s,
            "net.connect",
            json!({"net":net,"pins":[pin_of(a,"1"),pin_of(b,"1")]}),
        )?;
        let wire_a = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[p1,joint],"pins":[pin_of(a,"1")],"net":net}),
        )?)?;
        let wire_b = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[joint,p2],"pins":[pin_of(b,"1")],"net":net}),
        )?)?;
        let before_a = points(&s, wire_a)?;
        s.batch(
            &[wire_a, wire_b].map(|id| Command {
                command: "wire.move".into(),
                params: json!({"id":id,"delta":{"x":0.0,"y":5.0}}),
            }),
            None,
        )?;
        let after_a = points(&s, wire_a)?;
        let after_b = points(&s, wire_b)?;
        let shifted_joint = Point::new(joint.x, joint.y + 5.0);
        assert!(
            after_a.iter().any(|q| spot(*q, shifted_joint)),
            "wire A should meet wire B at the moved joint: {after_a:?}"
        );
        assert!(
            after_b.iter().any(|q| spot(*q, shifted_joint)),
            "wire B should meet wire A at the moved joint: {after_b:?}"
        );
        assert!(
            !after_a.iter().any(|q| spot(*q, joint)),
            "wire A should not keep a leg at the old joint: {before_a:?} -> {after_a:?}"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn moving_all_three_parts_of_a_tee_keeps_every_leg_joined() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 40.0, 0.0, 0)?;
        let c = part(&mut s, 20.0, -20.0, 0)?;
        let tee = Point::new(20.0, 0.0);
        let net = id_of(&run(&mut s, "net.create", json!({"name":"T"}))?)?;
        run(
            &mut s,
            "net.connect",
            json!({"net":net,"pins":[pin_of(a,"2"),pin_of(b,"1"),pin_of(c,"1")]}),
        )?;
        let pa = pin_at(&s, a, "2")?;
        let pb = pin_at(&s, b, "1")?;
        let pc = pin_at(&s, c, "1")?;
        id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[pa,tee],"pins":[pin_of(a,"2")],"net":net}),
        )?)?;
        id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[tee,pb],"pins":[pin_of(b,"1")],"net":net}),
        )?)?;
        id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[tee,pc],"pins":[pin_of(c,"1")],"net":net}),
        )?)?;
        run(
            &mut s,
            "selection.translate",
            json!({"ids":[a,b,c],"dx":5.0,"dy":3.0}),
        )?;
        let shared = s
            .project
            .drawn_wires
            .iter()
            .filter(|w| w.net == Some(net))
            .all(|w| w.points.iter().any(|q| spot(*q, tee)));
        assert!(shared, "every leg should still meet at the tee");
        for (id, number) in [(a, "2"), (b, "1"), (c, "1")] {
            let pin = pin_at(&s, id, number)?;
            let wired = s
                .project
                .drawn_wires
                .iter()
                .any(|w| w.points.iter().any(|q| spot(*q, pin)));
            assert!(wired, "a leg should follow each moved pin: {pin:?}");
        }
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn moving_a_tee_selection_with_its_dot_keeps_the_dot_on_the_wires() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 40.0, 0.0, 0)?;
        let c = part(&mut s, 20.0, -20.0, 0)?;
        let tee = Point::new(20.0, 0.0);
        let net = id_of(&run(&mut s, "net.create", json!({"name":"T"}))?)?;
        run(
            &mut s,
            "net.connect",
            json!({"net":net,"pins":[pin_of(a,"2"),pin_of(b,"1"),pin_of(c,"1")]}),
        )?;
        let pa = pin_at(&s, a, "2")?;
        let pb = pin_at(&s, b, "1")?;
        let pc = pin_at(&s, c, "1")?;
        id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[pa,tee],"pins":[pin_of(a,"2")],"net":net}),
        )?)?;
        id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[tee,pb],"pins":[pin_of(b,"1")],"net":net}),
        )?)?;
        id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[tee,pc],"pins":[pin_of(c,"1")],"net":net}),
        )?)?;
        let junction = id_of(&run(
            &mut s,
            "label.place",
            json!({"kind":"junction","net":net,"position":tee}),
        )?)?;
        run(
            &mut s,
            "selection.translate",
            json!({"ids":[a,b,c,junction],"dx":5.0,"dy":3.0}),
        )?;
        let junction_pos = s
            .project
            .labels
            .iter()
            .find(|l| l.id == junction)
            .ok_or_else(missing)?
            .position;
        assert!(
            spot(junction_pos, tee),
            "the junction should stay on the tee"
        );
        let on_wire = s
            .project
            .drawn_wires
            .iter()
            .filter(|w| w.net == Some(net))
            .all(|w| w.points.iter().any(|q| spot(*q, junction_pos)));
        assert!(on_wire, "every leg should still meet at the dot");
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn box_selecting_a_bus_label_moves_the_bus_polyline() -> Result<(), Error> {
        let mut s = Session::default();
        run(
            &mut s,
            "wire.draw_bus",
            json!({"name":"DB*8","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}]}),
        )?;
        let bus_id = s.project.drawn_wires[0].id;
        let label_id = s
            .project
            .labels
            .iter()
            .find(|l| l.kind == "bus")
            .ok_or_else(missing)?
            .id;
        let head_before = s.project.drawn_wires[0]
            .points
            .first()
            .copied()
            .ok_or_else(missing)?;
        run(
            &mut s,
            "selection.translate",
            json!({"ids":[label_id],"dx":4.0,"dy":0.0}),
        )?;
        let head_after = s
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == bus_id)
            .and_then(|w| w.points.first())
            .copied()
            .ok_or_else(missing)?;
        let expect = Point::new(head_before.x + 4.0, head_before.y);
        assert!(
            head_after.distance(expect) < 0.1,
            "the bus should move with its label: {head_after:?}"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn batch_with_129_commands_is_rejected() -> Result<(), Error> {
        let mut s = Session::default();
        let id = part(&mut s, 0.0, 0.0, 0)?;
        let cmds: Vec<Command> = (0..129)
            .map(|_| Command {
                command: "object.nudge".into(),
                params: json!({"id": id, "dx": 1.0, "dy": 0.0}),
            })
            .collect();
        assert!(
            matches!(
                s.batch(&cmds, None),
                Err(Error::Invalid(ref m)) if m.contains("batch must contain")
            ),
            "engine batch must stay capped at 128 commands"
        );
        Ok(())
    }

    #[test]
    fn selection_translate_on_the_board_does_not_run_auto_sync() -> Result<(), Error> {
        let mut s = Session::default();
        assert!(s.project.auto_sync);
        let r1 = part(&mut s, 10.0, 10.0, 0)?;
        let r2 = part(&mut s, 30.0, 10.0, 0)?;
        assert_eq!(s.project.board.footprints.len(), 2);
        let fp2 = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == r2)
            .ok_or_else(missing)?
            .id;
        run(&mut s, "object.delete", json!({"id": fp2}))?;
        assert_eq!(s.project.board.footprints.len(), 1);
        let footprint_ids: Vec<Id> = s.project.board.footprints.iter().map(|f| f.id).collect();
        run(
            &mut s,
            "selection.translate",
            json!({"ids": [r1, r2], "dx": 5.0, "dy": 0.0}),
        )?;
        assert_eq!(
            s.project.board.footprints.len(),
            1,
            "moving two parts must not run board sync and recreate a removed footprint"
        );
        assert_eq!(
            s.project
                .board
                .footprints
                .iter()
                .map(|f| f.id)
                .collect::<Vec<_>>(),
            footprint_ids
        );
        assert!(
            s.project.board.footprints.iter().all(|f| f.component != r2),
            "the part without a footprint should stay off the board"
        );
        Ok(())
    }

    #[test]
    fn selection_translate_then_nudge_in_one_batch_follows_once() -> Result<(), Error> {
        let mut s = Session::default();
        let (r, wire, at) = wired(&mut s)?;
        let pin_before = pin_at(&s, r, "1")?;
        s.batch(
            &[
                Command {
                    command: "selection.translate".into(),
                    params: json!({"ids": [r], "dx": 5.0, "dy": 0.0}),
                },
                Command {
                    command: "object.nudge".into(),
                    params: json!({"id": r, "dx": 0.0, "dy": 3.0}),
                },
            ],
            None,
        )?;
        let expect_pin = Point::new(pin_before.x + 5.0, pin_before.y + 3.0);
        let wire_pts = points(&s, wire)?;
        assert!(
            wire_pts
                .first()
                .is_some_and(|p| p.distance(expect_pin) < 0.05),
            "translate then nudge in one batch should leave one wire end on the pin: pin {expect_pin:?}, wire {wire_pts:?}"
        );
        assert!(
            joins(&wire_pts, expect_pin, at),
            "the other end should still reach the power port: port {at:?}, wire {wire_pts:?}"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn selection_translate_between_wire_moves_keeps_joint_tracking() -> Result<(), Error> {
        let mut s = Session::default();
        let a = part(&mut s, 0.0, 0.0, 0)?;
        let b = part(&mut s, 10.0, 10.0, 0)?;
        let other = part(&mut s, 80.0, 80.0, 0)?;
        let p1 = pin_at(&s, a, "1")?;
        let p2 = pin_at(&s, b, "1")?;
        let joint = Point::new(10.0, 0.0);
        let net = id_of(&run(&mut s, "net.create", json!({"name":"J"}))?)?;
        run(
            &mut s,
            "net.connect",
            json!({"net":net,"pins":[pin_of(a,"1"),pin_of(b,"1")]}),
        )?;
        let wire_a = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[p1,joint],"pins":[pin_of(a,"1")],"net":net}),
        )?)?;
        let wire_b = id_of(&run(
            &mut s,
            "wire.place",
            json!({"points":[joint,p2],"pins":[pin_of(b,"1")],"net":net}),
        )?)?;
        let delta = json!({"x": 0.0, "y": 5.0});
        s.batch(
            &[
                Command {
                    command: "wire.move".into(),
                    params: json!({"id": wire_a, "delta": delta.clone()}),
                },
                Command {
                    command: "selection.translate".into(),
                    params: json!({"ids": [other], "dx": 1.0, "dy": 0.0}),
                },
                Command {
                    command: "wire.move".into(),
                    params: json!({"id": wire_b, "delta": delta}),
                },
            ],
            None,
        )?;
        let shifted_joint = Point::new(joint.x, joint.y + 5.0);
        let after_a = points(&s, wire_a)?;
        let after_b = points(&s, wire_b)?;
        assert!(
            after_a.iter().any(|q| spot(*q, shifted_joint)),
            "wire A should still meet wire B after translate sat between the moves: {after_a:?}"
        );
        assert!(
            after_b.iter().any(|q| spot(*q, shifted_joint)),
            "wire B should still meet wire A after translate sat between the moves: {after_b:?}"
        );
        assert_eq!(breaks(&s), 0);
        Ok(())
    }

    #[test]
    fn selection_translate_moves_more_than_512_parts() -> Result<(), Error> {
        let mut s = Session::default();
        let mut ids = vec![];
        for i in 0..513_u32 {
            ids.push(part(&mut s, f64::from(i), 0.0, 0)?);
        }
        let undo_before = s.undo.len();
        run(
            &mut s,
            "selection.translate",
            json!({"ids": ids, "dx": 1.0, "dy": 0.0}),
        )?;
        assert_eq!(
            s.undo.len(),
            undo_before + 1,
            "a large selection move should be one undo step"
        );
        for (i, id) in ids.iter().enumerate() {
            let c = s.project.component(*id).ok_or_else(missing)?;
            let expect = f64::from(i as u32) + 1.0;
            assert!(
                (c.position.x - expect).abs() < 1e-6,
                "part {id} should sit at x={expect}, not {:?}",
                c.position
            );
        }
        Ok(())
    }
}
