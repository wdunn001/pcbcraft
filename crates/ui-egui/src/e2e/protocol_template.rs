//! Apply protocol template from a net row in the Layers tree.
//!
//! Context: issue #410.
use super::super::*;
use super::board::right_click;
use super::support::*;

fn named_connections(ctx: &egui::Context, app: &mut App, names: &[&str]) {
    for name in names {
        app.tool_call("net.create", json!({"name": name}));
    }
    app.refresh();
    app.change_tab(Tab::Pcb);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    open_tree_row(ctx, app, "nets");
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

fn usb_connections(ctx: &egui::Context, app: &mut App) {
    named_connections(ctx, app, &["USB_D+", "USB_D-"]);
}

fn open_dialog(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    open_dialog_on_net(ctx, app, "USB_D+")
}

fn open_dialog_on_net(ctx: &egui::Context, app: &mut App, net: &str) -> Result<(), String> {
    assert!(scrolled_to(ctx, app, net)?, "the tree lists the net row");
    let row = text_at(ctx, app, net).ok_or_else(|| format!("{net} row position"))?;
    right_click(ctx, app, row);
    authoring::tests::tap(ctx, app, "Apply protocol template")?;
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

fn tap_skip_beside_row(ctx: &egui::Context, app: &mut App, row: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let centres = |word: &str| -> Vec<egui::Pos2> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == word => {
                    let c = t.pos + t.galley.size() / 2.0;
                    shape.clip_rect.contains(c).then_some(c)
                }
                _ => None,
            })
            .collect()
    };
    let skip_label = pcbcraft_text::lookup("rules.protocol.mark_skip", &[]);
    let buttons = centres(&skip_label);
    let at = centres(row)
        .into_iter()
        .find_map(|r| buttons.iter().copied().find(|b| (b.y - r.y).abs() < 12.0))
        .ok_or_else(|| format!("no Skip button beside {row}"))?;
    super::support::tap_at(ctx, app, at)
}

fn text_at(ctx: &egui::Context, app: &mut App, label: &str) -> Option<egui::Pos2> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape
            && text.galley.text() == label
        {
            return Some(text.pos + text.galley.size() / 2.0);
        }
    }
    None
}

#[test]
fn a_newcomer_picks_usb_2_0_and_gets_the_net_class_and_required_parts() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    usb_connections(&ctx, &mut app);
    open_dialog(&ctx, &mut app)?;
    assert!(app.protocol_template.open, "the menu opened the dialog");
    authoring::tests::tap(&ctx, &mut app, "USB 2.0 HS")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for words in [
        "USB 2.0 HS",
        "Differential impedance",
        "Required parts",
        "Series resistor",
        "ESD protection",
    ] {
        assert!(
            paints_text(&ctx, &mut app, words)?,
            "the dialog shows {words}"
        );
    }
    assert!(
        paints_text(&ctx, &mut app, "Missing")?,
        "bare USB nets show missing companion parts"
    );
    assert!(
        paints_text(&ctx, &mut app, "Series resistor")? && paints_text(&ctx, &mut app, "Optional")?,
        "high-speed treats the series resistor as optional, not skippable"
    );
    let parts_before = app.project.components.len();
    authoring::tests::tap(&ctx, &mut app, "Add missing parts")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.components.len() > parts_before,
        "add missing parts placed at least one component"
    );
    assert!(
        app.protocol_template.placed_companion_keys.contains("esd:"),
        "empty-target roles use a role: placed key"
    );
    assert!(
        paints_text(&ctx, &mut app, "Placed")?,
        "ESD shows placed after add missing parts"
    );
    authoring::tests::tap(&ctx, &mut app, "USB 2.0 FS")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "USB 2.0 FS")?,
        "full-speed segment is a separate template choice"
    );
    assert!(
        paints_text(&ctx, &mut app, "Missing")?,
        "full-speed still lists missing series resistors on bare USB nets"
    );
    tap_skip_beside_row(&ctx, &mut app, "Series resistor")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.protocol_template.skipped.contains("series_resistor"),
        "skip marks the missing series resistor row the newcomer skipped"
    );
    authoring::tests::tap(&ctx, &mut app, "Apply template")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.net_classes.len(),
        1,
        "the USB class was added: {}",
        app.message
    );
    assert_eq!(app.project.net_classes[0].name, "USB");
    let dp = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "USB_D+")
        .map(|n| n.id)
        .ok_or("USB_D+")?;
    let dn = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "USB_D-")
        .map(|n| n.id)
        .ok_or("USB_D-")?;
    assert!(
        app.project.net_classes[0].nets.contains(&dp)
            && app.project.net_classes[0].nets.contains(&dn),
        "both USB data nets joined the class"
    );
    assert_eq!(
        app.project.board.diff_pairs.len(),
        1,
        "one differential pair was added"
    );
    assert_eq!(app.project.board.diff_pairs[0].target_impedance, Some(90.0));
    let embedded = app
        .project
        .library
        .interface_profiles
        .iter()
        .find(|e| e.id == "usb2")
        .ok_or("embedded usb2 profile after FS apply")?;
    assert!(
        embedded.toml.contains("edge_rate_band = \"full_speed\""),
        "USB 2.0 FS apply stores the full-speed edge-rate band on the embedded profile"
    );
    app.tool_call("undo", json!({}));
    assert!(
        app.project.net_classes.is_empty(),
        "one undo after apply template removes the USB class"
    );
    assert!(
        app.project.board.diff_pairs.is_empty(),
        "one undo removes the differential pair"
    );
    assert!(
        !app.project
            .library
            .interface_profiles
            .iter()
            .any(|e| e.id == "usb2"),
        "one undo drops the embedded usb2 profile copy"
    );
    Ok(())
}

