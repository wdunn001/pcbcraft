//! Apply protocol template from a net row in the Layers tree.
//!
//! Context: issue #410.
use super::super::*;
use super::board::right_click;
use super::support::*;

fn usb_connections(ctx: &egui::Context, app: &mut App) {
    for name in ["USB_D+", "USB_D-"] {
        app.tool_call("net.create", json!({"name": name}));
    }
    app.refresh();
    app.change_tab(Tab::Pcb);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    open_tree_row(ctx, app, "nets");
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

fn open_dialog(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    assert!(
        scrolled_to(ctx, app, "USB_D+")?,
        "the tree lists the USB nets"
    );
    let row = text_at(ctx, app, "USB_D+").ok_or("USB_D+ row position")?;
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
