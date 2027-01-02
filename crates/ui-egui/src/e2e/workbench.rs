//! Stories for the left aside, the workspace layouts, the library dock, the datasheet action and the
//! breathing room around every dock and tab body.
use super::super::*;
use super::support::{
    frame, paints_text, paints_text_tall, scrolled_to, type_into, waits_for_text,
};

const SCREEN: Vec2 = Vec2::new(1440.0, 940.0);

fn frame_plain(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            events,
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    output
}

/// Painted text as (words, left edge, right edge, top).
fn texts(output: &egui::FullOutput) -> Vec<(String, f32, f32, f32)> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if shape.clip_rect.contains(t.pos) => Some((
                t.galley.text().to_owned(),
                t.pos.x,
                t.pos.x + t.galley.size().x,
                t.pos.y,
            )),
            _ => None,
        })
        .collect()
}

pub(crate) fn centre_of(
    output: &egui::FullOutput,
    label: &str,
    left_of: f32,
) -> Option<egui::Pos2> {
    output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.text() == label && t.pos.x < left_of => {
            Some(t.pos + t.galley.size() / 2.0)
        }
        _ => None,
    })
}

pub(crate) fn fresh() -> App {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app
}

pub(crate) fn fresh_with_datasheet_fixture() -> App {
    use std::sync::Arc;
    let mut app = fresh();
    let path = crate::datasheet_reader::fixture_pdf_path();
    app.datasheet.test_loader = Some(Arc::new(move |source| {
        if source.contains("example.com") {
            std::fs::read(&path).map_err(|e| e.to_string())
        } else {
            pcbcraft_datasheet::load_bytes(source).map_err(|e| e.to_string())
        }
    }));
    app
}

pub(crate) fn settled(ctx: &egui::Context, app: &mut App) -> egui::FullOutput {
    for _ in 0..4 {
        frame_plain(ctx, app, vec![]);
    }
    frame_plain(ctx, app, vec![])
}

#[test]
fn finding_counts_split_by_loudness() {
    let checks = json!({
        "erc": [{"severity":"error"},{"severity":"warning"}],
        "drc": [{"severity":"error"},{"severity":"info"},{}]
    });
    let counts = finding_set::FindingSet::build(&checks, &[]).counts();
    assert_eq!((counts.errors, counts.warnings, counts.notes), (2, 1, 2));
    assert_eq!(
        finding_set::FindingSet::build(&json!({}), &[])
            .counts()
            .total(),
        0
    );
}

#[test]
fn a_newcomer_documents_open_as_dock_tabs() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Schematic);
    settled(&ctx, &mut app);
    app.change_tab(Tab::Pcb);
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "View")?;
    authoring::tests::tap(&ctx, &mut app, "Board settings")?;
    settled(&ctx, &mut app);
    for label in ["Schematic", "Layout", "Board settings"] {
        assert!(
            tab_bar_text(&ctx, &mut app, label)?,
            "the dock shows the {label} document tab"
        );
    }
    close_tab(&ctx, &mut app, "shell.tab.settings")?;
    settled(&ctx, &mut app);
    assert!(
        !tab_bar_text(&ctx, &mut app, "Board settings")?,
        "Board settings is gone from the dock tab bar after close"
    );
    authoring::tests::tap(&ctx, &mut app, "View")?;
    authoring::tests::tap(&ctx, &mut app, "Board settings")?;
    settled(&ctx, &mut app);
    assert!(
        tab_bar_text(&ctx, &mut app, "Board settings")?,
        "Board settings opens again from the View menu"
    );
    Ok(())
}

/// Right-clicks the dock tab published under `anchor` and picks Close.
fn close_tab(ctx: &egui::Context, app: &mut App, anchor: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let pos = crate::tour::anchor::lookup(ctx, anchor)
        .ok_or_else(|| format!("the {anchor} document tab is not on the screen"))?
        .center();
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(pos)],
        egui::Modifiers::NONE,
    );
    for pressed in [true, false] {
        let event = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, app, vec![event], egui::Modifiers::NONE);
    }
    authoring::tests::tap(ctx, app, "Close")
}

#[test]
fn a_newcomer_reopens_a_closed_document_from_the_view_menu() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Schematic);
    settled(&ctx, &mut app);
    close_tab(&ctx, &mut app, "shell.tab.schematic")?;
    settled(&ctx, &mut app);
    assert!(
        app.documents
            .find_tab(&workbench_dock::Doc::Schematic)
            .is_none(),
        "Close removes the Schematic document from the dock"
    );
    assert_ne!(app.tab, Tab::Schematic, "another document takes its place");
    authoring::tests::tap(&ctx, &mut app, "View")?;
    authoring::tests::tap(&ctx, &mut app, "Schematic")?;
    settled(&ctx, &mut app);
    assert_eq!(app.tab, Tab::Schematic, "View brings the Schematic back");
    assert!(
        app.documents
            .find_tab(&workbench_dock::Doc::Schematic)
            .is_some(),
        "the Schematic document is in the dock again"
    );
    Ok(())
}

