//! Net names on wires and pins stay off pin numbers, on the showcase and on short bent wires.

use super::super::*;
use super::modifiers::{click, drag, screen_of};
use super::support::*;
use egui::Modifiers;
use pcbcraft_doc::Label;

const DEBUG_NETS: [&str; 4] = ["SWDIO", "SWCLK", "UART_TX", "UART_RX"];

const SCHEMATIC_SIZE: Vec2 = Vec2::new(1440.0, 940.0);

fn schematic_rect() -> Rect {
    Rect::from_min_size(egui::Pos2::ZERO, SCHEMATIC_SIZE)
}

/// Where a world point sits when the sheet is painted in [`schematic_rect`].
fn schematic_screen(app: &App, world: Point) -> egui::Pos2 {
    app.schematic.screen(world, schematic_rect())
}

fn showcase_compute() -> Result<App, String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.home_open = true;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Showcase board")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Schematic")?;
    app.active_page = app
        .project
        .sheets
        .iter()
        .find(|s| s.name == "Compute")
        .map(|s| s.id)
        .ok_or("the showcase has a Compute page")?;
    Ok(app)
}

/// One text on the sheet: its words, its box and its colour.
type Painted = (String, egui::Rect, egui::Color32);

fn schematic_text_boxes(app: &App) -> Vec<Painted> {
    let ctx = egui::Context::default();
    crate::fonts::install(&ctx);
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(schematic_rect()),
            ..Default::default()
        },
        |root_ui| {
            egui::CentralPanel::default().show(root_ui, |ui| {
                let rect = ui.max_rect();
                app.paint_schematic(ui.painter(), rect, app.schematic, &app.project);
            });
        },
    );
    output.textures_delta.clear();
    let mut out = Vec::new();
    for clipped in output.shapes {
        if let egui::Shape::Text(text) = clipped.shape {
            let at = text.galley.rect.translate(text.pos.to_vec2());
            out.push((text.galley.text().to_string(), at, text.fallback_color));
        }
    }
    out
}

fn is_pin_number(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '~')
}

fn overlaps(a: egui::Rect, b: egui::Rect) -> bool {
    let shrink = 0.35;
    a.shrink(shrink).intersects(b.shrink(shrink))
}

/// The texts that name one of `nets` in the wire colour. A pin name with the same
/// words has another colour, so it does not count.
fn net_names<'a>(app: &App, texts: &'a [Painted], nets: &[&str]) -> Vec<&'a Painted> {
    let ink = canvas::sheet::SheetColours::for_theme(app.colours().dark).wire;
    texts
        .iter()
        .filter(|(text, _, colour)| nets.contains(&text.as_str()) && *colour == ink)
        .collect()
}

/// Fail when one of these net names covers a pin number.
fn names_clear_of_numbers(names: &[&Painted], texts: &[Painted], view: &str) -> Result<(), String> {
    let numbers: Vec<_> = texts.iter().filter(|(t, ..)| is_pin_number(t)).collect();
    if numbers.is_empty() {
        return Err(format!("{view}: pin numbers should be painted"));
    }
    for (net, net_box, _) in names {
        for (pin, pin_box, _) in &numbers {
            if overlaps(*net_box, *pin_box) {
                return Err(format!(
                    "{view}: net {net} at {net_box:?} covers pin number {pin} at {pin_box:?}"
                ));
            }
        }
    }
    Ok(())
}