#[test]
fn a_newcomer_applies_the_spi_template_to_spi_named_nets() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    named_connections(
        &ctx,
        &mut app,
        &["SPI_SCLK", "SPI_MOSI", "SPI_MISO", "SPI_CS"],
    );
    open_dialog_on_net(&ctx, &mut app, "SPI_SCLK")?;
    authoring::tests::tap(&ctx, &mut app, "SPI")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Apply template")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let spi = app
        .project
        .net_classes
        .iter()
        .find(|c| c.name == "SPI")
        .ok_or("SPI net class after apply")?;
    assert!(!spi.nets.is_empty(), "SPI class includes the scoped nets");
    Ok(())
}

#[test]
fn a_newcomer_adds_missing_usb_parts_in_one_undo_step() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    app.route_layer = pcbcraft_doc::Layer::Back;
    usb_connections(&ctx, &mut app);
    open_dialog(&ctx, &mut app)?;
    authoring::tests::tap(&ctx, &mut app, "USB 2.0 FS")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Missing")?,
        "full-speed lists missing series resistors on both USB data nets"
    );
    let parts_before = app.project.components.len();
    authoring::tests::tap(&ctx, &mut app, "Add missing parts")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let placed = app.project.components.len() - parts_before;
    assert!(
        placed >= 2,
        "add missing parts placed at least two series resistors, got {placed}"
    );
    assert!(
        app.protocol_template
            .placed_companion_keys
            .contains("series_resistor:USB_D+")
            && app
                .protocol_template
                .placed_companion_keys
                .contains("series_resistor:USB_D-"),
        "both series resistor rows were recorded as placed"
    );
    for component in app.project.components.iter().skip(parts_before) {
        let footprint = app
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == component.id)
            .ok_or("each added part should reach the board")?;
        assert_eq!(
            footprint.board_side(),
            pcbcraft_doc::Layer::Back,
            "bottom-layer adoption flips added footprints onto the bottom"
        );
    }
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        parts_before,
        "one undo after add missing parts removes every placed companion"
    );
    Ok(())
}

#[test]
fn a_newcomer_applies_the_i2c_template_to_sda_and_scl() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    named_connections(&ctx, &mut app, &["SDA", "SCL"]);
    open_dialog_on_net(&ctx, &mut app, "SDA")?;
    authoring::tests::tap(&ctx, &mut app, "I2C")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Pull up resistor")?,
        "I2C template lists pull up companions on the scoped net"
    );
    authoring::tests::tap(&ctx, &mut app, "Apply template")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let i2c = app
        .project
        .net_classes
        .iter()
        .find(|c| c.name == "I2C")
        .ok_or("I2C net class after apply")?;
    let sda = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "SDA")
        .map(|n| n.id)
        .ok_or("SDA net")?;
    assert_eq!(
        i2c.nets.len(),
        1,
        "only the anchored SDA net was in dialog scope for I2C"
    );
    assert!(
        i2c.nets.contains(&sda),
        "the I2C class includes the scoped SDA net"
    );
    Ok(())
}

#[test]
fn a_newcomer_applies_the_can_template_with_bus_termination_hints() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    named_connections(&ctx, &mut app, &["CAN_H", "CAN_L"]);
    open_dialog_on_net(&ctx, &mut app, "CAN_H")?;
    authoring::tests::tap(&ctx, &mut app, "CAN")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Bus termination")?,
        "CAN template lists bus termination on the pair"
    );
    authoring::tests::tap(&ctx, &mut app, "Apply template")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let can = app
        .project
        .net_classes
        .iter()
        .find(|c| c.name == "CAN")
        .ok_or("CAN net class after apply")?;
    let can_h = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "CAN_H")
        .map(|n| n.id)
        .ok_or("CAN_H net")?;
    assert!(
        can.nets.contains(&can_h),
        "the CAN class includes the scoped CAN_H net"
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_pull_ups_to_prefixed_i2c_nets_and_gets_one_per_line() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    named_connections(&ctx, &mut app, &["I2C_SDA", "I2C_SCL"]);
    open_dialog_on_net(&ctx, &mut app, "I2C_SDA")?;
    authoring::tests::tap(&ctx, &mut app, "I2C")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let parts_before = app.project.components.len();
    authoring::tests::tap(&ctx, &mut app, "Add missing parts")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let placed = app.project.components.len() - parts_before;
    assert_eq!(
        placed, 2,
        "one pull up resistor per prefixed line, got {placed}"
    );
    assert!(
        app.protocol_template
            .placed_companion_keys
            .contains("pull_up:I2C_SDA")
            && app
                .protocol_template
                .placed_companion_keys
                .contains("pull_up:I2C_SCL"),
        "each prefixed net has its own placed key"
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_companions_and_they_land_on_the_active_layer() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    app.route_layer = pcbcraft_doc::Layer::Back;
    usb_connections(&ctx, &mut app);
    open_dialog(&ctx, &mut app)?;
    authoring::tests::tap(&ctx, &mut app, "USB 2.0 HS")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let parts_before = app.project.components.len();
    authoring::tests::tap(&ctx, &mut app, "Add missing parts")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.components.len() > parts_before,
        "add missing parts placed companions"
    );
    assert!(
        app.selected.is_some(),
        "the batch selects the last added part"
    );
    let new_ids: Vec<_> = app
        .project
        .components
        .iter()
        .skip(parts_before)
        .map(|c| c.id)
        .collect();
    for id in new_ids {
        let fp = app
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == id)
            .ok_or("each new part reached the board with auto sync on")?;
        assert_eq!(
            fp.board_side(),
            pcbcraft_doc::Layer::Back,
            "companions follow the active bottom layer"
        );
    }
    Ok(())
}
