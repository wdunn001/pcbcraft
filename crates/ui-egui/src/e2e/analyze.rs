//! Stories for the Analyze tab: it exists, each page opens from the aside, the pages with no data
//! source say what is missing, and the Checks and Net classes pages show the design's real values.
//!
//! Context: issue #1421 (the sixth tab) and the simulation epic #1360. No story here expects a
//! number the design did not produce, except Eye diagram: it may show an estimate from the
//! page controls and a teaching mask (`docs/page-layouts.md`, Analyze section).
use super::super::*;
use super::support::*;

/// A fresh window on the sample board, showing the Analyze tab.
fn analyze_open() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Analyze);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    (ctx, app)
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

/// The control whose gate id is `kind:label` for any kind, with the label starting `label`.
fn control_named(
    ctx: &egui::Context,
    app: &App,
    label: &str,
) -> Result<super::audit::Control, String> {
    // The gate folds digits to `#`, so I2C is listed as I#C.
    let label = &super::audit::fold_label(label);
    super::audit::controls(ctx, app)
        .into_iter()
        .find(|c| {
            c.id.as_deref()
                .and_then(|id| id.split_once(':'))
                .is_some_and(|(_, name)| name == label || name.starts_with(&format!("{label},")))
        })
        .ok_or_else(|| format!("no control named {label}"))
}

/// Press the control named `label`, like a hand.
fn press(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    // A tooltip left by the last control must not cover this one.
    for _ in 0..3 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    let control = control_named(ctx, app, label)?;
    tap_at(ctx, app, control.rect.center())?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// True when the control named `label` is painted and can be pressed. A disabled button is
/// painted but not listed as a control, so it reads as not enabled.
fn is_enabled(ctx: &egui::Context, app: &mut App, label: &str) -> Result<bool, String> {
    if !paints_text(ctx, app, label)? {
        return Err(format!("{label} is not painted: {}", painted(ctx, app)));
    }
    Ok(control_named(ctx, app, label).is_ok_and(|c| c.enabled))
}

#[test]
fn a_newcomer_finds_the_analyze_tab_after_layout_and_opens_it() -> Result<(), String> {
    use super::super::tour::anchor;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let layout = anchor::lookup(&ctx, "shell.tab.layout").ok_or("no Layout tab")?;
    let analyze = anchor::lookup(&ctx, "shell.tab.analyze").ok_or("no Analyze tab")?;
    let manufacture = anchor::lookup(&ctx, "shell.tab.manufacture").ok_or("no Manufacture tab")?;
    assert!(
        layout.center().x < analyze.center().x && analyze.center().x < manufacture.center().x,
        "Analyze sits between Layout and Manufacture"
    );
    tap_at(&ctx, &mut app, analyze.center())?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.tab, Tab::Analyze, "pressing the tab opens it");
    assert!(
        paints_text(&ctx, &mut app, "Analyses")?,
        "the left aside is titled Analyses: {}",
        painted(&ctx, &mut app)
    );
    press(&ctx, &mut app, "Analyses")?;
    assert_eq!(
        app.tab,
        Tab::Analyze,
        "pressing the aside tab keeps the page"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_analyze_from_the_view_menu() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "View")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    press(&ctx, &mut app, "Analyze")?;
    assert_eq!(app.tab, Tab::Analyze, "the View menu entry opens the tab");
    Ok(())
}

