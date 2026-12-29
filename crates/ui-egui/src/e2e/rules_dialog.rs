//! Stories for Edit > Rules and checks: opening it, the results list and the strictness
//! of a check, all through the real menu, tabs and dropdowns.
//!
//! Context: issue #1052. The window is `crates/ui-egui/src/rules_dialog.rs`.
use super::super::*;
use super::support::*;

/// The sample board on the Layout tab, a few frames drawn.
fn board() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    (ctx, app)
}

/// Edit > Rules and checks…
fn open_from_menu(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    authoring::tests::tap(ctx, app, "Edit")?;
    authoring::tests::tap(ctx, app, "Rules and checks…")?;
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

/// Press and release one key.
fn key(ctx: &egui::Context, app: &mut App, key: egui::Key, modifiers: egui::Modifiers) {
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }],
            modifiers,
        );
    }
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

fn tab_key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn a_newcomer_opens_rules_and_checks_from_the_edit_menu() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_from_menu(&ctx, &mut app)?;
    assert!(app.rules_dialog.open, "the menu item opened the window");
    for words in ["Rules and checks", "Results", "Rules", "Run checks"] {
        assert!(
            paints_text(&ctx, &mut app, words)?,
            "the window shows {words}"
        );
    }
    tap_id(&ctx, &mut app, "tab:Rules")?;
    key(&ctx, &mut app, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(!app.rules_dialog.open, "Escape closes the window");
    open_from_menu(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "Switch a check off")?,
        "it opens on the tab last used"
    );
    key(&ctx, &mut app, egui::Key::Escape, egui::Modifiers::NONE);
    let chord = egui::Modifiers {
        ctrl: true,
        shift: true,
        command: true,
        ..Default::default()
    };
    key(&ctx, &mut app, egui::Key::R, chord);
    assert!(app.rules_dialog.open, "Ctrl+Shift+R opens the window");
    Ok(())
}

fn tab_to(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    for _ in 0..250 {
        let out = frame(
            ctx,
            app,
            vec![tab_key(egui::Key::Tab)],
            egui::Modifiers::NONE,
        );
        if let Some(label) = crate::a11y::audit::focused_name(ctx, &out)
            && label == name
        {
            return Ok(());
        }
    }
    Err(format!("Tab never reached {name}"))
}

fn pick_level(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    let picked = ["button", "radiobutton", "menuitem", "selectable"]
        .iter()
        .any(|role| tap_id(ctx, app, &format!("{role}:{label}")).is_ok());
    if !picked {
        authoring::tests::tap(ctx, app, label)?;
    }
    Ok(())
}

