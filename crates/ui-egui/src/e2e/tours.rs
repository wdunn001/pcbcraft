//! Tour anchors (#772), Help > Tours listing (#769).

use super::super::a11y;
use super::super::authoring;
use super::super::bottom_sheet::SheetTab;
use super::super::tour::{self, anchor, data};
use super::super::*;
use super::support::*;
use egui::accesskit::Role;

#[test]
fn a_newcomer_opens_help_tours_and_sees_every_tour_listed() -> Result<(), String> {
    let doc = data::embedded()?;
    assert!(
        doc.tour.len() >= 2,
        "the shipped catalog must hold real tours, found {}",
        doc.tour.len()
    );
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Help")?;
    authoring::tests::tap(&ctx, &mut app, "Tours")?;
    let start = pcbcraft_text::lookup("tour.menu.start", &[]);
    for tour in &doc.tour {
        let title = pcbcraft_text::lookup(&tour.list_key(), &[]);
        let row = format!("{title} ({start})");
        assert!(
            paints_text(&ctx, &mut app, &row)?,
            "the open Help > Tours menu lists the row `{row}`"
        );
    }
    Ok(())
}

#[test]
fn canvas_tour_anchors_resolve_the_first_part_in_board_units() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", serde_json::json!({}));
    app.change_tab(Tab::Schematic);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let canvas = anchor::lookup(&ctx, "canvas.schematic")
        .ok_or("expected canvas.schematic after a frame on the schematic tab")?;
    let part = anchor::lookup(&ctx, "canvas.schematic.part:first")
        .ok_or("expected the first part anchor in board units")?;
    assert!(
        part.width() > 0.0 && part.height() > 0.0,
        "the part anchor should be a visible box"
    );
    assert!(
        canvas.contains_rect(part),
        "the part box should sit inside the canvas"
    );
    assert!(
        part.width() < canvas.width() * 0.95 && part.height() < canvas.height() * 0.95,
        "the part box should be smaller than the whole canvas"
    );
    Ok(())
}

#[test]
fn canvas_tour_anchors_resolve_the_first_net_in_board_units_on_layout() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", serde_json::json!({}));
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let net = anchor::lookup(&ctx, "canvas.layout.net:first")
        .ok_or("expected the first net anchor on the layout canvas")?;
    assert!(
        net.width() > 0.0 && net.height() > 0.0,
        "the net anchor should be a visible box"
    );
    let canvas = anchor::lookup(&ctx, "canvas.layout")
        .ok_or("expected canvas.layout after a frame on the layout tab")?;
    assert!(
        canvas.contains_rect(net),
        "the net box should sit inside the canvas"
    );
    Ok(())
}