#[test]
fn a_newcomer_opens_every_analyze_page_from_the_aside() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    // Each row of the aside, the entry it picks and a card title its page paints.
    let rows: [(&str, analyze::Entry, &str); 24] = [
        ("Design rules", analyze::Entry::DesignRules, "findings"),
        (
            "Electrical checks",
            analyze::Entry::ElectricalChecks,
            "What this check means",
        ),
        ("Placement", analyze::Entry::Placement, "No page yet"),
        (
            "Impedance targets",
            analyze::Entry::ImpedanceTargets,
            "No page yet",
        ),
        ("Return path", analyze::Entry::ReturnPath, "No page yet"),
        ("Crosstalk", analyze::Entry::Crosstalk, "No page yet"),
        (
            "EMC risks",
            analyze::Entry::EmcRisks,
            "No EMC risks were found",
        ),
        (
            "Reflections and levels",
            analyze::Entry::Reflections,
            "Noise margin",
        ),
        ("Eye diagram", analyze::Entry::EyeDiagram, "Eye plot"),
        ("Rails", analyze::Entry::Rails, "No page yet"),
        (
            "PDN impedance",
            analyze::Entry::PdnImpedance,
            "Load step response",
        ),
        ("Load step", analyze::Entry::LoadStep, "Load step response"),
        ("UART", analyze::Entry::Uart, "Decoded lanes"),
        ("SPI", analyze::Entry::Spi, "Decoded lanes"),
        ("I2C", analyze::Entry::I2c, "Decoded lanes"),
        ("CAN", analyze::Entry::Can, "Decoded lanes"),
        ("Scope", analyze::Entry::Scope, "Measurements"),
        ("Firmware", analyze::Entry::Firmware, "Console"),
        (
            "Hardware link",
            analyze::Entry::HardwareLink,
            "Simulated and measured trace",
        ),
        ("IDE link", analyze::Entry::IdeLink, "How it will work"),
        ("RF", analyze::Entry::Rf, "S11 on a Smith chart"),
        (
            "Antenna (future)",
            analyze::Entry::Antenna,
            "Radiation pattern",
        ),
        (
            "Rule sets",
            analyze::Entry::RuleSets,
            "Design rules travel with the design",
        ),
        (
            "Net classes",
            analyze::Entry::NetClasses,
            "Rules for groups of nets",
        ),
    ];
    for (label, entry, text) in rows {
        press(&ctx, &mut app, label)?;
        assert_eq!(app.analyze.entry, entry, "pressing {label} picks its entry");
        assert!(
            paints_text(&ctx, &mut app, text)?,
            "{label} opens a page that paints {text}: {}",
            painted(&ctx, &mut app)
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_filters_the_analyses_by_name() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    assert!(
        paints_text(&ctx, &mut app, "Crosstalk")?,
        "Crosstalk is listed"
    );
    type_into(
        &ctx,
        &mut app,
        "textinput:Filter checks and analyses",
        "scope",
    )?;
    assert!(
        !paints_text(&ctx, &mut app, "Crosstalk")?,
        "a name that does not match drops out of the list"
    );
    assert!(
        paints_text(&ctx, &mut app, "Scope")?,
        "a name that matches stays: {}",
        painted(&ctx, &mut app)
    );
    Ok(())
}

#[test]
fn a_newcomer_is_told_what_is_missing_on_the_pages_with_no_data_source() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    for (label, title, sentence) in [
        ("Scope", "No waveform yet", "No simulation feeds it yet"),
        (
            "PDN impedance",
            "No rail analysed yet",
            "decoupling capacitors",
        ),
        (
            "Reflections and levels",
            "No line analysed yet",
            "driver, a receiver",
        ),
        ("RF", "No spectrum yet", "RF source model"),
        ("Antenna (future)", "No pattern yet", "later release"),
        (
            "Firmware",
            "No image loaded",
            "Running firmware is not built yet",
        ),
        ("Hardware link", "No link yet", "hardware connection"),
        ("IDE link", "Not connected", "None of this is built yet"),
    ] {
        press(&ctx, &mut app, label)?;
        assert!(
            paints_text(&ctx, &mut app, title)?,
            "{label} says {title}: {}",
            painted(&ctx, &mut app)
        );
        assert!(
            paints_text(&ctx, &mut app, sentence)?,
            "{label} says what is missing ({sentence}): {}",
            painted(&ctx, &mut app)
        );
        assert!(
            paints_text(&ctx, &mut app, "Not set")?,
            "{label} Properties rows read Not set, not a made-up value"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_the_buttons_with_nothing_behind_them_disabled() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    press(&ctx, &mut app, "Scope")?;
    for label in [
        "Run",
        "Stop",
        "Single",
        "Probe",
        "Cursors",
        "FFT",
        "Export CSV",
        "Export image",
    ] {
        assert!(
            !is_enabled(&ctx, &mut app, label)?,
            "{label} on the Scope page does nothing yet, so it is disabled"
        );
    }
    press(&ctx, &mut app, "Hardware link")?;
    for label in ["Connect", "Disconnect"] {
        assert!(
            !is_enabled(&ctx, &mut app, label)?,
            "{label} on the Hardware link page is disabled"
        );
    }
    press(&ctx, &mut app, "Firmware")?;
    assert!(
        !is_enabled(&ctx, &mut app, "Choose image")?,
        "Choose image is disabled until firmware can run"
    );
    press(&ctx, &mut app, "IDE link")?;
    assert!(
        !is_enabled(&ctx, &mut app, "Run pushed image")?,
        "Run pushed image is disabled until a link exists"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_the_tab_that_will_make_the_scope_data() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    press(&ctx, &mut app, "Scope")?;
    press(&ctx, &mut app, "Open Schematic")?;
    assert_eq!(
        app.tab,
        Tab::Schematic,
        "the empty state sends you to the Schematic"
    );
    app.change_tab(Tab::Analyze);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    press(&ctx, &mut app, "Reflections and levels")?;
    press(&ctx, &mut app, "Open Layout")?;
    assert_eq!(app.tab, Tab::Pcb, "the empty state sends you to the Layout");
    app.change_tab(Tab::Analyze);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    press(&ctx, &mut app, "Rule sets")?;
    assert_eq!(app.tab, Tab::Analyze, "Rule sets stays on Analyze");
    assert!(
        paints_text(&ctx, &mut app, "Add profile")?,
        "the editors are on the page itself: {}",
        painted(&ctx, &mut app)
    );
    assert!(
        !paints_text(&ctx, &mut app, "Open Rules")?,
        "there is no other page to send the person to"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_real_finding_counts_on_the_checks_page() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    let set = app.findings();
    let electrical = set
        .visible(bottom_sheet::SeverityFilter::All)
        .filter(|r| r.key == "erc" || r.key == "peripheral")
        .count();
    let design = set
        .visible(bottom_sheet::SeverityFilter::All)
        .filter(|r| r.key == "drc" || r.key == "lib")
        .count();
    press(&ctx, &mut app, "Electrical checks")?;
    assert!(
        paints_text(&ctx, &mut app, &format!("{electrical} findings"))?,
        "the page counts the {electrical} electrical findings the design reports: {}",
        painted(&ctx, &mut app)
    );
    // The aside row carries the same number, in its accessible name.
    let row = control_named(&ctx, &app, "Electrical checks")?;
    assert!(row.id.is_some(), "the aside row is named");
    press(&ctx, &mut app, "Design rules")?;
    assert!(
        paints_text(&ctx, &mut app, &format!("{design} findings"))?,
        "the page counts the {design} design rule findings: {}",
        painted(&ctx, &mut app)
    );
    Ok(())
}

#[test]
fn a_newcomer_runs_the_checks_again_from_analyze() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    app.message.clear();
    press(&ctx, &mut app, "Run all")?;
    assert_eq!(
        app.message,
        t!("sheet.checks_ran"),
        "Run all runs the checks and says so"
    );
    app.message.clear();
    press(&ctx, &mut app, "Electrical checks")?;
    press(&ctx, &mut app, "Run selected")?;
    assert_eq!(
        app.message,
        t!("sheet.checks_ran"),
        "Run selected on a Checks page runs them too"
    );
    assert!(
        !is_enabled(&ctx, &mut app, "Export CSV")?,
        "Export CSV is disabled: findings cannot be saved as a spreadsheet yet"
    );
    Ok(())
}

#[test]
fn a_newcomer_shows_a_finding_and_reads_it_in_properties() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    let set = app.findings();
    let first = set
        .visible(bottom_sheet::SeverityFilter::All)
        .find(|r| matches!(r.key, "erc" | "peripheral"))
        .cloned();
    let Some(first) = first else {
        // The sample has no electrical finding: the page says so plainly.
        press(&ctx, &mut app, "Electrical checks")?;
        assert!(
            paints_text(&ctx, &mut app, "This check found nothing")?,
            "an empty check says so: {}",
            painted(&ctx, &mut app)
        );
        return Ok(());
    };
    press(&ctx, &mut app, "Electrical checks")?;
    for level in ["Errors", "Warnings", "Notes", "All"] {
        press(&ctx, &mut app, level)?;
    }
    press(&ctx, &mut app, "Show")?;
    assert!(
        app.analyze.shown.is_some(),
        "pressing Show keeps the finding for Properties"
    );
    assert!(
        paints_text(&ctx, &mut app, &first.code)?,
        "Properties names the check {}: {}",
        first.code,
        painted(&ctx, &mut app)
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_net_classes_of_the_design() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    press(&ctx, &mut app, "Net classes")?;
    assert!(
        paints_text(&ctx, &mut app, "No net classes yet")?,
        "a design with no class says so: {}",
        painted(&ctx, &mut app)
    );
    app.tool_call(
        "netclass.add",
        json!({"name": "High speed", "clearance": 0.15, "width": 0.15}),
    );
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(app.project.net_classes.len(), 1, "the class was added");
    assert!(
        paints_text(&ctx, &mut app, "High speed")?,
        "the class is listed by name: {}",
        painted(&ctx, &mut app)
    );
    assert!(
        paints_text(&ctx, &mut app, "0.15 mm")?,
        "its width and clearance come from the design: {}",
        painted(&ctx, &mut app)
    );
    assert!(
        paints_text(&ctx, &mut app, "Not set")?,
        "a value the class does not set reads Not set"
    );
    press(&ctx, &mut app, "High speed")?;
    tap_id(&ctx, &mut app, "button:Set a target")?;
    assert_eq!(
        app.project.net_classes[0].impedance_target,
        Some(50.0),
        "Properties edits the picked class in place: {}",
        app.message
    );
    assert_eq!(app.tab, Tab::Analyze, "without leaving Analyze");
    assert!(!app.project_settings.open, "and without opening a dialog");
    press(&ctx, &mut app, "Remove High speed")?;
    assert!(
        app.project.net_classes.is_empty(),
        "Remove drops the class that was added for the read test: {}",
        app.message
    );
    Ok(())
}

fn undo(app: &mut App) -> Result<(), String> {
    app.session
        .lock()
        .map_err(|_| "session is busy".to_owned())?
        .undo()
        .map_err(|e| e.to_string())?;
    app.refresh();
    Ok(())
}

#[test]
fn a_newcomer_adds_and_removes_a_net_class() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    press(&ctx, &mut app, "Net classes")?;
    press(&ctx, &mut app, "New class")?;
    press(&ctx, &mut app, "New class")?;
    assert_eq!(
        app.project.net_classes.len(),
        2,
        "two default classes were added: {}",
        app.message
    );
    let class_one = app
        .project
        .net_classes
        .iter()
        .find(|c| c.name == "Class 1")
        .ok_or("Class 1 should exist")?;
    let class_id = class_one.id;
    let net = app
        .project
        .nets
        .first()
        .ok_or("the sample should have a net")?
        .id;
    press(&ctx, &mut app, "Class 1")?;
    tap_id(&ctx, &mut app, "combobox:Net to add")?;
    press(&ctx, &mut app, "Add net")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project
            .net_classes
            .iter()
            .find(|c| c.id == class_id)
            .map(|c| c.nets.len())
            .unwrap_or(0),
        1,
        "one net joined Class 1"
    );
    press(&ctx, &mut app, "Remove Class 1")?;
    assert_eq!(
        app.project.net_classes.len(),
        1,
        "Class 1 is gone: {}",
        app.message
    );
    assert!(
        app.project.net_classes[0].name == "Class 2",
        "Class 2 should remain"
    );
    assert!(
        paints_text(&ctx, &mut app, "follow the project rules")?,
        "removing a class with nets says they follow the project rules: {}",
        painted(&ctx, &mut app)
    );
    let loose = app
        .project
        .net_classes
        .iter()
        .flat_map(|k| k.nets.iter())
        .any(|id| *id == net);
    assert!(!loose, "the net is not in any class after the remove");
    undo(&mut app)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project.net_classes.len(),
        2,
        "one Undo brings Class 1 back"
    );
    assert_eq!(
        app.project
            .net_classes
            .iter()
            .find(|c| c.name == "Class 1")
            .map(|c| c.nets.len())
            .unwrap_or(0),
        1,
        "one Undo puts the net back in Class 1"
    );
    assert!(
        !paints_text(&ctx, &mut app, "follow the project rules")?,
        "the remove note clears when the revision changes: {}",
        painted(&ctx, &mut app)
    );
    press(&ctx, &mut app, "Remove Class 1")?;
    assert_eq!(
        app.project.net_classes.len(),
        1,
        "Class 1 is gone again: {}",
        app.message
    );
    press(&ctx, &mut app, "New class")?;
    assert_eq!(
        app.project.net_classes.len(),
        2,
        "Add works after a removal: {}",
        app.message
    );
    assert!(
        app.project.net_classes.iter().any(|c| c.name == "Class 1"),
        "the next class reuses the first free number Class 1"
    );
    Ok(())
}