#[test]
fn a_newcomer_turns_a_signal_integrity_check_down_to_a_warning() -> Result<(), String> {
    let (ctx, mut app) = board();
    ctx.enable_accesskit();
    open_from_menu(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "tab:Rules")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "SIGNAL INTEGRITY")?,
        "the Rules tab groups signal integrity checks"
    );
    for row in [
        "Impedance target",
        "Return path",
        "Parallel crosstalk estimate",
        "Stub length",
        "Net with no probe pad",
        "Peripheral conflict",
        "Companion parts present",
    ] {
        assert!(
            paints_text(&ctx, &mut app, row)?,
            "the Signal integrity group lists {row}"
        );
    }
    tab_to(&ctx, &mut app, "Impedance target is on")?;
    tap_id(&ctx, &mut app, "combobox:Impedance target")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    pick_level(&ctx, &mut app, "Info")?;
    assert_eq!(
        app.project
            .rule_severity
            .get("impedance_target")
            .map(String::as_str),
        Some("info"),
        "Impedance target can report at info: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "combobox:Impedance target")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    pick_level(&ctx, &mut app, "Warning")?;
    assert_eq!(
        app.project
            .rule_severity
            .get("impedance_target")
            .map(String::as_str),
        Some("warning"),
        "Impedance target now reports warnings: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "checkbox:Impedance target is on")?;
    assert_eq!(
        app.project
            .rule_severity
            .get("impedance_target")
            .map(String::as_str),
        Some("off"),
        "unticking switches the check off: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_runs_checks_and_reads_the_results() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_from_menu(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Run checks")?;
    assert_eq!(
        app.message, "Checks ran again.",
        "the button ran the checks"
    );
    for words in [
        "Errors",
        "Warnings",
        "All areas",
        "Electrical",
        "Board",
        "Library",
    ] {
        assert!(
            paints_text(&ctx, &mut app, words)?,
            "the results show {words}"
        );
    }
    Ok(())
}

/// Issue #110: a mounting hole drilled with the real tool, a track routed close
/// to it, and a fab limit; Run checks names the problem in plain words.
#[test]
fn a_newcomer_is_told_a_mounting_hole_sits_too_close_to_copper() -> Result<(), String> {
    let (ctx, mut app) = board();
    app.run("board.fab_limits.set", json!({"hole_to_copper_npth": 0.4}));
    tap_strip(&ctx, &mut app, "button:Mounting hole")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.canvas_click(Point::new(-25.0, -17.0), 1.0);
    app.tool = Tool::Select;
    // The default drill is 3.2 mm, so its wall is 1.6 mm out. A 0.2 mm track
    // centred 1.95 mm out leaves 0.25 mm of air, under the 0.4 mm limit.
    let net = app.project.nets.first().ok_or("the sample has nets")?.id;
    app.run(
        "track.add",
        json!({"net":net,"start":{"x":-35.0,"y":-15.05},"end":{"x":-15.0,"y":-15.05},"width":0.2,"layer":"F.Cu"}),
    );
    app.refresh();
    assert!(
        pcbcraft_rules::drc(&app.project)
            .iter()
            .any(|f| f.code == "hole_to_copper_npth"),
        "the engine reports the close copper: {}",
        app.message
    );
    open_from_menu(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Run checks")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Unplated hole to copper")?,
        "the results name the finding in plain words: {}",
        app.message
    );
    Ok(())
}

/// Issue #110: Run checks on a hole that is too close to copper and the results
/// list shows the fix hint alongside the finding.
#[test]
fn a_newcomer_is_told_how_to_fix_a_hole_too_close_to_copper() -> Result<(), String> {
    let (ctx, mut app) = board();
    app.run("board.fab_limits.set", json!({"hole_to_copper_npth": 0.4}));
    tap_strip(&ctx, &mut app, "button:Mounting hole")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.canvas_click(Point::new(-25.0, -17.0), 1.0);
    app.tool = Tool::Select;
    let net = app.project.nets.first().ok_or("the sample has nets")?.id;
    app.run(
        "track.add",
        json!({
            "net": net,
            "start": {"x": -35.0, "y": -15.05},
            "end": {"x": -15.0, "y": -15.05},
            "width": 0.2,
            "layer": "F.Cu"
        }),
    );
    app.refresh();
    let findings = pcbcraft_rules::drc(&app.project);
    let has_finding = findings.iter().any(|f| f.code == "hole_to_copper_npth");
    assert!(
        has_finding,
        "the engine reports the close copper: {}",
        app.message
    );
    let has_hint = findings
        .iter()
        .find(|f| f.code == "hole_to_copper_npth")
        .and_then(|f| f.hint.as_ref())
        .is_some();
    assert!(has_hint, "the check provides a fix hint: {}", app.message);
    open_from_menu(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Run checks")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let hint_shown = paints_text(&ctx, &mut app, "Move the copper away from the hole.")?;
    assert!(
        hint_shown,
        "the results show how to fix it: {}",
        app.message
    );
    Ok(())
}

/// Issue #939: at 320 points wide, Show on a finding stays inside the dialog.
#[test]
fn a_newcomer_uses_show_on_a_finding_in_a_narrow_window() -> Result<(), String> {
    let narrow = egui::Vec2::new(320.0, 640.0);
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    REPLAY_SCREEN.with(|cell| cell.set(Some((narrow.x, narrow.y))));
    let result = (|| {
        for _ in 0..4 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        authoring::tests::tap(&ctx, &mut app, "Edit")?;
        authoring::tests::tap(&ctx, &mut app, "Rules and checks…")?;
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        tap_id(&ctx, &mut app, "button:Run checks")?;
        for _ in 0..4 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        let show = super::audit::controls(&ctx, &app)
            .into_iter()
            .find(|c| c.id.as_deref() == Some("button:Show"))
            .ok_or_else(|| {
                format!(
                    "a finding row still offers Show at 320 points: {}",
                    app.message
                )
            })?;
        assert!(
            show.rect.min.x >= -0.5 && show.rect.max.x <= narrow.x + 0.5,
            "Show stays inside the window: {:?}",
            show.rect
        );
        for name in [
            "button:Run checks",
            "button:Show",
            "button:Hide",
            "button:Mute",
        ] {
            let rect = super::audit::controls(&ctx, &app)
                .into_iter()
                .find(|c| c.id.as_deref() == Some(name))
                .map(|c| c.rect)
                .ok_or_else(|| format!("{name} is on screen"))?;
            assert!(
                rect.min.x >= -0.5 && rect.max.x <= narrow.x + 0.5,
                "{name} stays inside the window: {rect:?}"
            );
        }
        let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        for clipped in &out.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                let words = text.galley.text();
                assert!(
                    !words.starts_with("Rules and checks") || rect.min.x >= -0.5,
                    "the dialog starts inside the window: {words:?} at {rect:?}"
                );
            }
        }
        tap_id(&ctx, &mut app, "button:Show")?;
        for _ in 0..2 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        assert!(
            !app.rules_dialog.open,
            "Show closes the dialog: {}",
            app.message
        );
        assert!(
            app.selected.is_some(),
            "Show selects the item the finding names: {}",
            app.message
        );
        Ok(())
    })();
    REPLAY_SCREEN.with(|cell| cell.set(None));
    result
}