#[test]
fn every_shipped_tour_step_target_is_registered() -> Result<(), String> {
    let doc = data::embedded()?;
    for tour in &doc.tour {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        open_tour_workspace(&mut app, &tour.workspace)?;
        let ctx = egui::Context::default();
        for step in &tour.steps {
            if step.target == "none" {
                continue;
            }
            prepare_for_target(&mut app, &step.target);
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            let rect = anchor::lookup(&ctx, &step.target).ok_or_else(|| {
                format!(
                    "tour `{}` step `{}`: anchor `{}` was not registered",
                    tour.id, step.id, step.target
                )
            })?;
            assert!(
                rect.width() > 0.0 && rect.height() > 0.0,
                "tour `{}` step `{}`: anchor `{}` has an empty rect",
                tour.id,
                step.id,
                step.target
            );
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_the_tour_card_beside_the_control_it_names() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Schematic);
    app.region().left_tab = "library".into();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let target = "shell.tab.schematic";
    let anchor_rect = anchor::lookup(&ctx, target)
        .ok_or_else(|| format!("expected anchor `{target}` on the schematic tab"))?;
    let screen = ctx.content_rect();
    let layout = tour::step_layout(screen, target, Some(anchor_rect), "bottom");
    assert!(
        screen.contains_rect(layout.card),
        "tour card should stay inside the window"
    );
    assert!(
        !layout.card.intersects(anchor_rect),
        "tour card should sit beside the control, not on top of it"
    );
    let gap = layout.card.min.y - anchor_rect.max.y;
    assert!(
        gap >= 8.0,
        "card should sit below the tab with a gap, got {gap}"
    );
    Ok(())
}

fn open_tour_workspace(app: &mut App, workspace: &str) -> Result<(), String> {
    let tab = match workspace {
        "files" => Tab::Files,
        "schematic" => Tab::Schematic,
        "layout" => Tab::Pcb,
        "manufacture" => Tab::PlotFiles,
        other => return Err(format!("unknown tour workspace `{other}`")),
    };
    app.change_tab(tab);
    Ok(())
}

fn prepare_for_target(app: &mut App, target: &str) {
    if let Some(rest) = target.strip_prefix("region.") {
        let mut parts = rest.split('.');
        if let Some(ws) = parts.next() {
            let _ = open_tour_workspace(app, ws);
        }
        if let Some(tab) = parts.next() {
            match tab {
                "findings" => app.open_sheet(SheetTab::Findings),
                "output" => app.open_sheet(SheetTab::Output),
                "console" => app.open_sheet(SheetTab::Console),
                "parts" => app.open_sheet(SheetTab::Parts),
                id => app.region().left_tab = id.to_owned(),
            }
        }
    }
    if target.ends_with(".library.search") || target.contains(".library.") {
        app.region().left_tab = "library".into();
    }
}

fn probe_step(id: &str, target: &str, title: &str, body: &str) -> data::Step {
    probe_step_wait(id, target, None, title, body)
}

fn probe_step_wait(
    id: &str,
    target: &str,
    wait_for: Option<&str>,
    title: &str,
    body: &str,
) -> data::Step {
    data::Step {
        id: id.into(),
        target: target.into(),
        title: title.into(),
        body: body.into(),
        placement: "bottom".into(),
        condition: None,
        wait_for: wait_for.map(str::to_owned),
    }
}

#[test]
fn a_newcomer_clicks_the_highlighted_control_while_a_tour_step_is_open() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Schematic);
    let target = "shell.tab.layout";
    app.tours = data::Doc {
        tour: vec![data::Tour {
            id: "cutout_click_probe".into(),
            version: 1,
            workspace: "schematic".into(),
            trigger: "manual".into(),
            steps: vec![probe_step_wait(
                "layout_tab",
                target,
                Some("click:shell.tab.layout"),
                "tour.card.first_launch.title",
                "tour.card.first_launch.body",
            )],
        }],
    };
    app.tour = tour::Controller::new(vec![tour::state::TourMeta {
        id: "cutout_click_probe".into(),
        version: 1,
        trigger: tour::state::Trigger::Manual,
        workspace: tour::WorkspaceId::Schematic,
        step_count: 1,
    }]);
    app.tour.start_from_menu(
        &mut app.preferences.tour_progress,
        "cutout_click_probe",
        tour::state::MenuAction::Start,
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Try it")?,
        "a wait_for step offers Try it"
    );
    let anchor_rect = anchor::lookup(&ctx, target)
        .ok_or_else(|| format!("expected anchor `{target}` while the tour step is open"))?;
    assert_eq!(app.tab, Tab::Schematic, "the tour starts on Schematic");
    tap_at(&ctx, &mut app, anchor_rect.center())?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Pcb,
        "a click in the spotlight cutout reaches the highlighted Layout tab"
    );
    Ok(())
}