/// Closing every document but one leaves that one open: the workbench is never blank.
#[test]
fn a_newcomer_keeps_the_last_open_document() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Pcb);
    settled(&ctx, &mut app);
    for anchor in [
        "shell.tab.files",
        "shell.tab.schematic",
        "shell.tab.analyze",
        "shell.tab.manufacture",
        "shell.tab.library",
    ] {
        close_tab(&ctx, &mut app, anchor)?;
        settled(&ctx, &mut app);
        assert_eq!(
            app.tab,
            Tab::Pcb,
            "closing {anchor} keeps the open document in front"
        );
    }
    close_tab(&ctx, &mut app, "shell.tab.layout")?;
    settled(&ctx, &mut app);
    assert!(
        tab_bar_text(&ctx, &mut app, "Layout")?,
        "the last document tab stays open"
    );
    Ok(())
}

fn tab_bar_text(ctx: &egui::Context, app: &mut App, label: &str) -> Result<bool, String> {
    let out = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let bar_bottom = crate::theme::BAR_HEIGHT * 2.0 + 40.0;
    Ok(out.shapes.iter().any(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.text() == label => t.pos.y < bar_bottom,
        _ => false,
    }))
}

#[test]
fn a_newcomer_switches_the_left_aside_between_layers_and_library() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Schematic);
    settled(&ctx, &mut app);
    for word in ["Layers", "Library"] {
        assert!(
            paints_text(&ctx, &mut app, word)?,
            "the left aside offers {word}"
        );
    }
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !out.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == "Hide")),
        "the left aside has no Hide button"
    );
    authoring::tests::tap(&ctx, &mut app, "Library")?;
    assert_eq!(app.region().left_tab, "library", "Library shows the parts");
    authoring::tests::tap(&ctx, &mut app, "Layers")?;
    assert_eq!(app.region().left_tab, "layers", "Layers comes back");
    app.change_tab(Tab::PlotFiles);
    settled(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "Outputs")? && paints_text(&ctx, &mut app, "Machines")?,
        "Manufacture has its own left tabs"
    );
    Ok(())
}

#[test]
fn a_newcomer_resets_the_layout_from_the_view_menu() -> Result<(), String> {
    let mut app = fresh();
    app.change_tab(Tab::Schematic);
    app.region().left_tab = "library".to_owned();
    app.region().bottom_open = true;
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "View")?;
    authoring::tests::tap(&ctx, &mut app, "Reset layout")?;
    assert_eq!(
        app.region().left_tab,
        "layers",
        "the default left tab returns"
    );
    assert!(!app.region().bottom_open, "the sheet collapses again");
    Ok(())
}

#[test]
fn a_newcomer_switches_the_layout_between_2d_and_3d_and_it_is_remembered() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Pcb);
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "3D")?;
    assert_eq!(app.tab, Tab::Board3d, "3D swaps the center");
    assert!(app.region().view_3d, "the Layout workspace remembers 3D");
    authoring::tests::tap(&ctx, &mut app, "Files")?;
    authoring::tests::tap(&ctx, &mut app, "Layout")?;
    assert_eq!(app.tab, Tab::Board3d, "coming back to Layout restores 3D");
    authoring::tests::tap(&ctx, &mut app, "2D")?;
    assert_eq!(app.tab, Tab::Pcb, "2D brings the board back");
    Ok(())
}

