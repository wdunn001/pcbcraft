//! Accessibility gate for `cargo xtask a11y`.
//! Walks tabs, About and menus via AccessKit.
//! Counts duplicate names and keyboard reach.
//! # Rules
//! - Counts compare to `a11y-ratchet.txt` and may only decrease.
//! - Set `PCBCRAFT_A11Y_REPORT=<dir>` to write `report.json` for the job summary.
//! # Dependencies
//! - crates/ui-egui/src/e2e/a11y-ratchet.txt
//! - crates/ui-egui/src/e2e/support.rs
//! - crates/ui-egui/src/a11y.rs
//! - xtask/src/a11y.rs reads the report
//! # Do not
//! - Raise a count to make the gate pass. Fix the control instead.
//! - File an issue and say so in the line when the count cannot drop yet.

use super::super::bottom_sheet::SheetTab;
use super::super::*;
use super::support::*;
use std::collections::{BTreeMap, BTreeSet};

/// Counts for one screen.
#[derive(Debug, Default, Clone)]
pub(crate) struct Row {
    pub screen: String,
    pub controls: usize,
    pub unnamed: usize,
    pub duplicate_names: usize,
    pub undersized: usize,
    pub unreached: usize,
    pub trapped: bool,
    pub colour_only_status: usize,
    pub focus_order: usize,
    pub duplicate_list: Vec<String>,
    pub undersized_list: Vec<String>,
    /// Each Tab step that moves up or left, as `from -> to`.
    pub focus_list: Vec<String>,
}

/// Interactive nodes of one frame: id, name, parent id, disabled.
fn interactive(
    out: &egui::FullOutput,
) -> Vec<(u64, egui::accesskit::Role, String, Option<u64>, bool)> {
    let Some(update) = &out.platform_output.accesskit_update else {
        return Vec::new();
    };
    let mut parent: BTreeMap<u64, u64> = BTreeMap::new();
    for (id, node) in &update.nodes {
        for child in node.children() {
            parent.insert(child.0, id.0);
        }
    }
    update
        .nodes
        .iter()
        .filter(|(_, n)| a11y::audit::needs_name(n.role()))
        .map(|(id, n)| {
            (
                id.0,
                n.role(),
                n.label().unwrap_or_default().trim().to_owned(),
                parent.get(&id.0).copied(),
                n.is_disabled(),
            )
        })
        .collect()
}

/// Measure the screen the app shows now.
fn measure(ctx: &egui::Context, app: &mut App, screen: &str) -> Row {
    let rects = interactive_rects(ctx, app);
    let out = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let nodes = interactive(&out);
    let mut row = Row {
        screen: screen.to_owned(),
        controls: nodes.len(),
        ..Row::default()
    };
    row.unnamed = nodes.iter().filter(|n| n.2.is_empty()).count();
    let mut groups: BTreeMap<(Option<u64>, String, String), usize> = BTreeMap::new();
    for (_, role, name, parent, _) in &nodes {
        if !name.is_empty() {
            *groups
                .entry((*parent, format!("{role:?}"), name.clone()))
                .or_default() += 1;
        }
    }
    row.duplicate_names = groups.values().filter(|n| **n > 1).count();
    row.duplicate_list = groups
        .iter()
        .filter(|(_, n)| **n > 1)
        .map(|((_, role, name), n)| format!("{role} `{name}` x{n}"))
        .collect();
    let exempt = crate::target_size::exemptions().unwrap_or_default();
    row.undersized_list = crate::target_size::undersized_targets(&rects, App::MIN_TARGET)
        .into_iter()
        .filter(|l| !exempt.iter().any(|(e, _)| l.contains(e.as_str())))
        .collect();
    row.undersized = row.undersized_list.len();
    row.colour_only_status = count_colour_only_status(&out, app);
    let names = nodes.iter().map(|n| (n.0, n.2.clone())).collect();
    row.focus_list = check_focus_order(ctx, app, nodes.len(), &names);
    row.focus_order = row.focus_list.len();
    // Keyboard reach: press Tab and note every control that takes focus.
    let wanted: BTreeSet<u64> = nodes.iter().filter(|n| !n.4).map(|n| n.0).collect();
    let mut reached = BTreeSet::new();
    let mut last = None;
    let mut stuck = 0;
    for _ in 0..(nodes.len() + 8).min(160) {
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, app, vec![tab], egui::Modifiers::NONE);
        let now = ctx.memory(|m| m.focused()).map(|id| id.accesskit_id().0);
        if let Some(id) = now {
            reached.insert(id);
        }
        stuck = if now == last { stuck + 1 } else { 0 };
        last = now;
        if stuck >= 3 {
            break;
        }
    }
    row.trapped = stuck >= 3 && wanted.len() > 2;
    row.unreached = wanted.difference(&reached).count();
    row
}