#[test]
fn a_newcomer_tries_the_highlighted_control_from_the_tour_card() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Schematic);
    let target = "shell.tab.layout";
    app.tours = data::Doc {
        tour: vec![data::Tour {
            id: "try_it_focus_probe".into(),
            version: 1,
            workspace: "schematic".into(),
            trigger: "manual".into(),
            steps: vec![probe_step_wait(
                "layout_tab",
                target,
                Some("click:shell.tab.layout"),
                "tour.card.first_launch.title",
                "tour.card.first_launch.body",
            )],
        }],
    };
    app.tour = tour::Controller::new(vec![tour::state::TourMeta {
        id: "try_it_focus_probe".into(),
        version: 1,
        trigger: tour::state::Trigger::Manual,
        workspace: tour::WorkspaceId::Schematic,
        step_count: 1,
    }]);
    app.tour.start_from_menu(
        &mut app.preferences.tour_progress,
        "try_it_focus_probe",
        tour::state::MenuAction::Start,
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Try it")?;
    for _ in 0..2 {
        let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let focus = a11y::audit::focused_name(&ctx, &out).unwrap_or_default();
        assert_eq!(
            focus, "Layout",
            "Try it leaves keyboard focus on the highlighted control while the step stays open"
        );
    }
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let step_one = pcbcraft_text::lookup("tour.runner.step", &[("step", "1"), ("total", "1")]);
    assert!(
        paints_text(&ctx, &mut app, &step_one)?,
        "arrow keys on the highlighted control do not advance the tour"
    );
    Ok(())
}

#[test]
fn a_newcomer_cannot_press_the_dimmed_app_behind_a_tour_step() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    start_keyboard_probe(&mut app);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let dimmed =
        anchor::lookup(&ctx, "shell.tab.schematic").ok_or("the Schematic tab is an anchor")?;
    tap_at(&ctx, &mut app, dimmed.center())?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.tab, Tab::Schematic, "a click on the dim does nothing");
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 3")?,
        "the step stays open"
    );
    Ok(())
}

#[test]
fn a_newcomer_cannot_press_the_dimmed_app_on_a_full_screen_tour_step() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    start_keyboard_probe(&mut app);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    assert!(
        paints_text(&ctx, &mut app, "Step 2 of 3")?,
        "step two is full screen dim"
    );
    let dimmed =
        anchor::lookup(&ctx, "shell.tab.schematic").ok_or("the Schematic tab is an anchor")?;
    tap_at(&ctx, &mut app, dimmed.center())?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.tab, Tab::Schematic, "a click on the dim does nothing");
    assert!(
        paints_text(&ctx, &mut app, "Step 2 of 3")?,
        "the full screen step stays open"
    );
    Ok(())
}

#[test]
fn tab_and_esc_work_on_a_full_screen_tour_step() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    start_keyboard_probe(&mut app);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    assert!(
        paints_text(&ctx, &mut app, "Step 2 of 3")?,
        "step two has no target"
    );
    let allowed = ["Back", "Skip", "Next"];
    let mut seen = Vec::new();
    for _ in 0..6 {
        let out = frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        if let Some(name) = a11y::audit::focused_name(&ctx, &out) {
            seen.push(name.clone());
            assert!(
                allowed.contains(&name.as_str()),
                "Tab should stay on the tour card buttons, saw {name} in {seen:?}"
            );
        }
    }
    assert!(
        seen.len() >= 2,
        "Tab should report focus on at least two card buttons on a full screen step, saw {seen:?}"
    );
    key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        !paints_text(&ctx, &mut app, "Step 2 of 3")?,
        "Esc closes the full screen step"
    );
    let layout_tab =
        anchor::lookup(&ctx, "shell.tab.layout").ok_or("the Layout tab is an anchor")?;
    tap_at(&ctx, &mut app, layout_tab.center())?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Pcb,
        "after Esc on a full screen step the shell is clickable again"
    );
    Ok(())
}

#[test]
fn a_newcomer_clicks_the_highlighted_control_after_back_from_a_full_screen_step()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    start_keyboard_probe(&mut app);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    assert!(
        paints_text(&ctx, &mut app, "Step 2 of 3")?,
        "step two is full screen dim"
    );
    key(&ctx, &mut app, egui::Key::ArrowLeft);
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 3")?,
        "Back returns to the spotlight step"
    );
    let target = "shell.tab.layout";
    let anchor_rect = anchor::lookup(&ctx, target)
        .ok_or_else(|| format!("expected anchor `{target}` on the spotlight step"))?;
    assert_eq!(app.tab, Tab::Schematic, "step one starts on Schematic");
    tap_at(&ctx, &mut app, anchor_rect.center())?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Pcb,
        "after Back from a full screen step the cutout still receives clicks"
    );
    Ok(())
}

