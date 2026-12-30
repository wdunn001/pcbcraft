//! End-to-end stories for outputs and previews from Manufacture: drawings, pours, drill maps,
//! 3D, panels and factory archives. Each `a_newcomer_*` test drives the real window like a
//! first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
use super::super::*;
use super::export::confirm_fabrication_export_if_blocked;
use super::support::*;
use crate::plot_viewer::drill_tool_message;
use std::collections::BTreeMap;

/// Code, shape and size of one aperture table row from a `%ADD…%` block, worded as the plot
/// viewer words them. The function that ends the row is left out.
fn aperture_row_from_add_chunk(chunk: &str, inch: bool) -> Option<String> {
    let chunk = chunk.trim().trim_end_matches('*').trim();
    let chunk = chunk.strip_prefix("ADD")?;
    let code_end = chunk.find(|c: char| !c.is_ascii_digit())?;
    let code: u32 = chunk[..code_end].parse().ok()?;
    let rest = &chunk[code_end..];
    let scale = if inch { 25.4 } else { 1.0 };
    if let Some(r) = rest.strip_prefix('C') {
        let d: f64 = r.trim_start_matches(',').parse().ok()?;
        let d = d * scale;
        return Some(format!("D{code} · C · {d:.3}×{d:.3} mm"));
    }
    if let Some(r) = rest.strip_prefix('R') {
        if rest.starts_with("R2") {
            return None;
        }
        let parts: Vec<&str> = r.trim_start_matches(',').split('X').collect();
        if parts.len() >= 2 {
            let w = parts[0].parse::<f64>().ok()? * scale;
            let h = parts[1].parse::<f64>().ok()? * scale;
            return Some(format!("D{code} · R · {w:.3}×{h:.3} mm"));
        }
    }
    if let Some(r) = rest.strip_prefix('O') {
        let parts: Vec<&str> = r.trim_start_matches(',').split('X').collect();
        if parts.len() >= 2 {
            let w = parts[0].parse::<f64>().ok()? * scale;
            let h = parts[1].parse::<f64>().ok()? * scale;
            return Some(format!("D{code} · O · {w:.3}×{h:.3} mm"));
        }
    }
    None
}

/// Split exported Gerber into statements the way `plot_read` does for `%ADD` lines.
fn exported_gerber_statements(text: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut extended = false;
    let mut after_comment = false;
    for ch in text.chars() {
        if ch == '%' && after_comment {
            after_comment = false;
            continue;
        }
        after_comment = false;
        match ch {
            '%' => {
                extended = !extended;
                cur.clear();
            }
            '*' => {
                let t = cur.trim();
                if !t.is_empty() {
                    after_comment = !extended && t.starts_with("G04");
                    out.push((extended, t.to_owned()));
                }
                cur.clear();
            }
            '\r' | '\n' if extended => {}
            _ => cur.push(ch),
        }
    }
    out
}

/// Aperture rows for the tables, read from exported front copper text.
fn aperture_rows_from_exported_gerber(text: &str) -> Vec<String> {
    let inch = text.contains("MOIN") && !text.contains("MOMM");
    let mut rows = Vec::new();
    for (extended, stmt) in exported_gerber_statements(text) {
        if !extended || !stmt.starts_with("ADD") {
            continue;
        }
        if let Some(row) = aperture_row_from_add_chunk(&stmt, inch) {
            rows.push(row);
        }
    }
    rows.sort();
    rows.dedup();
    rows
}