#[test]
fn a_newcomer_finds_no_board_statistics_in_the_library_dock() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    let out = settled(&ctx, &mut app);
    for (words, left, _, _) in texts(&out) {
        if left > 44.0 && left < 304.0 {
            let lower = words.to_lowercase();
            for banned in ["board size", "dimensions", "layer count", "parts placed"] {
                assert!(
                    !lower.contains(banned),
                    "left dock shows a statistic: {words}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn datasheet_addresses_must_be_plain_web_links() {
    assert_eq!(
        App::datasheet_url(Some(" https://example.com/a.pdf ")).as_deref(),
        Some("https://example.com/a.pdf")
    );
    assert!(App::datasheet_url(Some("HTTP://example.com/a")).is_some());
    for bad in [
        "",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://a b",
    ] {
        assert!(App::datasheet_url(Some(bad)).is_none(), "{bad} is refused");
    }
    assert!(App::datasheet_url(None).is_none());
}

#[test]
fn a_newcomer_opens_a_part_datasheet_from_properties() -> Result<(), String> {
    let mut app = fresh_with_datasheet_fixture();
    app.tool_call("sample_design", json!({}));
    let resistor = app
        .project
        .components
        .iter()
        .find(|c| c.reference.starts_with('R'))
        .map(|c| c.id)
        .ok_or("the practice design carries a resistor")?;
    app.select(Some(resistor));
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    assert!(
        scrolled_to(&ctx, &mut app, "View datasheet")?,
        "a chosen part offers its datasheet: {}",
        app.message
    );
    let opens_reader = |app: &mut App, ctx: &egui::Context| -> Result<bool, String> {
        let out = frame(ctx, app, vec![], egui::Modifiers::NONE);
        let at = centre_of(&out, "View datasheet", f32::MAX)
            .ok_or("the datasheet action stays visible")?;
        for pressed in [None, Some(true), Some(false)] {
            let event = match pressed {
                None => egui::Event::PointerMoved(at),
                Some(pressed) => egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            };
            let _ = frame(ctx, app, vec![event], egui::Modifiers::NONE);
        }
        Ok(app.datasheet.open)
    };
    assert!(
        !opens_reader(&mut app, &ctx)?,
        "without a web link in the Datasheet field the action is disabled"
    );
    app.tool_call(
        "component.field",
        json!({"id": resistor, "key": "Datasheet", "value": "https://example.com/r.pdf"}),
    );
    app.select(None);
    app.select(Some(resistor));
    settled(&ctx, &mut app);
    assert!(
        scrolled_to(&ctx, &mut app, "View datasheet")?,
        "the datasheet action stays visible"
    );
    assert!(
        opens_reader(&mut app, &ctx)?,
        "with a web link in the Datasheet field the reader opens"
    );
    assert!(
        waits_for_text(&ctx, &mut app, "of 1")?,
        "page 1 should appear in the reader pane"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_a_part_and_reads_its_datasheet() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    let path = crate::datasheet_reader::fixture_pdf_path();
    app.datasheet.test_loader = Some(std::sync::Arc::new(move |source| {
        if source.contains("example.com") {
            std::fs::read(&path).map_err(|e| e.to_string())
        } else {
            pcbcraft_datasheet::load_bytes(source).map_err(|e| e.to_string())
        }
    }));
    app.refresh();
    app.tool_call("sample_design", json!({}));
    // Opening the practice design replaces the library, so the record goes in after it.
    let part_id =
        super::part_record::seed_soic8_part_record(&shared, "TEST-SOIC8", false, "TestMfg")?;
    app.refresh();
    let resistor = app
        .project
        .components
        .iter()
        .find(|c| c.reference.starts_with('R'))
        .map(|c| c.id)
        .ok_or("the practice design carries a resistor")?;
    assert!(
        app.tool_call(
            "part.attach",
            json!({"component": resistor, "part": part_id}),
        ),
        "the resistor should link to the part record"
    );
    app.select(Some(resistor));
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    assert!(
        scrolled_to(&ctx, &mut app, "TestMfg")?,
        "Manufacturer from the part record should show in Properties"
    );
    assert!(
        scrolled_to(&ctx, &mut app, "TEST-SOIC8")?,
        "Part number from the part record should show in Properties"
    );
    assert!(
        !app.datasheet.open,
        "the reader stays closed until View datasheet is pressed"
    );
    super::support::tap_id(&ctx, &mut app, "button:View datasheet")?;
    // Wait for the datasheet to open.
    for _ in 0..32 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        if app.datasheet.open {
            break;
        }
    }
    if !app.datasheet.open {
        let seen: Vec<String> = super::audit::controls(&ctx, &app)
            .into_iter()
            .filter(|c| c.id.as_deref() == Some("button:View datasheet"))
            .map(|c| format!("{:?} on {:?}", c.rect, c.layer))
            .collect();
        return Err(format!(
            "View datasheet should open the reader; status: {}; button at: {seen:?}",
            app.message
        ));
    }
    // Now wait for the page indicator.
    for _ in 0..256 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        if paints_text_tall(&ctx, &mut app, "of 1")? {
            return Ok(());
        }
    }
    Err("View datasheet should show page 1 in the Library reader".into())
}

#[test]
fn a_newcomer_reads_every_dock_and_tab_body_with_room_to_spare() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    let out = settled(&ctx, &mut app);
    // No rail any more: the left aside runs from the window edge, 320 wide.
    let (rail, dock) = (0.0, 320.0);
    // The aside may grow past its 280 px minimum, so find its edge from
    // the panel's own heading, which sits one 16 px margin inside it.
    let aside = texts(&out)
        .into_iter()
        .find(|(w, l, _, _)| w == "Properties" && *l > SCREEN.x / 2.0)
        // 16 px margin plus the 1 px panel stroke.
        .map(|(_, l, _, _)| l - 17.0)
        .ok_or("the right aside should show its Details heading")?;
    assert!(
        aside <= SCREEN.x - 280.0 && aside > SCREEN.x - 420.0,
        "the right aside is at least 280 px wide: starts at {aside}"
    );
    for (words, left, right, top) in texts(&out) {
        if words.trim().is_empty() || top < 80.0 || top > 900.0 {
            continue;
        }
        if left > rail && left < dock {
            assert!(
                left >= rail + 12.0,
                "left dock text hugs the edge: {words} at {left}"
            );
        }
        if left > aside {
            assert!(
                left >= aside + 12.0,
                "right aside text hugs the edge: {words} at {left},{top}"
            );
            assert!(
                right <= SCREEN.x - 12.0,
                "right aside text hugs the far edge: {words} to {right}"
            );
        }
    }
    for tab in [Tab::Files, Tab::Pcb] {
        app.change_tab(tab);
        if tab == Tab::Pcb {
            app.open_sheet(bottom_sheet::SheetTab::Findings);
        }
        let out = settled(&ctx, &mut app);
        // The left aside grows to the widest thing it held (the Layers tree).
        // The page starts where the aside really ends.
        let dock = egui::containers::panel::PanelState::load(&ctx, egui::Id::new("left-aside"))
            .map_or(dock, |panel| panel.outer_rect.right().max(dock));
        for (words, left, _, top) in texts(&out) {
            if words.trim().is_empty() || top < 110.0 || top > 900.0 {
                continue;
            }
            if left > dock && left < SCREEN.x - 280.0 - 40.0 {
                assert!(
                    left >= dock + 12.0,
                    "{tab:?} body text hugs the dock edge: {words} at {left},{top}"
                );
            }
        }
    }
    Ok(())
}

/// A focused control that a window drawn above it covers on all five probe
/// points (centre and four inset corners), as (screen, control name).
fn obscured_focus(ctx: &egui::Context, screen: &str, found: &mut Vec<String>) -> bool {
    let Some(id) = ctx.memory(|m| m.focused()) else {
        return false;
    };
    let Some(widget) = ctx.read_response(id) else {
        return false;
    };
    let rect = widget.rect;
    if !rect.is_finite() || rect.width() < 2.0 || rect.height() < 2.0 {
        return false;
    }
    let inner = rect.shrink2(rect.size() * 0.2);
    let probes = [
        rect.center(),
        inner.left_top(),
        inner.right_top(),
        inner.left_bottom(),
        inner.right_bottom(),
    ];
    let covered = probes.iter().all(|p| {
        ctx.layer_id_at(*p)
            .is_some_and(|top| top != widget.layer_id && top.order > widget.layer_id.order)
    });
    if covered {
        found.push(format!(
            "{screen}: control at {rect:?} is under another window"
        ));
    }
    true
}

#[test]
fn tabbing_through_the_docks_never_leaves_focus_under_a_floating_window() -> Result<(), String> {
    let tab_key = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: Some(egui::Key::Tab),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut found = Vec::new();
    let mut walked = Vec::new();
    let mut checked = 0usize;
    for (tab, palette) in [
        (Tab::Schematic, false),
        (Tab::Pcb, false),
        (Tab::Pcb, true),
        (Tab::Analyze, false),
        (Tab::Settings, false),
    ] {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.select(Some(app.project.components[0].id));
        app.analyze.entry = analyze::Entry::RuleSets;
        app.change_tab(tab);
        app.command_open = palette;
        let ctx = egui::Context::default();
        frame_plain(&ctx, &mut app, vec![]);
        let screen = format!(
            "{tab:?}{}",
            if palette {
                " with the command console"
            } else {
                ""
            }
        );
        for _ in 0..90 {
            frame_plain(&ctx, &mut app, vec![tab_key.clone()]);
            checked += usize::from(obscured_focus(&ctx, &screen, &mut found));
        }
        walked.push(screen);
    }
    assert!(
        checked > 100,
        "the walk really lands on controls: {checked}"
    );
    found.sort();
    found.dedup();
    assert!(
        found.is_empty(),
        "walked {walked:?}; focus hidden under a floating window:\n{}",
        found.join("\n")
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_the_bottom_sheet_and_reads_its_tabs() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Schematic);
    settled(&ctx, &mut app);
    assert!(!app.region().bottom_open, "the sheet starts collapsed");
    super::support::tap_id(&ctx, &mut app, "button:Expand")?;
    assert!(app.region().bottom_open, "the chevron opens the sheet");
    super::support::tap_id(&ctx, &mut app, "tab:Console")?;
    assert_eq!(app.region().bottom_tab, "console", "Console is a tab");
    super::support::tap_id(&ctx, &mut app, "tab:Output")?;
    assert_eq!(app.region().bottom_tab, "output", "Output is a tab");
    assert!(
        paints_text(&ctx, &mut app, "Last run:")?,
        "Output says what the last run found"
    );
    super::support::tap_id(&ctx, &mut app, "tab:Findings")?;
    assert_eq!(app.region().bottom_tab, "findings", "Findings is a tab");
    super::support::tap_id(&ctx, &mut app, "button:Collapse")?;
    assert!(!app.region().bottom_open, "the chevron collapses it again");
    Ok(())
}

#[test]
fn a_newcomer_keeps_board3d_after_the_document_dock_syncs() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Board3d);
    for _ in 0..5 {
        super::support::frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.tab,
        Tab::Board3d,
        "the dock must not downgrade a direct 3D tab request"
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_the_3d_view_from_the_layout_toolbar() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Board3d);
    settled(&ctx, &mut app);
    let before = app.view3d.yaw;
    super::support::tap_id(&ctx, &mut app, "icon:board3d-turn")?;
    assert!(
        (app.view3d.yaw - before).abs() > 1e-9,
        "Turn rotates the view"
    );
    super::support::tap_segment(&ctx, &mut app, "3D view", 0.0, f32::INFINITY, 3, 4)?;
    assert!(
        app.view3d.pitch.abs() < 1e-9,
        "Front looks level at the board"
    );
    Ok(())
}