const NARROW_TOOLBAR: Vec2 = Vec2::new(320.0, 640.0);

/// The fixed tool bar panel under the tab nav on the Analyze tab.
fn analyze_tool_bar(ctx: &egui::Context) -> Result<Rect, String> {
    egui::containers::panel::PanelState::load(ctx, egui::Id::new("tool-bar"))
        .map(|s| s.outer_rect)
        .ok_or_else(|| "the Analyze tool bar should be on screen".to_string())
}

fn settled_narrow(ctx: &egui::Context, app: &mut App) {
    for _ in 0..3 {
        frame_at(ctx, app, NARROW_TOOLBAR, vec![], egui::Modifiers::NONE);
    }
}

/// True when `needle` is painted with its centre inside `area` at 320 points wide.
fn paints_text_in_area_narrow(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
    area: egui::Rect,
) -> Result<bool, String> {
    let output = frame_at(ctx, app, NARROW_TOOLBAR, vec![], egui::Modifiers::NONE);
    Ok(output.shapes.iter().any(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            if !text.galley.text().contains(needle) {
                return false;
            }
            let center = text.pos + text.galley.size() / 2.0;
            shape.clip_rect.contains(center) && area.contains(center)
        } else {
            false
        }
    }))
}

/// Screen bounds of the menu the More button opened, as of the last frame.
///
/// Why: egui gives a popup no menu role in the accessibility tree, so the menu is found by the
/// popup id egui derives from the More button. egui remembers the area of a closed popup, so
/// the popup must also be open.
fn analyze_more_menu_rect(ctx: &egui::Context, app: &App) -> Result<egui::Rect, String> {
    let more = control_named(ctx, app, "More")?;
    let response = ctx
        .read_response(more.widget)
        .ok_or_else(|| "the More button was not drawn in the last frame".to_string())?;
    let popup = egui::Popup::default_response_id(&response);
    if !egui::Popup::is_id_open(ctx, popup) {
        return Err("the More menu is not open".to_string());
    }
    ctx.memory(|m| m.area_rect(popup))
        .ok_or_else(|| "the open More menu has no area on screen".to_string())
}