/// Drill tool rows for the tables, read from exported Excellon text.
fn drill_tool_rows_from_excellon(
    text: &str,
    catalog: &pcbcraft_text::Catalog,
) -> Result<Vec<String>, String> {
    let mut diameter: BTreeMap<u32, f64> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some(c_at) = line.find('C') else {
            continue;
        };
        if !line.starts_with('T') || line.contains('X') {
            continue;
        }
        let tool_part = &line[1..c_at];
        let tool: u32 = tool_part
            .parse()
            .map_err(|_| format!("bad drill tool line {line}"))?;
        let dia: f64 = line[c_at + 1..]
            .parse()
            .map_err(|_| format!("bad drill diameter on {line}"))?;
        diameter.insert(tool, dia);
    }
    let mut hits: BTreeMap<u32, usize> = BTreeMap::new();
    let mut current = 0u32;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('T')
            && line.len() > 1
            && !line.contains('C')
            && line[1..].chars().all(|c| c.is_ascii_digit())
        {
            current = line[1..]
                .parse()
                .map_err(|_| format!("bad drill tool select {line}"))?;
            continue;
        }
        if line.starts_with('X') && current != 0 {
            *hits.entry(current).or_default() += 1;
        }
    }
    Ok(diameter
        .iter()
        .map(|(tool, dia)| {
            drill_tool_message(
                catalog,
                *tool,
                *dia,
                hits.get(tool).copied().unwrap_or(0) as u64,
            )
        })
        .collect())
}

/// Front copper flash colour from the plot reader.
const FRONT_COPPER_RGB: [u8; 3] = [184, 115, 51];

