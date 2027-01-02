//! End-to-end stories for nets and copper wiring: assign pins, clear routes, wire width, diff
//! pairs, split wires and renumber parts. Each `a_newcomer_*` test drives the real window like
//! a first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
use super::super::*;
use super::support::*;
use pcbcraft_geom::Point;
use std::path::Path;

#[test]
fn a_newcomer_puts_a_pin_on_a_connection_and_takes_it_back_off() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","reference":"R1","value":"330","position":{"x":40.0,"y":14.0}}),
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Pcb);
    open_tree_row(&ctx, &mut app, "nets");
    assert!(
        scrolled_to(&ctx, &mut app, "New net")?,
        "the layers tree offers a way to add a connection"
    );
    authoring::tests::tap(&ctx, &mut app, "New net")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.project.nets.len(), 1, "one click adds one connection");
    assert!(
        scrolled_to(&ctx, &mut app, "No pins on this connection yet.")?,
        "a fresh connection says so plainly: {}",
        app.message
    );
    assert!(
        scrolled_to(&ctx, &mut app, "choose a spare pin")?,
        "the new connection offers a pin picker: {}",
        app.message
    );
    let net_id = app.project.nets[0].id;
    let on_net = |app: &App| -> usize {
        app.project
            .components
            .iter()
            .flat_map(|c| c.pins.iter())
            .filter(|p| p.net == Some(net_id))
            .count()
    };
    assert_eq!(on_net(&app), 0, "the resistor starts unconnected");
    authoring::tests::tap(&ctx, &mut app, "choose a spare pin")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "R1 pin 1")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Connect")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        on_net(&app),
        1,
        "the chosen pin joins the connection: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "R1 pin 1")?,
        "the pin is listed on the connection"
    );
    authoring::tests::tap(&ctx, &mut app, "\u{d7}")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        on_net(&app),
        0,
        "one click takes the pin back off: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_clears_the_wiring_on_one_connection_then_the_whole_board() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    let routed = app.project.board.tracks.len();
    assert!(
        routed > 0,
        "routing a pad to pad should draw copper: {}",
        app.message
    );
    let vcc = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "VCC")
        .map(|n| n.id)
        .ok_or("the sample should have a VCC connection")?;
    app.highlight_net = Some(vcc);
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_strip(&ctx, &mut app, "button:More")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Clear wiring on VCC")?,
        "the lit connection gets its own clear item"
    );
    authoring::tests::tap(&ctx, &mut app, "Clear wiring on VCC")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.board.tracks.len() < routed,
        "the connection's copper lifts: {}",
        app.message
    );
    app.tool_call(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    let routed = app.project.board.tracks.len();
    assert!(
        routed > 0,
        "the copper should be back for the whole-board clear"
    );
    tap_strip(&ctx, &mut app, "button:More")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Clear all wiring")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.board.tracks.len(),
        0,
        "the board starts over clean: {}",
        app.message
    );
    assert_eq!(app.project.nets.len(), 3, "the connections themselves stay");
    Ok(())
}
#[test]
fn a_newcomer_thickens_a_wire_with_one_click() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    let (id, middle) = app
        .project
        .board
        .tracks
        .first()
        .map(|t| {
            (
                t.id,
                Point::new((t.start.x + t.end.x) / 2.0, (t.start.y + t.end.y) / 2.0),
            )
        })
        .ok_or("routing should have left a wire on the board")?;
    app.change_tab(Tab::Pcb);
    app.canvas_click(middle, 15.0);
    assert_eq!(
        app.selected,
        Some(id),
        "clicking the middle of a wire picks it up: {}",
        app.message
    );
    app.track_width = 0.6;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Wire width")?,
        "the picked wire's width is editable in the inspector: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Set width")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project
            .board
            .tracks
            .iter()
            .any(|t| t.id == id && (t.width - 0.6).abs() < 1e-9),
        "the wire is now half a millimetre across: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_hardens_the_junctions_for_the_etcher() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.run(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    app.refresh();
    let teardrops = |app: &App| -> usize {
        app.project
            .board
            .zones
            .iter()
            .filter(|zone| zone.kind.as_deref() == Some("teardrop"))
            .count()
    };
    assert_eq!(
        teardrops(&app),
        0,
        "a fresh route has no teardrops yet: {}",
        app.message
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to_at(&ctx, &mut app, "TEARDROPS", 720.0)?,
        "Rule sets should offer teardrops in the center column: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Harden junctions")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        teardrops(&app) > 0,
        "one click grows teardrop copper at every joint: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Remove teardrops")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert_eq!(
        teardrops(&app),
        0,
        "removing teardrops leaves the plain wires exactly as they were: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_learns_where_a_wire_s_size_comes_from() -> Result<(), String> {
    assert_eq!(
        pcbcraft_text::format_length_mm(0.127, "mm"),
        "0.127 mm",
        "mil-grade widths need a third decimal in millimetres"
    );
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    let (track, net, width) = app
        .project
        .board
        .tracks
        .first()
        .map(|t| (t.id, t.net, t.width))
        .ok_or("the practice board should have copper to inspect")?;
    app.tool_call(
        "netclass.add",
        json!({"name": "Power", "clearance": 0.2, "width": width, "nets": [net]}),
    );
    app.select(Some(track));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let usual = t!(
        "schematic.object_detail_rows.width_mm_the_usual_width",
        width = pcbcraft_text::format_length_mm(width, &app.project.unit),
        name = "Power"
    );
    assert!(
        paints_text(&ctx, &mut app, &usual)?,
        "the properties panel should say the width came from the net class ({usual}): {}",
        app.message
    );
    app.tool_call(
        "track.set_width",
        json!({"id": track, "width": width + 0.1}),
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let own = t!(
        "schematic.object_detail_rows.width_mm_chosen_for_this",
        width = pcbcraft_text::format_length_mm(width + 0.1, &app.project.unit),
        width2 = pcbcraft_text::format_length_mm(width, &app.project.unit),
        name = "Power"
    );
    assert!(
        paints_text(&ctx, &mut app, &own)?,
        "after widening one wire the panel should say it is no longer the class default ({own}): {}",
        app.message
    );
    let equal = t!(
        "schematic.object_detail_rows.value_mm_source",
        value = pcbcraft_text::format_length_mm(0.2, &app.project.unit),
        source = t!(
            "schematic.object_detail_rows.the_board_s_usual_gap",
            name = "Power"
        )
    );
    assert!(
        paints_text(&ctx, &mut app, &equal)?,
        "a class that asks no more than the board should say the gap is the board's ({equal}): {}",
        app.message
    );
    let class_id = app
        .project
        .net_classes
        .iter()
        .find(|c| c.name == "Power")
        .map(|c| c.id)
        .ok_or("the class should still exist")?;
    app.tool_call(
        "netclass.clearance",
        json!({"class": class_id, "clearance": 0.35}),
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let usual_gap = t!(
        "schematic.object_detail_rows.value_mm_source",
        value = pcbcraft_text::format_length_mm(0.35, &app.project.unit),
        source = t!(
            "schematic.object_detail_rows.the_usual_gap_for_name",
            name = "Power"
        )
    );
    assert!(
        paints_text(&ctx, &mut app, &usual_gap)?,
        "a stricter class should own the gap note ({usual_gap}): {}",
        app.message
    );
    let (other_id, other_name) = app
        .project
        .nets
        .iter()
        .find(|n| n.id != net)
        .map(|n| (n.id, n.name.clone()))
        .ok_or("the practice board should have another net")?;
    app.tool_call(
        "board.set_pair_rule",
        json!({"net_a": net, "net_b": other_id, "clearance": 0.5}),
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let special = t!(
        "schematic.object_detail_rows.clearance_mm_away_from_v1",
        clearance = pcbcraft_text::format_length_mm(0.5, &app.project.unit),
        v1 = other_name.as_str()
    );
    assert!(
        paints_text(&ctx, &mut app, &special)?,
        "a rule between two named nets should be listed beside the wire ({special}): {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_declares_a_pair_of_connections() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    for _ in 0..18 {
        frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(egui::pos2(1180.0, 500.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -4.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    assert!(
        scrolled_to_at(&ctx, &mut app, "DIFFERENTIAL PAIRS", 700.0)?,
        "the rules page should offer team lines: {}",
        app.message
    );
    app.dp_gap = 0.3;
    authoring::tests::tap(&ctx, &mut app, "Declare pair")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project
            .board
            .diff_pairs
            .iter()
            .any(|d| d.name == "USB" && (d.gap - 0.3).abs() < 1e-9 && d.net_p != d.net_n),
        "one click declares the pair with the typed gap: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Pairs you have declared")?,
        "the pair is listed so it can be taken away: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Remove")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project.board.diff_pairs.is_empty(),
        "removing stops the checks watching the pair: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_keeps_two_connections_apart() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    assert!(
        app.project.nets.len() >= 2,
        "the practice design has more than one connection"
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "PAIR CLEARANCES", 720.0)?,
        "the rules dock should offer pair spacing: {}",
        app.message
    );
    app.pair_clearance = 0.9;
    authoring::tests::tap(&ctx, &mut app, "Set spacing")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project
            .board
            .pair_rules
            .iter()
            .any(|r| r.clearance > 0.89 && r.a != r.b),
        "one click sets a spacing rule between two different connections: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "away from")?,
        "the rule is listed in plain words: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Clear")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project.board.pair_rules.is_empty(),
        "clearing hands the pair back to the normal rules: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_thickens_a_whole_connection_at_once() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    let (id, net, middle) = app
        .project
        .board
        .tracks
        .first()
        .map(|t| {
            (
                t.id,
                t.net,
                Point::new((t.start.x + t.end.x) / 2.0, (t.start.y + t.end.y) / 2.0),
            )
        })
        .ok_or("routing should leave a connection to thicken")?;
    app.change_tab(Tab::Pcb);
    app.canvas_click(middle, 15.0);
    assert_eq!(
        app.selected,
        Some(id),
        "one leg is picked up: {}",
        app.message
    );
    app.track_width = 0.6;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // The inspector rows are 24 px tall now, so the button can sit just below
    // the fold of the lower right aside. Wheel that aside up a little first.
    let over_inspector = egui::pos2(1300.0, 700.0);
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::PointerMoved(over_inspector)],
        egui::Modifiers::NONE,
    );
    for _ in 0..3 {
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -60.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
    }
    authoring::tests::tap(&ctx, &mut app, "Thicken whole connection")
        .map_err(|e| format!("the inspector offers to widen the entire run: {e}"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let legs: Vec<f64> = app
        .project
        .board
        .tracks
        .iter()
        .filter(|t| t.net == net)
        .map(|t| t.width)
        .collect();
    assert!(
        legs.len() > 1 && legs.iter().all(|w| (w - 0.6).abs() < 1e-9),
        "every stretch of the connection is now half a millimetre across: {:?}",
        legs
    );
    Ok(())
}
#[test]
fn a_newcomer_cuts_a_wire_in_half() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    let (id, middle, before) = app
        .project
        .board
        .tracks
        .first()
        .map(|t| {
            (
                t.id,
                Point::new((t.start.x + t.end.x) / 2.0, (t.start.y + t.end.y) / 2.0),
                app.project.board.tracks.len(),
            )
        })
        .ok_or("routing should leave a wire to cut")?;
    app.select(Some(id));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to(&ctx, &mut app, "Cut in half")?,
        "a chosen wire offers to be cut in half: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Cut in half")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert_eq!(
        app.project.board.tracks.len(),
        before + 1,
        "one wire becomes two: {}",
        app.message
    );
    let on_mid = |p: Point| (p.x - middle.x).abs() < 1e-6 && (p.y - middle.y).abs() < 1e-6;
    assert!(
        app.project
            .board
            .tracks
            .iter()
            .any(|t| on_mid(t.start) || on_mid(t.end)),
        "the two halves meet exactly at the middle of the original wire"
    );
    Ok(())
}
#[test]
fn a_newcomer_renumbers_a_messy_pile_of_parts_in_one_step() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.run(
        "component.add",
        json!({"kind":"resistor","reference":"R7","value":"1 k","position":{"x":50.0,"y":40.0}}),
    );
    app.run(
        "component.add",
        json!({"kind":"resistor","reference":"R9","value":"10 k","position":{"x":10.0,"y":40.0}}),
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Edit")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Renumber parts")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Preview")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to_at(&ctx, &mut app, "R7  →  R3", 150.0)?,
        "the plan spells out a new number before anything changes: {}",
        app.message
    );
    let untouched = app.project.components.iter().any(|c| c.reference == "R9");
    assert!(untouched, "a preview never touches the design");
    authoring::tests::tap(&ctx, &mut app, "Renumber")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let mut references: Vec<String> = app
        .project
        .components
        .iter()
        .map(|c| c.reference.clone())
        .collect();
    references.sort();
    assert_eq!(
        references,
        ["D1", "J1", "R1", "R2", "R3"],
        "the numbers follow placement order: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_marks_an_unused_pin_so_no_one_asks_again() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.run(
        "component.add",
        json!({"kind":"resistor","reference":"R9","value":"1 k","position":{"x":20.0,"y":40.0}}),
    );
    app.refresh();
    app.tab = Tab::Schematic;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_strip(&ctx, &mut app, "icon:tool-noconnect")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let spare = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "R9")
        .and_then(|c| c.pin_position("1"))
        .ok_or("the spare resistor should have a pin 1")?;
    let before = app.project.no_connects.len();
    app.canvas_click(spare, 1.0);
    assert_eq!(
        app.project.no_connects.len(),
        before + 1,
        "clicking the pin marks it unused: {}",
        app.message
    );
    assert!(
        app.project.no_connects.iter().any(|f| {
            f.pin.component
                == app
                    .project
                    .components
                    .iter()
                    .find(|c| c.reference == "R9")
                    .map(|c| c.id)
                    .unwrap_or_default()
                && f.pin.pin == "1"
        }),
        "the mark lands on the pin that was clicked: {}",
        app.message
    );
    app.canvas_click(spare, 1.0);
    assert_eq!(
        app.project.no_connects.len(),
        before,
        "clicking the mark again clears it: {}",
        app.message
    );
    app.canvas_click(spare, 1.0);
    assert_eq!(
        app.project.no_connects.len(),
        before + 1,
        "the tool stays ready for the next unused pin: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_spotlights_a_net_and_sees_its_name_in_the_spotlight_line() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Pcb);
    open_tree_row(&ctx, &mut app, "nets");
    tap_properties_text(&ctx, &mut app, "VCC")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.highlight_net,
        app.project
            .nets
            .iter()
            .find(|n| n.name == "VCC")
            .map(|n| n.id),
        "clicking the connection row lights it on the board"
    );
    assert!(
        paints_text(&ctx, &mut app, "VCC")?,
        "the spotlight line names the connection"
    );
    assert!(
        paints_text(&ctx, &mut app, "Spotlighting")?,
        "the spotlight line says the board is highlighting it"
    );
    Ok(())
}

