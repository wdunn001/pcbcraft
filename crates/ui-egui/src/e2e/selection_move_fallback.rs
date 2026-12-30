//! Selection move fallback: batch refusal, drag reuse, and tail retry (#1549).

use super::super::*;
use super::modifiers::sample;
use pcbcraft_geom::Point;

fn resistor(app: &mut App, dx: f64, dy: f64) -> Result<Id, String> {
    let c = app.schematic.center;
    let params = app.on_current_page(
        json!({"kind":"resistor","position":canvas::snap(Point::new(c.x + dx, c.y + dy))}),
    );
    app.run("component.add", params);
    app.project
        .components
        .last()
        .map(|p| p.id)
        .ok_or_else(|| app.message.clone())
}

fn junction_group_selection(app: &mut App) -> Result<(Id, Id, Id), String> {
    let a = resistor(app, 0.0, 0.0)?;
    let b = resistor(app, 50.0, 18.0)?;
    let from = app
        .project
        .component(a)
        .and_then(|c| c.pin_position("2"))
        .ok_or("pin 2 on the first part")?;
    let to = app
        .project
        .component(b)
        .and_then(|c| c.pin_position("1"))
        .ok_or("pin 1 on the second part")?;
    app.run("net.create", json!({"name": "SIG"}));
    let net = app.project.nets.last().map(|n| n.id).ok_or("the SIG net")?;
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
        .map(|l| l.id)
        .ok_or("the junction label")?;
    Ok((a, b, junction))
}

#[test]
fn a_batch_refused_for_one_member_still_moves_the_others() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, b, junction) = junction_group_selection(&mut app)?;
    let pos_a = app.project.component(a).ok_or("part a")?.position;
    let pos_b = app.project.component(b).ok_or("part b")?.position;
    app.set_selection(vec![a, b, junction]);
    app.move_selection(5.0, 0.0);
    let after_a = app.project.component(a).ok_or("part a")?.position;
    let after_b = app.project.component(b).ok_or("part b")?.position;
    assert!(
        (after_a.x - pos_a.x - 5.0).abs() < 1e-9 && (after_b.x - pos_b.x - 5.0).abs() < 1e-9,
        "both wired parts should move when the batch refuses the junction: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_long_drag_does_not_repeat_the_fallback() -> Result<(), String> {
    let (mut app, _ctx) = sample(Tab::Schematic);
    let (a, b, junction) = junction_group_selection(&mut app)?;
    app.set_selection(vec![a, b, junction]);
    let origin = app.project.component(a).ok_or("part a")?.position;
    app.edit.selection_move_fallbacks.set(0);
    app.clear_drag_move_members();
    for step in 1..=4 {
        let at = Point::new(origin.x + step as f64, origin.y);
        app.drag = Some((a, at));
        let _ = app.drag_view();
    }
    assert_eq!(
        app.edit.selection_move_fallbacks.get(),
        1,
        "the fallback should run once per drag, not on every pointer move"
    );
    Ok(())
}