/// A newcomer on the Compute page reads debug net names without them covering pin numbers.
#[test]
fn a_newcomer_reads_pin_numbers_beside_debug_net_names() -> Result<(), String> {
    let mut app = showcase_compute()?;
    for zoom in [5.0_f32, 8.0, 14.0, 24.0] {
        for turns in 0_u8..4 {
            for mirror in [false, true] {
                app.schematic.zoom = zoom;
                app.schematic.turns = turns;
                app.schematic.mirror = mirror;
                let view = format!("zoom {zoom} turns {turns} mirror {mirror}");
                let texts = schematic_text_boxes(&app);
                let names = net_names(&app, &texts, &DEBUG_NETS);
                for net in DEBUG_NETS {
                    assert_eq!(
                        names.iter().filter(|(t, ..)| t == net).count(),
                        1,
                        "{view}: the net name {net} is painted once on its wire"
                    );
                }
                names_clear_of_numbers(&names, &texts, &view)?;
            }
        }
    }
    app.schematic.turns = 0;
    app.schematic.mirror = false;
    for rotation in [0.0, 90.0, 180.0, 270.0] {
        let id = app
            .project
            .components
            .iter()
            .find(|c| c.reference == "U3")
            .map(|c| c.id)
            .ok_or("the MCU is on the showcase")?;
        if !app.tool_call("component.rotate", json!({"id": id, "degrees": rotation})) {
            return Err(format!(
                "component.rotate at {rotation} deg failed: {}",
                app.message
            ));
        }
        app.schematic.zoom = 10.0;
        let texts = schematic_text_boxes(&app);
        let names = net_names(&app, &texts, &DEBUG_NETS);
        names_clear_of_numbers(&names, &texts, &format!("MCU at {rotation} deg"))?;
    }
    Ok(())
}

/// Place a resistor on the shown page and give back its id.
fn resistor(app: &mut App, x: f64, y: f64, rotation: f64) -> Result<Id, String> {
    let params = app.on_current_page(
        json!({"kind": "resistor", "position": {"x": x, "y": y}, "rotation": rotation}),
    );
    app.run("component.add", params);
    app.project
        .components
        .last()
        .map(|c| c.id)
        .ok_or_else(|| format!("the resistor should be placed: {}", app.message))
}

fn new_net(app: &mut App, name: &str) -> Result<Id, String> {
    app.run("net.create", json!({"name": name}));
    app.project
        .nets
        .iter()
        .find(|n| n.name == name)
        .map(|n| n.id)
        .ok_or_else(|| format!("the net {name} should be created: {}", app.message))
}

/// A newcomer reads the pin numbers beside a long label on a pin and a short bent wire.
#[test]
fn a_newcomer_reads_pin_numbers_beside_long_labels_and_short_bent_wires() -> Result<(), String> {
    const LONG: &str = "LONG_SENSOR_BUS_NAME";
    const SHORT: &str = "BENT1";
    let (mut app, ctx) = super::modifiers::sample(Tab::Schematic);
    app.run("schematic.new_sheet", json!({"name": "Two"}));
    let page = app.project.sheets.last().ok_or("a second page")?.id;
    app.show_page(page);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    // One resistor at each rotation with a label on pin 1, far apart from each other.
    let long = new_net(&mut app, LONG)?;
    for (i, rotation) in [0.0, 90.0, 180.0, 270.0].into_iter().enumerate() {
        let part = resistor(&mut app, 100.0 * i as f64, 0.0, rotation)?;
        app.run(
            "net.connect",
            json!({"net": long, "pins": [{"component": part, "pin": "1"}]}),
        );
    }
    let on_pins: Vec<_> = app
        .project
        .labels
        .iter()
        .filter(|l| l.net == long)
        .cloned()
        .collect();
    assert_eq!(
        on_pins.len(),
        4,
        "each connected pin gets a label of its net: {}",
        app.message
    );

    // Two resistors joined by a wire with two legs of about two grid steps.
    let a = resistor(&mut app, 0.0, 150.0, 0.0)?;
    let b = resistor(&mut app, 15.08, 155.08, 0.0)?;
    let pin = |app: &App, part: Id, number: &str| {
        app.project
            .component(part)
            .and_then(|c| c.pin_position(number))
            .ok_or_else(|| format!("pin {number} should exist"))
    };
    let (from, to) = (pin(&app, a, "2")?, pin(&app, b, "1")?);
    let elbow = Point::new(to.x, from.y);
    assert!(
        from.distance(elbow) < 7.0 && elbow.distance(to) < 7.0,
        "both legs of the wire are short: {from:?} {elbow:?} {to:?}"
    );
    let bent = new_net(&mut app, SHORT)?;
    app.run(
        "wire.place",
        json!({
            "points": [from, elbow, to],
            "pins": [{"component": a, "pin": "2"}, {"component": b, "pin": "1"}],
            "net": bent
        }),
    );
    assert!(
        app.project.drawn_wires.iter().any(|w| w.net == Some(bent)),
        "the bent wire should be placed: {}",
        app.message
    );

    for zoom in [2.0_f32, 5.0, 10.0, 24.0] {
        for turns in 0_u8..4 {
            for mirror in [false, true] {
                app.schematic.zoom = zoom;
                app.schematic.turns = turns;
                app.schematic.mirror = mirror;
                let view = format!("zoom {zoom} turns {turns} mirror {mirror}");
                let texts = schematic_text_boxes(&app);
                let names = net_names(&app, &texts, &[LONG, SHORT]);
                assert_eq!(
                    names.iter().filter(|(t, ..)| t == LONG).count(),
                    4,
                    "{view}: every label on a pin is painted"
                );
                names_clear_of_numbers(&names, &texts, &view)?;
            }
        }
    }

    // The far end of a label's text still picks that label.
    app.schematic.zoom = 10.0;
    app.schematic.turns = 0;
    app.schematic.mirror = false;
    let first = on_pins.first().ok_or("a label on a pin")?;
    let spot = canvas::sheet::label_spot(&app.project, first, app.schematic);
    assert_eq!(
        app.label_under(spot.end, 10.0).map(|l| l.id),
        Some(first.id),
        "a press on the end of the name picks the label up"
    );
    Ok(())
}

