//! Stories for the secondary tool bar under the tab nav on each work area.
use super::super::*;
use super::export::confirm_fabrication_export_if_blocked;
use super::layers::pcb_app;
use super::support::*;
use crate::selection::Selection;
use crate::theme::{self, BAR_HEIGHT};
use egui::accesskit::Role;

fn sample_app() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (ctx, app)
}

fn showcase_on_main() -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.home_open = true;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Showcase board")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Schematic")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((ctx, app))
}

fn tool_bar_rect(ctx: &egui::Context) -> Result<egui::Rect, String> {
    egui::containers::panel::PanelState::load(ctx, egui::Id::new("tool-bar"))
        .map(|s| s.outer_rect)
        .ok_or_else(|| "the secondary tool bar panel is missing".to_string())
}

/// Clip rect of tool-hint caption text on the secondary strip.
fn tool_strip_hint_clip_rect(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<egui::Rect, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape
            && text.pos.y < TOOL_BAR_BOTTOM
            && text.galley.text().contains(needle)
        {
            return Ok(shape.clip_rect);
        }
    }
    Err(format!(
        "no tool strip hint contains {needle:?}: {}",
        painted(ctx, app)
    ))
}

fn paints_on_tool_strip(ctx: &egui::Context, app: &mut App, needle: &str) -> Result<bool, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(output.shapes.iter().any(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            text.pos.y < TOOL_BAR_BOTTOM && text.galley.text().contains(needle)
        } else {
            false
        }
    }))
}

/// Every line of text painted this frame, for failure messages.
fn painted(ctx: &egui::Context, app: &mut App) -> String {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// True when a tool bar control with `label` is painted and can be pressed.
fn toolbar_control_enabled(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
) -> Result<bool, String> {
    if !paints_on_tool_strip(ctx, app, label)? {
        return Err(format!(
            "{label} is not on the tool bar: {}",
            painted(ctx, app)
        ));
    }
    let label = super::audit::fold_label(label);
    Ok(super::audit::controls(ctx, app).into_iter().any(|c| {
        c.enabled
            && c.id
                .as_deref()
                .is_some_and(|id| id.split_once(':').is_some_and(|(_, name)| name == label))
    }))
}

/// Accessible names of the controls on the tool bar.
fn toolbar_control_names(ctx: &egui::Context, app: &mut App) -> Result<Vec<String>, String> {
    let bar = tool_bar_rect(ctx)?;
    control_names_in(ctx, app, bar)
}

/// Accessible names of the controls whose centre lies inside `area`.
fn control_names_in(
    ctx: &egui::Context,
    app: &mut App,
    area: egui::Rect,
) -> Result<Vec<String>, String> {
    let out = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let Some(update) = &out.platform_output.accesskit_update else {
        return Err("the window has no accessibility tree".to_string());
    };
    let mut names = Vec::new();
    for (_, node) in &update.nodes {
        if !crate::a11y::audit::needs_name(node.role()) {
            continue;
        }
        let Some(b) = node.bounds() else {
            continue;
        };
        let center = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        if !area.contains(center) {
            continue;
        }
        if let Some(name) = node.label()
            && !name.trim().is_empty()
        {
            names.push(name.trim().to_owned());
        }
    }
    Ok(names)
}

#[test]
fn schematic_tab_shows_correct_tools() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for label in [
        "Select",
        "Move",
        "Wire",
        "No connect",
        "Draw",
        "Text",
        "Add",
        "Measure",
    ] {
        assert!(
            paints_on_tool_strip(&ctx, &mut app, label)?,
            "the Schematic tool bar shows {label}"
        );
    }
    Ok(())
}