#[test]
fn a_newcomer_spotlights_a_net_in_pseudo_rtl_and_the_latin_name_stays_in_order()
-> Result<(), String> {
    use pcbcraft_text::FIXTURE_RTL_TAG;

    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    app.set_language(&ctx, FIXTURE_RTL_TAG);
    app.tool_call("sample_design", json!({}));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Pcb);
    open_tree_row(&ctx, &mut app, "nets");
    tap_properties_text(&ctx, &mut app, "VCC")?;
    let mut pieces = Vec::new();
    for _ in 0..3 {
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                pieces.push((t.pos.x, t.pos.y, t.galley.text().to_owned()));
            }
        }
        if pieces
            .iter()
            .any(|(_, _, text)| text.contains("gnithgilthpotS"))
        {
            break;
        }
        pieces.clear();
    }
    let line_y = pieces
        .iter()
        .find(|(_, _, text)| text.contains("gnithgilthpotS"))
        .map(|(_, y, _)| *y)
        .ok_or_else(|| {
            format!("the spotlight line should say the board is highlighting it: {pieces:?}")
        })?;
    const LINE_EPS: f32 = 4.0;
    let mut line: Vec<(f32, String)> = pieces
        .iter()
        .filter(|(_, y, _)| (*y - line_y).abs() <= LINE_EPS)
        .map(|(x, _, text)| (*x, text.clone()))
        .collect();
    line.sort_by(|a, b| a.0.total_cmp(&b.0));
    line.iter()
        .find(|(_, text)| text.as_str() == "VCC")
        .ok_or_else(|| format!("the net name should appear as its own label: {line:?}"))?;
    assert!(
        line.first()
            .is_some_and(|(_, t)| t.contains("gnithgilthpotS")),
        "pseudo RTL text anchors on the left while the sentence reads right to left: {line:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_sets_a_net_private_and_a_same_named_net_on_another_page_stays_apart()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("schematic.new_sheet", json!({"name": "Page 1"}));
    let page1 = app
        .project
        .sheets
        .iter()
        .find(|s| s.name == "Page 1")
        .map(|s| s.id)
        .ok_or("Page 1 should exist")?;
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":20.0,"y":20.0}}),
    );
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":20.0,"y":20.0}}),
    );
    let r1 = app.project.components.first().ok_or("R1 should exist")?.id;
    let r2 = app.project.components.get(1).ok_or("R2 should exist")?.id;
    app.tool_call(
        "schematic.move_component",
        json!({"id": r2, "sheet": page1}),
    );
    app.tool_call("net.create", json!({"name": "SIG"}));
    let sig_id = app.project.nets[0].id;
    app.tool_call(
        "net.connect",
        json!({"net": sig_id, "pins": [{"component": r1, "pin": "1"}]}),
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    app.region().left_tab = "layers".to_owned();
    app.select(None);
    app.tree.expanded.insert("nets".to_owned());
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:SIG")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Private")?,
        "Properties shows Private on the selected net: {}",
        app.message
    );
    tap_properties(&ctx, &mut app, "checkbox:Private")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project
            .nets
            .iter()
            .find(|n| n.id == sig_id)
            .is_some_and(|n| n.private),
        "toggling Private marks the net private: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Private")?,
        "toggling Private keeps the net selected in Properties"
    );
    app.session
        .lock()
        .map_err(|_| "session is busy".to_owned())?
        .undo()
        .map_err(|e| e.to_string())?;
    app.refresh();
    let restored = app
        .project
        .nets
        .iter()
        .find(|n| n.id == sig_id)
        .ok_or("the net still exists after undo")?;
    assert!(
        !restored.private,
        "one undo restores the public net after toggling Private"
    );
    let r1_pin = app
        .project
        .components
        .iter()
        .find(|c| c.id == r1)
        .and_then(|c| c.pins.iter().find(|p| p.number == "1"))
        .ok_or("R1 pin 1 should exist")?;
    assert_eq!(
        r1_pin.net,
        Some(sig_id),
        "R1 pin 1 stays on the net after undo"
    );
    app.tool_call("net.set_private", json!({"id": sig_id, "private": true}));
    assert!(
        paints_text(&ctx, &mut app, "private")?,
        "the tree and net list mark the private net"
    );

    // Placing a same-named label on Page 1 must create a separate public net.
    let r2_pos = app.project.components[1]
        .pin_position("1")
        .ok_or("R2 pin 1 should have a position")?;
    app.tool_call(
        "label.place",
        json!({"kind": "label", "name": "SIG", "position": {"x": r2_pos.x, "y": r2_pos.y}, "sheet": page1}),
    );
    let sigs: Vec<&pcbcraft_doc::Net> = app
        .project
        .nets
        .iter()
        .filter(|n| n.name == "SIG")
        .collect();
    assert_eq!(sigs.len(), 2, "the same-named net on Page 1 stays separate");
    assert_eq!(
        sigs.iter().filter(|n| n.private).count(),
        1,
        "one SIG is private and the other is public"
    );

    // Setting Private on a multi-page net asks which page keeps it.
    app.tool_call("net.create", json!({"name": "SPAN"}));
    let span_id = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "SPAN")
        .map(|n| n.id)
        .ok_or("SPAN should exist")?;
    app.tool_call(
        "net.connect",
        json!({"net": span_id, "pins": [{"component": r1, "pin": "2"}, {"component": r2, "pin": "2"}]}),
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    scrolled_to_left(&ctx, &mut app, "SPAN")?;
    tap_left(&ctx, &mut app, "SPAN")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_properties(&ctx, &mut app, "checkbox:Private")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Keep net on one page")?,
        "setting a multi-page net private opens the keep-page dialog"
    );
    authoring::tests::tap(&ctx, &mut app, "Keep on Main")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let spans: Vec<&pcbcraft_doc::Net> = app
        .project
        .nets
        .iter()
        .filter(|n| n.name == "SPAN")
        .collect();
    assert_eq!(spans.len(), 2, "other page moves to a new private net");
    assert!(spans.iter().all(|n| n.private));
    Ok(())
}

