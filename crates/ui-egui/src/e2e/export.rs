//! Stories for Import, Save as and Export: one dialog fed by the format registry.
//!
//! Context: issue #194 and `crates/io/src/formats.rs`. A newcomer finds a bill of
//! materials under File > Export, in a part's right-click menu and in Manufacture;
//! the File menu itself names no format.
use super::super::*;
use super::board::right_click;
use super::support::*;
use crate::file_dialogs::{FileDialogLayoutProbe, file_dialog_probe_key};
use pcbcraft_io::formats::{self, Direction, Scope};

/// The sample board on the Layout tab with a fresh make folder.
fn board(dir: &std::path::Path) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    app.make_dir = dir.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    (ctx, app)
}

/// Right-click the first part of the board.
fn right_click_first_part(ctx: &egui::Context, app: &mut App) -> Result<Id, String> {
    let fp = app
        .project
        .board
        .footprints
        .first()
        .map(|f| f.id)
        .ok_or("the sample board has no part")?;
    let at = app
        .project
        .object_position(fp)
        .ok_or("the part has no position")?;
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    let screen = pcb_screen(app, at);
    right_click(ctx, app, screen);
    Ok(fp)
}

/// Scroll the format list of the open dialog until `label` shows.
pub(crate) fn in_format_list(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
) -> Result<bool, String> {
    scrolled_to_at(ctx, app, label, 450.0)
}

/// Scroll the options column of the open dialog until `label` shows.
fn in_options_column(ctx: &egui::Context, app: &mut App, label: &str) -> Result<bool, String> {
    scrolled_to_at(ctx, app, label, 560.0)
}

const SHORT_VIEW: (f32, f32) = (1280.0, 600.0);
const NARROW_VIEW: (f32, f32) = (320.0, 640.0);

fn settle_short(ctx: &egui::Context, app: &mut App) {
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

/// Where the Export button of the dialog shows. The window title reads "Export"
/// too, so only a match below the title bar counts.
fn export_button(ctx: &egui::Context, output: &egui::FullOutput) -> Option<egui::Pos2> {
    let window = ctx.memory(|m| m.area_rect(egui::Id::new("file-dialog")))?;
    output.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(text) = &shape.shape else {
            return None;
        };
        let center = text.pos + text.galley.size() / 2.0;
        (text.galley.text() == "Export"
            && shape.clip_rect.contains(center)
            && window.contains(center)
            && center.y > window.top() + 48.0)
            .then_some(center)
    })
}

/// Turn the wheel over the options column until the Export button shows.
fn scroll_to_export_button(ctx: &egui::Context, app: &mut App) -> Option<egui::Pos2> {
    for _ in 0..100 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        if let Some(at) = export_button(ctx, &output) {
            return Some(at);
        }
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -40.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(egui::pos2(640.0, 350.0)), wheel],
            egui::Modifiers::NONE,
        );
    }
    None
}

/// The export dialog window stays inside the screen at the given size.
fn export_dialog_fits(ctx: &egui::Context, width: f32, height: f32) -> Result<(), String> {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(width, height));
    let rect = ctx
        .memory(|m| m.area_rect(egui::Id::new("file-dialog")))
        .ok_or("the export dialog should register an area")?;
    if !screen.contains_rect(rect) {
        return Err(format!(
            "the dialog should fit inside a {width} by {height} window, but its area is {rect:?}"
        ));
    }
    Ok(())
}

/// Run frames until the open dialog has kept one place and size for three
/// frames. The window grows over a dozen frames after it opens and its Export
/// button moves with it, so a press aimed at a frame in between misses it.
fn dialog_at_rest(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    let mut last = None;
    let mut still = 0;
    for _ in 0..120 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
        let rect = ctx.memory(|m| m.area_rect(egui::Id::new("file-dialog")));
        if rect.is_some() && rect == last {
            still += 1;
            if still == 3 {
                return Ok(());
            }
        } else {
            still = 0;
        }
        last = rect;
    }
    Err("the export dialog never came to rest".into())
}

pub(crate) fn file_export(ctx: &egui::Context, app: &mut App, entry: &str) -> Result<(), String> {
    authoring::tests::tap(ctx, app, "File")?;
    authoring::tests::tap(ctx, app, "Export")?;
    authoring::tests::tap(ctx, app, entry)?;
    dialog_at_rest(ctx, app)
}