#[test]
fn a_newcomer_prints_a_drawing_of_the_board() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let folder = std::env::temp_dir().join(format!("pcbcraftdraw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    app.make_dir = folder.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for _ in 0..6 {
        frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(egui::pos2(1300.0, 500.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -4.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    scrolled_to_at(&ctx, &mut app, "Printable drawing (PDF)", 700.0)?;
    authoring::tests::tap(&ctx, &mut app, "Printable drawing (PDF)")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        folder.join("board.pdf").is_file(),
        "one click leaves a printable drawing on disk: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Web drawing (SVG)")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        folder.join("board.svg").is_file(),
        "the web drawing lands next to the printable one: {}",
        app.message
    );
    assert!(
        app.message.contains("Web drawing saved"),
        "the app says where the drawing went: {}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}
#[test]
fn a_newcomer_pours_a_block_of_copper() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let before = app.project.board.zones.len();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "Pour copper", 700.0)?,
        "the board geometry section should offer a copper pour: {}",
        app.message
    );
    app.pour_x = 2.0;
    app.pour_y = 2.0;
    app.pour_w = 6.0;
    app.pour_h = 4.0;
    authoring::tests::tap(&ctx, &mut app, "Pour copper")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert_eq!(
        app.project.board.zones.len(),
        before + 1,
        "one rectangle of copper is poured: {}",
        app.message
    );
    let zone = app
        .project
        .board
        .zones
        .last()
        .ok_or("the pour should be on the board")?;
    assert_eq!(
        zone.net, app.pour_net,
        "the pour went to the connection picked in the box"
    );
    assert!(
        zone.outline
            .iter()
            .all(|p| p.x >= 2.0 && p.x <= 8.0 && p.y >= 2.0 && p.y <= 6.0)
            && zone.outline.iter().any(|p| (p.x - 8.0).abs() < 1e-9),
        "the copper covers exactly the rectangle that was typed"
    );
    Ok(())
}
#[test]
fn a_newcomer_fills_a_copper_area_with_vias() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice design should have a net")?;
    app.tool_call(
        "zone.place",
        json!({"net": net, "layer":"F.Cu","outline":[
            {"x":2.0,"y":2.0},{"x":8.0,"y":2.0},{"x":8.0,"y":6.0},{"x":2.0,"y":6.0},{"x":2.0,"y":2.0}
        ]}),
    );
    let zone_id = app
        .project
        .board
        .zones
        .last()
        .map(|z| z.id)
        .ok_or("the poured area should be on the board")?;
    let vias_before = app.project.board.vias.len();
    app.select(Some(zone_id));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to(&ctx, &mut app, "Fill with vias")?,
        "a chosen copper area offers to be stitched: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Fill with vias")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let stitched = app.project.board.vias.len() - vias_before;
    assert!(
        stitched >= 4,
        "a grid of connecting holes lands inside the area: {}",
        app.message
    );
    assert!(
        app.project
            .board
            .vias
            .iter()
            .rev()
            .take(stitched)
            .all(|v| v.net == net),
        "every new hole belongs to the area's connection"
    );
    Ok(())
}
#[test]
fn a_newcomer_writes_a_drill_map() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let folder = std::env::temp_dir().join(format!("pcbcraft-drill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    app.make_dir = folder.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "Drill map (CSV)", 700.0)?,
        "the make files should include a drill map: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Drill map (CSV)")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let map = folder.join("board-drill-tools.csv");
    let text = std::fs::read_to_string(&map)
        .map_err(|e| format!("the drill map should land in the make folder: {e}"))?;
    assert!(
        !text.is_empty(),
        "the drill map counts the holes on the board"
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}
#[test]
fn a_newcomer_gets_a_3d_model_of_the_board() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let folder = std::env::temp_dir().join(format!("pcbcraft3d-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    app.make_dir = folder.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for _ in 0..6 {
        frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(egui::pos2(1300.0, 500.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -4.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "BOARD DRAWINGS", 700.0)?,
        "the factory folder section should also offer a 3D look: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "3D model (Step)")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        folder.join("board.step").is_file(),
        "one click leaves a Step model on disk: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "3D viewer file")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        folder.join("board.wrl").is_file(),
        "the viewer file lands next to the model: {}",
        app.message
    );
    assert!(
        app.message.contains("3D viewer file saved"),
        "the app says where the file went: {}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}
#[test]
fn a_newcomer_plans_a_panel_of_board_copies() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for _ in 0..8 {
        frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(egui::pos2(1300.0, 500.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -4.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "PANEL PLAN", 700.0)?,
        "the factory folder section should also plan panels: {}",
        app.message
    );
    let width = app.project.board.width;
    assert!(
        scrolled_to_at(&ctx, &mut app, "Preview panel", 700.0)?,
        "the Preview panel button should come into view: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Preview panel")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "4 copies")?,
        "a two by two preview counts four boards: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "panel")?,
        "the panel's finished size is spelled out: {}",
        app.message
    );
    app.refresh();
    assert_eq!(
        app.project.board.width, width,
        "planning a panel never touches the design"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_a_two_by_two_panel_and_sees_four_placement_references() -> Result<(), String>
{
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let directory = std::env::temp_dir().join(format!("pcbcraft-panel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    app.make_dir = directory.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for _ in 0..8 {
        frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(egui::pos2(1300.0, 500.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -4.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "PANEL PLAN", 700.0)?,
        "the factory section lists panel planning: {}",
        app.message
    );
    app.panel_enabled = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Apply panel settings")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.panel.enabled,
        "apply stores enabled panel settings: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Export panel files")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let placement_path = directory.join("panel-placement.txt");
    assert!(
        placement_path.is_file(),
        "export writes panel placement beside gerbers: {}",
        app.message
    );
    let placement = std::fs::read_to_string(&placement_path).map_err(|e| e.to_string())?;
    for reference in ["J1_1", "R1_2", "D1_3", "J1_4"] {
        assert!(
            placement.contains(reference),
            "placement must suffix {reference}: {placement}"
        );
    }
    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}

#[test]
fn a_newcomer_panel_settings_survive_save_and_reopen() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.panel_enabled = true;
    app.panel_columns = 2;
    app.panel_rows = 2;
    app.panel_gap = 2.0;
    app.run("panel.set", app.panel_set_params());
    let path = std::env::temp_dir().join(format!(
        "pcbcraft-panel-save-{}.pcbcraft",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    assert!(
        app.tool_call("save", json!({"path": path.to_string_lossy()})),
        "save the design with panel settings: {}",
        app.message
    );
    let mut reopened = App::create(shared, Preferences::default(), None, None);
    assert!(
        reopened.tool_call("open", json!({"path": path.to_string_lossy()})),
        "reopen the saved design: {}",
        reopened.message
    );
    assert_eq!(reopened.project.panel.columns, 2);
    assert_eq!(reopened.project.panel.rows, 2);
    assert!(reopened.project.panel.enabled);
    assert_eq!(reopened.panel_columns, 2);
    assert_eq!(reopened.panel_rows, 2);
    let _ = std::fs::remove_file(&path);
    Ok(())
}

fn fabrication_zip_from(directory: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "a plot file has no name".to_string())?
            .to_owned();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".gbr") || lower.ends_with(".drl") {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            files.push((name, bytes));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let zip_bytes = pcbcraft_io::zip_entries(&files)?;
    let zip_path = directory.with_file_name(format!("factory-{}.zip", std::process::id()));
    std::fs::write(&zip_path, zip_bytes).map_err(|e| e.to_string())?;
    Ok(zip_path)
}

fn plot_tap_world(
    ctx: &egui::Context,
    app: &mut App,
    world: pcbcraft_geom::Point,
) -> Result<(), String> {
    // The whole page fits a tall screen, so the canvas is not below the fold.
    let _tall = TallScope::enter();
    for _ in 0..2 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    let rect = app
        .plot_viewer
        .test_canvas_rect()
        .ok_or_else(|| "the plot canvas should have a size".to_string())?;
    let screen = app.plot_viewer.screen_at(world, rect);
    tap_at(ctx, app, screen)
}

#[test]
fn a_newcomer_opens_their_factory_zip_and_hides_a_layer() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    // The practice board's starter pads write no copper flashes or holes, so give it two vias.
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice design should have a net")?;
    for x in [20.0, 36.0] {
        assert!(
            app.tool_call(
                "via.place",
                json!({"net": net, "position": {"x": x, "y": 30.0}, "diameter": 0.7, "drill": 0.3}),
            ),
            "a via should land on the practice board: {}",
            app.message
        );
    }
    app.refresh();
    let directory = std::env::temp_dir().join(format!("pcbcraft-fab-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    app.make_dir = directory.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "Copper & drill files", 700.0)?,
        "the make files section offers the copper and drill files"
    );
    authoring::tests::tap(&ctx, &mut app, "Copper & drill files")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "tab:Manufacture")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let front_copper_path = directory.join("pcb-F.Cu.gbr");
    let drill_path = directory.join("pcb-Plated.drl");
    assert!(
        front_copper_path.is_file(),
        "copper export should write front copper: {}",
        app.message
    );
    assert!(
        drill_path.is_file(),
        "copper export should write plated drills: {}",
        app.message
    );
    let front_copper_text =
        std::fs::read_to_string(&front_copper_path).map_err(|e| e.to_string())?;
    let drill_text = std::fs::read_to_string(&drill_path).map_err(|e| e.to_string())?;
    let catalog = pcbcraft_text::Catalog::english();
    let expected_apertures = aperture_rows_from_exported_gerber(&front_copper_text);
    let expected_drills = drill_tool_rows_from_excellon(&drill_text, &catalog)?;
    let zip_path = fabrication_zip_from(&directory)?;
    app.plot_viewer.folder_path = zip_path.to_string_lossy().into_owned();
    authoring::tests::tap(&ctx, &mut app, "Load")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text_tall(&ctx, &mut app, "pcb-F.Cu.gbr")?,
        "front copper should appear in the layer list: {}",
        app.message
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "pcb-B.Cu.gbr")?,
        "back copper should appear in the layer list: {}",
        app.message
    );
    assert!(
        !expected_apertures.is_empty(),
        "the board's front copper should declare apertures to check"
    );
    for row in &expected_apertures {
        assert!(
            paints_text_tall(&ctx, &mut app, row)?,
            "the aperture table should list {row}"
        );
    }
    assert!(
        !expected_drills.is_empty(),
        "the board should declare drill tools to check"
    );
    for row in &expected_drills {
        assert!(
            paints_text_tall(&ctx, &mut app, row)?,
            "the drill table should list {row}"
        );
    }
    let front_circles_before = plot_canvas_filled_circles(&ctx, &mut app, FRONT_COPPER_RGB)?;
    let front_d03_count = front_copper_text
        .lines()
        .filter(|line| line.trim().ends_with("D03*"))
        .count();
    assert_eq!(
        front_circles_before, front_d03_count,
        "canvas circles should match D03 flashes: {front_circles_before} circles, {front_d03_count} D03 lines"
    );
    let visible_before = app.plot_viewer.visible_layer_count();
    assert!(visible_before >= 2, "at least two layers should show");
    // The aperture list repeats the layer name, so press the check box by its role.
    tap_named_holding(
        &ctx,
        &mut app,
        "CheckBox pcb-F.Cu.gbr",
        egui::Modifiers::NONE,
    )?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text_tall(&ctx, &mut app, "pcb-F.Cu.gbr (hidden)")?,
        "turning a layer off should mark it hidden in the list"
    );
    assert!(
        app.plot_viewer.visible_layer_count() < visible_before,
        "one fewer layer should stay visible in the list"
    );
    let front_circles_after = plot_canvas_filled_circles(&ctx, &mut app, FRONT_COPPER_RGB)?;
    assert!(
        front_circles_after < front_circles_before,
        "hiding front copper should remove its circles from the canvas: {} before, {} after",
        front_circles_before,
        front_circles_after
    );
    authoring::tests::tap(&ctx, &mut app, "Fit view")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Measure")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.plot_viewer.measure_active(),
        "Measure should stay on until Esc"
    );
    plot_tap_world(&ctx, &mut app, pcbcraft_geom::Point::new(0.0, 0.0))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    plot_tap_world(&ctx, &mut app, pcbcraft_geom::Point::new(10.0, 0.0))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text_tall(&ctx, &mut app, "Distance: 10.000 mm")?,
        "two canvas clicks should show the distance in millimetres"
    );
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        egui::Modifiers::NONE,
    );
    assert!(
        !app.plot_viewer.measure_active(),
        "Esc should leave measure mode"
    );
    assert!(
        !paints_text_tall(&ctx, &mut app, "Distance: 10.000 mm")?,
        "Esc should clear the painted distance"
    );
    let _ = std::fs::remove_dir_all(&directory);
    let _ = std::fs::remove_file(&zip_path);
    Ok(())
}