/// True when `needle` is painted inside the open More menu at 320 points wide.
fn paints_text_in_more_menu_narrow(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    let menu = analyze_more_menu_rect(ctx, app)?;
    paints_text_in_area_narrow(ctx, app, needle, menu)
}

fn tap_at_narrow(ctx: &egui::Context, app: &mut App, pos: egui::Pos2) -> Result<(), String> {
    frame_at(
        ctx,
        app,
        NARROW_TOOLBAR,
        vec![egui::Event::PointerMoved(pos)],
        egui::Modifiers::NONE,
    );
    for pressed in [true, false] {
        frame_at(
            ctx,
            app,
            NARROW_TOOLBAR,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    frame_at(ctx, app, NARROW_TOOLBAR, vec![], egui::Modifiers::NONE);
    Ok(())
}

fn press_narrow(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    for _ in 0..3 {
        frame_at(
            ctx,
            app,
            NARROW_TOOLBAR,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    let control = control_named(ctx, app, label)?;
    tap_at_narrow(ctx, app, control.rect.center())
}

/// Close the Analyze tool bar More menu after a disabled overflow tool was found there.
fn dismiss_narrow_more(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    press_narrow(ctx, app, "More")?;
    settled_narrow(ctx, app);
    Ok(())
}

/// Label of the last tool on the page the entry opens.
fn last_analyze_tool(entry: analyze::Entry) -> &'static str {
    if entry.page() == analyze::Page::Scope {
        "Export image"
    } else {
        "Export CSV"
    }
}

/// Where the named tool sits at 320 points wide after the row or More menu is opened.
enum ToolbarTool {
    OnRow(super::audit::Control),
    InMore(super::audit::Control),
    InMoreDisabled,
}

/// Open the tool bar row or its More menu until `label` is on screen at 320 points wide.
///
/// Leaves More closed when the tool is disabled and only listed under overflow.
fn reach_toolbar_button(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
) -> Result<ToolbarTool, String> {
    settled_narrow(ctx, app);
    let bar = analyze_tool_bar(ctx)?;
    if let Ok(control) = control_named(ctx, app, label)
        && bar.contains_rect(control.rect)
    {
        return Ok(ToolbarTool::OnRow(control));
    }
    // Disabled row tools paint but are omitted from the control list; when every tool fits
    // the row there is no More button.
    if control_named(ctx, app, "More").is_err() && paints_text_in_area_narrow(ctx, app, label, bar)?
    {
        return Ok(ToolbarTool::InMoreDisabled);
    }
    press_narrow(ctx, app, "More")?;
    settled_narrow(ctx, app);
    if let Ok(control) = control_named(ctx, app, label) {
        if !control.enabled {
            dismiss_narrow_more(ctx, app)?;
            return Ok(ToolbarTool::InMoreDisabled);
        }
        return Ok(ToolbarTool::InMore(control));
    }
    if paints_text_in_more_menu_narrow(ctx, app, label)? {
        dismiss_narrow_more(ctx, app)?;
        return Ok(ToolbarTool::InMoreDisabled);
    }
    Err(format!(
        "{label} is not on the toolbar row or in More at 320 points"
    ))
}

#[test]
fn dismiss_narrow_more_errors_when_more_control_missing() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    app.change_tab(Tab::Files);
    settled_narrow(&ctx, &mut app);
    assert!(
        control_named(&ctx, &app, "More").is_err(),
        "Files tab at 320 points should not expose the Analyze More button"
    );
    match dismiss_narrow_more(&ctx, &mut app) {
        Ok(()) => {
            return Err("dismiss_narrow_more should fail when More is missing".to_string());
        }
        Err(err) => assert!(
            err.contains("More"),
            "the error should name the missing More control: {err}"
        ),
    }
    Ok(())
}

#[test]
fn dismiss_narrow_more_does_not_return_ok_after_pointer_gone_only() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    app.change_tab(Tab::Files);
    settled_narrow(&ctx, &mut app);
    assert!(
        dismiss_narrow_more(&ctx, &mut app).is_err(),
        "dismiss_narrow_more must not return Ok when More was never found"
    );
    Ok(())
}

#[test]
fn a_newcomer_finds_a_disabled_tool_inside_the_more_menu() -> Result<(), String> {
    let _tall = TallScope::enter();
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Analyze);
    app.analyze.entry = analyze::Entry::Scope;
    let ctx = egui::Context::default();
    settled_narrow(&ctx, &mut app);
    press_narrow(&ctx, &mut app, "More")?;
    settled_narrow(&ctx, &mut app);
    assert!(
        paints_text_in_more_menu_narrow(&ctx, &mut app, "Export image")?,
        "Export image is a disabled Scope tool that waits in More at 320 points"
    );
    let bar = analyze_tool_bar(&ctx)?;
    assert!(
        paints_text_in_area_narrow(&ctx, &mut app, "Run", bar)?,
        "Run stays on the toolbar row while More is open at 320 points"
    );
    assert!(
        !paints_text_in_more_menu_narrow(&ctx, &mut app, "Run")?,
        "toolbar row labels must not count as inside the More menu"
    );
    Ok(())
}