/// When fabrication export is blocked on the sample board, press Export anyway.
pub(crate) fn confirm_fabrication_export_if_blocked(
    ctx: &egui::Context,
    app: &mut App,
) -> Result<(), String> {
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    if app.fabrication_export_confirm.open {
        tap_label(ctx, app, "Export anyway")?;
        for _ in 0..4 {
            frame(ctx, app, vec![], egui::Modifiers::NONE);
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_exports_a_bom_from_the_file_menu() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "Bill of materials")?;
    assert!(
        paints_text(&ctx, &mut app, "Group identical parts")?
            && paints_text(&ctx, &mut app, "Preview")?
            && paints_text(&ctx, &mut app, "Generic CSV")?,
        "the dialog shows the options and a preview"
    );
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    let text = std::fs::read_to_string(dir.path().join("bom.csv")).map_err(|e| e.to_string())?;
    assert!(
        text.starts_with("Reference,Value,Footprint,MPN,Manufacturer,Quantity"),
        "the file has the columns the dialog showed: {text}"
    );
    assert!(text.lines().count() > 1, "and at least one part row");
    Ok(())
}

fn file_dialog_probe(ctx: &egui::Context) -> FileDialogLayoutProbe {
    ctx.data(|d| d.get_temp(file_dialog_probe_key()))
        .unwrap_or_default()
}

/// True when the last preview column is fully visible or a horizontal scroll bar shows.
fn bom_preview_last_column_ok(probe: &FileDialogLayoutProbe) -> bool {
    let (Some(last), Some(inner)) = (probe.bom_last_header, probe.bom_preview_inner) else {
        return false;
    };
    if inner.contains_rect(last) {
        return true;
    }
    probe.bom_preview_horizontal_bar
}

fn settled_bom_export_preview(ctx: &egui::Context, app: &mut App) {
    for _ in 0..6 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

#[test]
fn a_newcomer_sees_every_bill_column_or_a_scroll_bar_in_the_export_dialog() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    REPLAY_SCREEN.with(|cell| cell.set(Some(SHORT_VIEW)));
    let result = (|| {
        settle_short(&ctx, &mut app);
        file_export(&ctx, &mut app, "Bill of materials")?;
        settled_bom_export_preview(&ctx, &mut app);
        assert!(
            paints_text(&ctx, &mut app, "Quantity")?,
            "the default bill lists a quantity column"
        );
        let probe = file_dialog_probe(&ctx);
        assert!(
            bom_preview_last_column_ok(&probe),
            "the last column should be readable or show a horizontal scroll bar: {probe:?}"
        );
        Ok(())
    })();
    REPLAY_SCREEN.with(|cell| cell.set(None));
    result
}

#[test]
fn a_newcomer_on_a_narrow_window_can_reach_the_last_bill_column() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    REPLAY_SCREEN.with(|cell| cell.set(Some(NARROW_VIEW)));
    let result = (|| {
        settle_short(&ctx, &mut app);
        file_export(&ctx, &mut app, "Bill of materials")?;
        settled_bom_export_preview(&ctx, &mut app);
        let initial = file_dialog_probe(&ctx);
        let inner = initial
            .bom_preview_inner
            .ok_or("the bill preview should record its viewport at narrow size")?;
        assert!(
            initial.bom_preview_content_width > inner.width() + 0.5,
            "the bill columns should be wider than the preview at narrow size"
        );
        assert!(
            initial.bom_preview_horizontal_bar,
            "a solid horizontal scroll bar should reserve space under the preview: {initial:?}"
        );
        let mut reached = false;
        for step in 0..160 {
            let probe = file_dialog_probe(&ctx);
            let inner = probe
                .bom_preview_inner
                .ok_or("the bill preview should record its viewport")?;
            if let Some(last) = probe.bom_last_header
                && inner.contains_rect(last)
            {
                reached = true;
                break;
            }
            let lane = egui::pos2(inner.left() + 8.0, inner.center().y);
            let delta = if step < 80 { 48.0 } else { -48.0 };
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(delta, 0.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            };
            frame(
                &ctx,
                &mut app,
                vec![egui::Event::PointerMoved(lane), wheel],
                egui::Modifiers::NONE,
            );
        }
        assert!(
            reached,
            "scroll the bill preview sideways until the last column is fully visible"
        );
        Ok(())
    })();
    REPLAY_SCREEN.with(|cell| cell.set(None));
    result
}

#[test]
fn a_newcomer_exports_a_bom_from_a_part_right_click() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    right_click_first_part(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "Export BOM…")?,
        "the part menu offers a bill of materials"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Export BOM for selection…")?,
        "one part selected: no selection entry"
    );
    authoring::tests::tap(&ctx, &mut app, "Export BOM…")?;
    assert!(app.edit.dialog.open, "the Export dialog opens");
    assert_eq!(app.edit.dialog.format, "bom", "on the bill of materials");
    assert!(
        app.edit.dialog.only.is_empty(),
        "with every part, not a selection"
    );
    Ok(())
}

#[test]
fn a_newcomer_excludes_a_part_from_the_bom() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    let before = app.bom_row_count();
    let fp = right_click_first_part(&ctx, &mut app)?;
    let reference = app
        .project
        .footprint(fp)
        .and_then(|f| app.project.component(f.component))
        .map(|c| c.reference.clone())
        .ok_or("no reference")?;
    authoring::tests::tap(&ctx, &mut app, "Exclude from BOM")?;
    assert!(app.part_excluded(fp), "the part now carries the flag");
    let after = app.bom_row_count();
    assert!(
        after < before || before == 0,
        "the list shrank: {before} to {after}"
    );
    file_export(&ctx, &mut app, "Bill of materials")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    let text = std::fs::read_to_string(dir.path().join("bom.csv")).map_err(|e| e.to_string())?;
    assert!(
        !text.lines().skip(1).any(|l| l
            .split(',')
            .any(|c| c.trim_matches('"').split(", ").any(|r| r == reference))),
        "{reference} is not in the file: {text}"
    );
    right_click_first_part(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "Include in BOM")?,
        "the menu now offers to put it back"
    );
    authoring::tests::tap(&ctx, &mut app, "Include in BOM")?;
    assert!(!app.part_excluded(fp), "and it comes back");
    Ok(())
}

#[test]
fn a_newcomer_sees_the_bom_in_manufacture() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    app.change_tab(Tab::PlotFiles);
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Bill of materials")? && paints_text(&ctx, &mut app, " rows")?,
        "Manufacture lists the bill with its row count"
    );
    authoring::tests::tap(&ctx, &mut app, "Preview")?;
    assert!(
        paints_text(&ctx, &mut app, "Bill of materials preview")?,
        "Preview opens the whole list"
    );
    // The output jobs that include `bom` write the same list, leaving out excluded parts.
    let component = app
        .project
        .components
        .first()
        .map(|c| (c.id, c.reference.clone()))
        .ok_or("no part")?;
    app.set_bom_exclusion(&[component.0], true);
    app.tool_call(
        "output_job.add",
        json!({"name": "assembly", "kinds": ["bom"]}),
    );
    let out = dir.path().join("job");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    app.tool_call(
        "output_job.run",
        json!({"name": "assembly", "directory": out.to_string_lossy()}),
    );
    let text = std::fs::read_to_string(out.join("bom.csv")).map_err(|e| e.to_string())?;
    assert!(
        !text.contains(&component.1),
        "the job's list leaves {} out: {text}",
        component.1
    );
    Ok(())
}

