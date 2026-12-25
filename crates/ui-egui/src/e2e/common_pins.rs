//! Stories for a multi-unit symbol whose supply pins are drawn on every unit
//! while the package has one pin and one pad for each number.

use super::super::*;
use super::support::*;
use pcbcraft_library::{FootprintDefinition, SymbolPin, UnitGraphic};

/// One pin of one unit of the quad amplifier.
fn pin(number: &str, name: &str, kind: &str, unit: u32, at: Point, angle: f64) -> SymbolPin {
    SymbolPin {
        number: number.into(),
        name: name.into(),
        position: at,
        angle,
        length: 2.0,
        electrical_type: kind.into(),
        unit,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    }
}

/// Four amplifiers in one 14 pin package. Pins 4 and 11 are the supplies and
/// the library file repeats them on every unit.
fn quad_amp() -> pcbcraft_library::SymbolDefinition {
    let mut symbol = authoring::new_symbol();
    symbol.name = "Quad amp".into();
    symbol.value = "Quad amp".into();
    symbol.pins = Vec::new();
    let amps = [
        ["1", "2", "3"],
        ["7", "6", "5"],
        ["8", "9", "10"],
        ["14", "13", "12"],
    ];
    for (unit, [out, minus, plus]) in (1..).zip(amps) {
        symbol.pins.extend([
            pin(out, "OUT", "output", unit, Point::new(5.0, 0.0), 180.0),
            pin(minus, "IN-", "input", unit, Point::new(-5.0, -2.0), 0.0),
            pin(plus, "IN+", "input", unit, Point::new(-5.0, 2.0), 0.0),
            pin("4", "V+", "power_in", unit, Point::new(0.0, -5.0), 90.0),
            pin("11", "V-", "power_in", unit, Point::new(0.0, 5.0), 270.0),
        ]);
    }
    if let Some(body) = symbol.graphics.first().map(|g| g.primitive.clone()) {
        symbol.graphics = (1..=4)
            .map(|unit| UnitGraphic {
                unit,
                body_style: 1,
                primitive: body.clone(),
            })
            .collect();
    }
    symbol
}

/// Two rows of seven pads, numbered 1 to 14.
fn fourteen_pads() -> FootprintDefinition {
    let mut footprint = authoring::new_footprint();
    footprint.name = "Fourteen pads".into();
    footprint.pads = (1..=14)
        .map(|n: u32| {
            let mut pad = authoring::new_pad(&n.to_string(), f64::from((n - 1) % 7) * 2.54);
            pad.position.y = if n > 7 { 7.62 } else { 0.0 };
            pad
        })
        .collect();
    footprint.graphics = Vec::new();
    footprint
}

/// Click the library card of the project's own symbol in the left dock.
fn tap_project_card(ctx: &egui::Context, app: &mut App, part: &str) -> Result<(), String> {
    let start = format!("Button {part}, ");
    let name = {
        let _tall = TallScope::enter();
        interactive_rects(ctx, app)
            .into_iter()
            .map(|(name, _)| name)
            .find(|name| name.starts_with(&start))
            .ok_or_else(|| format!("the library has no card for {part}"))?
    };
    tap_named_holding(ctx, app, &name, egui::Modifiers::NONE)
}

#[test]
fn a_newcomer_places_a_quad_amp_with_shared_supply_pins() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("library.symbol.upsert", json!({"definition": quad_amp()}));
    app.tool_call(
        "library.footprint.upsert",
        json!({"definition": fourteen_pads()}),
    );
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","reference":"R1","position":{"x":80.0,"y":50.0}}),
    );
    app.refresh();
    app.tab = Tab::Schematic;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    tap_left(&ctx, &mut app, "Library")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_project_card(&ctx, &mut app, "Quad amp")?;
    let zoom = app.schematic.zoom;
    app.canvas_click(Point::new(20.0, 20.0), zoom);
    app.refresh();
    let amp = app
        .project
        .components
        .iter()
        .find(|c| c.value == "Quad amp")
        .cloned()
        .ok_or_else(|| format!("the amplifier is on the sheet: {}", app.message))?;
    assert_eq!(amp.units.len(), 3, "all four amplifiers are drawn");
    assert_eq!(
        amp.pins.len(),
        14,
        "the package has fourteen pins, although the supplies are drawn four times"
    );
    for unit in 1..=4 {
        for number in ["4", "11"] {
            assert!(
                amp.pin_world_position(number, Some(unit)).is_some(),
                "amplifier {unit} shows supply pin {number}"
            );
        }
    }

    // Wire the supply pin where the second amplifier draws it.
    let first = amp
        .pin_world_position("4", Some(1))
        .ok_or("pin 4 on the first amplifier")?;
    let second = amp
        .pin_world_position("4", Some(2))
        .ok_or("pin 4 on the second amplifier")?;
    let resistor = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .and_then(|c| c.pin_position("1"))
        .ok_or("the resistor has a pin 1")?;
    app.tool = Tool::Select;
    app.canvas_click(second, zoom);
    app.canvas_click(resistor, zoom);
    app.refresh();
    let wire = app
        .project
        .wires
        .first()
        .cloned()
        .ok_or_else(|| format!("a wire was drawn: {}", app.message))?;
    assert_eq!(
        wire.from.unit,
        Some(2),
        "the wire belongs to the second amplifier's copy of the pin"
    );
    let path = app
        .project
        .wire_path(&wire)
        .ok_or("the wire has a path on the sheet")?;
    assert!(
        path[0].distance(second) < 1e-6 && path[0].distance(first) > 1.0,
        "the wire starts at the pin that was clicked, not at the first copy"
    );
    let nets: Vec<_> = app
        .project
        .components
        .iter()
        .find(|c| c.id == amp.id)
        .into_iter()
        .flat_map(|c| c.pins.iter().filter_map(|p| p.net))
        .collect();
    assert_eq!(nets.len(), 1, "one pin of the amplifier joined one net");

    // Give the package its footprint and bring the board up to date.
    app.select(Some(amp.id));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(
        &ctx,
        &mut app,
        "button:Assign footprint in Library \u{2192}",
    )?;
    tap_id(&ctx, &mut app, "button:Assign to selection")?;
    // The board follows the schematic by itself in a new design.
    app.refresh();
    let pads: Vec<_> = app
        .project
        .board
        .footprints
        .iter()
        .filter(|f| f.component == amp.id)
        .flat_map(|f| f.pads.iter().filter(|p| p.number == "4"))
        .collect();
    assert_eq!(pads.len(), 1, "the board has one pad 4: {}", app.message);
    assert_eq!(
        pads[0].net,
        nets.first().copied(),
        "that pad is on the net drawn from the second amplifier"
    );
    Ok(())
}