/// Bottom centre of the painted net name `net` on screen.
fn net_name_center(_app: &App, texts: &[Painted], net: &str) -> Result<egui::Pos2, String> {
    let (_, rect, _) = texts
        .iter()
        .find(|(t, ..)| t == net)
        .ok_or_else(|| format!("the net name {net} should be painted"))?;
    Ok(rect.center())
}

/// The painted anchor of a net name should sit on the text box that names it.
fn painted_matches_spot(app: &App, label: &Label, texts: &[Painted]) -> Result<(), String> {
    let spot = canvas::sheet::label_spot(&app.project, label, app.schematic);
    let net = app.project.net_name(label.net);
    let (_, rect, _) = texts
        .iter()
        .find(|(t, ..)| t == net)
        .ok_or_else(|| format!("the net name {net} should be painted"))?;
    let anchor = schematic_screen(app, spot.at);
    if !rect.expand(4.0).contains(anchor) {
        return Err(format!(
            "the painted name {net} at {rect:?} should cover the label spot at {anchor:?}"
        ));
    }
    Ok(())
}

/// A newcomer drags a pin label by its painted name without the text jumping away from the pointer.
#[test]
fn a_newcomer_drags_a_pin_label_without_the_name_jumping() -> Result<(), String> {
    const NET: &str = "DRAG_PIN_NET";
    let (mut app, ctx) = super::modifiers::sample(Tab::Schematic);
    let net = new_net(&mut app, NET)?;
    let part = resistor(&mut app, 40.0, 40.0, 0.0)?;
    app.run(
        "net.connect",
        json!({"net": net, "pins": [{"component": part, "pin": "1"}]}),
    );
    let label = app
        .project
        .labels
        .iter()
        .find(|l| l.net == net)
        .cloned()
        .ok_or_else(|| format!("connecting the pin should place a label: {}", app.message))?;
    let pin_at = app
        .project
        .component(part)
        .and_then(|c| c.pin_position("1"))
        .ok_or("pin 1 should exist")?;
    assert!(
        label.position.distance(pin_at) < 0.1,
        "the stored label sits on the pin centre before the drag"
    );
    app.schematic.zoom = 10.0;
    app.schematic.turns = 0;
    app.schematic.mirror = false;
    let before_texts = schematic_text_boxes(&app);
    painted_matches_spot(&app, &label, &before_texts)?;
    let spot = canvas::sheet::label_spot(&app.project, &label, app.schematic);
    let before_center = net_name_center(&app, &before_texts, NET)?;
    let from = screen_of(&app, spot.end);
    let to = from + egui::vec2(72.0, 48.0);
    let from_world = app.schematic.world(from, app.canvas_rect);
    let to_world = app.schematic.world(to, app.canvas_rect);
    let travel = Point::new(to_world.x - from_world.x, to_world.y - from_world.y);
    let expected_bottom = canvas::snap(canvas::sheet::label_bottom_center(spot).offset(travel));
    drag(&ctx, &mut app, from, to, Modifiers::NONE);
    let after = app
        .project
        .labels
        .iter()
        .find(|l| l.id == label.id)
        .ok_or("the label should remain after the drag")?;
    assert!(
        after.position.distance(pin_at) > 0.1,
        "dragging off the pin stores a position away from the pin centre"
    );
    assert!(
        after.position.distance(expected_bottom) < 0.26,
        "the stored label should land where the painted name moved, not only where the anchor travelled"
    );
    let after_texts = schematic_text_boxes(&app);
    painted_matches_spot(&app, after, &after_texts)?;
    let after_center = net_name_center(&app, &after_texts, NET)?;
    let moved = after_center - before_center;
    let expected_screen = to - from;
    if (moved - expected_screen).length() > 3.0 {
        return Err(format!(
            "the painted name should follow the pointer travel {expected_screen:?}, not jump to {moved:?}"
        ));
    }
    Ok(())
}