#[test]
fn a_newcomer_finds_every_export_format_in_export_as() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    // The list scrolls inside the dialog, so a newcomer reads it top to bottom.
    for (group, list) in formats::grouped(Direction::Export, Scope::Output) {
        assert!(
            in_format_list(&ctx, &mut app, group.label())?,
            "heading {}",
            group.label()
        );
        for f in list {
            assert!(
                in_format_list(&ctx, &mut app, f.label)?,
                "{} is listed",
                f.label
            );
        }
    }
    for project_format in formats::listed(Direction::Export, Scope::Project) {
        assert!(
            !paints_text(&ctx, &mut app, project_format.label)?,
            "{} belongs to Save as, not Export",
            project_format.label
        );
    }
    assert!(
        in_format_list(&ctx, &mut app, "Packages")?
            && in_format_list(&ctx, &mut app, "Prototype fab (Gerber + drill)")?
            && !paints_text(&ctx, &mut app, "No packages yet.")?,
        "the Packages group lists the bundled packages"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_more_and_sees_every_format() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    assert!(
        app.edit.dialog.open && app.edit.dialog.format.is_empty(),
        "nothing preselected"
    );
    assert!(paints_text(&ctx, &mut app, "Pick a format on the left.")?);
    app.edit.dialog.open = false;
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Import")?;
    authoring::tests::tap(&ctx, &mut app, "More…")?;
    for f in formats::listed(Direction::Import, Scope::Parts) {
        assert!(
            paints_text(&ctx, &mut app, f.label)?,
            "{} can be imported",
            f.label
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_exports_from_a_common_item_with_the_dialog_preconfigured() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    for f in formats::listed(Direction::Export, Scope::Output)
        .into_iter()
        .filter(|f| f.common)
    {
        assert!(
            paints_text(&ctx, &mut app, f.label)?,
            "{} is a common entry",
            f.label
        );
    }
    authoring::tests::tap(&ctx, &mut app, "Pick and place")?;
    assert_eq!(
        app.edit.dialog.format, "placement",
        "the dialog opens on that format"
    );
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        std::fs::read_dir(dir.path())
            .map_err(|e| e.to_string())?
            .any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().contains("placement"))),
        "one press writes the file: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_the_placement_file_with_a_bottom_part() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.select(Some(10));
    app.refresh();
    app.make_dir = dir.path().to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_properties_segment(&ctx, &mut app, "Side", 1, 2)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let side = app
        .project
        .footprint(10)
        .map(|f| f.board_side())
        .ok_or("the practice part should still be on the board")?;
    assert_eq!(
        side,
        pcbcraft_doc::Layer::Back,
        "the flipped part sits on the bottom"
    );
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    authoring::tests::tap(&ctx, &mut app, "Pick and place")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let files: Vec<_> = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("placement"))
        .collect();
    assert_eq!(files.len(), 1, "one placement file was written");
    let text = std::fs::read_to_string(files[0].path()).map_err(|e| e.to_string())?;
    assert!(
        text.lines()
            .nth(4)
            .map(|h| h.contains("Side"))
            .unwrap_or(false),
        "the placement file has a Side column"
    );
    let flipped = app
        .project
        .footprint(10)
        .and_then(|fp| app.project.component(fp.component))
        .map(|c| c.reference.clone())
        .ok_or("the flipped part should have a reference")?;
    let has_bottom = text
        .lines()
        .any(|l| l.contains(&flipped) && l.contains(",B,"));
    assert!(has_bottom, "the flipped part is listed as bottom");
    let has_top = text.lines().any(|l| l.contains(",T,"));
    assert!(has_top, "at least one other part is listed as top");
    Ok(())
}
#[test]
fn a_newcomer_repeats_a_recent_export_with_its_options() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    app.open_dialog(file_dialogs::Mode::Export, Some("bom"), None, vec![]);
    app.edit
        .dialog
        .values
        .insert("File type".into(), "tsv".into());
    app.edit
        .dialog
        .values
        .insert("Group identical parts".into(), "false".into());
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    assert!(
        dir.path().join("bom.tsv").exists(),
        "first export: {}",
        app.message
    );
    std::fs::remove_file(dir.path().join("bom.tsv")).map_err(|e| e.to_string())?;
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    assert!(paints_text(&ctx, &mut app, "Recent")?, "a Recent heading");
    authoring::tests::tap(&ctx, &mut app, "Bill of materials (TSV, one row per part)")?;
    assert_eq!(
        app.edit.dialog.values.get("File type").map(String::as_str),
        Some("tsv"),
        "its options come back"
    );
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    assert!(
        dir.path().join("bom.tsv").exists(),
        "one press repeats it: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_saves_the_project_and_exports_a_bom() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Save as…")?;
    assert!(
        paints_text(&ctx, &mut app, "PCBCraft project")?
            && paints_text(&ctx, &mut app, "Project archive")?
            && !paints_text(&ctx, &mut app, "Bill of materials")?,
        "Save as lists whole-project formats only"
    );
    let target = dir.path().join("mine.pcbcraft");
    app.edit.dialog.path = target.to_string_lossy().into_owned();
    authoring::tests::tap(&ctx, &mut app, "Save")?;
    assert!(target.exists(), "the project is saved: {}", app.message);
    file_export(&ctx, &mut app, "Bill of materials")?;
    assert!(
        !paints_text(&ctx, &mut app, "PCBCraft project")?,
        "Export lists made-from-the-project formats only"
    );
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    assert!(dir.path().join("bom.csv").exists(), "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_gets_a_bring_up_checklist_for_the_board() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    authoring::tests::tap(&ctx, &mut app, "Bring-up test plan")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    let md =
        std::fs::read_to_string(dir.path().join("bring-up-plan.md")).map_err(|e| e.to_string())?;
    assert!(
        md.contains("Bring-up plan") && md.contains("Power rails"),
        "the markdown checklist covers rails: {md}"
    );
    assert!(
        md.contains("Programming and debug headers"),
        "the markdown checklist names the header pins: {md}"
    );
    assert!(
        md.contains("Continuity pairs"),
        "the markdown checklist names the continuity pairs: {md}"
    );
    assert!(
        md.contains("Nets without a probe pad"),
        "the markdown checklist names nets with no probe pad: {md}"
    );
    let csv =
        std::fs::read_to_string(dir.path().join("bring-up-plan.csv")).map_err(|e| e.to_string())?;
    assert!(
        csv.contains("SECTION") && csv.contains("rail"),
        "the csv mirrors the plan: {csv}"
    );
    assert!(
        csv.contains("header"),
        "the csv lists the header pins: {csv}"
    );
    assert!(
        md.contains("What to check if wrong"),
        "the markdown plan names what to check when a reading is off: {md}"
    );
    assert!(
        md.contains("Source"),
        "the markdown plan labels where each expected voltage came from: {md}"
    );
    assert!(
        csv.contains("If the reading is not near"),
        "the csv lists what to check for each rail: {csv}"
    );
    Ok(())
}