#[test]
fn a_newcomer_makes_print_art_for_the_silkscreen() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let folder = std::env::temp_dir().join(format!("pcbcraftuv-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    app.make_dir = folder.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "Print art, top silkscreen", 700.0)?,
        "the make files list offers print art for the top silkscreen: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Print art, top silkscreen")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        folder.join("top-colour.png").is_file(),
        "one click leaves the colour picture on disk: {}",
        app.message
    );
    assert!(
        folder.join("top-white.png").is_file(),
        "the white-ink picture lands beside it: {}",
        app.message
    );
    assert!(
        folder.join("top.svg").is_file(),
        "the drawing lands beside it: {}",
        app.message
    );
    assert!(
        app.message.contains("saved in"),
        "the app says where the print art went: {}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

/// Make every kind of fabrication output from the sample board with the
/// language set to `tag`, and return each file's name and bytes in name order.
fn outputs_in(tag: &str) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
    // Every timestamp comes from one pinned clock on this thread, so the two
    // languages are compared byte for byte with nothing blanked out.
    pcbcraft_io::with_fixed_clock(1_800_000_000, || outputs_in_pinned(tag))
}

fn outputs_in_pinned(tag: &str) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.set_language(&egui::Context::default(), tag);
    app.tool_call("sample_design", json!({}));
    static RUN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let run = RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let folder =
        std::env::temp_dir().join(format!("pcbcraft-lang-{tag}-{}-{run}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.to_string_lossy().into_owned();
    for tool in [
        "gerber.export",
        "drill_chart.write",
        "bom.write",
        "placement.write",
    ] {
        if !app.tool_call(tool, json!({"path": path})) {
            return Err(format!("{tool} failed in {tag}: {}", app.message));
        }
    }
    let mut files = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(&folder)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let bytes = std::fs::read(entry.path()).map_err(|e| e.to_string())?;
        files.insert(entry.file_name().to_string_lossy().into_owned(), bytes);
    }
    let _ = std::fs::remove_dir_all(&folder);
    Ok(files)
}