#[test]
fn a_newcomer_sets_a_net_public_again_and_it_joins_by_name() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("schematic.new_sheet", json!({"name": "Page 1"}));
    let page1 = app
        .project
        .sheets
        .iter()
        .find(|s| s.name == "Page 1")
        .map(|s| s.id)
        .ok_or("Page 1 should exist")?;
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":20.0,"y":20.0}}),
    );
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":20.0,"y":20.0}}),
    );
    let r1 = app.project.components.first().ok_or("R1 should exist")?.id;
    let r2 = app.project.components.get(1).ok_or("R2 should exist")?.id;
    app.tool_call(
        "schematic.move_component",
        json!({"id": r2, "sheet": page1}),
    );
    app.tool_call("net.create", json!({"name": "SIG"}));
    let priv_id = app.project.nets[0].id;
    app.tool_call(
        "net.connect",
        json!({"net": priv_id, "pins": [{"component": r1, "pin": "1"}]}),
    );
    app.tool_call("net.set_private", json!({"id": priv_id, "private": true}));
    app.tool_call("net.create", json!({"name": "SIG"}));
    let pub_id = app
        .project
        .nets
        .iter()
        .find(|n| n.id != priv_id)
        .map(|n| n.id)
        .ok_or("public SIG should exist")?;
    app.tool_call(
        "net.connect",
        json!({"net": pub_id, "pins": [{"component": r2, "pin": "1"}]}),
    );

    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    open_tree_row(&ctx, &mut app, "nets");
    app.tree.selected_key = Some(format!("nets/net:{priv_id}"));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_properties(&ctx, &mut app, "checkbox:Private")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Join public net?")?,
        "setting a private net public asks before joining an existing public net"
    );
    authoring::tests::tap(&ctx, &mut app, "Join SIG")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let sigs: Vec<&pcbcraft_doc::Net> = app
        .project
        .nets
        .iter()
        .filter(|n| n.name == "SIG")
        .collect();
    assert_eq!(sigs.len(), 1, "the two nets joined by name");
    assert!(!sigs[0].private, "the joined net is public");
    assert_eq!(
        app.project
            .components
            .iter()
            .filter(|c| c.pins.iter().any(|p| p.net == Some(sigs[0].id)))
            .count(),
        2,
        "both components' pins now share the kept public net"
    );

    app.session
        .lock()
        .map_err(|_| "session is busy".to_owned())?
        .undo()
        .map_err(|e| e.to_string())?;
    app.refresh();
    assert_eq!(
        app.project.nets.iter().filter(|n| n.name == "SIG").count(),
        2,
        "one undo restores the private net"
    );
    Ok(())
}