fn design_with_uncovered_probe_net(shared: &pcbcraft_mcp::SharedSession) -> Result<Id, String> {
    let geometry = pcbcraft_library::FootprintPad {
        number: "1".into(),
        pad_type: "smd".into(),
        shape: "circle".into(),
        position: pcbcraft_geom::Point::default(),
        rotation: 0.0,
        size: pcbcraft_geom::Point::new(0.6, 0.6),
        layers: vec!["F.Cu".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    };
    let mut s = shared.lock().map_err(|_| "session lock".to_string())?;
    let net_id = 2_u64;
    let part_id = 11_u64;
    let fp_id = 21_u64;
    s.project.nets.push(pcbcraft_doc::Net {
        id: net_id,
        name: "I2C_SDA".into(),
        ..Default::default()
    });
    s.project.components.push(pcbcraft_doc::Component {
        id: part_id,
        reference: "U1".into(),
        value: "U".into(),
        kind: "library".into(),
        position: pcbcraft_geom::Point::default(),
        rotation: 0.0,
        pins: vec![pcbcraft_doc::Pin {
            number: "1".into(),
            net: Some(net_id),
            ..Default::default()
        }],
        units: vec![],
        library_symbol: None,
        library_footprint: Some(pcbcraft_doc::LibraryFootprint {
            library: "test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "TP".into(),
                pads: vec![geometry.clone()],
                ..Default::default()
            },
        }),
        fields: vec![],
        sheet: 0,
        compliance: Default::default(),
        part: None,
        sourcing: Default::default(),
        instance: Default::default(),
        prototype: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
    });
    s.project.board.footprints.push(pcbcraft_doc::Footprint {
        id: fp_id,
        component: part_id,
        position: pcbcraft_geom::Point::new(5.0, 5.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![pcbcraft_doc::Pad {
            number: "1".into(),
            offset: pcbcraft_geom::Point::default(),
            diameter: 0.6,
            net: Some(net_id),
            castellated: None,
            geometry: Some(geometry),
        }],
        preserved: Default::default(),
    });
    s.project.parameters.insert(
        "probe_min_pad_mm".into(),
        pcbcraft_doc::Parameter {
            value: 0.8,
            note: String::new(),
        },
    );
    s.project.board.width = 60.0;
    s.project.board.height = 40.0;
    s.project.validate()?;
    let project = s.project.clone();
    s.replace(project).map_err(|e| e.to_string())?;
    Ok(net_id)
}

#[test]
fn a_newcomer_adds_a_test_point_for_an_uncovered_net() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    let net_id = design_with_uncovered_probe_net(&shared)?;
    app.refresh();
    app.make_dir = dir.path().to_string_lossy().into_owned();
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    for _ in 0..6 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let summary = t!("props.testpoint_coverage.summary", covered = 0, total = 1);
    assert!(
        paints_text(&ctx, &mut app, &summary)?,
        "Manufacture Properties lists probe coverage"
    );
    assert!(
        paints_text(&ctx, &mut app, "I2C_SDA")?,
        "the uncovered net is named in Properties"
    );
    let ids = super::support::controls_tall(&ctx, &mut app);
    let add_pad_gate =
        super::audit::fold_label(&t!("props.testpoint_add_pad.name", name = "I2C_SDA"));
    assert!(
        ids.iter().any(|id| id.contains(&add_pad_gate)),
        "the button says which net it adds a pad to: {ids:?}"
    );
    authoring::tests::tap(&ctx, &mut app, "Add pad")?;
    assert_eq!(app.tab, Tab::Pcb, "Add pad opens the Layout tab");
    assert!(matches!(app.tool, Tool::Pad), "Add pad arms the Pad tool");
    assert_eq!(
        app.pad_draft.net,
        Some(net_id),
        "the pad draft is tied to the uncovered net"
    );
    let before = app.project.board.footprints.len();
    app.canvas_click(pcbcraft_geom::Point::new(-20.0, -10.0), 1.0);
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.project.board.footprints.len() > before,
        "a click on the board places the pad: {}",
        app.message
    );
    let on_net = app.project.board.footprints.iter().any(|f| {
        f.pads
            .iter()
            .any(|p| p.net == Some(net_id) && p.diameter >= 0.79)
    });
    assert!(on_net, "the new pad sits on I2C_SDA with probe size");
    Ok(())
}

#[test]
fn a_newcomer_exports_the_per_net_signal_integrity_results() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    // The SI export is in the full list, not the common items.
    file_export(&ctx, &mut app, "More…")?;
    authoring::tests::tap(&ctx, &mut app, "Signal integrity results (CSV)")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    let results = std::fs::read_to_string(dir.path().join("si-net-results.csv"))
        .map_err(|e| e.to_string())?;
    assert!(
        results.contains("NET,CLASS") && results.contains("IMPEDANCE_OHM"),
        "the per-net results list nets with impedance columns: {results}"
    );
    // The impedance table is a separate export used in the fab package.
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    authoring::tests::tap(&ctx, &mut app, "More…")?;
    authoring::tests::tap(&ctx, &mut app, "Impedance table (CSV)")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    let table = std::fs::read_to_string(dir.path().join("impedance-table.csv"))
        .map_err(|e| e.to_string())?;
    assert!(
        table.contains("method:"),
        "the impedance table states its method: {table}"
    );
    Ok(())
}
#[test]
fn a_newcomer_sees_no_format_in_the_file_menu() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    authoring::tests::tap(&ctx, &mut app, "File")?;
    for word in ["Open…", "Import", "Save", "Save as…", "Export"] {
        assert!(paints_text(&ctx, &mut app, word)?, "File has {word}");
    }
    for f in formats::FORMATS {
        assert!(
            !paints_text(&ctx, &mut app, f.label)?,
            "the File menu names no format, but shows {}",
            f.label
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_picks_a_naming_style_and_sees_the_file_names() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "Copper and drill files")?;
    let stem = pcbcraft_io::gerber_preset::file_stem(&app.project);
    assert!(
        paints_text(&ctx, &mut app, "pcb-F.Cu.gbr")?,
        "the preview starts with the project names"
    );
    authoring::tests::tap(&ctx, &mut app, "Three-letter extensions")?;
    assert!(
        paints_text(&ctx, &mut app, &format!("{stem}.GTL"))?
            && paints_text(&ctx, &mut app, &format!("{stem}.GKO"))?,
        "the preview now lists the three-letter names"
    );
    authoring::tests::tap(&ctx, &mut app, "One file")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    for name in [format!("{stem}.GTL"), format!("{stem}.GBL")] {
        assert!(
            dir.path().join(&name).is_file(),
            "{name} was written: {}",
            app.message
        );
    }
    assert!(
        !dir.path().join(format!("{stem}-NPTH.XLN")).exists(),
        "one drill file means no separate non-plated file"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_a_fab_package_from_export() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    // The window sizes itself over a few frames; the Packages group is the last in the list.
    let listed = in_format_list(&ctx, &mut app, "Prototype fab (Gerber + drill)")?;
    assert!(listed, "the fab package is listed under Packages");
    authoring::tests::tap(&ctx, &mut app, "Prototype fab (Gerber + drill)")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    // The package is now picked but not exported; tap the Export button.
    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let zip = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.ends_with("-fab-A.zip"))
        .ok_or("no fab zip was written into the make folder")?;
    let bytes = std::fs::read(dir.path().join(&zip)).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("manifest.json"),
        "the zip carries its manifest"
    );
    assert!(
        text.contains(".GTL") && text.contains(".TXT"),
        "Protel-style layer and drill names"
    );
    assert!(!app.edit.dialog.open, "the dialog closes after the export");
    Ok(())
}

