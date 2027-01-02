//! Stories for firmware loading connections and recovery notes.
use super::super::*;
use super::pin_map::firmware_project;
use super::support::*;
use pcbcraft_doc::{MAX_PROGRAMMING_RECOVERY_NOTE, Net, Pin, Project};
use pcbcraft_geom::Point;

const OVERLONG_RECOVERY_MARKER: &str = "OVERLONG_RECOVERY_TAIL";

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

fn overlong_recovery_draft() -> String {
    let pad = MAX_PROGRAMMING_RECOVERY_NOTE + 32;
    format!("{OVERLONG_RECOVERY_MARKER}{}", "n".repeat(pad))
}

fn lose_recovery_note_focus_by_tapping_value(
    ctx: &egui::Context,
    app: &mut App,
) -> Result<(), String> {
    tap_properties(ctx, app, "textinput:Value")?;
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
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

#[test]
fn overlong_recovery_note_keeps_typed_text_after_rejected_save() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    install_project(&mut app, &shared, firmware_project_with_programming_pins()?)?;
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let draft = overlong_recovery_draft();
    let rev_before = app.revision;
    type_recovery_note_into_properties(&ctx, &mut app, &draft)?;
    lose_recovery_note_focus_by_tapping_value(&ctx, &mut app)?;
    assert_eq!(
        app.revision, rev_before,
        "an over-long recovery note must not change the design: {}",
        app.message
    );
    assert!(
        scroll_properties_until_text(&ctx, &mut app, OVERLONG_RECOVERY_MARKER)?,
        "the over-long recovery draft should stay visible after a refused save"
    );
    Ok(())
}

#[test]
fn overlong_recovery_note_shows_limit_or_save_failure_reason() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    install_project(&mut app, &shared, firmware_project_with_programming_pins()?)?;
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    type_recovery_note_into_properties(&ctx, &mut app, &overlong_recovery_draft())?;
    lose_recovery_note_focus_by_tapping_value(&ctx, &mut app)?;
    assert!(
        app.message.contains("2048"),
        "the status line should state the byte limit: {}",
        app.message
    );
    Ok(())
}

#[test]
fn overlong_recovery_note_is_not_silently_lost_on_focus_loss() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    install_project(&mut app, &shared, firmware_project_with_programming_pins()?)?;
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    type_recovery_note_into_properties(&ctx, &mut app, &overlong_recovery_draft())?;
    lose_recovery_note_focus_by_tapping_value(&ctx, &mut app)?;
    let still_visible =
        scroll_properties_until_text(&ctx, &mut app, OVERLONG_RECOVERY_MARKER)?.then_some(());
    let explained = app.message.contains("2048");
    assert!(
        still_visible.is_some() || explained,
        "losing focus on an over-long note must keep the text or explain the limit, not drop it silently (visible={still_visible:?}, message={})",
        app.message
    );
    Ok(())
}