type OlderNetCounts = (&'static str, usize, usize);

fn pins_on_net(p: &pcbcraft_doc::Project, name: &str) -> usize {
    let Some(id) = p.nets.iter().find(|n| n.name == name).map(|n| n.id) else {
        return 0;
    };
    p.components
        .iter()
        .flat_map(|c| c.pins.iter())
        .filter(|pin| pin.net == Some(id))
        .count()
}

fn wires_on_net(p: &pcbcraft_doc::Project, name: &str) -> usize {
    let Some(id) = p.nets.iter().find(|n| n.name == name).map(|n| n.id) else {
        return 0;
    };
    p.wires.iter().filter(|w| w.net == id).count()
}

fn drawn_wire_joins_two_pins_on_net(
    p: &pcbcraft_doc::Project,
    wire: &pcbcraft_doc::DrawnWire,
    net: pcbcraft_doc::Id,
    from: (pcbcraft_doc::Id, &str),
    to: (pcbcraft_doc::Id, &str),
) -> Result<(), String> {
    if wire.net != Some(net) {
        return Err("the drawn wire should stay on the net that joins the two pins".into());
    }
    let pin_a = p
        .component(from.0)
        .and_then(|c| c.pin_position(from.1))
        .ok_or_else(|| format!("pin {} should exist on the first component", from.1))?;
    let pin_b = p
        .component(to.0)
        .and_then(|c| c.pin_position(to.1))
        .ok_or_else(|| format!("pin {} should exist on the second component", to.1))?;
    let first = wire
        .points
        .first()
        .copied()
        .ok_or("a drawn wire needs at least one point")?;
    let last = wire
        .points
        .last()
        .copied()
        .ok_or("a drawn wire needs at least one point")?;
    let snap = 0.01;
    let touches_a = first.distance(pin_a) <= snap || last.distance(pin_a) <= snap;
    let touches_b = first.distance(pin_b) <= snap || last.distance(pin_b) <= snap;
    if !(touches_a && touches_b) {
        return Err("the drawn wire should join the two pins on the net".into());
    }
    Ok(())
}

/// Build the legacy schematic file and record the VCC drawn wire for open-story checks.
fn older_design_open_fixture() -> Result<
    (
        tempfile::TempDir,
        std::path::PathBuf,
        pcbcraft_doc::DrawnWire,
        Vec<OlderNetCounts>,
    ),
    String,
> {
    let mut build_session = pcbcraft_engine::Session::default();
    let add_resistor = |s: &mut pcbcraft_engine::Session,
                        reference: &str,
                        x: f64,
                        y: f64|
     -> Result<pcbcraft_doc::Id, String> {
        s.execute(
            "component.add",
            json!({
                "kind": "resistor",
                "reference": reference,
                "value": "1k",
                "position": {"x": x, "y": y}
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
        s.project
            .components
            .iter()
            .find(|c| c.reference == reference)
            .map(|c| c.id)
            .ok_or_else(|| format!("{reference} should exist"))
    };
    let r1 = add_resistor(&mut build_session, "R1", 20.0, 20.0)?;
    let r2 = add_resistor(&mut build_session, "R2", 40.0, 20.0)?;
    for name in ["VCC", "SIG"] {
        build_session
            .execute("net.create", json!({"name": name}), None)
            .map_err(|e| e.to_string())?;
    }
    let net_id = |p: &pcbcraft_doc::Project, name: &str| -> Result<pcbcraft_doc::Id, String> {
        p.nets
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.id)
            .ok_or_else(|| format!("{name} should exist"))
    };
    let vcc = net_id(&build_session.project, "VCC")?;
    let sig = net_id(&build_session.project, "SIG")?;
    build_session
        .execute(
            "wire.connect",
            json!({
                "net": vcc,
                "from": {"component": r1, "pin": "1"},
                "to": {"component": r2, "pin": "1"}
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    build_session
        .execute(
            "wire.connect",
            json!({
                "net": sig,
                "from": {"component": r1, "pin": "2"},
                "to": {"component": r2, "pin": "2"}
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let pin_vcc_a = build_session
        .project
        .component(r1)
        .and_then(|c| c.pin_position("1"))
        .ok_or("R1 pin 1 should exist")?;
    let pin_vcc_b = build_session
        .project
        .component(r2)
        .and_then(|c| c.pin_position("1"))
        .ok_or("R2 pin 1 should exist")?;
    let elbow_y = pin_vcc_a.y + 5.0;
    let vcc_points = vec![
        pin_vcc_a,
        Point::new(pin_vcc_a.x, elbow_y),
        Point::new(pin_vcc_b.x, elbow_y),
        pin_vcc_b,
    ];
    build_session
        .execute(
            "wire.place",
            json!({
                "points": vcc_points,
                "pins": [
                    {"component": r1, "pin": "1"},
                    {"component": r2, "pin": "1"},
                ],
                "net": vcc
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let drawn_vcc = build_session
        .project
        .drawn_wires
        .iter()
        .find(|w| w.net == Some(vcc))
        .cloned()
        .ok_or("the older design fixture should have a drawn wire on VCC")?;
    drawn_wire_joins_two_pins_on_net(
        &build_session.project,
        &drawn_vcc,
        vcc,
        (r1, "1"),
        (r2, "1"),
    )?;
    let expected = vec![
        (
            "VCC",
            pins_on_net(&build_session.project, "VCC"),
            wires_on_net(&build_session.project, "VCC"),
        ),
        (
            "SIG",
            pins_on_net(&build_session.project, "SIG"),
            wires_on_net(&build_session.project, "SIG"),
        ),
    ];
    assert_eq!(expected[0], ("VCC", 2, 1));
    assert_eq!(expected[1], ("SIG", 2, 1));

    let mut value = serde_json::to_value(&build_session.project).map_err(|e| e.to_string())?;
    if let Some(nets) = value.get_mut("nets").and_then(|v| v.as_array_mut()) {
        for n in nets {
            if let Some(obj) = n.as_object_mut() {
                obj.remove("private");
            }
        }
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("legacy.pcbcraft");
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok((dir, path, drawn_vcc, expected))
}

fn assert_older_design_open_preserves_drawn_wire(
    path: &Path,
    expected_drawn: &pcbcraft_doc::DrawnWire,
    expected: &[OlderNetCounts],
) -> Result<(), String> {
    let loaded = pcbcraft_io::load_for_open(path)?;
    let mut session = pcbcraft_engine::Session::default();
    session
        .open_project(loaded)
        .map_err(|e| format!("open failed: {e}"))?;
    assert_eq!(session.project.nets.len(), 2);
    assert!(
        session.project.nets.iter().all(|n| !n.private),
        "older nets without a private field open as public"
    );
    for (name, pin_count, wire_count) in expected {
        assert_eq!(
            pins_on_net(&session.project, name),
            *pin_count,
            "pin connections on {name} survive opening an older design"
        );
        assert_eq!(
            wires_on_net(&session.project, name),
            *wire_count,
            "wire connections on {name} survive opening an older design"
        );
    }
    let after = session
        .project
        .drawn_wires
        .iter()
        .find(|w| w.id == expected_drawn.id)
        .ok_or_else(|| "the drawn wire on VCC should survive opening an older design".to_owned())?;
    if after.net != expected_drawn.net {
        return Err("the opened drawn wire should stay on the same net".into());
    }
    if after.points != expected_drawn.points {
        return Err("the opened drawn wire should keep every vertex from before open".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_opens_an_older_design_fixture_has_drawn_wire_on_net() -> Result<(), String> {
    let (_dir, _path, drawn, _expected) = older_design_open_fixture()?;
    assert!(
        !drawn.points.is_empty(),
        "the fixture drawn wire should have vertices"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_an_older_design_preserves_drawn_wire_after_open() -> Result<(), String> {
    let (_dir, path, drawn, expected) = older_design_open_fixture()?;
    assert_older_design_open_preserves_drawn_wire(&path, &drawn, &expected)
}

#[test]
fn a_newcomer_opens_an_older_design_rejects_drawn_wire_point_change() -> Result<(), String> {
    let (dir, path, drawn, expected) = older_design_open_fixture()?;
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let wires = value
        .get_mut("drawn_wires")
        .and_then(|v| v.as_array_mut())
        .ok_or("fixture should list drawn_wires")?;
    let wire = wires
        .iter_mut()
        .find(|w| w.get("id").and_then(|id| id.as_u64()) == Some(drawn.id))
        .ok_or("fixture should include the VCC drawn wire")?;
    if let Some(points) = wire.get_mut("points").and_then(|p| p.as_array_mut()) {
        let first = points
            .first_mut()
            .and_then(|p| p.as_object_mut())
            .ok_or("fixture drawn wire should list point coordinates")?;
        let x = first
            .get("x")
            .and_then(|v| v.as_f64())
            .ok_or("fixture drawn wire should store x coordinates")?;
        first.insert("x".into(), json!(x + 1.0));
    }
    let tampered = dir.path().join("tampered.pcbcraft");
    std::fs::write(
        &tampered,
        serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    match assert_older_design_open_preserves_drawn_wire(&tampered, &drawn, &expected) {
        Ok(()) => Err("opening should fail when a drawn wire point changed in the file".into()),
        Err(_) => Ok(()),
    }
}

#[test]
fn a_newcomer_opens_an_older_design_rejects_removed_drawn_wire() -> Result<(), String> {
    let (dir, path, drawn, expected) = older_design_open_fixture()?;
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    value["drawn_wires"] = json!([]);
    let stripped = dir.path().join("stripped.pcbcraft");
    std::fs::write(
        &stripped,
        serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    match assert_older_design_open_preserves_drawn_wire(&stripped, &drawn, &expected) {
        Ok(()) => Err("opening should fail when the drawn wire was removed from the file".into()),
        Err(_) => Ok(()),
    }
}

#[test]
fn a_newcomer_opens_an_older_design_and_nothing_changes() -> Result<(), String> {
    let (_dir, path, drawn, expected) = older_design_open_fixture()?;
    assert_older_design_open_preserves_drawn_wire(&path, &drawn, &expected)
}
