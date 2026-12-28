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
    let part_pos = app.project.component(r).ok_or("part")?.position;
    tap_world(&ctx, &mut app, part_pos);
    assert_eq!(app.selected, Some(r), "a click should select the part");
    key(&ctx, &mut app, egui::Key::Delete);
    assert!(app.project.component(r).is_none(), "{}", app.message);
    assert!(
        app.project.drawn_wires.is_empty(),
        "deleting the part should trim or remove its wire, not leave it hanging"
    );
    assert_eq!(wiring_findings(&app), Vec::<String>::new());

    let (r2, pin2) = resistor(&mut app, 40.0, 18.0)?;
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
        app.project.drawn_wires.is_empty(),
        "deleting the wire should remove it"
    );
    assert_eq!(
        app.highlight_net, None,
        "deleting the selected wire should put out its net"
    );
    tap_world(
        &ctx,
        &mut app,
        app.project.component(r2).ok_or("part")?.position,
    );
    key(&ctx, &mut app, egui::Key::Delete);
    assert!(app.project.component(r2).is_none(), "{}", app.message);
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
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
    let prompted = waits_until(&ctx, &mut app, |_| {
        on_screen(&ctx, &mut app, "button:Cancel")
    });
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
    assert_eq!(
        wiring_findings(&app),
        Vec::<String>::new(),
        "the joined wire should not raise wiring errors"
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
    let prompted = waits_until(&ctx, &mut app, |_| {
        on_screen(&ctx, &mut app, "button:Cancel")
    });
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
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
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
    assert_eq!(wiring_findings(&app).len(), 3, "two loose ends and a pin");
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
    let mid = Point::new(from.x, to.y);
    let elbow = Point::new(to.x, to.y);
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
    assert_eq!(
        after, shifted,
        "the middle leg should slide with the parts: {after:?}"
    );
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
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
    let mid = Point::new(from.x, to.y);
    let elbow = Point::new(to.x, to.y);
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
    assert_eq!(
        after, shifted,
        "including the wire in the selection must not move it twice: {after:?}"
    );
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
    Ok(())
}

