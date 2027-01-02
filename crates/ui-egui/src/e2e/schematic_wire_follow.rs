//! Draw wiring with the real controls, move and delete parts, and read the
//! drawing against the netlist (#1077, #1079).

use super::super::*;
use super::modifiers::{click, drag, sample, screen_of};
use super::support::*;
use egui::Modifiers;
use pcbcraft_geom::Point;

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

fn tap_world(ctx: &egui::Context, app: &mut App, at: Point) {
    let at = screen_of(app, at);
    click(ctx, app, at, Modifiers::NONE);
}

/// A resistor on the page being shown, and where its pin 1 is.
fn resistor(app: &mut App, dx: f64, dy: f64) -> Result<(Id, Point), String> {
    let c = app.schematic.center;
    let params = app.on_current_page(
        json!({"kind":"resistor","position":canvas::snap(Point::new(c.x + dx, c.y + dy))}),
    );
    app.run("component.add", params);
    let part = app
        .project
        .components
        .last()
        .ok_or("the resistor should be placed")?;
    let pin = part.pin_position("1").ok_or("pin 1 should be placed")?;
    Ok((part.id, pin))
}

/// Place a 3V3 symbol at `at` with the Power symbol tool.
fn power_symbol(
    ctx: &egui::Context,
    app: &mut App,
    at: Point,
) -> Result<pcbcraft_doc::Label, String> {
    tap_strip(ctx, app, "icon:tool-power")?;
    tap_world(ctx, app, at);
    app.project
        .labels
        .last()
        .cloned()
        .ok_or_else(|| format!("the symbol should be placed: {}", app.message))
}

/// Place a GND power symbol at `at` with the engine so tests can clash nets.
fn gnd_power_symbol(app: &mut App, at: Point) -> Result<pcbcraft_doc::Label, String> {
    app.run("net.create", json!({"name": "GND"}));
    let net = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .ok_or("GND net")?
        .id;
    app.run(
        "label.place",
        json!({
            "kind": "power",
            "name": "GND",
            "style": "bar",
            "position": {"x": at.x, "y": at.y},
            "rotation": 0.0,
            "net": net
        }),
    );
    app.project
        .labels
        .last()
        .cloned()
        .ok_or_else(|| format!("the GND symbol should be placed: {}", app.message))
}

fn pin_of(app: &App, part: Id) -> Result<Point, String> {
    app.project
        .component(part)
        .and_then(|c| c.pin_position("1"))
        .ok_or_else(|| "pin 1 should still exist".into())
}

fn wiring_findings(app: &App) -> Vec<String> {
    pcbcraft_doc::schematic_wiring_breaks(&app.project)
        .into_iter()
        .map(|b| b.message)
        .collect()
}