#[test]
fn a_newcomer_reaches_the_last_analyze_toolbar_button_at_three_twenty_points() -> Result<(), String>
{
    let _tall = TallScope::enter();
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Analyze);
    let ctx = egui::Context::default();
    settled_narrow(&ctx, &mut app);
    let pages: [(analyze::Entry, &str); 11] = [
        (analyze::Entry::Scope, "Scope"),
        (analyze::Entry::DesignRules, "Design rules"),
        (analyze::Entry::NetClasses, "Net classes"),
        (analyze::Entry::PdnImpedance, "PDN impedance"),
        (analyze::Entry::Reflections, "Reflections and levels"),
        (analyze::Entry::Rf, "RF"),
        (analyze::Entry::Antenna, "Antenna (future)"),
        (analyze::Entry::Firmware, "Firmware"),
        (analyze::Entry::HardwareLink, "Hardware link"),
        (analyze::Entry::IdeLink, "IDE link"),
        (analyze::Entry::Placement, "Placement"),
    ];
    for (entry, aside) in pages {
        // Below 640 points the left aside steps aside (aside::is_narrow); pick the page directly.
        app.analyze.entry = entry;
        settled_narrow(&ctx, &mut app);
        assert_eq!(
            app.analyze.entry, entry,
            "{aside} is open before the toolbar is measured at 320 points"
        );
        let last = last_analyze_tool(entry);
        let reach = reach_toolbar_button(&ctx, &mut app, last)?;
        if entry == analyze::Entry::Scope {
            assert!(
                matches!(reach, ToolbarTool::InMoreDisabled),
                "Export image on Scope at 320 points is disabled and listed under More"
            );
        }
        match reach {
            ToolbarTool::OnRow(control) | ToolbarTool::InMore(control) => {
                tap_at_narrow(&ctx, &mut app, control.rect.center())?;
            }
            ToolbarTool::InMoreDisabled => {
                assert!(
                    control_named(&ctx, &app, "More").is_err()
                        || analyze_more_menu_rect(&ctx, &app).is_err(),
                    "More is closed after the disabled last tool on {aside} ({last})"
                );
            }
        }
        if entry.page() == analyze::Page::Checks {
            app.message.clear();
            let run = match reach_toolbar_button(&ctx, &mut app, "Run selected")? {
                ToolbarTool::OnRow(c) | ToolbarTool::InMore(c) => c,
                ToolbarTool::InMoreDisabled => {
                    return Err(
                        "Run selected is live on a Checks page so it must not be a disabled More item"
                            .to_string(),
                    );
                }
            };
            assert!(
                run.enabled,
                "Run selected is live on a Checks page at 320 points"
            );
            tap_at_narrow(&ctx, &mut app, run.rect.center())?;
            settled_narrow(&ctx, &mut app);
            assert_eq!(
                app.message,
                t!("sheet.checks_ran"),
                "Run selected on {aside} still runs the checks when tools overflow into More"
            );
        }
    }
    Ok(())
}

fn eye_board_with_usb_pair() -> Result<App, String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run("project.set_auto_sync", json!({"auto_sync": false}));
    app.run(
        "component.add",
        json!({"kind":"resistor","reference":"R1","value":"1 k","position":{"x":10.0,"y":20.0}}),
    );
    app.run(
        "component.add",
        json!({"kind":"resistor","reference":"R2","value":"1 k","position":{"x":50.0,"y":20.0}}),
    );
    for pin in ["1", "2"] {
        app.run(
            "wire.connect",
            json!({"from":{"component":1,"pin":pin},"to":{"component":2,"pin":pin}}),
        );
    }
    let nets: Vec<pcbcraft_doc::Id> = app
        .project
        .components
        .first()
        .ok_or("the first part exists")?
        .pins
        .iter()
        .filter_map(|p| p.net)
        .collect();
    let net_p = *nets.first().ok_or("pin 1 has a net")?;
    let net_n = *nets.get(1).ok_or("pin 2 has a net")?;
    app.run(
        "board.set_diffpair",
        json!({"name":"USB","net_p":net_p,"net_n":net_n,"gap":0.3}),
    );
    app.run("board.sync", json!({}));
    let len = 30.0;
    let width = 0.35;
    for (net, y) in [(net_p, 20.15), (net_n, 19.85)] {
        app.run(
            "track.add",
            json!({
                "net": net,
                "start": {"x": 10.0, "y": y},
                "end": {"x": 10.0 + len, "y": y},
                "width": width,
            }),
        );
    }
    app.refresh();
    Ok(app)
}