#[test]
fn layout_tab_shows_correct_tools() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::Pcb);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for label in ["Select", "Move", "Route", "Via", "Keepout"] {
        assert!(
            paints_on_tool_strip(&ctx, &mut app, label)?,
            "the Layout tool bar shows {label}"
        );
    }
    assert!(
        !on_screen(&ctx, &mut app, "icon:tool-box"),
        "shape tools wait in More while copper is the drawing layer"
    );
    // The tools that do not fit fold into More, where Measure can still be picked.
    tap_strip(&ctx, &mut app, "icon:tool-measure")?;
    assert!(
        matches!(app.tool, Tool::Measure),
        "Measure arms from the Layout tool bar or its More menu"
    );
    Ok(())
}

#[test]
fn files_tab_shows_correct_tools() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::Files);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for label in ["New", "Open", "Save", "Import", "Export"] {
        assert!(
            paints_on_tool_strip(&ctx, &mut app, label)?,
            "the Files tool bar shows {label}"
        );
    }
    Ok(())
}

#[test]
fn three_d_tab_shows_correct_tools() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::Board3d);
    // The floating controls are placed on the viewport of the frame before.
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let on_bar = toolbar_control_names(&ctx, &mut app)?;
    for want in [
        t!("board.board3d.show_parts"),
        t!("board.board3d.show_silk"),
        t!("board.board3d.show_copper"),
        t!("board.board3d.show_mask"),
        t!("board.board3d.part_marking"),
    ] {
        assert!(
            on_bar.contains(&want),
            "the 3D tool bar has a control named {want}: {on_bar:?}"
        );
    }
    // The view controls float on the board view and are not repeated on the bar.
    let viewport = app.view3d.rect;
    let on_view = control_names_in(&ctx, &mut app, viewport)?;
    for want in [
        t!("board.board3d.view_angle"),
        t!("workspace.turn"),
        t!("board.canvas.zoom_out"),
        t!("board.canvas.zoom_in"),
        t!("board.board3d.fit_view"),
    ] {
        // The angle switch adds its position to its name: "3D view, 1 of 4".
        let numbered = format!("{want}, ");
        let named = |name: &String| *name == want || name.starts_with(&numbered);
        assert!(
            on_view.iter().any(named),
            "the 3D view has a control named {want}: {on_view:?}"
        );
        assert!(
            !on_bar.iter().any(named),
            "{want} is on the 3D view, not on the tool bar: {on_bar:?}"
        );
    }
    Ok(())
}