/// Status and image nodes with no text label rely on colour alone. Hidden decorative nodes do not count.
pub(crate) fn count_colour_only_status(out: &egui::FullOutput, _app: &mut App) -> usize {
    let Some(update) = &out.platform_output.accesskit_update else {
        return 0;
    };
    let mut count = 0;
    for (_, node) in update.nodes.iter() {
        if node.is_hidden() {
            continue;
        }
        if matches!(
            node.role(),
            egui::accesskit::Role::Status | egui::accesskit::Role::Image
        ) && node.label().unwrap_or_default().is_empty()
        {
            count += 1;
        }
    }
    count
}

/// Walk the Tab order and list the steps that move up or left.
fn check_focus_order(
    ctx: &egui::Context,
    app: &mut App,
    node_count: usize,
    names: &BTreeMap<u64, String>,
) -> Vec<String> {
    let mut violations = Vec::new();
    let mut last_rect: Option<egui::Rect> = None;
    let mut last_name = String::new();
    for _ in 0..node_count.min(160) {
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, app, vec![tab], egui::Modifiers::NONE);
        let Some(id) = ctx.memory(|m| m.focused()) else {
            break;
        };
        let Some(resp) = ctx.read_response(id) else {
            break;
        };
        let center = resp.rect.center();
        let name = format!(
            "`{}` at {:.0},{:.0}",
            names
                .get(&id.accesskit_id().0)
                .map_or("drawing", String::as_str),
            center.x,
            center.y
        );
        if let Some(prev) = last_rect {
            let prev_center = prev.center();
            if center.y < prev_center.y - 10.0
                || ((center.y - prev_center.y).abs() < 10.0 && center.x < prev_center.x - 10.0)
            {
                violations.push(format!("{last_name} -> {name}"));
            }
        }
        last_rect = Some(resp.rect);
        last_name = name;
    }
    violations
}

/// The same agents to install on every computer, so the counts do not follow what it has.
pub(crate) fn no_agent() -> pcbcraft_assistant::AcpDetection {
    let missing = |id, name, install| pcbcraft_assistant::AcpMissing { id, name, install };
    pcbcraft_assistant::AcpDetection {
        missing: vec![
            missing("example", "Example agent", "npm install -g example-agent"),
            missing("second", "Second agent", "npm install -g second-agent"),
        ],
        ..Default::default()
    }
}

pub(crate) fn practice() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.assistant.agent_detection = Some(no_agent());
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (ctx, app)
}

/// Visit every screen a person reaches without typing: each tab, the lower dock's
/// second page, the Findings sheet on Layout, the start page, the About dialog and
/// each menu. `setup` runs on a fresh app before it is drawn; `visit` is called with
/// the screen's name.
pub(crate) fn each_screen(
    setup: &dyn Fn(&mut App),
    visit: &mut dyn FnMut(&str, &egui::Context, &mut App),
) -> Result<(), String> {
    for tab in [
        Tab::Files,
        Tab::Schematic,
        Tab::Pcb,
        Tab::Board3d,
        Tab::Settings,
        Tab::PlotFiles,
    ] {
        let (ctx, mut app) = practice();
        setup(&mut app);
        app.change_tab(tab);
        visit(&format!("{tab:?}"), &ctx, &mut app);
    }
    for (name, entry) in [
        ("Rule sets", analyze::Entry::RuleSets),
        ("Net classes", analyze::Entry::NetClasses),
    ] {
        let (ctx, mut app) = practice();
        setup(&mut app);
        app.analyze.entry = entry;
        app.change_tab(Tab::Analyze);
        visit(name, &ctx, &mut app);
    }
    let (ctx, mut app) = practice();
    setup(&mut app);
    app.change_tab(Tab::Pcb);
    app.preferences.aside_lower_tab = 1;
    visit("Pcb, lower dock page 2", &ctx, &mut app);
    let (ctx, mut app) = practice();
    setup(&mut app);
    app.change_tab(Tab::Pcb);
    app.open_sheet(SheetTab::Findings);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let run = super::audit::fold_label(&t!("sheet.run_checks"));
    tap_id(&ctx, &mut app, &format!("button:{run}"))?;
    visit("Pcb, Findings sheet", &ctx, &mut app);
    let (ctx, mut app) = practice();
    setup(&mut app);
    app.home_open = true;
    visit("Start page", &ctx, &mut app);
    let (ctx, mut app) = practice();
    setup(&mut app);
    app.about_open = true;
    visit("About dialog", &ctx, &mut app);
    for menu in ["File", "Edit", "View", "Help"] {
        let (ctx, mut app) = practice();
        authoring::tests::tap(&ctx, &mut app, menu)?;
        setup(&mut app);
        visit(&format!("{menu} menu"), &ctx, &mut app);
    }
    Ok(())
}