#[test]
fn a_newcomer_eye_diagram_starts_from_the_usb_differential_pair() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    app.change_tab(Tab::Analyze);
    let ctx = egui::Context::default();
    press(&ctx, &mut app, "Eye diagram")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "From differential pair USB")?,
        "the eye page should name the USB pair: {}",
        painted(&ctx, &mut app)
    );
    assert!(
        app.project.eye_diagram.diff_pair_id.is_none(),
        "opening the page should not write pair settings to the project"
    );
    assert!(
        app.project.eye_diagram.bit_rate_hz.is_none(),
        "opening the page should not write the bit rate to the project"
    );
    assert!(
        (app.analyze.eye.channel_length_mm - 30.0).abs() < 2.0,
        "channel length should come from the routed pair, not the 80 mm default"
    );
    Ok(())
}

fn session_revision_and_undo(app: &App) -> Result<(u64, bool), String> {
    let s = app
        .session
        .lock()
        .map_err(|_| "session is busy".to_owned())?;
    Ok((s.revision, s.can_undo()))
}

fn undo_history_len(app: &App) -> Result<usize, String> {
    app.session
        .lock()
        .map_err(|_| "session is busy".to_owned())
        .map(|s| s.history_len())
}

/// Fill the undo stack so older steps drop on the next edit, as in a long session.
fn fill_undo_history(app: &mut App, steps: usize) -> Result<(), String> {
    let id = app
        .project
        .components
        .first()
        .map(|c| c.id)
        .ok_or("the sample design should carry a part")?;
    for n in 0..steps {
        app.run(
            "component.value",
            json!({"id": id, "value": format!("warm-{n}")}),
        );
    }
    let len = undo_history_len(app)?;
    if len != steps {
        return Err(format!(
            "expected {steps} undo steps after warming the history, got {len}"
        ));
    }
    Ok(())
}

fn open_eye_diagram(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    app.change_tab(Tab::Analyze);
    press(ctx, app, "Eye diagram")?;
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

#[test]
fn opening_the_eye_diagram_page_does_not_change_revision_or_undo() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    let (revision, undoable) = session_revision_and_undo(&app)?;
    app.change_tab(Tab::Analyze);
    let ctx = egui::Context::default();
    press(&ctx, &mut app, "Eye diagram")?;
    for _ in 0..6 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let (after_revision, after_undoable) = session_revision_and_undo(&app)?;
    assert_eq!(
        after_revision, revision,
        "opening the eye page should not bump revision"
    );
    assert_eq!(
        after_undoable, undoable,
        "opening the eye page should not add an undo step"
    );
    let tracks_before = app.project.board.tracks.len();
    undo(&mut app)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.project.board.tracks.len() < tracks_before,
        "undo should still work while the eye page is open"
    );
    Ok(())
}

fn eye_estimate_height_mbps(
    prbs_order: u8,
    bit_rate_mbps: f64,
    channel_length_mm: f64,
    trace_width_mm: f64,
    dielectric_mm: f64,
) -> Result<f64, String> {
    use pcbcraft_rules::{eye_estimate, eye_input_from_controls};
    let input = eye_input_from_controls(
        prbs_order,
        bit_rate_mbps * 1.0e6,
        channel_length_mm,
        trace_width_mm,
        dielectric_mm,
    );
    eye_estimate(&input)
        .map(|out| out.eye_height_v)
        .map_err(|e| e.to_string())
}

#[test]
fn arrow_key_rate_steps_add_at_most_one_undo_step() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    let ctx = egui::Context::default();
    open_eye_diagram(&ctx, &mut app)?;
    let depth_before = undo_history_len(&app)?;
    tap_id(&ctx, &mut app, "spinbutton:Bit rate")?;
    let rate_before = app.analyze.eye.bit_rate_mbps;
    for _ in 0..40 {
        key(&ctx, &mut app, egui::Key::ArrowUp);
    }
    assert!(
        app.analyze.eye.bit_rate_mbps > rate_before,
        "arrow keys should raise the bit rate"
    );
    assert_eq!(
        undo_history_len(&app)?,
        depth_before + 1,
        "many arrow key steps on the rate should add one undo step"
    );
    Ok(())
}

#[test]
fn arrow_key_rate_steps_add_at_most_one_undo_when_history_is_full() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    fill_undo_history(&mut app, 32)?;
    let part_id = app
        .project
        .components
        .first()
        .ok_or("the board should have a part")?
        .id;
    let value_before = app.project.components[0].value.clone();
    app.run(
        "component.value",
        json!({"id": part_id, "value": "full-history-rate-marker"}),
    );
    assert_eq!(
        undo_history_len(&app)?,
        32,
        "the marker edit should sit on a full undo history"
    );
    let ctx = egui::Context::default();
    open_eye_diagram(&ctx, &mut app)?;
    let depth_before = undo_history_len(&app)?;
    tap_id(&ctx, &mut app, "spinbutton:Bit rate")?;
    for _ in 0..40 {
        key(&ctx, &mut app, egui::Key::ArrowUp);
    }
    assert_eq!(
        undo_history_len(&app)?,
        depth_before,
        "many arrow key steps with a full undo history should add at most one undo step"
    );
    tap_id(&ctx, &mut app, "spinbutton:Channel length")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    undo(&mut app)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    undo(&mut app)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project.components[0].value, value_before,
        "earlier edits should stay undoable after rate stepping on a full history"
    );
    Ok(())
}