/// A practice design on the Manufacture tab with one copper plot record, writing to a
/// folder of its own.
fn manufacture_app(
    name: &str,
) -> Result<(egui::Context, App, std::path::PathBuf, Selection), String> {
    let folder = std::env::temp_dir().join(format!("pcbcraft-mfg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (ctx, mut app) = pcb_app();
    app.make_dir = folder.to_string_lossy().into_owned();
    app.run(
        "artifact.add",
        json!({"name": "Top copper plot", "kind": "copper_plot", "path": "pcb-F.Cu.gbr", "layers": ["F.Cu"]}),
    );
    app.refresh();
    let copper = copper_plot(&app)?;
    app.change_tab(Tab::PlotFiles);
    Ok((ctx, app, folder, copper))
}

/// The selection value of the copper plot record.
fn copper_plot(app: &App) -> Result<Selection, String> {
    app.project
        .artifacts
        .iter()
        .find(|a| a.kind == "copper_plot")
        .map(|a| Selection::Artifact(crate::artifact_rows::rest_of(a)))
        .ok_or_else(|| format!("the copper plot record should exist: {}", app.message))
}

#[test]
fn a_newcomer_runs_and_exports_an_output_and_it_stays_picked() -> Result<(), String> {
    let (ctx, mut app, folder, want) = manufacture_app("export")?;
    app.select_subject(want.clone());
    for label in ["Export", "Run"] {
        let _ = std::fs::remove_dir_all(&folder);
        assert!(
            toolbar_control_enabled(&ctx, &mut app, label)?,
            "{label} is on while an output is picked: {}",
            app.message
        );
        tap_strip(&ctx, &mut app, &format!("button:{label}"))?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.fabrication_export_confirm.open && !folder.exists(),
            "{label} asks about the open nets before it writes anything: {}",
            app.message
        );
        confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
        assert!(
            std::fs::read_dir(&folder).is_ok_and(|mut files| files.next().is_some()),
            "{label} writes the file into the make folder: {}",
            app.message
        );
        assert_eq!(
            app.subject, want,
            "{label} leaves the same output picked: {}",
            app.message
        );
        assert!(
            toolbar_control_enabled(&ctx, &mut app, label)?,
            "{label} can be pressed again straight away: {}",
            app.message
        );
    }
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_newcomer_generates_all_files_and_keeps_the_picked_output() -> Result<(), String> {
    let (ctx, mut app, folder, want) = manufacture_app("all")?;
    app.select_subject(want.clone());
    tap_strip(&ctx, &mut app, "button:Generate all")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    // One frame writes the file; the next would pick up a changed selection.
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.sheet.output_run.is_none(),
        "the run is over once its only file is written: {}",
        app.message
    );
    assert!(
        std::fs::read_dir(&folder).is_ok_and(|mut files| files.next().is_some()),
        "Generate all writes into the make folder: {}",
        app.message
    );
    assert_eq!(
        app.subject, want,
        "Generate all leaves the picked output alone: {}",
        app.message
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_newcomer_adds_an_output_and_can_export_it_straight_away() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    assert!(
        copper_plot(&app).is_err(),
        "the practice design starts without a copper plot"
    );
    app.change_tab(Tab::PlotFiles);
    tap_strip(&ctx, &mut app, "button:Add output")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let added = copper_plot(&app)?;
    assert_eq!(
        app.subject, added,
        "the new output is the picked one: {}",
        app.message
    );
    for label in ["Run", "Export"] {
        assert!(
            toolbar_control_enabled(&ctx, &mut app, label)?,
            "{label} is on straight after adding an output: {}",
            app.message
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_hides_the_preview_and_opens_the_machines_from_the_tool_bar() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::PlotFiles);
    for shown in [false, true] {
        tap_strip(&ctx, &mut app, "checkbox:Preview")?;
        assert_eq!(
            app.plot_viewer.show_preview, shown,
            "pressing Preview flips the preview card"
        );
    }
    tap_strip(&ctx, &mut app, "button:Machine picker")?;
    assert_eq!(
        app.region().left_tab,
        "machines",
        "Machine picker shows the Machines list in the left aside"
    );
    Ok(())
}

#[test]
fn manufacture_tab_shows_correct_tools() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::PlotFiles);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for label in [
        "Generate all",
        "Add output",
        "Panelize",
        "Machine picker",
        "Run",
        "Export",
        "Preview",
    ] {
        assert!(
            paints_on_tool_strip(&ctx, &mut app, label)?,
            "the Manufacture tool bar shows {label}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_on_a_narrow_window_reads_the_manufacture_tool_bar_from_icons_and_tooltips()
-> Result<(), String> {
    let (ctx, mut app, folder, want) = manufacture_app("narrow-bar")?;
    app.select_subject(want);
    app.panel_enabled = true;
    let wide = egui::Vec2::new(1280.0, 900.0);
    let narrow = egui::Vec2::new(640.0, 900.0);
    let bar_labels = [
        "Generate all",
        "Add output",
        "Panelize",
        "Machine picker",
        "Run",
        "Export",
    ];
    REPLAY_SCREEN.with(|cell| cell.set(Some((wide.x, wide.y))));
    let wide_ok = (|| {
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        for label in bar_labels {
            assert!(
                paints_on_tool_strip(&ctx, &mut app, label)?,
                "a wide window still paints {label} on the Manufacture row"
            );
        }
        Ok::<(), String>(())
    })();
    REPLAY_SCREEN.with(|cell| cell.set(None));
    wide_ok?;

    REPLAY_SCREEN.with(|cell| cell.set(Some((narrow.x, narrow.y))));
    let result = (|| {
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        for label in bar_labels {
            assert!(
                !paints_on_tool_strip(&ctx, &mut app, label)?,
                "below 860 points the Manufacture row is icon only, not {label}"
            );
        }
        assert!(
            !paints_on_tool_strip(&ctx, &mut app, "Preview")?,
            "below 860 points Preview drops its word label and keeps the checkbox"
        );
        let names = toolbar_control_names(&ctx, &mut app)?;
        for want in [
            "Generate all",
            "Add output",
            "Panelize",
            "Machine picker",
            "Run",
            "Export",
            "Preview",
        ] {
            assert!(
                names.iter().any(|name| name == want),
                "{want} stays named on a narrow Manufacture row: {names:?}"
            );
        }
        let tips = [
            ("button:Generate all", "out of date fabrication"),
            ("button:Add output", "Add a top copper plot"),
            ("button:Panelize", "panel settings"),
            ("button:Machine picker", "Machines list"),
            ("button:Run", "selected output"),
            ("button:Export", "selected output"),
            ("checkbox:Preview", "plot preview"),
        ];
        for (id, needle) in tips {
            let at = control_center_within(&ctx, &mut app, id, 0.0, TOOL_BAR_BOTTOM)?;
            assert!(
                paints_while_hovering(&ctx, &mut app, at, needle)?,
                "hovering {id} on a narrow Manufacture row shows its tooltip"
            );
        }
        Ok(())
    })();
    REPLAY_SCREEN.with(|cell| cell.set(None));
    let _ = std::fs::remove_dir_all(folder);
    result
}

#[test]
fn active_tool_has_copper_styling() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::Pcb);
    tap_strip(&ctx, &mut app, "icon:tool-route")?;
    let tint = theme::tokens(&ctx).copper_tint;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let painted = output.shapes.iter().any(|shape| {
        if let egui::Shape::Rect(rect) = &shape.shape {
            rect.rect.center().y < TOOL_BAR_BOTTOM && rect.fill == tint && rect.rect.width() > 24.0
        } else {
            false
        }
    });
    assert!(
        painted,
        "the armed Route tool wears the copper tint on the strip"
    );
    Ok(())
}

#[test]
fn keyboard_shortcuts_still_work() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::Pcb);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::V);
    assert!(
        matches!(app.tool, Tool::Via),
        "V still arms Via from the keyboard"
    );
    key(&ctx, &mut app, egui::Key::X);
    assert!(
        matches!(app.tool, Tool::Route(_)),
        "X still arms Route from the keyboard"
    );
    key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        matches!(app.tool, Tool::Select),
        "Escape still returns to Select"
    );
    Ok(())
}