#[test]
fn a_newcomer_follows_a_tour_card_with_a_spotlight_and_leaves_it_with_skip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Schematic);
    app.preferences.reduced_motion = true;
    app.tours = data::Doc {
        tour: vec![data::Tour {
            id: "overlay_probe".into(),
            version: 1,
            workspace: "schematic".into(),
            trigger: "manual".into(),
            steps: vec![
                probe_step(
                    "one",
                    "shell.tab.layout",
                    "tour.card.first_launch.title",
                    "tour.card.first_launch.body",
                ),
                probe_step(
                    "two",
                    "none",
                    "tour.card.learn_more",
                    "tour.card.first_launch.footer",
                ),
                probe_step("three", "none", "tour.card.not_now", "tour.chip.hint"),
            ],
        }],
    };
    app.tour = tour::Controller::new(vec![tour::state::TourMeta {
        id: "overlay_probe".into(),
        version: 1,
        trigger: tour::state::Trigger::Manual,
        workspace: tour::WorkspaceId::Schematic,
        step_count: 3,
    }]);
    app.tour.start_from_menu(
        &mut app.preferences.tour_progress,
        "overlay_probe",
        tour::state::MenuAction::Start,
    );
    let ctx = egui::Context::default();
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(paints_text(&ctx, &mut app, "New here?")?, "step one title");
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 3")?,
        "step one counter"
    );
    let target = "shell.tab.layout";
    let anchor_rect = anchor::lookup(&ctx, target)
        .ok_or_else(|| format!("expected anchor `{target}` on step one"))?;
    let screen = ctx.content_rect();
    let layout = tour::step_layout(screen, target, Some(anchor_rect), "bottom");
    let hole = layout
        .hole
        .ok_or("step one should compute a spotlight hole")?;
    assert!(
        hole.contains(anchor_rect.center()),
        "the cutout should cover the layout tab control"
    );
    let scrim = crate::theme::tokens(&ctx).scrim;
    let accent = app.accent();
    assert!(
        output.shapes.iter().any(|s| {
            let egui::Shape::Rect(r) = &s.shape else {
                return false;
            };
            r.fill == scrim
                && r.rect.width() > 1.0
                && r.rect.height() > 1.0
                && (r.rect.width() < screen.width() * 0.99
                    || r.rect.height() < screen.height() * 0.99)
        }),
        "step one should paint dim strips around the cutout"
    );
    assert!(
        output.shapes.iter().any(|s| {
            let egui::Shape::Rect(r) = &s.shape else {
                return false;
            };
            r.stroke.width >= 2.0
                && r.stroke.color == accent
                && hole.expand(6.0).contains_rect(r.rect)
        }),
        "step one should paint a ring around the spotlight hole"
    );
    authoring::tests::tap(&ctx, &mut app, "Next")?;
    assert!(paints_text(&ctx, &mut app, "Show me")?, "step two title");
    assert!(
        !paints_text(&ctx, &mut app, "New here?")?,
        "step one card is gone"
    );
    authoring::tests::tap(&ctx, &mut app, "Skip")?;
    assert!(
        !paints_text(&ctx, &mut app, "Show me")?,
        "the card closes on Skip"
    );
    let record = app
        .preferences
        .tour_progress
        .get("overlay_probe")
        .ok_or("Skip keeps the place")?;
    assert_eq!(record.step, 1);
    Ok(())
}

/// Two spotlight steps on different tab anchors so a cutout snap is observable.
fn start_two_spotlight_cutout_probe(app: &mut App) {
    app.change_tab(Tab::Schematic);
    app.tours = data::Doc {
        tour: vec![data::Tour {
            id: "cutout_motion_probe".into(),
            version: 1,
            workspace: "schematic".into(),
            trigger: "manual".into(),
            steps: vec![
                probe_step(
                    "schematic_tab",
                    "shell.tab.schematic",
                    "tour.card.first_launch.title",
                    "tour.card.first_launch.body",
                ),
                probe_step(
                    "layout_tab",
                    "shell.tab.layout",
                    "tour.card.learn_more",
                    "tour.card.first_launch.footer",
                ),
            ],
        }],
    };
    app.tour = tour::Controller::new(vec![tour::state::TourMeta {
        id: "cutout_motion_probe".into(),
        version: 1,
        trigger: tour::state::Trigger::Manual,
        workspace: tour::WorkspaceId::Schematic,
        step_count: 2,
    }]);
    app.tour.start_from_menu(
        &mut app.preferences.tour_progress,
        "cutout_motion_probe",
        tour::state::MenuAction::Start,
    );
}