/// A press and release on a pin label without moving the pointer leaves the stored position on the pin.
#[test]
fn a_newcomer_clicks_a_pin_label_without_moving_it() -> Result<(), String> {
    const NET: &str = "CLICK_PIN_NET";
    let (mut app, ctx) = super::modifiers::sample(Tab::Schematic);
    let net = new_net(&mut app, NET)?;
    let part = resistor(&mut app, 80.0, 80.0, 0.0)?;
    app.run(
        "net.connect",
        json!({"net": net, "pins": [{"component": part, "pin": "1"}]}),
    );
    let label = app
        .project
        .labels
        .iter()
        .find(|l| l.net == net)
        .cloned()
        .ok_or_else(|| format!("connecting the pin should place a label: {}", app.message))?;
    let pin_at = label.position;
    app.schematic.zoom = 10.0;
    let spot = canvas::sheet::label_spot(&app.project, &label, app.schematic);
    let at = screen_of(&app, spot.end);
    click(&ctx, &mut app, at, Modifiers::NONE);
    let after = app
        .project
        .labels
        .iter()
        .find(|l| l.id == label.id)
        .map(|l| l.position)
        .ok_or("the label should remain")?;
    assert_eq!(
        after, pin_at,
        "a click on the painted name without a drag leaves the stored position on the pin"
    );
    Ok(())
}

/// A press and release on a pin label through the drag path, without moving, leaves it on the pin.
#[test]
fn a_newcomer_releases_a_pin_label_drag_without_moving_the_pointer() -> Result<(), String> {
    const NET: &str = "STILL_PIN_NET";
    let (mut app, ctx) = super::modifiers::sample(Tab::Schematic);
    let net = new_net(&mut app, NET)?;
    let part = resistor(&mut app, 120.0, 80.0, 0.0)?;
    app.run(
        "net.connect",
        json!({"net": net, "pins": [{"component": part, "pin": "1"}]}),
    );
    let label = app
        .project
        .labels
        .iter()
        .find(|l| l.net == net)
        .cloned()
        .ok_or_else(|| format!("connecting the pin should place a label: {}", app.message))?;
    let pin_at = label.position;
    app.schematic.zoom = 10.0;
    let spot = canvas::sheet::label_spot(&app.project, &label, app.schematic);
    let at = screen_of(&app, spot.end);
    drag(&ctx, &mut app, at, at, Modifiers::NONE);
    let after = app
        .project
        .labels
        .iter()
        .find(|l| l.id == label.id)
        .map(|l| l.position)
        .ok_or("the label should remain")?;
    assert_eq!(
        after, pin_at,
        "a drag that returns to the press point without travel leaves the stored position on the pin"
    );
    Ok(())
}