#[test]
fn toolbar_buttons_have_accessible_names() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::PlotFiles);
    app.run(
        "artifact.add",
        json!({"name": "Top copper plot", "kind": "copper_plot", "path": "pcb-F.Cu.gbr", "layers": ["F.Cu"]}),
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let names = toolbar_control_names(&ctx, &mut app)?;
    for want in [
        "Generate all",
        "Add output",
        "Panelize",
        "Machine picker",
        "Run",
        "Export",
        "Preview",
    ] {
        assert!(
            names.iter().any(|name| name == want),
            "{want} is named for screen readers: {names:?}"
        );
    }
    let unnamed: usize = {
        let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        out.platform_output
            .accesskit_update
            .as_ref()
            .map(|u| {
                u.nodes
                    .iter()
                    .filter(|(_, n)| {
                        n.role() == Role::Button
                            && n.label().unwrap_or_default().trim().is_empty()
                            && n.bounds()
                                .is_some_and(|b| (((b.y0 + b.y1) / 2.0) as f32) < TOOL_BAR_BOTTOM)
                    })
                    .count()
            })
            .unwrap_or(0)
    };
    assert_eq!(
        unnamed, 0,
        "no unnamed buttons sit on the Manufacture tool bar"
    );
    Ok(())
}

/// Accessible names on the Layout tool row at `size`, not counting More.
fn layout_row_tool_labels(
    ctx: &egui::Context,
    app: &mut App,
    size: egui::Vec2,
) -> Result<Vec<String>, String> {
    app.change_tab(Tab::Pcb);
    REPLAY_SCREEN.with(|cell| cell.set(Some((size.x, size.y))));
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let bar = tool_bar_rect(ctx)?;
    let names = control_names_in(ctx, app, bar)?;
    REPLAY_SCREEN.with(|cell| cell.set(None));
    let more = t!("toolbar.more");
    Ok(names.into_iter().filter(|n| n != &more).collect())
}