#[test]
fn a_newcomer_sees_package_preview_in_dialog() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    // The window sizes itself over a few frames; the Packages group is the last in the list.
    let listed = in_format_list(&ctx, &mut app, "Prototype fab (Gerber + drill)")?;
    assert!(listed, "the fab package is listed under Packages");
    authoring::tests::tap(&ctx, &mut app, "Prototype fab (Gerber + drill)")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.edit.dialog.package_pick, "fab_prototype",
        "picking the package sets package_pick"
    );
    assert!(
        app.edit.dialog.open,
        "the dialog is still open after picking"
    );
    // No zip should exist yet; the package is only picked, not exported.
    let zips: Vec<String> = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with("-fab-A.zip"))
        .collect();
    assert!(zips.is_empty(), "no fab zip exists before exporting");
    // Now tap Export to actually write the package.
    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let zip = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.ends_with("-fab-A.zip"))
        .ok_or("no fab zip was written after exporting")?;
    assert!(
        std::fs::read(dir.path().join(&zip)).is_ok(),
        "the zip file is readable"
    );
    assert!(!app.edit.dialog.open, "the dialog closes after exporting");
    Ok(())
}

#[test]
fn a_newcomer_exports_an_assembly_package() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    let listed = in_format_list(&ctx, &mut app, "Assembly, online prototype house")?;
    assert!(listed, "the assembly prototype package is listed");
    authoring::tests::tap(&ctx, &mut app, "Assembly, online prototype house")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let entries: Vec<_> = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let has_bom = entries.iter().any(|n| n.contains("-bom-A"));
    let has_cpl = entries.iter().any(|n| n.contains("-cpl-A"));
    assert!(has_bom, "the bom file was written");
    assert!(has_cpl, "the cpl file was written");
    assert!(!app.edit.dialog.open, "the dialog closes after the export");
    Ok(())
}

#[test]
fn a_newcomer_exports_the_bill_of_materials_as_a_spreadsheet() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    let listed = in_format_list(&ctx, &mut app, "Bill of materials, spreadsheet")?;
    assert!(listed, "the spreadsheet bill of materials is listed");
    authoring::tests::tap(&ctx, &mut app, "Bill of materials, spreadsheet")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let book = names
        .iter()
        .find(|n| n.ends_with("-bom-A.xlsx"))
        .ok_or_else(|| {
            format!(
                "no spreadsheet after exporting: {names:?} / {}",
                app.message
            )
        })?;
    let bytes = std::fs::read(dir.path().join(book)).map_err(|e| e.to_string())?;
    assert!(bytes.starts_with(b"PK"), "the spreadsheet is a zip archive");
    assert!(
        names.iter().any(|n| n.ends_with("-bom-grouped-A.csv")),
        "the grouped list is written beside it: {names:?}"
    );
    assert!(!app.edit.dialog.open, "the dialog closes after the export");
    Ok(())
}

#[test]
fn a_newcomer_exports_a_solder_paste_stencil_package() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    let listed = in_format_list(&ctx, &mut app, "Solder paste stencil")?;
    assert!(listed, "the stencil package is listed");
    authoring::tests::tap(&ctx, &mut app, "Solder paste stencil")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.edit.dialog.package_pick, "stencil",
        "the stencil package is picked"
    );
    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let zip = names
        .iter()
        .find(|n| n.ends_with("-stencil-A.zip"))
        .cloned()
        .ok_or_else(|| {
            format!(
                "no stencil zip after exporting: {names:?} / {}",
                app.message
            )
        })?;
    assert!(
        std::fs::read(dir.path().join(&zip)).is_ok(),
        "the zip file is readable"
    );
    assert!(!app.edit.dialog.open, "the dialog closes after exporting");
    Ok(())
}

#[test]
fn a_newcomer_opens_an_interchange_board_file() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }

    // Count parts before import.
    let parts_before = app.project.components.len();

    // Open the Import dialog.
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Import")?;
    authoring::tests::tap(&ctx, &mut app, "Board interchange file")?;
    assert!(app.edit.dialog.open, "the Import dialog opens");
    assert_eq!(
        app.edit.dialog.format, "board_interchange",
        "on the Board interchange file"
    );

    // Set the file path.
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../io/tests/fixtures/board_import_simple_2layer.kicad_pcb");
    app.edit.dialog.path = fixture.to_string_lossy().into_owned();

    // Run the import.
    authoring::tests::tap(&ctx, &mut app, "Import")?;
    assert!(!app.edit.dialog.open, "the dialog closes after the import");

    // Verify the board was imported.
    let parts_after = app.project.components.len();
    // The import replaces the open design with the file's board: the file holds one resistor, the sample three parts.
    assert_eq!(
        parts_after, 1,
        "the design is now the file's board with its one resistor"
    );
    assert_ne!(parts_after, parts_before, "the sample design was replaced");

    // Verify undo restores the prior design.
    app.tool_call("undo", json!({}));
    let parts_after_undo = app.project.components.len();
    assert_eq!(
        parts_after_undo, parts_before,
        "undo restores the prior design"
    );

    Ok(())
}

