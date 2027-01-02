//! Stories for reusable schematic page copies, board repeat layout, and design blocks.

use super::super::*;
use super::support::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn fresh() -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    // A new design opens the setup window on the first run; this person has been through it.
    let preferences = Preferences {
        setup_wizard_seen: true,
        ..Preferences::default()
    };
    let mut app = App::create(shared, preferences, None, None);
    app.refresh();
    app.home_open = false;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((ctx, app))
}

fn channel_template(app: &mut App) -> Result<pcbcraft_doc::Id, String> {
    app.tool_call("schematic.new_sheet", json!({"name": "channel"}));
    let sheet = app
        .project
        .sheets
        .iter()
        .find(|s| s.name == "channel")
        .map(|s| s.id)
        .ok_or("the channel page was not added")?;
    app.run(
        "component.add",
        json!({"kind": "resistor", "reference": "R1", "position": {"x": 10.0, "y": 10.0}}),
    );
    let r1 = app.selected.ok_or("R1 was not added")?;
    app.run(
        "component.add",
        json!({"kind": "resistor", "reference": "R2", "position": {"x": 20.0, "y": 10.0}}),
    );
    let r2 = app.selected.ok_or("R2 was not added")?;
    app.run(
        "schematic.move_component",
        json!({"id": r1, "sheet": sheet}),
    );
    app.run(
        "schematic.move_component",
        json!({"id": r2, "sheet": sheet}),
    );
    app.run("net.create", json!({"name": "LOCAL"}));
    let net = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "LOCAL")
        .map(|n| n.id)
        .ok_or("the local net was not created")?;
    app.run(
        "net.connect",
        json!({
            "net": net,
            "pins": [
                {"component": r1, "pin": "1"},
                {"component": r2, "pin": "1"},
            ],
        }),
    );
    Ok(sheet)
}

fn instance_footprint_positions(
    app: &App,
    instance: pcbcraft_doc::Id,
) -> BTreeMap<pcbcraft_doc::Id, (f64, f64)> {
    let comp_ids: BTreeSet<pcbcraft_doc::Id> = app
        .project
        .components
        .iter()
        .filter(|c| c.instance == Some(instance))
        .map(|c| c.id)
        .collect();
    app.project
        .board
        .footprints
        .iter()
        .filter(|f| comp_ids.contains(&f.component))
        .map(|f| (f.component, (f.position.x, f.position.y)))
        .collect()
}

fn place_copy(ctx: &egui::Context, app: &mut App, name: &str, offset: u64) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    type_into(ctx, app, "textinput:Copy name", name)?;
    type_into(ctx, app, "spinbutton:Reference offset", &offset.to_string())?;
    authoring::tests::tap(ctx, app, &t!("schematic.instances.place"))?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

fn materialized_refs(app: &App) -> BTreeSet<String> {
    app.project
        .components
        .iter()
        .filter(|c| c.instance.is_some())
        .map(|c| c.reference.clone())
        .collect()
}

#[test]
fn a_newcomer_places_three_identical_channel_blocks() -> Result<(), String> {
    let (ctx, mut app) = fresh()?;
    channel_template(&mut app)?;
    app.show_page(0);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for (name, offset) in [("A", 0_u64), ("B", 100), ("C", 200)] {
        place_copy(&ctx, &mut app, name, offset)?;
    }
    let refs = materialized_refs(&app);
    assert_eq!(
        app.project.sheet_instances.len(),
        3,
        "three copies exist on the parent page"
    );
    assert!(refs.contains("R1") && refs.contains("R101") && refs.contains("R201"));
    assert!(refs.contains("R2") && refs.contains("R102") && refs.contains("R202"));
    assert_eq!(refs.len(), 6, "six distinct references: {refs:?}");
    let spots: BTreeSet<String> = app
        .project
        .sheet_instances
        .iter()
        .map(|i| format!("{} {}", i.entry.x, i.entry.y))
        .collect();
    assert_eq!(spots.len(), 3, "each copy gets its own spot: {spots:?}");
    Ok(())
}

