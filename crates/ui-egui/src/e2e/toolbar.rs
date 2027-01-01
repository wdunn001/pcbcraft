//! Stories for the tool bar's own controls on the Layout page: the Layer
//! choice, the Corners switch, Update from schematic and the tools that wait
//! in More. Tools on the Schematic page are told in `board.rs`.
use super::super::*;
use super::support::*;
use crate::authoring;

fn layout_page() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (ctx, app)
}

#[test]
fn a_newcomer_picks_the_layer_to_draw_on_from_the_layers_tree() -> Result<(), String> {
    use crate::draw_target::{Side, Target};
    let (ctx, mut app) = layout_page();
    assert_eq!(
        app.current_target(),
        Target::Copper(pcbcraft_doc::Layer::Front)
    );
    assert!(
        tap_id(&ctx, &mut app, "combobox:Layer").is_err(),
        "the tool bar no longer carries a Layer box"
    );
    press_on(&ctx, &mut app, "side:top/silk", egui::Key::Enter);
    assert_eq!(
        app.current_target(),
        Target::Silk(Side::Top),
        "a Layers tree row sets what the drawing tools draw on: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_switches_the_route_tool_between_45_and_90_corners() -> Result<(), String> {
    let (ctx, mut app) = layout_page();
    tap_strip(&ctx, &mut app, "icon:tool-route")?;
    assert!(
        matches!(app.tool, Tool::Route(_)),
        "Route must be active for the Corners control"
    );
    assert!(app.preferences.chamfer_corners, "corners start at 45");
    tap_toolbar_corner(&ctx, &mut app, false)?;
    assert!(
        !app.preferences.chamfer_corners,
        "the 90 choice squares the corners"
    );
    tap_toolbar_corner(&ctx, &mut app, true)?;
    assert!(
        app.preferences.chamfer_corners,
        "the 45 choice chamfers them again"
    );
    Ok(())
}

/// Press the 45 (true) or 90 (false) choice of the Corners control while Route
/// is active.
pub(crate) fn tap_toolbar_corner(
    ctx: &egui::Context,
    app: &mut App,
    chamfer: bool,
) -> Result<(), String> {
    // The options follow the tool, so let the bar redraw for it first.
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    tap_segment(ctx, app, "Corners", 0.0, 120.0, usize::from(!chamfer), 2)?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

#[test]
fn a_newcomer_updates_the_board_from_the_edit_menu_when_sync_is_off() -> Result<(), String> {
    let (ctx, mut app) = layout_page();
    assert!(
        tap_id(&ctx, &mut app, "button:Update from schematic").is_err(),
        "the Layout toolbar no longer carries an Update button"
    );
    assert!(
        app.project.auto_sync,
        "the board follows the schematic by default"
    );
    app.run("project.set_auto_sync", json!({"auto_sync": false}));
    assert!(
        !app.project.auto_sync,
        "Keep board in sync can be turned off"
    );
    app.run("board.sync", json!({}));
    assert!(
        app.message.contains("board.sync"),
        "Update board from schematic runs the sync: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_arms_via_and_keepout_from_the_tool_bar() -> Result<(), String> {
    let (ctx, mut app) = layout_page();
    tap_strip(&ctx, &mut app, "icon:tool-via")?;
    assert!(matches!(app.tool, Tool::Via), "Via arms the via tool");
    tap_strip(&ctx, &mut app, "icon:tool-keepout")?;
    assert!(
        matches!(app.tool, Tool::Keepout),
        "Keepout arms the keepout tool"
    );
    Ok(())
}

#[test]
fn a_newcomer_arms_the_power_port_tool_on_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = layout_page();
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_strip(&ctx, &mut app, "icon:tool-power")?;
    assert!(
        matches!(
            app.tool,
            Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Power)
        ),
        "the Power tool is armed: {}",
        app.message
    );
    Ok(())
}

/// Centres of 1 px hairline dividers on the secondary tool bar.
fn toolbar_hairline_centers(output: &egui::FullOutput) -> Vec<f32> {
    let mut xs = Vec::new();
    fn walk(shape: &egui::Shape, xs: &mut Vec<f32>) {
        match shape {
            egui::Shape::Rect(r) => {
                let h = r.rect.height();
                if r.rect.width() <= 1.5
                    && (16.0..=24.0).contains(&h)
                    && r.rect.center().y < super::support::TOOL_BAR_BOTTOM
                {
                    xs.push(r.rect.center().x);
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, xs)),
            _ => {}
        }
    }
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut xs);
    }
    xs
}