#[test]
fn a_newcomer_sets_up_a_four_layer_board_with_the_wizard() -> Result<(), String> {
    let mut app = fresh();
    app.home_open = true;
    app.preferences.setup_wizard_seen = false;
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "New design")?;
    settled(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "Design setup")?,
        "a new design opens the setup wizard"
    );
    type_into(&ctx, &mut app, "spinbutton:Width", "80")?;
    type_into(&ctx, &mut app, "spinbutton:Height", "50")?;
    authoring::tests::tap(&ctx, &mut app, "Next")?;
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "Four layers")?;
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "Next")?;
    settled(&ctx, &mut app);
    super::support::tap_id(&ctx, &mut app, "combobox:Fabrication preset")?;
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "JLCPCB 1-2L")?;
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "Next")?;
    settled(&ctx, &mut app);
    type_into(&ctx, &mut app, "spinbutton:Clearance", "0.33")?;
    type_into(&ctx, &mut app, "spinbutton:Track width", "0.42")?;
    for _ in 0..2 {
        authoring::tests::tap(&ctx, &mut app, "Next")?;
        settled(&ctx, &mut app);
    }
    authoring::tests::tap(&ctx, &mut app, "Finish")?;
    settled(&ctx, &mut app);
    assert_eq!(
        app.project.copper_layer_count(),
        4,
        "the wizard leaves four copper layers: {}",
        app.message
    );
    assert!(
        (app.project.board.width - 80.0).abs() < 1e-6
            && (app.project.board.height - 50.0).abs() < 1e-6,
        "the board size matches what was typed: {}",
        app.message
    );
    assert!(
        (app.project.board.clearance - 0.33).abs() < 1e-6
            && (app.project.board.track_width - 0.42).abs() < 1e-6,
        "clearance and default track width match what was typed: {}",
        app.message
    );
    assert!(
        app.project.net_classes.iter().any(|c| c.name == "Power")
            && app.project.net_classes.iter().any(|c| c.name == "Signal"),
        "Power and Signal classes exist"
    );
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    settled(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "Min track 0.127 mm")?,
        "the preset minimums show in Rule sets Properties"
    );
    let layers_before = app.project.board.layer_records.len();
    let classes_before = app.project.net_classes.len();
    app.tool_call("undo", json!({}));
    app.refresh();
    assert!(
        app.project.board.layer_records.len() < layers_before
            && app.project.net_classes.len() < classes_before,
        "one undo reverts the whole wizard step: {}",
        app.message
    );
    assert!(
        app.project.board.rules.is_none(),
        "fabrication rules are cleared by undo"
    );
    Ok(())
}