#[test]
fn a_newcomer_opens_an_existing_schematic() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Schematic);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }

    // Count parts before import.
    let parts_before = app.project.components.len();

    // Open the Import dialog.
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Import")?;
    authoring::tests::tap(&ctx, &mut app, "Schematic interchange file")?;
    assert!(app.edit.dialog.open, "the Import dialog opens");
    assert_eq!(
        app.edit.dialog.format, "schematic_interchange",
        "on the Schematic interchange file"
    );

    // Set the file path.
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../io/tests/fixtures/schematic_import_flat.kicad_sch");
    app.edit.dialog.path = fixture.to_string_lossy().into_owned();

    // Run the import.
    authoring::tests::tap(&ctx, &mut app, "Import")?;
    assert!(!app.edit.dialog.open, "the dialog closes after the import");

    // Verify the schematic was imported.
    let parts_after = app.project.components.len();
    // The import replaces the open design with the file's schematic: the file holds two resistors.
    assert_eq!(
        parts_after, 2,
        "the design is now the file's schematic with its two resistors"
    );
    assert_ne!(parts_after, parts_before, "the sample design was replaced");

    // Verify the net count.
    let nets = app.project.nets.len();
    assert!(
        nets >= 1,
        "the imported schematic has at least one net, got {}",
        nets
    );

    // Verify undo restores the prior design.
    app.tool_call("undo", json!({}));
    let parts_after_undo = app.project.components.len();
    assert_eq!(
        parts_after_undo, parts_before,
        "undo restores the prior design"
    );

    Ok(())
}

#[test]
fn a_newcomer_exports_a_compliance_report() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    let listed = in_format_list(&ctx, &mut app, "Compliance data report")?;
    assert!(
        listed,
        "the compliance report is listed under Documentation"
    );
    authoring::tests::tap(&ctx, &mut app, "Compliance data report")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let path = dir.path().join("compliance-report.md");
    assert!(path.exists(), "no report was written: {}", app.message);
    let first = std::fs::read(&path).map_err(|e| e.to_string())?;
    std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    file_export(&ctx, &mut app, "More…")?;
    in_format_list(&ctx, &mut app, "Compliance data report")?;
    authoring::tests::tap(&ctx, &mut app, "Compliance data report")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let second = std::fs::read(&path).map_err(|e| e.to_string())?;
    assert_eq!(first, second, "two exports are byte identical");
    let text = String::from_utf8(first).map_err(|e| e.to_string())?;
    assert!(
        !text.to_ascii_lowercase().contains("product is compliant"),
        "the report never claims the product is compliant"
    );
    assert!(
        text.contains("data-quality aid"),
        "the report names itself a data-quality aid"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_a_complete_fab_package() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    let listed = in_format_list(&ctx, &mut app, "Complete fab package")?;
    assert!(listed, "the complete fab package is listed under Packages");
    authoring::tests::tap(&ctx, &mut app, "Complete fab package")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    // The package is now picked but not exported; tap the Export button.
    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let zip = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.ends_with("-fab-complete-A.zip"))
        .ok_or("no complete fab zip was written into the make folder")?;
    let bytes = std::fs::read(dir.path().join(&zip)).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("manifest.json"),
        "the zip carries its manifest"
    );
    assert!(
        text.contains(".GTL") && text.contains(".TXT"),
        "Protel-style layer and drill names"
    );
    assert!(
        text.contains("bom"),
        "the package includes the bill of materials"
    );
    assert!(
        text.contains("cpl"),
        "the package includes the pick and place file"
    );
    assert!(!app.edit.dialog.open, "the dialog closes after the export");
    Ok(())
}

/// Open Export > More..., pick the complete fab package and press Export package.
fn export_complete_fab_package(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    pick_complete_fab_package(ctx, app)?;
    authoring::tests::tap(ctx, app, "Export package")?;
    confirm_fabrication_export_if_blocked(ctx, app)?;
    Ok(())
}