#[test]
fn a_newcomer_repeats_board_layout_across_channel_copies() -> Result<(), String> {
    let (ctx, mut app) = fresh()?;
    channel_template(&mut app)?;
    app.show_page(0);
    place_copy(&ctx, &mut app, "src", 0)?;
    place_copy(&ctx, &mut app, "dst", 100)?;
    app.run("board.sync", json!({}));
    let src_inst = app
        .project
        .sheet_instances
        .iter()
        .find(|i| i.name == "src")
        .map(|i| i.id)
        .ok_or("the source copy is missing")?;
    let src_r1 = app
        .project
        .components
        .iter()
        .find(|c| c.instance == Some(src_inst) && c.reference == "R1")
        .map(|c| c.id)
        .ok_or("R1 on the source copy is missing")?;
    let src_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == src_r1)
        .map(|f| f.id)
        .ok_or("the source footprint is missing")?;
    app.run(
        "footprint.move",
        json!({"id": src_fp, "position": {"x": 12.0, "y": 14.0}}),
    );
    let src_net = app
        .project
        .nets
        .iter()
        .find(|n| n.instance == Some(src_inst))
        .map(|n| n.id)
        .ok_or("a net on the source copy is missing")?;
    app.run(
        "track.add",
        json!({
            "net": src_net,
            "start": {"x": 1.0, "y": 1.0},
            "end": {"x": 5.0, "y": 5.0},
            "width": 0.25,
        }),
    );
    let dst_inst = app
        .project
        .sheet_instances
        .iter()
        .find(|i| i.name == "dst")
        .map(|i| i.id)
        .ok_or("the target copy is missing before repeat")?;
    let fps_before = instance_footprint_positions(&app, dst_inst);
    assert!(
        !fps_before.is_empty(),
        "the target copy has footprints before repeat layout"
    );
    let tracks_before_repeat = app.project.board.tracks.len();
    authoring::tests::tap(&ctx, &mut app, "Edit")?;
    authoring::tests::tap(&ctx, &mut app, &t!("menu.edit.repeat_layout"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, &t!("schematic.instances.repeat_run"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.sheet_instances_ui.repeat_open,
        "the repeat layout window closes after it runs"
    );
    assert_ne!(
        instance_footprint_positions(&app, dst_inst),
        fps_before,
        "repeat layout moved the target footprints: {}",
        app.message
    );
    let dst_r2 = app
        .project
        .components
        .iter()
        .find(|c| c.instance == Some(dst_inst) && c.reference == "R102")
        .ok_or("R102 on the target copy is missing")?;
    let dst_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == dst_r2.id)
        .ok_or("the target R102 footprint is missing")?;
    let src_r2 = app
        .project
        .components
        .iter()
        .find(|c| c.instance == Some(src_inst) && c.reference == "R2")
        .ok_or("R2 on the source copy is missing")?;
    let src_r2_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == src_r2.id)
        .ok_or("the source R2 footprint is missing")?;
    let src_anchor_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == src_r1)
        .ok_or("the anchor footprint is missing")?;
    let rel_x = src_r2_fp.position.x - src_anchor_fp.position.x;
    let rel_y = src_r2_fp.position.y - src_anchor_fp.position.y;
    let dst_r1 = app
        .project
        .components
        .iter()
        .find(|c| c.instance == Some(dst_inst) && c.reference == "R101")
        .ok_or("R101 on the target copy is missing")?;
    let dst_r1_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == dst_r1.id)
        .ok_or("the target anchor footprint is missing")?;
    assert!(
        (dst_fp.position.x - (dst_r1_fp.position.x + rel_x)).abs() < 1e-6
            && (dst_fp.position.y - (dst_r1_fp.position.y + rel_y)).abs() < 1e-6,
        "the copied layout keeps the same relative spacing"
    );
    assert!(
        app.project.board.tracks.len() > tracks_before_repeat,
        "repeat layout copied copper onto the board"
    );
    app.tool_call("undo", json!({}));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.board.tracks.len(),
        tracks_before_repeat,
        "one undo removes the copied tracks"
    );
    assert_eq!(
        instance_footprint_positions(&app, dst_inst),
        fps_before,
        "one undo restores the target footprints"
    );
    Ok(())
}