/// Every screen, measured.
pub(crate) fn walk() -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    each_screen(&|_| {}, &mut |name, ctx, app| {
        rows.push(measure(ctx, app, name))
    })?;
    Ok(rows)
}

/// `kind | screen | count | reason` lines of the ratchet file.
fn ratchet() -> Vec<(String, String, usize)> {
    include_str!("a11y-ratchet.txt")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let p: Vec<&str> = l.splitn(4, '|').map(str::trim).collect();
            Some((
                p.first()?.to_string(),
                p.get(1)?.to_string(),
                p.get(2)?.parse().ok()?,
            ))
        })
        .collect()
}

/// Write the per-screen table for the job summary when asked.
fn write_report(rows: &[Row]) {
    let Ok(dir) = std::env::var("PCBCRAFT_A11Y_REPORT") else {
        return;
    };
    let list: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            json!({
                "screen": r.screen, "controls": r.controls, "unnamed": r.unnamed,
                "duplicate_names": r.duplicate_names, "undersized": r.undersized,
                "unreached": r.unreached, "trapped": r.trapped,
                "colour_only_status": r.colour_only_status,
                "focus_order": r.focus_order,
                "duplicates": r.duplicate_list,
            })
        })
        .collect();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(
        std::path::Path::new(&dir).join("report.json"),
        serde_json::to_string_pretty(&list).unwrap_or_default(),
    );
}

#[test]
fn the_walk_covers_the_findings_sheet_on_layout() -> Result<(), String> {
    let mut screens = Vec::new();
    each_screen(&|_| {}, &mut |name, _ctx, _app| {
        screens.push(name.to_owned());
    })?;
    assert!(
        screens.iter().any(|s| s == "Pcb, Findings sheet"),
        "the accessibility walk must open the Findings sheet on Layout: {screens:?}"
    );
    Ok(())
}

#[test]
fn a11y_walk_stays_within_the_ratchet() -> Result<(), String> {
    let rows = walk()?;
    write_report(&rows);
    assert!(
        rows.iter().map(|r| r.controls).sum::<usize>() > 100,
        "the walk should find real controls"
    );
    let allowed = ratchet();
    let limit = |kind: &str, screen: &str| {
        allowed
            .iter()
            .find(|(k, s, _)| k == kind && s == screen)
            .map_or(0, |(_, _, n)| *n)
    };
    let mut now_lines = Vec::new();
    let mut problems = Vec::new();
    for r in &rows {
        if r.undersized > limit("undersized", &r.screen) {
            problems.push(format!("{}: {}", r.screen, r.undersized_list.join("; ")));
        }
        if r.duplicate_names > limit("duplicate-name", &r.screen) {
            problems.push(format!("{}: {}", r.screen, r.duplicate_list.join("; ")));
        }
        for (kind, now) in [
            ("duplicate-name", r.duplicate_names),
            ("unreached-by-tab", r.unreached),
            ("focus-trap", usize::from(r.trapped)),
            ("undersized", r.undersized),
            ("colour-only", r.colour_only_status),
            ("focus-order", r.focus_order),
        ] {
            if now > 0 {
                now_lines.push(format!("{kind} | {} | {now} | ", r.screen));
            }
            let max = limit(kind, &r.screen);
            if now > max {
                problems.push(format!("{} on {}: {now}, allowed {max}", kind, r.screen));
                if kind == "focus-order" {
                    problems.push(format!("  {}", r.focus_list.join("\n  ")));
                }
            } else if now < max {
                problems.push(format!(
                    "{} on {}: now {now}, file says {max}; lower the count",
                    kind, r.screen
                ));
            }
        }
    }
    for (kind, screen, _) in &allowed {
        if !rows.iter().any(|r| &r.screen == screen) {
            problems.push(format!("ratchet names unknown screen `{screen}` ({kind})"));
        }
    }
    assert!(
        problems.is_empty(),
        "accessibility counts moved:\n{}\ncurrent lines for a11y-ratchet.txt:\n{}",
        problems.join("\n"),
        now_lines.join("\n")
    );
    Ok(())
}

#[test]
fn reduce_motion_switches_off_fades_and_collapses() -> Result<(), String> {
    let (ctx, mut app) = practice();
    app.preferences.reduced_motion = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(ctx.global_style().animation_time, 0.0);
    app.preferences.reduced_motion = false;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(ctx.global_style().animation_time > 0.0);
    Ok(())
}