/// True when every file in `names` is in both sets and has the same bytes.
fn same_files(
    english: &std::collections::BTreeMap<String, Vec<u8>>,
    german: &std::collections::BTreeMap<String, Vec<u8>>,
    wanted: impl Fn(&str) -> bool,
) -> Result<usize, String> {
    let mut compared = 0;
    for (name, bytes) in english.iter().filter(|(n, _)| wanted(n)) {
        let other = german
            .get(name)
            .ok_or_else(|| format!("{name} is missing when the language is German"))?;
        if bytes != other {
            return Err(format!("{name} differs between English and German"));
        }
        compared += 1;
    }
    Ok(compared)
}

#[test]
fn a_gerber_export_made_in_german_is_byte_identical_to_one_made_in_english() -> Result<(), String> {
    let english = outputs_in("en")?;
    let german = outputs_in("de")?;
    let count = same_files(&english, &german, |n| {
        n.ends_with(".gbr")
            || n.ends_with(".gtl")
            || n.ends_with(".gbl")
            || n.ends_with(".gko")
            || n.starts_with("board-")
    })?;
    assert!(
        count > 0,
        "the sample board should write Gerber files: {:?}",
        english.keys()
    );
    assert_eq!(
        english.keys().collect::<Vec<_>>(),
        german.keys().collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn drill_and_bom_exports_are_byte_identical_across_languages() -> Result<(), String> {
    let english = outputs_in("en")?;
    let german = outputs_in("de")?;
    let count = same_files(&english, &german, |_| true)?;
    assert!(
        english.contains_key("bom.csv"),
        "the bill of materials is written"
    );
    assert!(
        english.keys().any(|n| n.contains("drill")),
        "a drill file is written: {:?}",
        english.keys()
    );
    assert!(count >= 4, "every output file is compared, got {count}");
    Ok(())
}

#[test]
fn io_and_mcp_never_use_the_localized_formatters() -> Result<(), String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let banned = [
        "fmt_ui",
        "fmt_count_ui",
        "fmt_with_unit",
        "fmt_date_ui",
        "pcbcraft_text",
    ];
    let mut hits = Vec::new();
    let mut pending = vec![root.join("io/src"), root.join("mcp/src")];
    let mut seen = 0;
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .flatten()
        {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                seen += 1;
                let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                for word in banned {
                    if text.contains(word) {
                        hits.push(format!("{} uses {word}", path.display()));
                    }
                }
            }
        }
    }
    assert!(seen > 0, "the scan found no source files");
    assert!(
        hits.is_empty(),
        "machine output must not localize: {hits:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_silkscreen_layers_with_the_fabrication_files() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let directory = std::env::temp_dir().join(format!("pcbcraft-silk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    app.make_dir = directory.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "Copper & drill files", 700.0)?,
        "the make files section offers the copper and drill files"
    );
    authoring::tests::tap(&ctx, &mut app, "Copper & drill files")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "tab:Manufacture")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.plot_viewer.folder_path = directory.to_string_lossy().into_owned();
    authoring::tests::tap(&ctx, &mut app, "Load")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "pcb-F.SilkS.gbr")?,
        "front silkscreen should appear in the layer list: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "pcb-B.SilkS.gbr")?,
        "back silkscreen should appear in the layer list: {}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}