/// Open Export > More... and pick the complete fab package, leaving the dialog open.
fn pick_complete_fab_package(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    file_export(ctx, app, "More…")?;
    let listed = in_format_list(ctx, app, "Complete fab package")?;
    assert!(listed, "the complete fab package is listed under Packages");
    authoring::tests::tap(ctx, app, "Complete fab package")?;
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

#[test]
fn a_newcomer_exports_twice_picks_the_first_package_and_finds_the_changed_part_in_the_notes()
-> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    export_complete_fab_package(&ctx, &mut app)?;
    let zip = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().ends_with("-fab-complete-A.zip"))
        .ok_or("no complete fab zip was written into the make folder")?;
    let first = dir.path().join("first-export.zip");
    std::fs::rename(&zip, &first).map_err(|e| e.to_string())?;

    // The design changes between the two exports: one part leaves the bill of materials.
    let part = app
        .project
        .components
        .first()
        .ok_or("the sample board has a part")?;
    let (id, reference) = (part.id, part.reference.clone());
    assert!(
        app.tool_call("component.set_in_bom", json!({"id": id, "in_bom": false})),
        "the part leaves the bill of materials: {}",
        app.message
    );

    pick_complete_fab_package(&ctx, &mut app)?;
    authoring::tests::tap(&ctx, &mut app, "Previous package")?;
    assert!(
        app.chooser_open(),
        "the Previous package button opens the chooser"
    );
    tap_id(&ctx, &mut app, "button:first-export.zip")?;
    tap_id(&ctx, &mut app, "button:Use this package")?;
    assert!(
        !app.chooser_open(),
        "the chooser closes once a package is taken"
    );
    assert!(
        app.edit
            .dialog
            .previous_package
            .ends_with("first-export.zip"),
        "the dialog remembers the package that was picked: {}",
        app.edit.dialog.previous_package
    );
    assert!(
        paints_text(&ctx, &mut app, "first-export.zip")?,
        "the dialog shows the name of the picked package"
    );

    // Clearing forgets the pick; picking again brings it back.
    authoring::tests::tap(&ctx, &mut app, "Clear previous package")?;
    assert!(
        app.edit.dialog.previous_package.is_empty(),
        "Clear previous package forgets the pick"
    );
    authoring::tests::tap(&ctx, &mut app, "Previous package")?;
    tap_id(&ctx, &mut app, "button:first-export.zip")?;
    tap_id(&ctx, &mut app, "button:Use this package")?;

    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let second = std::fs::read_dir(dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().ends_with("-fab-complete-A.zip"))
        .ok_or_else(|| format!("the second export wrote no zip: {}", app.message))?;
    let bytes = std::fs::read(&second).map_err(|e| e.to_string())?;
    let notes = pcbcraft_io::package_stored_zip_entries(&bytes)?
        .into_iter()
        .find(|(name, _)| name.contains("-revision-notes-"))
        .map(|(_, bytes)| String::from_utf8_lossy(&bytes).into_owned())
        .ok_or("the second package holds revision notes")?;
    assert!(
        notes.contains(&format!("Removed parts: {reference}")),
        "the notes name {reference} as removed since the first package: {notes}"
    );
    assert!(
        !notes.contains("no previous export was supplied"),
        "the notes compare with the first package: {notes}"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_a_placement_file_split_by_side() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (_ctx, mut app) = board(dir.path());
    // Create a placement artifact with a split-by-side flavour.
    app.run(
        "artifact.add",
        json!({
            "name": "Placement split",
            "kind": "placement",
            "path": "placement.csv",
            "settings": { "flavour": "cpl_inch" }
        }),
    );
    app.refresh();
    let artifact = app
        .project
        .artifacts
        .iter()
        .find(|a| a.name == "Placement split")
        .ok_or_else(|| format!("the placement artifact should exist: {}", app.message))?;
    // Export it.
    app.run(
        "artifact.export",
        json!({"id": artifact.id, "directory": dir.path().to_string_lossy()}),
    );
    app.refresh();
    // A split flavour writes a folder with one file per side. Each file on disk is the flavour's
    // own output for that side.
    let flavour = pcbcraft_io::bundled_placement_flavours()?
        .into_iter()
        .find(|f| f.id == "cpl_inch")
        .ok_or("the cpl_inch flavour is bundled")?;
    let expected = pcbcraft_io::placement_flavoured(
        &app.project,
        &flavour,
        &pcbcraft_io::PlacementOptions::default(),
    )?;
    assert!(
        expected.files.len() >= 2,
        "the cpl_inch flavour splits the file by side"
    );
    let folder = dir.path().join("placement.csv");
    for (name, text) in &expected.files {
        let on_disk = std::fs::read_to_string(folder.join(name))
            .map_err(|e| format!("the side file {name} was not written: {e}"))?;
        assert_eq!(
            &on_disk, text,
            "the file {name} on disk is the flavour's own output"
        );
    }
    assert_ne!(
        expected.files[0].1,
        pcbcraft_io::placement_text(&app.project)?,
        "a flavour changes the file from the classic placement file"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_the_board_to_solidcraft() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    let listed = in_format_list(&ctx, &mut app, "SolidCraft project")?;
    assert!(listed, "SolidCraft is listed under Exchange");
    authoring::tests::tap(&ctx, &mut app, "SolidCraft project")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let scraft = dir.path().join("board.solidcraft");
    assert!(
        scraft.exists(),
        "board.solidcraft was written: {}",
        app.message
    );
    let text = std::fs::read_to_string(&scraft).map_err(|e| e.to_string())?;
    assert!(
        text.contains("\"format\"") && text.contains("solidcraft/22"),
        "the file has the SolidCraft format stamp"
    );
    assert!(
        text.contains("org.pcbcraft"),
        "the file carries the PCBCraft metadata key"
    );
    Ok(())
}

#[test]
fn a_newcomer_scrolls_bom_export_options_in_a_short_window() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    REPLAY_SCREEN.with(|cell| cell.set(Some(SHORT_VIEW)));
    let result = (|| {
        settle_short(&ctx, &mut app);
        file_export(&ctx, &mut app, "Bill of materials")?;
        settle_short(&ctx, &mut app);
        export_dialog_fits(&ctx, SHORT_VIEW.0, SHORT_VIEW.1)?;
        let before = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            export_button(&ctx, &before).is_none(),
            "the export button starts below the fold in a short window"
        );
        let button = scroll_to_export_button(&ctx, &mut app)
            .ok_or("the right column scrolls until the export button is reachable")?;
        tap_at(&ctx, &mut app, button)?;
        settle_short(&ctx, &mut app);
        let text =
            std::fs::read_to_string(dir.path().join("bom.csv")).map_err(|e| e.to_string())?;
        assert!(
            text.starts_with("Reference,Value,Footprint,MPN,Manufacturer,Quantity"),
            "the bill of materials file was written after scrolling: {text}"
        );
        Ok(())
    })();
    REPLAY_SCREEN.with(|cell| cell.set(None));
    result
}

#[test]
fn a_newcomer_scrolls_a_package_export_in_a_short_window() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    REPLAY_SCREEN.with(|cell| cell.set(Some(SHORT_VIEW)));
    let result = (|| {
        settle_short(&ctx, &mut app);
        file_export(&ctx, &mut app, "More…")?;
        assert!(
            in_format_list(&ctx, &mut app, "Prototype fab (Gerber + drill)")?,
            "the fab package is listed under Packages"
        );
        authoring::tests::tap(&ctx, &mut app, "Prototype fab (Gerber + drill)")?;
        settle_short(&ctx, &mut app);
        export_dialog_fits(&ctx, SHORT_VIEW.0, SHORT_VIEW.1)?;
        assert!(
            in_options_column(&ctx, &mut app, "Export package")?,
            "the right column scrolls until the package export button is reachable"
        );
        authoring::tests::tap(&ctx, &mut app, "Export package")?;
        confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
        let found: Vec<String> = std::fs::read_dir(dir.path())
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            found.iter().any(|n| n.ends_with("-fab-A.zip")),
            "the package zip was written after scrolling: {found:?} / {}",
            app.message
        );
        Ok(())
    })();
    REPLAY_SCREEN.with(|cell| cell.set(None));
    result
}