#[test]
fn a_newcomer_keeps_the_setup_wizard_open_when_finish_is_refused() -> Result<(), String> {
    let mut app = fresh();
    app.home_open = true;
    app.preferences.setup_wizard_seen = true;
    if !app.tool_call("new_design", json!({})) {
        return Err(format!(
            "blank design for stack shrink refusal: {}",
            app.message
        ));
    }
    if !app.tool_call("board.stackup_add_pair", json!({"after": "F.Cu"})) {
        return Err(format!(
            "inner copper pair for a four-layer board: {}",
            app.message
        ));
    }
    if !app.tool_call("net.create", json!({"name": "SIG"})) {
        return Err(format!("net for inner track: {}", app.message));
    }
    let net = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "SIG")
        .ok_or("SIG net missing")?
        .id;
    if !app.tool_call(
        "track.add",
        json!({
            "net": net,
            "start": {"x": 1.0, "y": 1.0},
            "end": {"x": 5.0, "y": 1.0},
            "width": 0.2,
            "layer": "In2.Cu"
        }),
    ) {
        return Err(format!(
            "track on inner copper so stack shrink is refused: {}",
            app.message
        ));
    }
    assert_eq!(
        app.project.copper_layer_count(),
        4,
        "the board should be four layers before the wizard"
    );
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "Design setup wizard")?;
    settled(&ctx, &mut app);
    type_into(&ctx, &mut app, "spinbutton:Width", "80")?;
    type_into(&ctx, &mut app, "spinbutton:Height", "50")?;
    authoring::tests::tap(&ctx, &mut app, "Next")?;
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "Two layers")?;
    settled(&ctx, &mut app);
    for _ in 0..2 {
        authoring::tests::tap(&ctx, &mut app, "Next")?;
        settled(&ctx, &mut app);
    }
    type_into(&ctx, &mut app, "spinbutton:Clearance", "0.33")?;
    type_into(&ctx, &mut app, "spinbutton:Track width", "0.42")?;
    for _ in 0..2 {
        authoring::tests::tap(&ctx, &mut app, "Next")?;
        settled(&ctx, &mut app);
    }
    let toolbar_w = app.width;
    let toolbar_h = app.height;
    let toolbar_tw = app.track_width;
    let board_w = app.project.board.width;
    let board_h = app.project.board.height;
    let clearance = app.project.board.clearance;
    let track_width = app.project.board.track_width;
    let layers = app.project.board.layer_records.len();
    let classes = app.project.net_classes.len();
    authoring::tests::tap(&ctx, &mut app, "Finish")?;
    settled(&ctx, &mut app);
    assert!(
        app.setup_wizard.open,
        "a refused finish keeps the wizard open: {}",
        app.message
    );
    assert!(
        (app.width - toolbar_w).abs() < 1e-6
            && (app.height - toolbar_h).abs() < 1e-6
            && (app.track_width - toolbar_tw).abs() < 1e-6,
        "refusal leaves the toolbar fields alone: {}",
        app.message
    );
    assert!(
        (app.project.board.width - board_w).abs() < 1e-6
            && (app.project.board.height - board_h).abs() < 1e-6
            && (app.project.board.clearance - clearance).abs() < 1e-6
            && (app.project.board.track_width - track_width).abs() < 1e-6
            && app.project.board.layer_records.len() == layers
            && app.project.net_classes.len() == classes,
        "refusal leaves the design unchanged: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_skips_the_design_setup_wizard_without_changing_the_board() -> Result<(), String> {
    let mut app = fresh();
    app.home_open = true;
    app.preferences.setup_wizard_seen = false;
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "New design")?;
    settled(&ctx, &mut app);
    let board_w = app.project.board.width;
    let board_h = app.project.board.height;
    let clearance = app.project.board.clearance;
    let track_width = app.project.board.track_width;
    let layers = app.project.board.layer_records.len();
    let classes = app.project.net_classes.len();
    authoring::tests::tap(&ctx, &mut app, "Skip")?;
    settled(&ctx, &mut app);
    assert!(
        !app.setup_wizard.open,
        "skip closes the wizard: {}",
        app.message
    );
    assert!(
        (app.project.board.width - board_w).abs() < 1e-6
            && (app.project.board.height - board_h).abs() < 1e-6
            && (app.project.board.clearance - clearance).abs() < 1e-6
            && (app.project.board.track_width - track_width).abs() < 1e-6
            && app.project.board.layer_records.len() == layers
            && app.project.net_classes.len() == classes,
        "skip leaves the design unchanged: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_opening_setup_wizard_on_two_layer_board() -> Result<(), String> {
    let mut app = fresh();
    app.home_open = true;
    app.preferences.setup_wizard_seen = true;
    assert_eq!(
        app.project.copper_layer_count(),
        2,
        "a new design starts as a two layer board"
    );
    let layers_before = app.project.board.layer_records.clone();
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "Design setup wizard")?;
    settled(&ctx, &mut app);
    assert!(
        app.setup_wizard.open,
        "the wizard should open on a two layer board: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Next")?;
    settled(&ctx, &mut app);
    assert!(
        !app.setup_wizard.is_four_layer_draft(),
        "the layers step should select two layers on a two layer board"
    );
    for _ in 0..4 {
        authoring::tests::tap(&ctx, &mut app, "Next")?;
        settled(&ctx, &mut app);
    }
    authoring::tests::tap(&ctx, &mut app, "Finish")?;
    settled(&ctx, &mut app);
    assert_eq!(
        app.project.board.layer_records, layers_before,
        "finishing without layer edits should keep the stack: {}",
        app.message
    );
    assert_eq!(
        app.project.copper_layer_count(),
        2,
        "the board should stay two layers: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_the_design_setup_wizard_from_the_start_page() -> Result<(), String> {
    let mut app = fresh();
    app.home_open = true;
    app.preferences.setup_wizard_seen = true;
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "Design setup wizard")?;
    settled(&ctx, &mut app);
    assert!(
        app.setup_wizard.open,
        "the start page tile opens the wizard: {}",
        app.message
    );
    Ok(())
}

