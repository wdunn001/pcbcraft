//! Stories for firmware loading connections and recovery notes.
use super::super::*;
use super::pin_map::firmware_project;
use super::support::*;
use pcbcraft_doc::{Component, Net, Pin, Project};
use pcbcraft_geom::Point;

fn firmware_project_with_programming_pins() -> Result<Project, String> {
    let mut project = firmware_project();
    let mcu = project
        .components
        .iter_mut()
        .find(|c| c.reference == "U1")
        .ok_or("the project has the microcontroller")?;
    mcu.pins.extend([
        Pin {
            number: "PB2".into(),
            name: "BOOT1".into(),
            offset: Point::default(),
            net: Some(20),
            electrical_type: "input".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        },
        Pin {
            number: "PA13".into(),
            name: "PA13".into(),
            offset: Point::default(),
            net: Some(21),
            electrical_type: "bidirectional".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        },
        Pin {
            number: "PA14".into(),
            name: "PA14".into(),
            offset: Point::default(),
            net: Some(21),
            electrical_type: "bidirectional".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        },
    ]);
    project.nets.push(Net {
        id: 20,
        name: "+3V3".into(),
        ..Net::default()
    });
    project.nets.push(Net {
        id: 21,
        name: "SWD".into(),
        ..Net::default()
    });
    Ok(project)
}

fn firmware_project_with_split_swd_loading_pins() -> Result<Project, String> {
    let mut project = firmware_project_with_programming_pins()?;
    let mcu = project
        .components
        .iter_mut()
        .find(|c| c.reference == "U1")
        .ok_or("the project has the microcontroller")?;
    if let Some(pin) = mcu.pins.iter_mut().find(|p| p.name == "PA14") {
        pin.net = None;
    }
    project.components.push(Component {
        id: 3,
        reference: "J1".into(),
        value: "SWD".into(),
        kind: "connector".into(),
        position: Point::default(),
        rotation: 0.0,
        pins: vec![Pin {
            number: "1".into(),
            name: "1".into(),
            offset: Point::default(),
            net: Some(21),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        }],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        sheet: 0,
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    });
    Ok(project)
}

fn properties_visible_texts(ctx: &egui::Context, app: &mut App) -> Vec<String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.pos.x >= PROPERTIES_LEFT => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn install_project(
    app: &mut App,
    shared: &pcbcraft_mcp::SharedSession,
    project: Project,
) -> Result<(), String> {
    {
        let mut session = shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?;
        session.project = project;
        session.revision += 1;
    }
    app.refresh();
    Ok(())
}

fn recovery_note_field_id() -> String {
    format!("textinput:{}", t!("a11y.programming_recovery_note"))
}

fn type_recovery_note_into_properties(
    ctx: &egui::Context,
    app: &mut App,
    text: &str,
) -> Result<(), String> {
    scroll_properties_until_control(ctx, app, &recovery_note_field_id())?;
    tap_properties(ctx, app, &recovery_note_field_id())?;
    let key = |key: egui::Key, modifiers: egui::Modifiers| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(
        ctx,
        app,
        vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
        egui::Modifiers::COMMAND,
    );
    frame(
        ctx,
        app,
        vec![egui::Event::Text(text.to_owned())],
        egui::Modifiers::NONE,
    );
    frame(
        ctx,
        app,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

fn select_firmware_mcu(app: &mut App, shared: &pcbcraft_mcp::SharedSession) -> Result<(), String> {
    let id = shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project
        .components
        .iter()
        .find(|c| c.reference == "U1")
        .map(|c| c.id)
        .ok_or("the project has the microcontroller")?;
    app.selected = Some(id);
    app.load_properties();
    Ok(())
}

#[test]
fn a_newcomer_sees_reachable_only_on_exposed_loading_pins() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    install_project(
        &mut app,
        &shared,
        firmware_project_with_split_swd_loading_pins()?,
    )?;
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    scroll_properties_until_text(&ctx, &mut app, "PA14")?;
    let mut max_reachable = 0;
    let mut saw_pa13 = false;
    let mut saw_pa14 = false;
    for step in 0..120 {
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, if step < 60 { -40.0 } else { 40.0 }),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &mut app, vec![wheel], egui::Modifiers::NONE);
        let visible = properties_visible_texts(&ctx, &mut app);
        saw_pa13 |= visible.iter().any(|line| line == "PA13");
        saw_pa14 |= visible.iter().any(|line| line == "PA14");
        let reachable = visible
            .iter()
            .filter(|line| line.as_str() == "reachable")
            .count();
        max_reachable = max_reachable.max(reachable);
    }
    assert!(saw_pa13, "the exposed SWD pin appears in Properties");
    assert!(saw_pa14, "the open SWD pin appears in Properties");
    assert_eq!(
        max_reachable, 1,
        "only the netted loading pin is labelled reachable at once"
    );
    Ok(())
}

#[test]
fn a_newcomer_records_how_the_board_is_recovered() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    install_project(&mut app, &shared, firmware_project_with_programming_pins()?)?;
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        scroll_properties_until_control(&ctx, &mut app, &recovery_note_field_id()).is_ok(),
        "Properties lists loading and recovery"
    );
    assert!(
        scroll_properties_until_text(&ctx, &mut app, "PB2")?,
        "boot pins appear in the panel"
    );
    let note = "Short the recovery header and power-cycle.";
    type_recovery_note_into_properties(&ctx, &mut app, note)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?
            .project
            .programming_recovery_note(1),
        Some(note),
        "the recovery note is stored: {}",
        app.message
    );
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        scroll_properties_until_text(&ctx, &mut app, note)?,
        "the note is visible after recording it"
    );
    Ok(())
}

#[test]
fn a_newcomer_stores_a_recovery_note_when_the_value_field_takes_focus() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    install_project(&mut app, &shared, firmware_project_with_programming_pins()?)?;
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let note = "Short the recovery header and power-cycle.";
    scroll_properties_until_control(&ctx, &mut app, &recovery_note_field_id())?;
    tap_properties(&ctx, &mut app, &recovery_note_field_id())?;
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: Some(egui::Key::A),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        egui::Modifiers::COMMAND,
    );
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Text(note.to_owned())],
        egui::Modifiers::NONE,
    );
    tap_properties(&ctx, &mut app, "textinput:Value")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?
            .project
            .programming_recovery_note(1),
        Some(note),
        "the recovery note is stored when focus moves to Value: {}",
        app.message
    );
    Ok(())
}