#[test]
fn an_edit_between_rate_steps_keeps_its_own_undo_step() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    let part = app
        .project
        .components
        .first()
        .ok_or("the board should have a part")?;
    let (part_id, value_before) = (part.id, part.value.clone());
    let ctx = egui::Context::default();
    open_eye_diagram(&ctx, &mut app)?;
    let depth_before = undo_history_len(&app)?;
    tap_id(&ctx, &mut app, "spinbutton:Bit rate")?;
    for _ in 0..3 {
        key(&ctx, &mut app, egui::Key::ArrowUp);
    }
    app.run(
        "component.value",
        json!({"id": part_id, "value": "between-rate-steps"}),
    );
    for _ in 0..3 {
        key(&ctx, &mut app, egui::Key::ArrowUp);
    }
    assert_eq!(
        undo_history_len(&app)?,
        depth_before + 3,
        "the value edit should split the rate steps into two runs around it"
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.components[0].value, "between-rate-steps",
        "undoing the later rate steps should leave the value edit in place"
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.components[0].value, value_before,
        "the next undo should take back the value edit"
    );
    Ok(())
}

#[test]
fn arrow_key_rate_steps_update_the_stored_design_before_leaving_the_field() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    let ctx = egui::Context::default();
    open_eye_diagram(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "spinbutton:Bit rate")?;
    for _ in 0..25 {
        key(&ctx, &mut app, egui::Key::ArrowUp);
    }
    let expected_hz = app.analyze.eye.bit_rate_mbps * 1.0e6;
    let stored = app
        .project
        .eye_diagram
        .bit_rate_hz
        .ok_or("stepping the rate should write bit_rate_hz to the design")?;
    assert!(
        (stored - expected_hz).abs() < 1.0,
        "the stored bit rate should match the field while focus stays on the rate"
    );
    Ok(())
}

#[test]
fn one_undo_after_rate_stepping_restores_prior_rate() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    let ctx = egui::Context::default();
    open_eye_diagram(&ctx, &mut app)?;
    let rate_before = app.analyze.eye.bit_rate_mbps;
    let stored_before = app.project.eye_diagram.bit_rate_hz;
    tap_id(&ctx, &mut app, "spinbutton:Bit rate")?;
    for _ in 0..35 {
        key(&ctx, &mut app, egui::Key::ArrowUp);
    }
    tap_id(&ctx, &mut app, "spinbutton:Channel length")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.analyze.eye.bit_rate_mbps > rate_before,
        "the rate should rise before undo"
    );
    undo(&mut app)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        (app.analyze.eye.bit_rate_mbps - rate_before).abs() < 0.5,
        "one undo should restore the bit rate from before stepping"
    );
    assert_eq!(
        app.project.eye_diagram.bit_rate_hz, stored_before,
        "undo should restore the stored project rate"
    );
    Ok(())
}

#[test]
fn earlier_design_edits_remain_undoable_after_many_rate_steps() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    let part_id = app
        .project
        .components
        .first()
        .ok_or("the board should have a part")?
        .id;
    let value_before = app.project.components[0].value.clone();
    app.run(
        "component.value",
        json!({"id": part_id, "value": "rate-step-marker"}),
    );
    assert_eq!(
        app.project.components[0].value, "rate-step-marker",
        "the marker edit should land before rate stepping"
    );
    let ctx = egui::Context::default();
    open_eye_diagram(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "spinbutton:Bit rate")?;
    for _ in 0..35 {
        key(&ctx, &mut app, egui::Key::ArrowUp);
    }
    tap_id(&ctx, &mut app, "spinbutton:Channel length")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    undo(&mut app)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    undo(&mut app)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project.components[0].value, value_before,
        "undo should still reach the value edit from before rate stepping"
    );
    Ok(())
}

#[test]
fn undo_after_an_eye_bit_rate_change_matches_the_restored_rate() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    app.change_tab(Tab::Analyze);
    let ctx = egui::Context::default();
    press(&ctx, &mut app, "Eye diagram")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    const EYE_PRBS_ORDERS: [u8; 4] = [7, 15, 23, 31];
    let prbs_order = EYE_PRBS_ORDERS[app.analyze.eye.prbs_index.min(EYE_PRBS_ORDERS.len() - 1)];
    let at_open = app
        .analyze
        .eye
        .last
        .as_ref()
        .map(|o| o.eye_height_v)
        .ok_or("the eye page should show an estimate before the rate changes")?;
    type_into(&ctx, &mut app, "spinbutton:Bit rate", "3200")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let at_high_rate = app
        .analyze
        .eye
        .last
        .as_ref()
        .map(|o| o.eye_height_v)
        .ok_or("the eye page should show an estimate at the higher rate")?;
    assert!(
        (at_high_rate - at_open).abs() > 1e-4,
        "3200 Mb/s and the default rate should produce different eye openings on the USB channel"
    );
    undo(&mut app)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let restored_height = app
        .analyze
        .eye
        .last
        .as_ref()
        .map(|o| o.eye_height_v)
        .ok_or("undo should leave an estimate on screen")?;
    let expected = eye_estimate_height_mbps(
        prbs_order,
        app.analyze.eye.bit_rate_mbps,
        app.analyze.eye.channel_length_mm,
        app.analyze.eye.trace_width_mm,
        app.analyze.eye.dielectric_mm,
    )?;
    assert!(
        (restored_height - expected).abs() < 1e-4,
        "after undo the plot should match the restored bit rate, not the previous high-rate estimate"
    );
    assert!(
        (restored_height - at_high_rate).abs() > 1e-4,
        "after undo the plot should not still show the high-rate estimate"
    );
    Ok(())
}