const OVERLAP_WINDOW: &str = "Overlap";

fn overlap_window_rect(at: egui::Pos2) -> egui::Rect {
    egui::Rect::from_min_size(at - egui::vec2(20.0, 20.0), egui::vec2(200.0, 100.0))
}

fn draw_with_overlap_window(
    ctx: &egui::Context,
    app: &mut App,
    at: egui::Pos2,
    events: Vec<egui::Event>,
) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            events,
            ..Default::default()
        },
        |ui| {
            app.show(ui);
            egui::Window::new(OVERLAP_WINDOW)
                .fixed_pos(overlap_window_rect(at).min)
                .fixed_size(overlap_window_rect(at).size())
                .show(ui.ctx(), |ui| {
                    ui.label("A window over the control");
                });
        },
    );
    output.textures_delta.clear();
}

fn settled_with_overlap_window(ctx: &egui::Context, app: &mut App, at: egui::Pos2) {
    for _ in 0..4 {
        draw_with_overlap_window(ctx, app, at, vec![]);
    }
    draw_with_overlap_window(ctx, app, at, vec![]);
}

/// Press and release on the card while the overlap window is painted every frame.
fn tap_at_with_overlap_window(
    ctx: &egui::Context,
    app: &mut App,
    window_at: egui::Pos2,
    pos: egui::Pos2,
) -> Result<(), String> {
    draw_with_overlap_window(ctx, app, window_at, vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        draw_with_overlap_window(
            ctx,
            app,
            window_at,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    draw_with_overlap_window(ctx, app, window_at, vec![]);
    Ok(())
}

fn area_root_layer(ctx: &egui::Context, mut layer: egui::LayerId) -> egui::LayerId {
    while let Some(parent) = ctx.memory(|m| m.areas().parent_layer(layer)) {
        layer = parent;
    }
    layer
}

fn layer_belongs_to_area(ctx: &egui::Context, layer: egui::LayerId, area_id: egui::Id) -> bool {
    let root = area_root_layer(ctx, layer);
    if root.id == area_id {
        return true;
    }
    ctx.memory(|m| {
        m.area_rect(area_id)
            .is_some_and(|want| m.area_rect(root.id).is_some_and(|got| got == want))
    })
}

fn assert_overlap_window_on_top(
    ctx: &egui::Context,
    probe: egui::Pos2,
    card_area_id: egui::Id,
) -> Result<(), String> {
    let top = ctx
        .layer_id_at(probe)
        .ok_or("something should be drawn over the control")?;
    assert!(
        !layer_belongs_to_area(ctx, top, card_area_id),
        "the canvas card must not be on top where the window overlaps it"
    );
    assert_ne!(
        top.order,
        egui::Order::Background,
        "the background card must not be the top layer where a window overlaps it"
    );
    assert_eq!(
        top.order,
        egui::Order::Middle,
        "a floating window is on top at the probe, not a menu or the card"
    );
    let foreground_layer = egui::LayerId::new(egui::Order::Foreground, card_area_id);
    assert!(
        !ctx.memory(|m| m.areas().visible_layer_ids().contains(&foreground_layer)),
        "the card stays below menus and popups, which are Foreground"
    );
    Ok(())
}

fn uncovered_card_point(card: egui::Rect, window: egui::Rect) -> Result<egui::Pos2, String> {
    let inset = egui::vec2(6.0, 6.0);
    for corner in [
        card.left_top(),
        card.right_top(),
        card.left_bottom(),
        card.right_bottom(),
    ] {
        let toward_center = (card.center() - corner) * 0.15;
        let probe = corner + toward_center;
        if card.contains(probe) && !window.contains(probe) {
            return Ok(probe);
        }
    }
    let fallback = card.left_top() + inset;
    if card.contains(fallback) && !window.contains(fallback) {
        return Ok(fallback);
    }
    Err("the overlap window should leave part of the card clickable".into())
}

fn window_covers_area(ctx: &egui::Context, app: &mut App, area_id: egui::Id) -> Result<(), String> {
    let card_rect = ctx
        .memory(|m| m.area_rect(area_id))
        .ok_or_else(|| format!("{area_id:?} should be on screen"))?;
    let at = card_rect.center();
    draw_with_overlap_window(ctx, app, at, vec![]);
    draw_with_overlap_window(ctx, app, at, vec![]);
    assert_overlap_window_on_top(ctx, at, area_id)?;
    let click = uncovered_card_point(card_rect, overlap_window_rect(at))?;
    tap_at_with_overlap_window(ctx, app, at, click)?;
    draw_with_overlap_window(ctx, app, at, vec![]);
    draw_with_overlap_window(ctx, app, at, vec![]);
    assert_overlap_window_on_top(ctx, at, area_id)?;
    Ok(())
}

fn window_stays_on_top_when_card_appears_late(
    ctx: &egui::Context,
    app: &mut App,
    area_id: egui::Id,
    hide_card: impl FnOnce(&mut App),
    show_card: impl FnOnce(&mut App),
) -> Result<(), String> {
    let at = ctx
        .memory(|m| m.area_rect(area_id))
        .ok_or_else(|| format!("{area_id:?} should be on screen"))?
        .center();
    draw_with_overlap_window(ctx, app, at, vec![]);
    draw_with_overlap_window(ctx, app, at, vec![]);
    hide_card(app);
    settled_with_overlap_window(ctx, app, at);
    show_card(app);
    draw_with_overlap_window(ctx, app, at, vec![]);
    draw_with_overlap_window(ctx, app, at, vec![]);
    assert_overlap_window_on_top(ctx, at, area_id)?;
    Ok(())
}

#[test]
fn a_newcomer_finds_the_view_toggles_in_the_top_right_of_the_canvas() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    let toggles = egui::Id::new("layout-view-toggles");
    let canvas = app.canvas_rect;
    let card = ctx
        .memory(|m| m.area_rect(toggles))
        .ok_or("the view toggles card should be on screen")?;
    assert!(
        canvas.contains_rect(card),
        "the card should stay inside the layout canvas"
    );
    assert!(
        card.center().x > canvas.center().x,
        "the card should sit on the right side of the canvas, not the left"
    );
    app.change_tab(Tab::Board3d);
    settled(&ctx, &mut app);
    let canvas = app.canvas_rect;
    let card = ctx
        .memory(|m| m.area_rect(toggles))
        .ok_or("the view toggles card should stay on screen in 3D")?;
    assert!(
        canvas.contains_rect(card),
        "the card should stay inside the 3D canvas"
    );
    assert!(
        card.center().x > canvas.center().x,
        "the card should stay on the right in 3D"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_menus_and_windows_over_the_view_toggles() -> Result<(), String> {
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Pcb);
    settled(&ctx, &mut app);
    window_covers_area(&ctx, &mut app, egui::Id::new("layout-view-toggles"))?;
    window_stays_on_top_when_card_appears_late(
        &ctx,
        &mut app,
        egui::Id::new("layout-view-toggles"),
        |app| app.change_tab(Tab::Analyze),
        |app| app.change_tab(Tab::Pcb),
    )?;
    window_covers_area(&ctx, &mut app, egui::Id::new("fit-fab"))?;
    window_stays_on_top_when_card_appears_late(
        &ctx,
        &mut app,
        egui::Id::new("fit-fab"),
        |app| app.change_tab(Tab::Board3d),
        |app| app.change_tab(Tab::Pcb),
    )?;
    Ok(())
}

#[test]
fn a_newcomer_switches_documents_from_the_dock_and_from_a_files_page_link() -> Result<(), String> {
    use super::support::{frame, tap_at, tap_id};
    use crate::tour::anchor;
    let mut app = fresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let component = app.project.components[0].id;
    app.change_tab(Tab::Schematic);
    app.select(Some(component));
    app.change_tab(Tab::Files);
    let ctx = egui::Context::default();
    settled(&ctx, &mut app);
    tap_id(&ctx, &mut app, "button:Open in Schematic")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Schematic,
        "the Files page link opens the schematic document"
    );
    assert_eq!(
        app.selected,
        Some(component),
        "the schematic selection stays on the part"
    );
    assert!(
        matches!(app.tool, Tool::Select),
        "changing documents resets the tool to Select"
    );
    let at = anchor::lookup(&ctx, "shell.tab.layout")
        .ok_or("the Layout dock tab should publish a tour anchor")?;
    tap_at(&ctx, &mut app, at.center())?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Pcb,
        "clicking the Layout dock tab opens the board"
    );
    assert!(
        matches!(app.tool, Tool::Select),
        "the dock tab switch resets the tool to Select"
    );
    let footprint = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == component)
        .map(|f| f.id)
        .ok_or("the sample board should place that part")?;
    assert_eq!(
        app.selected,
        Some(footprint),
        "Layout should select the footprint for the part"
    );
    Ok(())
}