#[test]
fn a_newcomer_group_moves_two_connected_wires_together() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, pin_a) = resistor(&mut app, 0.0, 0.0)?;
    let (b, _) = resistor(&mut app, 10.0, 10.0)?;
    let pin_b = pin_of(&app, b)?;
    app.run("net.create", json!({"name": "SIG"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    let joint = Point::new(10.0, 0.0);
    app.run(
        "wire.place",
        json!({
            "points": [pin_a, joint],
            "pins": [{"component": a, "pin": "1"}],
            "net": net
        }),
    );
    let wire_a = app
        .project
        .drawn_wires
        .last()
        .ok_or("the first wire should be placed")?
        .id;
    app.run(
        "wire.place",
        json!({
            "points": [joint, pin_b],
            "pins": [{"component": b, "pin": "1"}],
            "net": net
        }),
    );
    let wire_b = app
        .project
        .drawn_wires
        .last()
        .ok_or("the second wire should be placed")?
        .id;
    app.set_selection(vec![wire_a, wire_b]);
    app.move_selection(0.0, 5.0);
    let moved_joint = Point::new(joint.x, joint.y + 5.0);
    for (id, label) in [(wire_a, "first"), (wire_b, "second")] {
        let pts = app
            .project
            .drawn_wires
            .iter()
            .find(|w| w.id == id)
            .map(|w| w.points.clone())
            .ok_or("the wire should remain")?;
        assert!(
            pts.iter().any(|q| q.distance(moved_joint) < 0.05),
            "the {label} wire should meet at the moved joint: {pts:?}"
        );
        assert!(
            !pts.iter().any(|q| q.distance(joint) < 0.05),
            "the {label} wire should not keep the old joint: {pts:?}"
        );
    }
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
    Ok(())
}

#[test]
fn a_newcomer_group_moves_a_power_symbol_and_its_wire_together() -> Result<(), String> {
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
        .ok_or("the wire should be placed")?
        .id;
    app.set_selection(vec![port.id, wire]);
    app.move_selection(4.0, 0.0);
    let after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    let pin_still = pin_of(&app, r)?;
    assert!(
        pin_still.distance(pin) < 0.05,
        "the resistor pin should stay put: {pin_still:?}"
    );
    let symbol_at = app
        .project
        .labels
        .iter()
        .find(|l| l.id == port.id)
        .map(|l| l.position)
        .ok_or("the symbol should remain")?;
    assert!(
        (symbol_at.x - port.position.x - 4.0).abs() < 0.1,
        "the symbol should move with the selection: {symbol_at:?}"
    );
    assert!(
        joins(&after, pin_still, symbol_at),
        "the wire should stay on the resistor and the symbol: {after:?}"
    );
    assert!(
        square(&after),
        "the wire should stay square when only the symbol end slides: {after:?}"
    );
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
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
fn a_newcomer_group_moves_a_part_and_its_straight_wire_to_a_power_symbol() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let (r, pin) = resistor(&mut app, 0.0, 0.0)?;
    let port = power_symbol(&ctx, &mut app, Point::new(pin.x - 12.0, pin.y - 8.0))?;
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    tap_world(&ctx, &mut app, pin);
    tap_world(&ctx, &mut app, port.position);
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or("the wire should be placed")?
        .id;
    let part_before = app.project.component(r).ok_or("part")?.position;
    let wire_before = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    app.set_selection(vec![r, wire]);
    app.move_selection(5.0, 0.0);
    let part_after = app.project.component(r).ok_or("part")?.position;
    assert!(
        (part_after.x - part_before.x - 5.0).abs() < 0.1,
        "the part should move with the selection: {part_after:?}"
    );
    let wire_after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    let symbol_at = app
        .project
        .labels
        .iter()
        .find(|l| l.id == port.id)
        .map(|l| l.position)
        .ok_or("the symbol should remain")?;
    assert!(
        joins(&wire_after, pin_of(&app, r)?, symbol_at),
        "the wire should stay on the pin and the symbol: {wire_after:?}"
    );
    assert!(
        square(&wire_after),
        "the straight wire should stay square: was {wire_before:?}, now {wire_after:?}"
    );
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
    Ok(())
}

#[test]
fn a_newcomer_group_moves_two_power_symbols_and_the_wire_between_them() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let left = power_symbol(&ctx, &mut app, Point::new(0.0, 0.0))?;
    let right = power_symbol(&ctx, &mut app, Point::new(30.0, 0.0))?;
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    tap_world(&ctx, &mut app, left.position);
    tap_world(&ctx, &mut app, right.position);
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
    app.set_selection(vec![left.id, right.id, wire]);
    app.move_selection(0.0, 4.0);
    let after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the wire should remain")?;
    let left_at = app
        .project
        .labels
        .iter()
        .find(|l| l.id == left.id)
        .map(|l| l.position)
        .ok_or("the left symbol should remain")?;
    let right_at = app
        .project
        .labels
        .iter()
        .find(|l| l.id == right.id)
        .map(|l| l.position)
        .ok_or("the right symbol should remain")?;
    assert!(
        joins(&after, left_at, right_at),
        "the wire should stay on both symbols: {after:?}"
    );
    let shifted: Vec<Point> = before.iter().map(|q| Point::new(q.x, q.y + 4.0)).collect();
    assert_eq!(
        after, shifted,
        "the wire should slide with both symbols: {after:?}"
    );
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
    Ok(())
}

#[test]
fn a_newcomer_group_moves_a_part_symbol_z_wire_and_plain_line_together() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let (r, pin) = resistor(&mut app, 0.0, 0.0)?;
    let port = power_symbol(&ctx, &mut app, Point::new(36.0, 16.0))?;
    app.run("net.create", json!({"name": "V"}));
    let net = app
        .project
        .nets
        .last()
        .map(|n| n.id)
        .ok_or("the net should be created")?;
    let sym = port.position;
    let mid = Point::new(pin.x, sym.y);
    let elbow = Point::new(sym.x, sym.y);
    app.run(
        "wire.place",
        json!({
            "points": [pin, mid, elbow, sym],
            "pins": [{"component": r, "pin": "1"}],
            "net": net
        }),
    );
    let wire = app
        .project
        .drawn_wires
        .last()
        .ok_or("the netted wire should exist")?
        .id;
    let line_end = Point::new(pin.x + 14.0, pin.y - 10.0);
    app.run("wire.draw", json!({"points": [pin, line_end]}));
    let line = app
        .project
        .drawn_wires
        .last()
        .ok_or("the plain line should exist")?
        .id;
    let wire_before = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the Z wire should remain")?;
    let line_before = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == line)
        .map(|w| w.points.clone())
        .ok_or("the plain line should remain")?;
    app.set_selection(vec![r, port.id, wire, line]);
    app.move_selection(4.0, 0.0);
    let wire_after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == wire)
        .map(|w| w.points.clone())
        .ok_or("the Z wire should remain")?;
    let line_after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == line)
        .map(|w| w.points.clone())
        .ok_or("the plain line should remain")?;
    let wire_shift: Vec<Point> = wire_before
        .iter()
        .map(|q| Point::new(q.x + 4.0, q.y))
        .collect();
    assert_eq!(
        wire_after, wire_shift,
        "the Z wire should slide with the part and symbol: {wire_after:?}"
    );
    let line_shift: Vec<Point> = line_before
        .iter()
        .map(|q| Point::new(q.x + 4.0, q.y))
        .collect();
    assert_eq!(
        line_after, line_shift,
        "the plain line should move with the selection: {line_after:?}"
    );
    assert_eq!(wiring_findings(&app), Vec::<String>::new());
    Ok(())
}

#[test]
fn a_newcomer_group_moves_a_part_and_a_selected_plain_line_together() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (r, pin) = resistor(&mut app, 0.0, 0.0)?;
    let line_end = Point::new(pin.x + 20.0, pin.y - 8.0);
    app.run("wire.draw", json!({"points": [pin, line_end]}));
    let line = app
        .project
        .drawn_wires
        .last()
        .ok_or("the plain line should exist")?
        .id;
    let before = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == line)
        .map(|w| w.points.clone())
        .ok_or("the line should remain")?;
    app.set_selection(vec![r, line]);
    app.move_selection(6.0, 0.0);
    let after = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == line)
        .map(|w| w.points.clone())
        .ok_or("the line should remain")?;
    let shifted: Vec<Point> = before.iter().map(|q| Point::new(q.x + 6.0, q.y)).collect();
    assert_eq!(
        after, shifted,
        "the selected plain line should move with the part: {after:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_clicks_empty_schematic_space() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Schematic);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    let empty = Point::new(-40.0, -40.0);
    assert!(app.pick_object(empty, 10.0).is_none());
    tap_world(&ctx, &mut app, empty);
    assert!(app.selected.is_none());
    Ok(())
}