#[test]
fn a_newcomer_wires_a_resistor_to_3v3_and_drags_the_resistor() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let (r, pin) = resistor(&mut app, 0.0, 18.0)?;
    let port = power_symbol(&ctx, &mut app, Point::new(pin.x - 12.0, pin.y - 14.0))?;
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    tap_world(&ctx, &mut app, pin);
    tap_world(&ctx, &mut app, Point::new(port.position.x, pin.y));
    tap_world(&ctx, &mut app, port.position);
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or_else(|| format!("a wire should exist: {}", app.message))?
        .id;
    let part = app.project.component(r).ok_or("part")?.position;
    let from = screen_of(&app, part);
    let to = screen_of(&app, Point::new(part.x + 22.0, part.y - 9.0));
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    let moved_pin = pin_of(&app, r)?;
    assert!(moved_pin.distance(pin) > 1.0, "the resistor should move");
    let points = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    assert!(
        joins(&points, moved_pin, port.position),
        "the wire should stay on pin 1 and the 3V3 symbol: {points:?}"
    );
    assert!(square(&points), "the wire should stay square: {points:?}");
    let (_, pin2) = resistor(&mut app, 40.0, 18.0)?;
    let port2 = power_symbol(&ctx, &mut app, Point::new(pin2.x - 12.0, pin2.y - 14.0))?;
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    tap_world(&ctx, &mut app, pin2);
    tap_world(&ctx, &mut app, Point::new(port2.position.x, pin2.y));
    tap_world(&ctx, &mut app, port2.position);
    let wire2 = app
        .project
        .drawn_wires
        .last()
        .ok_or_else(|| format!("a wire should exist: {}", app.message))?
        .id;
    let mid = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire2)
        .ok_or("wire")?
        .points
        .windows(2)
        .next()
        .map(|s| Point::new((s[0].x + s[1].x) / 2.0, (s[0].y + s[1].y) / 2.0))
        .ok_or("the wire has a segment")?;
    tap_world(&ctx, &mut app, mid);
    assert_eq!(app.selected, Some(wire2), "a click should select the wire");
    assert_eq!(app.highlight_net, Some(port2.net), "and light its net");
    key(&ctx, &mut app, egui::Key::Delete);
    assert!(
        !app.project.drawn_wires.iter().any(|w| w.id == wire2),
        "deleting the wire should remove it: {}",
        app.message
    );
    assert_eq!(
        app.highlight_net, None,
        "deleting the selected wire should put out its net"
    );
    Ok(())
}

#[test]
fn a_newcomer_starts_a_wire_on_a_power_symbol() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let (r, pin) = resistor(&mut app, 0.0, 18.0)?;
    let port = power_symbol(&ctx, &mut app, Point::new(pin.x - 12.0, pin.y - 14.0))?;
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    tap_world(&ctx, &mut app, port.position);
    tap_world(&ctx, &mut app, Point::new(port.position.x, pin.y));
    tap_world(&ctx, &mut app, pin);
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or_else(|| format!("a wire should exist: {}", app.message))?;
    assert!(joins(&wire.points, pin, port.position), "{:?}", wire.points);
    assert_eq!(wire.net, Some(port.net));
    assert_eq!(
        app.project.component(r).and_then(|c| c.pins.first()?.net),
        Some(port.net),
        "pin 1 joins 3V3"
    );
    Ok(())
}