#[test]
fn main_toolbar_more_lists_overflow_tool_when_narrow() -> Result<(), String> {
    let narrow = egui::Vec2::new(320.0, 640.0);
    let wide = egui::Vec2::new(1280.0, 640.0);
    let (ctx, mut app) = sample_app();
    let wide_labels = layout_row_tool_labels(&ctx, &mut app, wide)?;
    let narrow_labels = layout_row_tool_labels(&ctx, &mut app, narrow)?;
    let overflow = wide_labels
        .into_iter()
        .find(|label| !narrow_labels.contains(label))
        .ok_or("at least one Layout tool should move into More at 320 points")?;
    REPLAY_SCREEN.with(|cell| cell.set(Some((narrow.x, narrow.y))));
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_on_tool_strip(&ctx, &mut app, "More")?,
        "More appears when the Layout row is narrow"
    );
    tap(&ctx, &mut app, "More")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, &overflow)?,
        "{overflow} should list in More when it does not fit the row"
    );
    REPLAY_SCREEN.with(|cell| cell.set(None));
    Ok(())
}

#[test]
fn a_newcomer_sees_the_same_layout_tools_on_the_row_in_both_directions() -> Result<(), String> {
    use pcbcraft_text::FIXTURE_RTL_TAG;

    let size = egui::Vec2::new(320.0, 640.0);
    let (ctx, mut app) = sample_app();
    let wide = layout_row_tool_labels(&ctx, &mut app, egui::Vec2::new(1280.0, 640.0))?;
    let mut ltr = layout_row_tool_labels(&ctx, &mut app, size)?;
    ltr.sort();
    assert!(
        ltr.iter().any(|n| n == "Select"),
        "Select stays on the Layout row at 320 points: {ltr:?}"
    );
    assert!(
        ltr.len() < wide.len(),
        "some Layout tools should move into More at 320 points: {ltr:?} of {wide:?}"
    );

    app.set_language(&ctx, FIXTURE_RTL_TAG);
    let mut rtl = layout_row_tool_labels(&ctx, &mut app, size)?;
    rtl.sort();
    assert_eq!(
        ltr, rtl,
        "pseudo RTL should show the same tools on the row as English"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_pseudo_rtl_and_the_layout_tool_row_mirrors_to_the_right() -> Result<(), String>
{
    use pcbcraft_text::FIXTURE_RTL_TAG;

    let (ctx, mut app) = sample_app();
    app.change_tab(Tab::Pcb);
    let size = egui::Vec2::new(1280.0, 900.0);
    for _ in 0..3 {
        frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let bar = tool_bar_rect(&ctx)?;
    let ltr_select =
        control_center_within(&ctx, &mut app, "icon:tool-select", 0.0, TOOL_BAR_BOTTOM)?;
    let ltr_route = control_center_within(&ctx, &mut app, "icon:tool-route", 0.0, TOOL_BAR_BOTTOM)?;
    assert!(
        ltr_select.x < ltr_route.x,
        "in English Select sits left of Route: {:?} vs {:?}",
        ltr_select,
        ltr_route
    );
    let ltr_start_gap = ltr_select.x - bar.left();
    let ltr_end_gap = bar.right() - ltr_select.x;
    assert!(
        ltr_start_gap < ltr_end_gap,
        "in English the tool row grows from the left: start gap {ltr_start_gap} vs end gap {ltr_end_gap}"
    );

    app.set_language(&ctx, FIXTURE_RTL_TAG);
    for _ in 0..3 {
        frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let bar = tool_bar_rect(&ctx)?;
    let rtl_select =
        control_center_within(&ctx, &mut app, "icon:tool-select", 0.0, TOOL_BAR_BOTTOM)?;
    let rtl_route = control_center_within(&ctx, &mut app, "icon:tool-route", 0.0, TOOL_BAR_BOTTOM)?;
    assert!(
        rtl_select.x > rtl_route.x,
        "in pseudo RTL Select sits right of Route: {:?} vs {:?}",
        rtl_select,
        rtl_route
    );
    let rtl_start_gap = bar.right() - rtl_select.x;
    let rtl_end_gap = rtl_select.x - bar.left();
    assert!(
        rtl_start_gap < rtl_end_gap,
        "in pseudo RTL the tool row grows from the right: start gap {rtl_start_gap} vs end gap {rtl_end_gap}"
    );

    tap_strip(&ctx, &mut app, "icon:tool-move")?;
    assert!(
        matches!(app.tool, Tool::Move),
        "Move must be active for the strip hint"
    );
    let hint = tool_strip_hint_clip_rect(&ctx, &mut app, "drop the selected")?;
    let tools: Vec<egui::Rect> = super::audit::controls(&ctx, &app)
        .into_iter()
        .filter(|c| {
            c.rect.center().y < TOOL_BAR_BOTTOM
                && c.id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("icon:tool-"))
        })
        .map(|c| c.rect)
        .collect();
    assert!(
        !tools.is_empty(),
        "expected toolbar tool buttons on the strip"
    );
    for tool in tools {
        assert!(
            !hint.intersects(tool),
            "the Move hint must not cover toolbar tools: hint {hint:?} vs {tool:?}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_on_main_in_pseudo_rtl_the_tool_hint_leaves_room_for_open_all_pages()
-> Result<(), String> {
    use pcbcraft_text::FIXTURE_RTL_TAG;

    let (ctx, mut app) = showcase_on_main()?;
    assert_eq!(app.schematic_page(), 0, "the showcase opens on Main");
    assert!(app.main_is_grouping(), "Main groups named pages");

    app.set_language(&ctx, FIXTURE_RTL_TAG);
    // Every helper below draws its own frames, so the narrow size must hold for all of them.
    REPLAY_SCREEN.with(|cell| cell.set(Some((640.0, 900.0))));
    let result = (|| {
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        tap_strip(&ctx, &mut app, "icon:tool-move")?;
        assert!(
            matches!(app.tool, Tool::Move),
            "Move must be active for the strip hint"
        );
        assert!(
            paints_on_tool_strip(&ctx, &mut app, "More")?,
            "a narrow window must overflow tools into More"
        );
        let hint = tool_strip_hint_clip_rect(&ctx, &mut app, "drop the selected")?;
        let open_all: Vec<egui::Rect> = interactive_rects(&ctx, &mut app)
            .into_iter()
            .filter(|(name, rect)| {
                rect.center().y < TOOL_BAR_BOTTOM && name.contains("Open all pages")
            })
            .map(|(_, rect)| rect)
            .collect();
        assert!(
            !open_all.is_empty(),
            "Open all pages must sit on the tool bar: {}",
            painted(&ctx, &mut app)
        );
        for control in open_all {
            assert!(
                !hint.intersects(control),
                "the Move hint must not cover Open all pages: hint {hint:?} vs {control:?}"
            );
        }
        Ok(())
    })();
    REPLAY_SCREEN.with(|cell| cell.set(None));
    result
}

#[test]
fn secondary_toolbar_is_forty_pixels_high() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    for tab in [Tab::Schematic, Tab::PlotFiles] {
        app.change_tab(tab);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let bar = tool_bar_rect(&ctx)?;
        assert!(
            (bar.height() - BAR_HEIGHT).abs() < 0.5,
            "the {tab:?} tool bar is {} px high, expected {BAR_HEIGHT}",
            bar.height()
        );
    }
    Ok(())
}