fn start_keyboard_probe(app: &mut App) {
    app.change_tab(Tab::Schematic);
    app.tours = data::Doc {
        tour: vec![data::Tour {
            id: "keyboard_probe".into(),
            version: 1,
            workspace: "schematic".into(),
            trigger: "manual".into(),
            steps: vec![
                probe_step(
                    "one",
                    "shell.tab.layout",
                    "tour.card.first_launch.title",
                    "tour.card.first_launch.body",
                ),
                probe_step(
                    "two",
                    "none",
                    "tour.card.learn_more",
                    "tour.card.first_launch.footer",
                ),
                probe_step("three", "none", "tour.card.not_now", "tour.chip.hint"),
            ],
        }],
    };
    app.tour = tour::Controller::new(vec![tour::state::TourMeta {
        id: "keyboard_probe".into(),
        version: 1,
        trigger: tour::state::Trigger::Manual,
        workspace: tour::WorkspaceId::Schematic,
        step_count: 3,
    }]);
    app.tour.start_from_menu(
        &mut app.preferences.tour_progress,
        "keyboard_probe",
        tour::state::MenuAction::Start,
    );
}

#[test]
fn a_newcomer_steps_through_a_tour_by_keyboard_only() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    start_keyboard_probe(&mut app);
    let ctx = egui::Context::default();
    // Step one appears
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 3")?,
        "step one counter"
    );
    // Advance with Right arrow
    key(&ctx, &mut app, egui::Key::ArrowRight);
    assert!(
        paints_text(&ctx, &mut app, "Step 2 of 3")?,
        "step two counter"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Step 1 of 3")?,
        "step one is gone"
    );
    // Back with Left arrow
    key(&ctx, &mut app, egui::Key::ArrowLeft);
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 3")?,
        "step one counter again"
    );
    // Advance all the way with Right arrows
    key(&ctx, &mut app, egui::Key::ArrowRight);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    // Tour should be complete
    assert!(
        !paints_text(&ctx, &mut app, "Step 1 of 3")?,
        "tour card is gone after completion"
    );
    let record = app
        .preferences
        .tour_progress
        .get("keyboard_probe")
        .ok_or("tour progress record should exist")?;
    assert_eq!(record.state, tour::state::PersistedState::Done);
    let layout_tab =
        anchor::lookup(&ctx, "shell.tab.layout").ok_or("the Layout tab is an anchor")?;
    tap_at(&ctx, &mut app, layout_tab.center())?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Pcb,
        "after keyboard completion on a modal step the shell is clickable again"
    );
    Ok(())
}

#[test]
fn tab_focus_stays_inside_card_and_esc_closes() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    start_keyboard_probe(&mut app);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let allowed = ["Skip", "Next"];
    let mut seen = Vec::new();
    for _ in 0..6 {
        let out = frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        if let Some(name) = a11y::audit::focused_name(&ctx, &out) {
            seen.push(name.clone());
            assert!(
                allowed.contains(&name.as_str()),
                "Tab should stay on the tour card buttons, saw {name} in {seen:?}"
            );
        }
    }
    assert!(
        seen.len() >= 2,
        "Tab should report focus on at least two card buttons on a spotlight step, saw {seen:?}"
    );
    key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        !paints_text(&ctx, &mut app, "Step 1 of 3")?,
        "Esc closes the tour card"
    );
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let focus = a11y::audit::focused_name(&ctx, &out).unwrap_or_default();
    assert_eq!(
        focus, "Layout",
        "focus returns to the step target after Esc"
    );
    Ok(())
}