/// Issue #110: a check added to the engine after this window shipped must appear
/// in the strictness rows. The window reads the engine's published codes, so
/// turning the new check off makes it visible in the Off filter.
#[test]
fn a_newcomer_finds_a_newly_added_check_in_the_off_list() -> Result<(), String> {
    let (ctx, mut app) = board();
    app.run(
        "rules.severity",
        json!({"code": "hole_to_copper_pth", "severity": "off"}),
    );
    open_from_menu(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "tab:Rules")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let off_segment = ["button", "radiobutton", "menuitem", "selectable"]
        .iter()
        .find(|role| {
            paints_text(&ctx, &mut app, "Off").unwrap_or(false)
                && tap_id(&ctx, &mut app, &format!("{role}:Off")).is_ok()
        });
    if off_segment.is_none() {
        authoring::tests::tap(&ctx, &mut app, "Off")?;
    }
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Plated hole to copper")?,
        "the new check appears in the Off filter: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_switches_the_companion_parts_check_off() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    {
        let mut s = shared.lock().map_err(|_| "session lock".to_string())?;
        let id = s.project.ids().max().unwrap_or(0) + 1;
        s.project.nets.push(pcbcraft_doc::Net {
            id,
            name: "CUSTOM_BUS".into(),
            ..Default::default()
        });
        s.project.companion_rules.push(pcbcraft_doc::CompanionRule {
            id: "story".into(),
            name: "bus resistor".into(),
            net_patterns: vec!["CUSTOM_*".into()],
            required_kind: "resistor".into(),
            value_min: Some("100".into()),
            value_max: Some("150".into()),
            before_kind: None,
            anchor_kind: None,
            sink_kind: None,
            count: None,
            exactly: None,
            role: None,
            finding_code: Some("missing_series_resistor".into()),
        });
        s.revision += 1;
    }
    app.refresh();
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    open_from_menu(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Run checks")?;
    assert!(
        app.checks.to_string().contains("bus resistor"),
        "the missing part is reported: {}",
        app.checks
    );
    tap_id(&ctx, &mut app, "tab:Rules")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, "checkbox:Companion parts present is on")?;
    assert_eq!(
        app.project
            .rule_severity
            .get("missing_companion")
            .map(String::as_str),
        Some("off"),
        "the row is switched off: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "tab:Results")?;
    tap_id(&ctx, &mut app, "button:Run checks")?;
    assert!(
        !app.checks.to_string().contains("bus resistor"),
        "the finding goes away: {}",
        app.checks
    );
    Ok(())
}