#[test]
fn a_newcomer_is_prompted_when_wiring_one_power_symbol_to_another_on_a_different_net()
-> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let v3 = power_symbol(&ctx, &mut app, Point::new(0.0, 0.0))?;
    let gnd = gnd_power_symbol(&mut app, Point::new(30.0, 0.0))?;
    let wires_before = app.project.drawn_wires.len();
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    tap_world(&ctx, &mut app, v3.position);
    tap_world(&ctx, &mut app, gnd.position);
    let prompted = waits_until(&ctx, &mut app, |app| on_screen(&ctx, app, "button:Cancel"));
    assert!(
        prompted,
        "clashing nets should open the choose-net prompt instead of placing: {}",
        app.message
    );
    assert_eq!(
        app.project.drawn_wires.len(),
        wires_before,
        "no wire should be placed until the user picks a net"
    );
    assert_ne!(
        v3.net, gnd.net,
        "the sample symbols should sit on different nets"
    );
    tap_id(&ctx, &mut app, "button:Use selected net")?;
    assert_eq!(
        app.project.drawn_wires.len(),
        wires_before + 1,
        "confirming a net should place one wire that joins both symbols: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_is_prompted_when_teeing_from_a_power_symbol_onto_a_wire_on_another_net()
-> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    app.run("net.create", json!({"name": "GND"}));
    let gnd = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .ok_or("GND net")?
        .id;
    app.run(
        "wire.place",
        json!({
            "points": [{"x": 0.0, "y": 20.0}, {"x": 50.0, "y": 20.0}],
            "net": gnd
        }),
    );
    let v3 = power_symbol(&ctx, &mut app, Point::new(25.0, 0.0))?;
    let wires_before = app.project.drawn_wires.len();
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    tap_world(&ctx, &mut app, v3.position);
    tap_world(&ctx, &mut app, Point::new(25.0, 20.0));
    let prompted = waits_until(&ctx, &mut app, |app| on_screen(&ctx, app, "button:Cancel"));
    assert!(
        prompted,
        "teeing 3V3 onto a GND wire should ask for a net: {}",
        app.message
    );
    assert_eq!(
        app.project.drawn_wires.len(),
        wires_before,
        "the GND wire should not gain a false junction"
    );
    tap_id(&ctx, &mut app, "button:Use selected net")?;
    let placed = app.project.drawn_wires.len();
    assert!(
        placed > wires_before,
        "confirming a net should tee onto the trunk without leaving loose ends: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_wires_on_a_second_page_and_it_stays_there() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    app.run("schematic.new_sheet", json!({"name":"Two"}));
    let page = app.project.sheets.last().ok_or("a second page")?.id;
    app.show_page(page);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let (r, pin) = resistor(&mut app, 0.0, 0.0)?;
    let port = power_symbol(&ctx, &mut app, Point::new(pin.x - 12.0, pin.y - 14.0))?;
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    tap_world(&ctx, &mut app, pin);
    tap_world(&ctx, &mut app, Point::new(port.position.x, pin.y));
    tap_world(&ctx, &mut app, port.position);
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or_else(|| format!("a wire should exist: {}", app.message))?
        .id;
    let before = app.project.component(r).ok_or("part")?.position;
    let from = screen_of(&app, before);
    let to = screen_of(&app, Point::new(before.x + 20.0, before.y + 8.0));
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    let after = app.project.component(r).ok_or("part")?.position;
    assert!(
        before.distance(after) > 5.0,
        "the resistor should move with the drag: {before:?} -> {after:?}"
    );
    for id in [wire, port.id] {
        assert!(app.project.on_schematic_page(page, id), "object {id}");
        assert!(!app.project.on_schematic_page(0, id), "object {id}");
    }
    Ok(())
}

#[test]
fn a_newcomer_group_move_slides_both_wired_parts_when_a_junction_in_the_selection_stays_behind()
-> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, _) = resistor(&mut app, 0.0, 0.0)?;
    let (b, _) = resistor(&mut app, 50.0, 18.0)?;
    let from = app
        .project
        .component(a)
        .and_then(|c| c.pin_position("2"))
        .ok_or("pin 2 should exist on the first part")?;
    let to = pin_of(&app, b)?;
    app.run("net.create", json!({"name": "SIG"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    let mid = Point::new((from.x + to.x) / 2.0, from.y);
    let elbow = Point::new(mid.x, to.y);
    app.run(
        "wire.place",
        json!({
            "points": [from, mid, elbow, to],
            "pins": [
                {"component": a, "pin": "2"},
                {"component": b, "pin": "1"}
            ],
            "net": net
        }),
    );
    app.run(
        "label.place",
        json!({"kind": "junction", "net": net, "position": elbow}),
    );
    let junction = app
        .project
        .labels
        .last()
        .ok_or("the junction should be placed")?
        .id;
    let pos_a = app.project.component(a).ok_or("part a")?.position;
    let pos_b = app.project.component(b).ok_or("part b")?.position;
    let junction_at = app
        .project
        .labels
        .iter()
        .find(|l| l.id == junction)
        .ok_or("junction")?
        .position;
    let dx = to.x - elbow.x;
    assert!(
        dx > 1.0,
        "the elbow should sit before the far pin so the junction slide lands on that vertex: elbow={elbow:?} to={to:?}"
    );
    let Ok(session) = app.session.lock() else {
        return Err("the engine session should be available".into());
    };
    let move_a = pcbcraft_engine::Command {
        command: "component.move".into(),
        params: json!({"id": a, "position": {"x": pos_a.x + dx, "y": pos_a.y}}),
    };
    let move_b = pcbcraft_engine::Command {
        command: "component.move".into(),
        params: json!({"id": b, "position": {"x": pos_b.x + dx, "y": pos_b.y}}),
    };
    let move_j = pcbcraft_engine::Command {
        command: "label.move".into(),
        params: json!({
            "id": junction,
            "position": {"x": junction_at.x + dx, "y": junction_at.y}
        }),
    };
    assert!(
        session
            .peek("component.move", move_a.params.clone())
            .is_ok()
            && session
                .peek("component.move", move_b.params.clone())
                .is_ok()
            && session.peek("label.move", move_j.params.clone()).is_ok(),
        "each move should pass a lone peek before the parts slide"
    );
    assert!(
        session
            .preview(&[move_a.clone(), move_b.clone(), move_j.clone()])
            .is_err(),
        "the batch should refuse once the parts slide and the junction target is no longer on the wire"
    );
    assert!(
        session.preview(&[move_a, move_b]).is_ok(),
        "both parts should preflight together"
    );
    drop(session);
    app.set_selection(vec![a, b, junction]);
    let rev = app.revision;
    app.move_selection(dx, 0.0);
    assert_eq!(
        app.revision,
        rev + 1,
        "the parts should commit when preflight accepts them: {}",
        app.message
    );
    let after_a = app.project.component(a).ok_or("part a")?.position;
    let after_b = app.project.component(b).ok_or("part b")?.position;
    assert!(
        (after_a.x - pos_a.x - dx).abs() < 1e-9 && (after_b.x - pos_b.x - dx).abs() < 1e-9,
        "wired parts should move together: {:?} {:?}",
        after_a,
        after_b
    );
    let still = app
        .project
        .labels
        .iter()
        .find(|l| l.id == junction)
        .ok_or("junction")?
        .position;
    assert!(
        still.distance(junction_at) < 0.05,
        "the junction should stay put when it cannot move yet: {:?}",
        still
    );
    assert!(
        app.message.contains("stayed") || app.message.contains("together"),
        "the status should mention the refused junction: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_group_move_leaves_behind_only_the_parts_that_are_refused() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, _) = resistor(&mut app, 0.0, 0.0)?;
    let (b, _) = resistor(&mut app, 50.0, 18.0)?;
    // Parts at the edge of the coordinate range, which a nudge right leaves.
    let mut stuck = Vec::new();
    for y in [0.0, 20.0] {
        let (id, _) = resistor(&mut app, 0.0, 40.0 + y)?;
        app.run(
            "component.move",
            json!({"id": id, "position": {"x": 99_999.0, "y": y}}),
        );
        stuck.push(id);
    }
    let at = |app: &App, id: Id| -> Result<Point, String> {
        Ok(app.project.component(id).ok_or("part")?.position)
    };
    for count in [1, 2] {
        let mut picked = vec![a];
        picked.extend(&stuck[..count]);
        picked.push(b);
        let before: Vec<Point> = picked
            .iter()
            .map(|id| at(&app, *id))
            .collect::<Result<_, _>>()?;
        app.set_selection(picked.clone());
        app.move_selection(10.0, 0.0);
        for (id, was) in picked.iter().zip(before) {
            let moved = at(&app, *id)?.x - was.x;
            let expected = if stuck.contains(id) { 0.0 } else { 10.0 };
            assert!(
                (moved - expected).abs() < 1e-6,
                "part {id} of {count} refused moved {moved}: {}",
                app.message
            );
        }
        assert!(
            app.message.contains("stayed") || app.message.contains("invalid component"),
            "the status says why parts stayed: {}",
            app.message
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_group_move_slides_wired_parts_together_when_a_refused_part_sits_in_the_selection()
-> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, _) = resistor(&mut app, 0.0, 0.0)?;
    let (b, _) = resistor(&mut app, 50.0, 0.0)?;
    let from = app
        .project
        .component(a)
        .and_then(|c| c.pin_position("2"))
        .ok_or("pin 2 should exist on the first part")?;
    let to = pin_of(&app, b)?;
    app.run("net.create", json!({"name": "SIG"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    app.run(
        "wire.place",
        json!({
            "points": [from, to],
            "pins": [
                {"component": a, "pin": "2"},
                {"component": b, "pin": "1"}
            ],
            "net": net
        }),
    );
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or("the wire should be placed")?
        .id;
    app.run(
        "label.place",
        json!({"kind": "junction", "net": net, "position": from}),
    );
    let junction = app
        .project
        .labels
        .last()
        .filter(|l| l.kind == "junction")
        .ok_or("the junction should be placed")?
        .id;
    let (stuck, _) = resistor(&mut app, 0.0, 40.0)?;
    app.run(
        "component.move",
        json!({"id": stuck, "position": {"x": 99_999.0, "y": 40.0}}),
    );
    let at = |app: &App, id: Id| -> Result<Point, String> {
        Ok(app.project.component(id).ok_or("part")?.position)
    };
    let stuck_before = at(&app, stuck)?;
    let a_before = at(&app, a)?;
    let b_before = at(&app, b)?;
    // Sliding by the length of the wire puts the first part's pin on the far
    // pin. Alone, that removes the wire and leaves the junction on nothing.
    let dx = to.x - from.x;
    assert!(
        dx > 1.0 && (to.y - from.y).abs() < 1e-9,
        "the wire should run straight right between the parts: {from:?} {to:?}"
    );
    let slide = |id: Id, was: Point| pcbcraft_engine::Command {
        command: "component.move".into(),
        params: json!({"id": id, "position": {"x": was.x + dx, "y": was.y}}),
    };
    let move_a = slide(a, a_before);
    let move_b = slide(b, b_before);
    let move_stuck = slide(stuck, stuck_before);
    let Ok(session) = app.session.lock() else {
        return Err("the engine session should be available".into());
    };
    assert!(
        session.preview(std::slice::from_ref(&move_a)).is_err(),
        "the first part should be refused alone, because its junction would lose the wire"
    );
    assert!(
        session.preview(&[move_a.clone(), move_b.clone()]).is_ok(),
        "the two wired parts should be accepted when they move together"
    );
    assert!(
        session.preview(&[move_stuck, move_a, move_b]).is_err(),
        "the whole selection should be refused while the over-limit part is in it"
    );
    drop(session);
    let rev = app.revision;
    app.set_selection(vec![stuck, a, b]);
    app.move_selection(dx, 0.0);
    assert_eq!(
        app.revision,
        rev + 1,
        "the pair should move in one step without the refused part: {}",
        app.message
    );
    assert!(
        (at(&app, stuck)?.x - stuck_before.x).abs() < 1e-6,
        "the refused part should stay put: {}",
        app.message
    );
    assert!(
        (at(&app, a)?.x - a_before.x - dx).abs() < 1e-6
            && (at(&app, b)?.x - b_before.x - dx).abs() < 1e-6,
        "the wired pair should slide together: {}",
        app.message
    );
    let junction_after = app
        .project
        .labels
        .iter()
        .find(|l| l.id == junction)
        .ok_or("the junction should remain")?
        .position;
    assert!(
        junction_after.distance(Point::new(from.x + dx, from.y)) < 1e-6,
        "the junction should ride along on the first part's pin: {junction_after:?}"
    );
    let wire_after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    let expected = [from, to].map(|q| Point::new(q.x + dx, q.y));
    assert!(
        wire_after.len() == expected.len()
            && wire_after
                .iter()
                .zip(expected)
                .all(|(q, wanted)| q.distance(wanted) < 1e-6),
        "the whole wire should slide with the pair: {wire_after:?}"
    );
    assert!(
        app.message.contains("stayed"),
        "the status should mention that one part stayed behind: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_group_moves_two_parts_and_the_z_wire_slides() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, _) = resistor(&mut app, 0.0, 0.0)?;
    let (b, _) = resistor(&mut app, 50.0, 18.0)?;
    let from = app
        .project
        .component(a)
        .and_then(|c| c.pin_position("2"))
        .ok_or("pin 2 should exist on the first part")?;
    let to = pin_of(&app, b)?;
    app.run("net.create", json!({"name": "SIG"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    let mid = Point::new((from.x + to.x) / 2.0, from.y);
    let elbow = Point::new(mid.x, to.y);
    app.run(
        "wire.place",
        json!({
            "points": [from, mid, elbow, to],
            "pins": [
                {"component": a, "pin": "2"},
                {"component": b, "pin": "1"}
            ],
            "net": net
        }),
    );
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or("the wire should be placed")?
        .id;
    let before = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    app.set_selection(vec![a, b]);
    app.move_selection(5.0, 0.0);
    let after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    let shifted: Vec<Point> = before.iter().map(|q| Point::new(q.x + 5.0, q.y)).collect();
    assert!(
        after.len() == shifted.len()
            && after
                .iter()
                .zip(&shifted)
                .all(|(q, wanted)| q.distance(*wanted) < 1e-6),
        "the middle leg should slide with the parts: {after:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_group_moves_two_parts_with_the_wire_in_the_selection() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, _) = resistor(&mut app, 0.0, 0.0)?;
    let (b, _) = resistor(&mut app, 50.0, 18.0)?;
    let from = app
        .project
        .component(a)
        .and_then(|c| c.pin_position("2"))
        .ok_or("pin 2 should exist on the first part")?;
    let to = pin_of(&app, b)?;
    app.run("net.create", json!({"name": "SIG"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    let mid = Point::new((from.x + to.x) / 2.0, from.y);
    let elbow = Point::new(mid.x, to.y);
    app.run(
        "wire.place",
        json!({
            "points": [from, mid, elbow, to],
            "pins": [
                {"component": a, "pin": "2"},
                {"component": b, "pin": "1"}
            ],
            "net": net
        }),
    );
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or("the wire should be placed")?
        .id;
    let before = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    app.set_selection(vec![a, b, wire]);
    app.move_selection(5.0, 0.0);
    let after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    let shifted: Vec<Point> = before.iter().map(|q| Point::new(q.x + 5.0, q.y)).collect();
    assert!(
        after.len() == shifted.len()
            && after
                .iter()
                .zip(&shifted)
                .all(|(q, wanted)| q.distance(*wanted) < 1e-6),
        "including the wire in the selection must not move it twice: {after:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_group_move_counts_only_objects_that_slid() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (part, pin) = resistor(&mut app, 0.0, 0.0)?;
    app.run("net.create", json!({"name": "FLOAT"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    let loose = Point::new(pin.x + 40.0, pin.y + 30.0);
    app.run(
        "wire.place",
        json!({
            "points": [loose, Point::new(loose.x + 10.0, loose.y)],
            "net": net
        }),
    );
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or("the loose wire should be placed")?
        .id;
    app.set_selection(vec![part, wire]);
    app.move_selection(5.0, 0.0);
    assert!(
        app.message.contains("Moved 1 objects together"),
        "only the part should count as moved when the wire is not attached: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_group_move_with_a_loose_wire_and_an_attached_wire_selected_together()
-> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, _) = resistor(&mut app, 0.0, 0.0)?;
    let (b, _) = resistor(&mut app, 50.0, 18.0)?;
    let from = app
        .project
        .component(a)
        .and_then(|c| c.pin_position("2"))
        .ok_or("pin 2 should exist on the first part")?;
    let to = pin_of(&app, b)?;
    app.run("net.create", json!({"name": "SIG"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    let mid = Point::new((from.x + to.x) / 2.0, from.y);
    let elbow = Point::new(mid.x, to.y);
    app.run(
        "wire.place",
        json!({
            "points": [from, mid, elbow, to],
            "pins": [
                {"component": a, "pin": "2"},
                {"component": b, "pin": "1"}
            ],
            "net": net
        }),
    );
    let attached = app
        .project
        .drawn_wires
        .last()
        .ok_or("the attached wire should be placed")?
        .id;
    let loose_origin = Point::new(from.x + 40.0, from.y + 30.0);
    app.run(
        "wire.place",
        json!({
            "points": [loose_origin, Point::new(loose_origin.x + 10.0, loose_origin.y)],
            "net": net
        }),
    );
    let loose = app
        .project
        .drawn_wires
        .last()
        .ok_or("the loose wire should be placed")?
        .id;
    let attached_before = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == attached)
        .map(|w| w.points.clone())
        .ok_or("the attached wire should remain")?;
    let loose_before = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == loose)
        .map(|w| w.points.clone())
        .ok_or("the loose wire should remain")?;
    let pos_a = app.project.component(a).ok_or("part a")?.position;
    let pos_b = app.project.component(b).ok_or("part b")?.position;
    let dx = 5.0;
    app.set_selection(vec![a, b, loose, attached]);
    app.move_selection(dx, 0.0);
    let after_a = app.project.component(a).ok_or("part a")?.position;
    let after_b = app.project.component(b).ok_or("part b")?.position;
    assert!(
        (after_a.x - pos_a.x - dx).abs() < 1e-9 && (after_b.x - pos_b.x - dx).abs() < 1e-9,
        "both wired parts should move: {:?} {:?}",
        after_a,
        after_b
    );
    let attached_after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == attached)
        .map(|w| w.points.clone())
        .ok_or("the attached wire should remain")?;
    let shifted: Vec<Point> = attached_before
        .iter()
        .map(|q| Point::new(q.x + dx, q.y))
        .collect();
    assert!(
        attached_after.len() == shifted.len()
            && attached_after
                .iter()
                .zip(&shifted)
                .all(|(q, wanted)| q.distance(*wanted) < 1e-6),
        "the attached wire should slide with the parts: {attached_after:?}"
    );
    let loose_after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == loose)
        .map(|w| w.points.clone())
        .ok_or("the loose wire should remain")?;
    assert_eq!(
        loose_after, loose_before,
        "the loose wire should stay put when it is not joined to the move: {loose_after:?}"
    );
    assert!(
        app.message.contains("Moved 3 objects together"),
        "two parts and the attached wire count; the loose wire does not: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_group_move_does_not_count_a_removed_wire_as_stayed() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (part, pin) = resistor(&mut app, 0.0, 0.0)?;
    app.run("net.create", json!({"name": "SHORT"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    let end = Point::new(pin.x + 5.0, pin.y);
    app.run(
        "wire.place",
        json!({
            "points": [pin, end],
            "pins": [{"component": part, "pin": "1"}],
            "net": net
        }),
    );
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or("the wire should be placed")?
        .id;
    app.set_selection(vec![part, wire]);
    app.move_selection(5.0, 0.0);
    assert!(
        !app.project.drawn_wires.iter().any(|w| w.id == wire),
        "the follow pass should drop a wire that shrinks to nothing"
    );
    assert!(
        app.message.contains("Moved 1 objects together") && !app.message.contains("stayed"),
        "a removed wire should not be counted among objects that stayed: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_lit_net_label_on_main_while_parts_sit_on_another_page() -> Result<(), String>
{
    let (mut app, ctx) = sample(Tab::Schematic);
    app.run("schematic.new_sheet", json!({"name":"Two"}));
    let page = app
        .project
        .sheets
        .last()
        .ok_or("a second page should exist")?
        .id;
    app.show_page(page);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let (part, _) = resistor(&mut app, 0.0, 0.0)?;
    app.run("net.create", json!({"name": "ONLY_TWO"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    app.run(
        "net.connect",
        json!({"net": net, "pins": [{"component": part, "pin": "1"}]}),
    );
    app.show_page(0);
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert!(
        app.project.on_schematic_page(page, part) && !app.project.on_schematic_page(0, part),
        "the only part should sit on page Two"
    );
    app.highlight_net = Some(net);
    tap_strip(&ctx, &mut app, "icon:tool-label")?;
    let at = screen_of(
        &app,
        Point::new(app.schematic.center.x, app.schematic.center.y),
    );
    click(&ctx, &mut app, at, Modifiers::NONE);
    let label = app
        .project
        .labels
        .last()
        .ok_or_else(|| format!("a label should be placed: {}", app.message))?;
    assert_eq!(label.net, net, "the label should name the lit net");
    assert!(
        app.project.on_schematic_page(0, label.id),
        "the label should stay on Main"
    );
    assert!(
        !app.project.on_schematic_page(page, label.id),
        "the label must not jump to page Two"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_a_broken_drawing_and_reads_why() -> Result<(), String> {
    // Parts carry their nets while the wires stop short of everything.
    let mut session = pcbcraft_engine::Session::default();
    let mut run = |id: &str, params: serde_json::Value| {
        session
            .execute(id, params, None)
            .map(|v| v["result"].clone())
            .map_err(|e| e.to_string())
    };
    let r = run(
        "component.add",
        json!({"kind":"resistor","position":{"x":26.5,"y":1.0}}),
    )?["id"]
        .clone();
    let net = run("net.create", json!({"name":"3V3"}))?["id"].clone();
    run(
        "net.connect",
        json!({"net":net,"pins":[{"component":r,"pin":"1"}]}),
    )?;
    run(
        "wire.draw",
        json!({"net":net,"points":[{"x":22.0,"y":0.5},{"x":-4.5,"y":4.5}]}),
    )?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("broken.pcbcraft");
    pcbcraft_io::save(&session.project, &path)?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let file = path.to_str().ok_or("the path is text")?;
    assert!(app.tool_call("open", json!({ "path": file })), "it opens");
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    for message in wiring_findings(&app) {
        assert!(
            paints_text(&ctx, &mut app, &message)?,
            "Findings should say: {message}"
        );
    }
    assert_eq!(
        wiring_findings(&app).len(),
        2,
        "connect repair labels the pin, so only the two loose wire ends report"
    );
    Ok(())
}

#[test]
fn a_newcomer_shows_the_wire_a_wiring_finding_names() -> Result<(), String> {
    let mut session = pcbcraft_engine::Session::default();
    let mut run = |id: &str, params: serde_json::Value| {
        session
            .execute(id, params, None)
            .map(|v| v["result"].clone())
            .map_err(|e| e.to_string())
    };
    let r = run(
        "component.add",
        json!({"kind":"resistor","position":{"x":26.5,"y":1.0}}),
    )?["id"]
        .clone();
    let net = run("net.create", json!({"name":"3V3"}))?["id"].clone();
    run(
        "net.connect",
        json!({"net":net,"pins":[{"component":r,"pin":"1"}]}),
    )?;
    run(
        "wire.draw",
        json!({"net":net,"points":[{"x":22.0,"y":0.5},{"x":5.0,"y":4.5}]}),
    )?;
    let wire_id = session
        .project
        .drawn_wires
        .first()
        .map(|w| w.id)
        .ok_or("the loose wire should exist")?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("loose.pcbcraft");
    pcbcraft_io::save(&session.project, &path)?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let file = path.to_str().ok_or("the path is text")?;
    assert!(app.tool_call("open", json!({ "path": file })), "it opens");
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    let message = wiring_findings(&app)
        .into_iter()
        .find(|m| m.contains("wire ends"))
        .ok_or("a loose wire finding should be listed")?;
    app.selected = None;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert!(
        scrolled_to_at(&ctx, &mut app, &message, 700.0)?,
        "the Findings row names the loose wire: {message}"
    );
    authoring::tests::tap(&ctx, &mut app, &message)?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert_eq!(app.tab, Tab::Schematic, "Show opens the schematic");
    assert_eq!(
        app.selected,
        Some(wire_id),
        "Show selects the wire the finding names"
    );
    Ok(())
}