#[test]
fn a_newcomer_saves_a_block_and_inserts_it_on_another_design() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let block = dir.path().join("channel.block.zip");
    let block_str = block.to_string_lossy().into_owned();
    let (ctx, mut app) = fresh()?;
    channel_template(&mut app)?;
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, &t!("menu.file.design_block_save"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    type_into(&ctx, &mut app, "textinput:File path", &block_str)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, &t!("menu.file.design_block_save"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(block.is_file(), "the block file was written");
    assert!(
        !app.sheet_instances_ui.block_save_open,
        "the save window closes after the file is written"
    );
    let refs_saved: BTreeSet<_> = app
        .project
        .components
        .iter()
        .filter(|c| c.sheet != 0 && c.instance.is_none())
        .map(|c| c.reference.clone())
        .collect();
    assert!(refs_saved.contains("R1") && refs_saved.contains("R2"));
    app.tool_call("new_design", json!({}));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.components.is_empty(),
        "the fresh design is empty"
    );
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, &t!("menu.file.design_block_insert"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    type_into(&ctx, &mut app, "textinput:File path", &block_str)?;
    type_into(&ctx, &mut app, "textinput:Copy name", "imported")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, &t!("menu.file.design_block_insert"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let refs: BTreeSet<String> = app
        .project
        .components
        .iter()
        .map(|c| c.reference.clone())
        .collect();
    assert!(
        refs.contains("R1") && refs.contains("R2"),
        "the inserted block brought parts: {refs:?}"
    );
    assert!(!app.project.nets.is_empty(), "nets arrived with the block");
    assert!(
        app.project
            .sheet_instances
            .iter()
            .any(|i| i.name == "imported"),
        "the first copy carries the typed name"
    );
    assert!(
        !app.sheet_instances_ui.block_insert_open,
        "the insert window closes after the block arrives"
    );
    Ok(())
}

#[test]
fn a_newcomer_in_the_browser_is_told_design_blocks_need_the_desktop() -> Result<(), String> {
    let (ctx, mut app) = fresh()?;
    app.browser = true;
    channel_template(&mut app)?;
    app.show_page(0);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let comps_before = app.project.components.len();
    let instances_before = app.project.sheet_instances.len();
    let export_path = "browser-block-export.block.zip";
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, &t!("menu.file.design_block_save"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    type_into(&ctx, &mut app, "textinput:File path", export_path)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, &t!("menu.file.design_block_save"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "cannot be used in the browser yet")?,
        "save design block should refuse in the browser: {}",
        app.message
    );
    assert!(
        !paints_text(&ctx, &mut app, "desktop app")?,
        "the refusal does not send people to the desktop app"
    );
    assert!(
        !std::path::Path::new(export_path).exists(),
        "save design block must not write a file in the browser"
    );
    assert_eq!(
        app.project.components.len(),
        comps_before,
        "save design block must not change the design in the browser"
    );
    app.message.clear();
    let import_path = "browser-block-import.block.zip";
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, &t!("menu.file.design_block_insert"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    type_into(&ctx, &mut app, "textinput:File path", import_path)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, &t!("menu.file.design_block_insert"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "cannot be used in the browser yet")?,
        "insert design block should refuse in the browser: {}",
        app.message
    );
    assert!(
        !std::path::Path::new(import_path).exists(),
        "insert design block must not read or write a file in the browser"
    );
    assert_eq!(
        app.project.sheet_instances.len(),
        instances_before,
        "insert design block must not add copies in the browser"
    );
    assert_eq!(
        app.project.components.len(),
        comps_before,
        "insert design block must not change parts in the browser"
    );
    Ok(())
}