fn make_folder_entries(dir: &std::path::Path) -> Result<Vec<String>, String> {
    Ok(std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect())
}

/// Scroll the Settings page to the make files section and press its copper and drill button.
fn press_copper_and_drill(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    assert!(
        scrolled_to_at(ctx, app, "Copper & drill files", 700.0)?,
        "the make files section offers the copper and drill files"
    );
    authoring::tests::tap(ctx, app, "Copper & drill files")?;
    settle_short(ctx, app);
    Ok(())
}

fn export_confirm_painted(ctx: &egui::Context, app: &mut App) -> Result<bool, String> {
    Ok(app.fabrication_export_confirm.open
        && paints_text(ctx, app, "Check findings before export")?)
}

#[test]
fn a_newcomer_sees_fabrication_confirm_over_the_export_dialog() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "Copper and drill files")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    settle_short(&ctx, &mut app);
    assert!(
        app.edit.dialog.open,
        "the export dialog stays open while the confirm step shows"
    );
    assert!(
        export_confirm_painted(&ctx, &mut app)?,
        "the confirm step paints above the export dialog"
    );
    tap_label(&ctx, &mut app, "Go back")?;
    settle_short(&ctx, &mut app);
    assert!(
        app.edit.dialog.open && !export_confirm_painted(&ctx, &mut app)?,
        "go back closes the confirm step but keeps the export dialog"
    );
    assert!(
        make_folder_entries(dir.path())?.is_empty(),
        "go back writes nothing to the make folder"
    );
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    settle_short(&ctx, &mut app);
    assert!(
        export_confirm_painted(&ctx, &mut app)?,
        "export can be offered again after go back"
    );
    tap_label(&ctx, &mut app, "Export anyway")?;
    settle_short(&ctx, &mut app);
    let names = make_folder_entries(dir.path())?;
    assert!(
        names
            .iter()
            .any(|n| n.ends_with(".gbr") || n.ends_with(".GTL") || n.ends_with(".drl")),
        "export anyway from the dialog writes fabrication files: {names:?} / {}",
        app.message
    );
    assert!(
        !app.edit.dialog.open,
        "a successful export anyway from the dialog closes it"
    );
    Ok(())
}

#[test]
fn a_newcomer_can_back_out_of_package_export_confirm_in_the_dialog() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    file_export(&ctx, &mut app, "More…")?;
    assert!(
        in_format_list(&ctx, &mut app, "Prototype fab (Gerber + drill)")?,
        "the fab package is listed"
    );
    authoring::tests::tap(&ctx, &mut app, "Prototype fab (Gerber + drill)")?;
    settle_short(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    settle_short(&ctx, &mut app);
    assert!(
        export_confirm_painted(&ctx, &mut app)?,
        "package export waits on the confirm step"
    );
    tap_label(&ctx, &mut app, "Go back")?;
    settle_short(&ctx, &mut app);
    assert!(
        !export_confirm_painted(&ctx, &mut app)?
            && app.edit.dialog.open
            && make_folder_entries(dir.path())?
                .iter()
                .all(|n| !n.ends_with("-fab-A.zip")),
        "go back leaves the dialog open and writes no package"
    );
    authoring::tests::tap(&ctx, &mut app, "Export package")?;
    settle_short(&ctx, &mut app);
    tap_label(&ctx, &mut app, "Export anyway")?;
    settle_short(&ctx, &mut app);
    let zips: Vec<String> = make_folder_entries(dir.path())?
        .into_iter()
        .filter(|n| n.ends_with("-fab-A.zip"))
        .collect();
    assert_eq!(
        zips.len(),
        1,
        "export anyway writes the package once: {zips:?} / {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_copper_after_confirm_when_the_make_folder_is_missing() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let make = dir.path().join("not_created_yet");
    let (ctx, mut app) = board(dir.path());
    app.make_dir = make.to_string_lossy().into_owned();
    assert!(!make.exists(), "the make folder does not exist yet");
    app.change_tab(Tab::Settings);
    settle_short(&ctx, &mut app);
    press_copper_and_drill(&ctx, &mut app)?;
    tap_label(&ctx, &mut app, "Export anyway")?;
    settle_short(&ctx, &mut app);
    assert!(make.is_dir(), "export anyway creates the make folder");
    let names = make_folder_entries(&make)?;
    assert!(
        names
            .iter()
            .any(|n| n.ends_with(".gbr") || n.ends_with(".drl")),
        "copper and drill files land in the new folder: {names:?} / {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_is_told_about_an_unrouted_net_before_export() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    app.change_tab(Tab::Settings);
    settle_short(&ctx, &mut app);
    press_copper_and_drill(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "Unrouted nets:")?,
        "the confirm step names open nets"
    );
    assert!(
        make_folder_entries(dir.path())
            .unwrap_or_default()
            .is_empty(),
        "going no further yet writes nothing"
    );
    tap_label(&ctx, &mut app, "Go back")?;
    settle_short(&ctx, &mut app);
    assert!(
        !export_confirm_painted(&ctx, &mut app)?,
        "go back closes the confirm step"
    );
    press_copper_and_drill(&ctx, &mut app)?;
    tap_label(&ctx, &mut app, "Export anyway")?;
    settle_short(&ctx, &mut app);
    let names = make_folder_entries(dir.path())?;
    assert!(
        names
            .iter()
            .any(|n| n.ends_with(".gbr") || n.ends_with(".drl")),
        "export anyway writes fabrication files: {names:?} / {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_clean_board_exports_at_once() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase.pcbcraft");
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("open", json!({"path": path.to_string_lossy()}));
    app.make_dir = dir.path().to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    settle_short(&ctx, &mut app);
    app.change_tab(Tab::Settings);
    settle_short(&ctx, &mut app);
    press_copper_and_drill(&ctx, &mut app)?;
    assert!(
        !paints_text(&ctx, &mut app, "Check findings before export")?,
        "a routed board exports without the confirm step"
    );
    let names = make_folder_entries(dir.path())?;
    assert!(
        names
            .iter()
            .any(|n| n.ends_with(".gbr") || n.ends_with(".drl")),
        "the files were written immediately: {names:?} / {}",
        app.message
    );
    Ok(())
}