#[test]
fn access_tree_has_card_dialog_without_dim_nodes() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    start_keyboard_probe(&mut app);
    let ctx = egui::Context::default();
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let update = out
        .platform_output
        .accesskit_update
        .as_ref()
        .ok_or("accesskit should be on in stories")?;
    let title = pcbcraft_text::lookup("tour.card.first_launch.title", &[]);
    let body = pcbcraft_text::lookup("tour.card.first_launch.body", &[]);
    let dialog = update
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Dialog && node.label() == Some(title.as_str()));
    assert!(dialog.is_some(), "the card is a dialog named `{title}`");
    let description = dialog
        .ok_or("dialog node missing")?
        .1
        .description()
        .unwrap_or("");
    assert!(
        description.contains(body.as_str()) && description.contains("Step 1 of 3"),
        "the dialog description names the body and step counter: `{description}`"
    );
    // Every container in the window is a GenericContainer node, so the check
    // names the dim strips and whatever holds them.
    let strips: Vec<_> = (0..4usize)
        .map(|i| egui::Id::new(("tour-dim-hit", i)).accesskit_id())
        .collect();
    let mut found = 0;
    for (id, node) in &update.nodes {
        let is_strip = strips.contains(id);
        if is_strip || node.children().iter().any(|c| strips.contains(c)) {
            assert!(
                node.is_hidden(),
                "the dim layer must be hidden from assistive technologies: {node:?}"
            );
        }
        found += usize::from(is_strip);
    }
    assert!(
        found > 0,
        "the dim strips should be in the tree to be checked"
    );
    Ok(())
}

#[test]
fn reduced_motion_snaps_the_cutout_when_the_tour_step_changes() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.preferences.reduced_motion = true;
    start_two_spotlight_cutout_probe(&mut app);
    let ctx = egui::Context::default();
    let step_one_target = "shell.tab.schematic";
    let step_two_target = "shell.tab.layout";
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let step_one_anchor =
        anchor::lookup(&ctx, step_one_target).ok_or("schematic tab anchor should be registered")?;
    let step_one_layout = tour::step_layout(
        ctx.content_rect(),
        step_one_target,
        Some(step_one_anchor),
        "bottom",
    );
    let step_one_hole = tour::test_shown_hole(&ctx).ok_or("overlay should publish the hole")?;
    assert_eq!(
        step_one_hole,
        step_one_layout.hole.ok_or("step one should have a hole")?,
        "step one shows its spotlight cutout"
    );
    let step_two_anchor =
        anchor::lookup(&ctx, step_two_target).ok_or("layout tab anchor should be registered")?;
    let step_two_layout = tour::step_layout(
        ctx.content_rect(),
        step_two_target,
        Some(step_two_anchor),
        "bottom",
    );
    let step_two_hole = step_two_layout.hole.ok_or("step two should have a hole")?;
    assert_ne!(
        step_one_hole, step_two_hole,
        "the probe must move between two different cutouts"
    );
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let hole = tour::test_shown_hole(&ctx).ok_or("overlay should publish the hole")?;
    assert_eq!(
        hole, step_two_hole,
        "reduce motion snaps to the new cutout on the first painted frame after a step change"
    );
    assert!(
        paints_text(&ctx, &mut app, "Step 2 of 2")?,
        "step two counter"
    );
    Ok(())
}

#[test]
fn full_motion_does_not_snap_the_cutout_on_the_first_frame_after_a_step_change()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.preferences.reduced_motion = false;
    start_two_spotlight_cutout_probe(&mut app);
    let ctx = egui::Context::default();
    let target = "shell.tab.layout";
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::ArrowRight);
    let anchor_rect =
        anchor::lookup(&ctx, target).ok_or("layout tab anchor should be registered")?;
    let layout = tour::step_layout(ctx.content_rect(), target, Some(anchor_rect), "bottom");
    let hole = tour::test_shown_hole(&ctx).ok_or("overlay should publish the hole")?;
    assert!(
        paints_text(&ctx, &mut app, "Step 2 of 2")?,
        "step two counter after ArrowRight"
    );
    let final_hole = layout.hole.ok_or("step two should have a hole")?;
    assert_ne!(
        hole, final_hole,
        "full motion should still be gliding on the first frame after a step change"
    );
    Ok(())
}
