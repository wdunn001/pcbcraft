//! Stories for the MCU pin function table, pin map export and conflict fixes.
use super::super::*;
use super::export::{confirm_fabrication_export_if_blocked, file_export, in_format_list};
use super::support::*;
use pcbcraft_doc::{Component, EmbeddedFile, Net, Pin, Project};
use pcbcraft_geom::Point;
use serde_json::Value;

/// A board with an MCU and a firmware design file, like the sample but with
/// pins already assigned to functions.
pub(crate) fn firmware_project() -> Project {
    let design_text = include_str!("../../../library/tests/fixtures/firmware-design.toml");
    let mcu_text = include_str!("../../../library/tests/fixtures/stm32f405-fixture.mcu.toml");
    let mut project = Project::default();
    project.files.push(EmbeddedFile {
        name: "firmware-design.toml".into(),
        data: design_text.into(),
        encoding: String::new(),
    });
    project.files.push(EmbeddedFile {
        name: "stm32f405-fixture.mcu.toml".into(),
        data: mcu_text.into(),
        encoding: String::new(),
    });
    project.components.push(Component {
        id: 1,
        reference: "U1".into(),
        value: "STM32F405".into(),
        kind: "mcu".into(),
        position: Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        pins: vec![
            Pin {
                number: "PA5".into(),
                name: "PA5".into(),
                offset: Point { x: 0.0, y: 0.0 },
                net: Some(10),
                electrical_type: "bidirectional".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
            Pin {
                number: "PA6".into(),
                name: "PA6".into(),
                offset: Point { x: 0.0, y: 0.0 },
                net: Some(10),
                electrical_type: "bidirectional".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
        ],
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
    project.nets.push(Net {
        id: 10,
        name: "+5V".into(),
        ..Net::default()
    });
    project.components.push(Component {
        id: 2,
        reference: "R1".into(),
        value: "10k".into(),
        kind: "resistor".into(),
        position: Point { x: 80.0, y: 0.0 },
        rotation: 0.0,
        pins: vec![
            Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point { x: -4.0, y: 0.0 },
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
            Pin {
                number: "2".into(),
                name: "2".into(),
                offset: Point { x: 4.0, y: 0.0 },
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
        ],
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
    project
}

/// Like `firmware_project`, but symbol pins use package numbers separate from MCU names.
pub(crate) fn firmware_project_packaged_pin_numbers() -> Project {
    let design_text = include_str!("../../../library/tests/fixtures/firmware-design.toml");
    let mcu_text = include_str!("../../../library/tests/fixtures/stm32f405-fixture.mcu.toml");
    let mut project = Project::default();
    project.files.push(EmbeddedFile {
        name: "firmware-design.toml".into(),
        data: design_text.into(),
        encoding: String::new(),
    });
    project.files.push(EmbeddedFile {
        name: "stm32f405-fixture.mcu.toml".into(),
        data: mcu_text.into(),
        encoding: String::new(),
    });
    project.components.push(Component {
        id: 1,
        reference: "U1".into(),
        value: "STM32F405".into(),
        kind: "mcu".into(),
        position: Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        pins: vec![
            Pin {
                number: "22".into(),
                name: "PA5".into(),
                offset: Point { x: 0.0, y: 0.0 },
                net: Some(10),
                electrical_type: "bidirectional".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
            Pin {
                number: "23".into(),
                name: "PA6".into(),
                offset: Point { x: 0.0, y: 0.0 },
                net: Some(10),
                electrical_type: "bidirectional".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
            Pin {
                number: "1".into(),
                name: "VDD".into(),
                offset: Point { x: 0.0, y: 0.0 },
                net: Some(11),
                electrical_type: "power_in".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
        ],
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
    project.nets.push(Net {
        id: 10,
        name: "SPI_SCK".into(),
        ..Net::default()
    });
    project.nets.push(Net {
        id: 11,
        name: "+3V3".into(),
        ..Net::default()
    });
    project
}

fn properties_paints_in_section(
    ctx: &egui::Context,
    app: &mut App,
    section: &str,
    text: &str,
) -> Result<bool, String> {
    let _tall = TallScope::enter();
    let mut saw_section = false;
    for _ in 0..6 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let c = t.pos + t.galley.size() / 2.0;
                if c.x < PROPERTIES_LEFT {
                    continue;
                }
                if t.galley.text() == section {
                    saw_section = true;
                }
                if saw_section && t.galley.text() == text {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

#[test]
fn a_newcomer_exports_the_pin_map_of_the_board() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = firmware_project();
    app.refresh();
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    app.make_dir = dir.path().to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    file_export(&ctx, &mut app, "More…")?;
    assert!(
        in_format_list(&ctx, &mut app, "Pin map (CSV)")?,
        "Pin map (CSV) is listed under the formats"
    );
    authoring::tests::tap(&ctx, &mut app, "Pin map (CSV)")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        !app.message.to_lowercase().contains("error"),
        "the export completes without an error: {}",
        app.message
    );
    let path = dir.path().join("pin-map.csv");
    let written: Vec<String> = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        path.exists(),
        "the pin map file was written; the folder holds {written:?} and the status says: {}",
        app.message
    );
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    assert!(
        text.contains("pin,function,net"),
        "the export has the pin map header: {text}"
    );
    Ok(())
}

fn set_firmware_design_data(project: &mut Project, data: String) -> Result<(), String> {
    let file = project
        .files
        .iter_mut()
        .find(|f| f.name == "firmware-design.toml")
        .ok_or("the firmware design file is missing")?;
    file.data = data;
    Ok(())
}

fn conflicting_usart_project() -> Result<Project, String> {
    let design_text = include_str!("../../../library/tests/fixtures/firmware-design.toml");
    let conflicting = design_text.replace("function = \"SPI1_MISO\"", "function = \"USART1_TX\"");
    let mut project = firmware_project();
    set_firmware_design_data(&mut project, conflicting)?;
    Ok(project)
}

fn invalid_usart_on_pa6_project() -> Result<Project, String> {
    let design_text = include_str!("../../../library/tests/fixtures/firmware-design.toml");
    let mut bad = design_text.replace(
        "pin = \"PA6\"\nfunction = \"SPI1_MISO\"",
        "pin = \"PA6\"\nfunction = \"USART1_TX\"",
    );
    bad = bad.replace(
        "[[assignment]]\npin = \"PA9\"\nfunction = \"USART1_TX\"\n\n",
        "",
    );
    let mut project = firmware_project();
    set_firmware_design_data(&mut project, bad)?;
    Ok(project)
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

fn select_resistor(app: &mut App, shared: &pcbcraft_mcp::SharedSession) -> Result<(), String> {
    let id = shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .map(|c| c.id)
        .ok_or("the project has the resistor")?;
    app.selected = Some(id);
    app.load_properties();
    Ok(())
}

fn properties_paints(ctx: &egui::Context, app: &mut App, title: &str) -> Result<bool, String> {
    let _tall = TallScope::enter();
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        if output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                let c = text.pos + text.galley.size() / 2.0;
                return c.x >= PROPERTIES_LEFT && text.galley.text() == title;
            }
            false
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn has_peripheral_code(app: &App, code: &str) -> bool {
    app.checks
        .get("peripheral")
        .and_then(Value::as_array)
        .is_some_and(|list| {
            list.iter()
                .any(|f| f.get("code").and_then(Value::as_str) == Some(code))
        })
}

#[test]
fn a_newcomer_is_told_a_pin_cannot_do_the_function_it_was_given() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = invalid_usart_on_pa6_project()?;
    {
        let mut s = shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?;
        s.revision += 1;
    }
    app.refresh();
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, &t!("props.mcu_pins.status_invalid"))?,
        "Properties shows the invalid status label"
    );
    assert!(
        has_peripheral_code(&app, "peripheral_invalid_function"),
        "the peripheral check flags the invalid function"
    );
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let message = app
        .checks
        .get("peripheral")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|f| f.get("code").and_then(Value::as_str) == Some("peripheral_invalid_function"))
        .and_then(|f| f.get("message").and_then(Value::as_str))
        .map(|s| s.to_string())
        .ok_or("the invalid function finding is listed")?;
    assert!(
        paints_text(&ctx, &mut app, &message)?,
        "the Findings sheet shows the invalid function: {message}"
    );
    Ok(())
}

#[test]
fn a_newcomer_drops_a_duplicate_pin_function_with_fix() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = conflicting_usart_project()?;
    {
        let mut s = shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?;
        s.revision += 1;
    }
    app.refresh();
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        has_peripheral_code(&app, "peripheral_instance_conflict"),
        "the design starts with an instance conflict"
    );
    assert!(
        paints_text(&ctx, &mut app, &t!("props.mcu_pins.conflicts", count = 2))?,
        "Properties shows the conflict count"
    );
    tap_properties_fix(&ctx, &mut app, "PA6", &t!("props.mcu_pins.fix"))?;
    for _ in 0..6 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !has_peripheral_code(&app, "peripheral_instance_conflict"),
        "the conflict is gone after the fix"
    );
    assert!(
        !has_peripheral_code(&app, "peripheral_invalid_function"),
        "the invalid duplicate row should be dropped, leaving a valid assignment"
    );
    assert!(
        design_text(&shared)?.contains("pin = \"PA9\"\nfunction = \"USART1_TX\""),
        "USART1_TX should remain on PA9 after the fix"
    );
    Ok(())
}

fn design_text(shared: &pcbcraft_mcp::SharedSession) -> Result<String, String> {
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project
        .files
        .iter()
        .find(|f| f.name == "firmware-design.toml")
        .map(|f| f.data.clone())
        .ok_or_else(|| "the firmware design file is missing".to_string())
}

#[test]
fn a_newcomer_moves_an_invalid_function_with_fix() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = invalid_usart_on_pa6_project()?;
    {
        let mut s = shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?;
        s.revision += 1;
    }
    app.refresh();
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_properties_fix(&ctx, &mut app, "PA6", &t!("props.mcu_pins.fix"))?;
    for _ in 0..6 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        design_text(&shared)?.contains("pin = \"PA9\"\nfunction = \"USART1_TX\""),
        "USART1_TX moved to PA9: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_pin_functions_once_for_the_firmware_mcu() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = firmware_project();
    app.refresh();
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        properties_paints(&ctx, &mut app, &t!("props.mcu_pins").to_uppercase())?,
        "Properties shows the MCU pin function section"
    );
    assert!(
        !properties_paints(&ctx, &mut app, &t!("props.pins").to_uppercase())?,
        "Properties should not also show the general Pins section"
    );
    Ok(())
}

#[test]
fn a_newcomer_still_sees_mcu_conflicts_status_and_fix_on_firmware_mcu() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = conflicting_usart_project()?;
    {
        let mut s = shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?;
        s.revision += 1;
    }
    app.refresh();
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        properties_paints(&ctx, &mut app, &t!("props.mcu_pins.conflicts", count = 2))?,
        "the conflict count stays on the MCU table"
    );
    assert!(
        paints_text(&ctx, &mut app, &t!("props.mcu_pins.fix"))?,
        "Fix stays on the MCU table rows"
    );
    assert!(
        !properties_paints(&ctx, &mut app, &t!("props.pins").to_uppercase())?,
        "the general Pins section should not duplicate the MCU table"
    );
    Ok(())
}

#[test]
fn a_newcomer_lights_a_pad_from_the_mcu_pin_table() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = firmware_project_packaged_pin_numbers();
    app.refresh();
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let mcu = shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project
        .components
        .iter()
        .find(|c| c.reference == "U1")
        .map(|c| c.id)
        .ok_or("the project has the microcontroller")?;
    tap_properties_text(&ctx, &mut app, "22")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let picked = app
        .pin_focus
        .as_ref()
        .is_some_and(|p| p.component == mcu && p.number == "22");
    assert!(
        picked,
        "choosing package pin 22 in the MCU table lights that pin, not the MCU name"
    );
    assert!(
        app.pin_lit(mcu, "22"),
        "pad highlighting uses the package number after the table row is chosen"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_every_pin_name_and_unassigned_rows_on_firmware_mcu() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = firmware_project_packaged_pin_numbers();
    app.refresh();
    let ctx = egui::Context::default();
    select_firmware_mcu(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let mcu_section = t!("props.mcu_pins").to_uppercase();
    assert!(
        properties_paints_in_section(&ctx, &mut app, &mcu_section, "PA5")?,
        "an assigned pin with a package number still shows its MCU name"
    );
    assert!(
        properties_paints_in_section(&ctx, &mut app, &mcu_section, "VDD")?,
        "an unassigned power pin still appears in the MCU table"
    );
    assert!(
        properties_paints_in_section(&ctx, &mut app, &mcu_section, "+3V3")?,
        "the unassigned pin still shows its net"
    );
    Ok(())
}

#[test]
fn a_newcomer_still_sees_the_general_pin_table_on_other_parts() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = firmware_project();
    app.refresh();
    let ctx = egui::Context::default();
    select_resistor(&mut app, &shared)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        properties_paints(&ctx, &mut app, &t!("props.pins").to_uppercase())?,
        "a resistor still gets the general Pins section"
    );
    assert!(
        !properties_paints(&ctx, &mut app, &t!("props.mcu_pins").to_uppercase())?,
        "non-firmware parts should not get the MCU-only pin function section"
    );
    Ok(())
}