fn divider_in_gap_between_icons(
    ctx: &egui::Context,
    app: &mut App,
    left_id: &str,
    right_id: &str,
) -> Result<bool, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let icons = app.icon_rects();
    let left = icons
        .get(left_id)
        .ok_or_else(|| format!("missing icon rect for {left_id}"))?;
    let right = icons
        .get(right_id)
        .ok_or_else(|| format!("missing icon rect for {right_id}"))?;
    let (l, r) = if left.min.x <= right.min.x {
        (left, right)
    } else {
        (right, left)
    };
    Ok(toolbar_hairline_centers(&output)
        .into_iter()
        .any(|x| x > l.max.x && x < r.min.x))
}

#[test]
fn schematic_tool_bar_dividers_separate_groups_in_rtl() -> Result<(), String> {
    use pcbcraft_text::FIXTURE_RTL_TAG;

    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Schematic);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    assert!(
        divider_in_gap_between_icons(&ctx, &mut app, "tool-move", "tool-wire")?,
        "in English a divider sits between Move and Wire"
    );
    assert!(
        !divider_in_gap_between_icons(&ctx, &mut app, "tool-wire", "tool-noconnect")?,
        "in English Wire and No connect share a group"
    );

    app.set_language(&ctx, FIXTURE_RTL_TAG);
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        divider_in_gap_between_icons(&ctx, &mut app, "tool-move", "tool-wire")?,
        "in pseudo RTL a divider still sits between Move and Wire"
    );
    assert!(
        !divider_in_gap_between_icons(&ctx, &mut app, "tool-wire", "tool-noconnect")?,
        "in pseudo RTL Wire and No connect still share a group"
    );
    Ok(())
}

/// True when `needle` appears in painted text above [`super::support::TOOL_BAR_BOTTOM`].
fn paints_text_on_the_tool_strip(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(output.shapes.iter().any(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            text.pos.y < super::support::TOOL_BAR_BOTTOM && text.galley.text().contains(needle)
        } else {
            false
        }
    }))
}

#[test]
fn a_newcomer_reads_the_tool_hint_on_the_layout_strip() -> Result<(), String> {
    let (ctx, mut app) = layout_page();
    tap_strip(&ctx, &mut app, "icon:tool-route")?;
    assert!(
        matches!(app.tool, Tool::Route(_)),
        "Route must be active for the strip hint"
    );
    assert!(
        paints_text_on_the_tool_strip(&ctx, &mut app, "first pad")?,
        "the strip names the next click while Route is armed"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_the_width_field_only_when_routing() -> Result<(), String> {
    let (ctx, mut app) = layout_page();

    // With Select active (default), there is no Width field on the toolbar.
    assert!(
        !paints_text(&ctx, &mut app, "Width")?,
        "the Width field must not show with Select active"
    );

    // Switch to Route: the Width field appears beside Corners.
    tap_strip(&ctx, &mut app, "icon:tool-route")?;
    assert!(
        matches!(app.tool, Tool::Route(_)),
        "Route must be active for the Width field"
    );
    assert!(
        paints_text(&ctx, &mut app, "Width")?,
        "the Width field must show with Route active"
    );

    // Switch to Select again: the Width field disappears.
    tap_strip(&ctx, &mut app, "icon:tool-select")?;
    assert!(
        !paints_text(&ctx, &mut app, "Width")?,
        "the Width field must not show with Select active again"
    );

    Ok(())
}

#[test]
fn schematic_tool_strip_only_on_schematic_tab() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        on_screen(&ctx, &mut app, "icon:tool-wire"),
        "Wire appears on the Schematic strip"
    );
    assert!(
        on_screen(&ctx, &mut app, "icon:tool-draw"),
        "Draw appears on the Schematic strip"
    );
    for gone in [
        "icon:tool-line",
        "icon:tool-box",
        "icon:tool-circle",
        "icon:tool-arc",
        "icon:tool-outline",
    ] {
        assert!(
            !on_screen(&ctx, &mut app, gone),
            "{gone} is not its own strip button on Schematic"
        );
    }
    authoring::tests::tap(&ctx, &mut app, "Layout")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !on_screen(&ctx, &mut app, "icon:tool-wire"),
        "Wire is not on the Layout strip"
    );
    app.set_target(crate::draw_target::Target::Silk(
        crate::draw_target::Side::Top,
    ));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        on_screen(&ctx, &mut app, "icon:tool-box"),
        "Box is on the Layout strip for board art"
    );
    authoring::tests::tap(&ctx, &mut app, "Files")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !on_screen(&ctx, &mut app, "icon:tool-select"),
        "the Files page has no tool strip"
    );
    Ok(())
}