#[test]
fn a_typed_eye_channel_length_survives_a_bit_rate_change() -> Result<(), String> {
    let _tall = TallScope::enter();
    let mut app = eye_board_with_usb_pair()?;
    app.change_tab(Tab::Analyze);
    let ctx = egui::Context::default();
    press(&ctx, &mut app, "Eye diagram")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let typed_length = 55.0;
    type_into(&ctx, &mut app, "spinbutton:Channel length", "55")?;
    type_into(&ctx, &mut app, "spinbutton:Bit rate", "3200")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        (app.analyze.eye.channel_length_mm - typed_length).abs() < 0.05,
        "changing bit rate should not reset a typed channel length"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_the_usb_eye_against_its_mask() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    press(&ctx, &mut app, "Eye diagram")?;
    assert!(
        paints_text(&ctx, &mut app, "Eye plot")?,
        "the eye page paints the plot card: {}",
        painted(&ctx, &mut app)
    );
    assert!(
        paints_text(&ctx, &mut app, "Teaching mask")?,
        "the plot names the mask outline: {}",
        painted(&ctx, &mut app)
    );
    let shown = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let gold = crate::theme::tokens(&ctx).gold;
    assert!(
        shown.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.stroke.width == 2.0 && r.stroke.color == gold)),
        "the plot draws the mask outline"
    );
    assert!(
        paints_text(&ctx, &mut app, "Status Pass:")?,
        "default channel controls should show a passing mask verdict, not only the tip text: {}",
        painted(&ctx, &mut app)
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_a_failing_eye_when_the_channel_is_too_lossy() -> Result<(), String> {
    let _tall = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    press(&ctx, &mut app, "Eye diagram")?;
    type_into(&ctx, &mut app, "spinbutton:Bit rate", "10000")?;
    type_into(&ctx, &mut app, "spinbutton:Channel length", "2000")?;
    assert!(
        TALL_SCREEN.with(std::cell::Cell::get),
        "type_into should not turn off the story tall scope before the final check"
    );
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Status Fail:")?,
        "a long lossy channel should show a failing mask verdict, not only Pass: {}",
        painted(&ctx, &mut app)
    );
    Ok(())
}

#[test]
fn type_into_leaves_tall_mode_on_inside_outer_tall_scope() -> Result<(), String> {
    let _outer = TallScope::enter();
    let (ctx, mut app) = analyze_open();
    press(&ctx, &mut app, "Eye diagram")?;
    type_into(&ctx, &mut app, "spinbutton:Bit rate", "1000")?;
    assert!(
        TALL_SCREEN.with(std::cell::Cell::get),
        "type_into should not turn off an outer tall scope"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_ranked_emc_risks() -> Result<(), String> {
    let _tall = TallScope::enter();
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    shared
        .lock()
        .map_err(|_| "the session is busy".to_string())?
        .project = emc_story_board()?;
    app.refresh();
    app.change_tab(Tab::Analyze);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    press(&ctx, &mut app, "EMC risks")?;
    assert_eq!(app.analyze.entry, analyze::Entry::EmcRisks);
    assert!(
        paints_text(&ctx, &mut app, "switching loop")?,
        "the highest risk should name the switching loop: {}",
        painted(&ctx, &mut app)
    );
    assert!(
        paints_text(&ctx, &mut app, "Needs measurement")?,
        "estimates should say a measurement is needed: {}",
        painted(&ctx, &mut app)
    );
    Ok(())
}

fn emc_story_board() -> Result<pcbcraft_doc::Project, String> {
    use pcbcraft_doc::{Footprint, Layer, Net, Pad, Project, Track, component_template};
    use pcbcraft_geom::Point;
    let mut p = Project::default();
    for (id, name) in [(1, "VIN"), (2, "SW"), (3, "GND"), (4, "CABLE")] {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
    }
    let at = Point::new(10.0, 10.0);
    let mut buck = component_template("buck", 10, "U1".into(), at).ok_or("buck")?;
    if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "1") {
        pn.net = Some(1);
        pn.electrical_type = "power_in".into();
    }
    if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "2") {
        pn.net = Some(2);
        pn.electrical_type = "power_out".into();
        pn.name = "SW".into();
    }
    buck.pins.push(pcbcraft_doc::Pin {
        number: "3".into(),
        name: "GND".into(),
        offset: Point::default(),
        net: Some(3),
        electrical_type: "passive".into(),
        direction: None,
        unit: 1,
        appearances: vec![],
    });
    p.components.push(buck);
    let j_at = Point::new(50.0, 5.0);
    let mut j = component_template("connector", 20, "J1".into(), j_at).ok_or("connector")?;
    if let Some(pin) = j.pins.first_mut() {
        pin.net = Some(4);
        pin.electrical_type = "bidirectional".into();
    }
    p.components.push(j);
    p.board.footprints.push(Footprint {
        id: 60,
        component: 10,
        position: at,
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![
            Pad {
                number: "1".into(),
                offset: Point::new(-1.0, 0.0),
                diameter: 1.0,
                net: Some(1),
                castellated: None,
                geometry: None,
            },
            Pad {
                number: "2".into(),
                offset: Point::new(1.0, 0.0),
                diameter: 1.0,
                net: Some(2),
                castellated: None,
                geometry: None,
            },
            Pad {
                number: "3".into(),
                offset: Point::new(0.0, -1.0),
                diameter: 1.0,
                net: Some(3),
                castellated: None,
                geometry: None,
            },
        ],
        preserved: Default::default(),
    });
    p.board.footprints.push(Footprint {
        id: 70,
        component: 20,
        position: j_at,
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 1.0,
            net: Some(4),
            castellated: None,
            geometry: None,
        }],
        preserved: Default::default(),
    });
    for (id, net, y) in [(101, 1, 0.0), (102, 2, 25.0)] {
        p.board.tracks.push(Track {
            id,
            net,
            start: Point::new(0.0, y),
            end: Point::new(30.0, y),
            width: 0.3,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
    }
    p.board.tracks.push(Track {
        id: 103,
        net: 3,
        start: Point::new(30.0, 0.0),
        end: Point::new(30.0, 25.0),
        width: 0.3,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    p.board.tracks.push(Track {
        id: 104,
        net: 4,
        start: Point::new(51.0, 5.0),
        end: Point::new(80.0, 5.0),
        width: 0.3,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    p.validate().map_err(|e| e.to_string())?;
    Ok(p)
}
