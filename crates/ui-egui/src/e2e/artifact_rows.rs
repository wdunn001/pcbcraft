//! Stories for artifact rows in the Layers tree: the files a layer makes sit
//! under that layer, say when they are out of date, and open in Manufacture.
use super::super::*;
use super::export::confirm_fabrication_export_if_blocked;
use super::layers::pcb_app;
use super::support::*;
use crate::selection::{Level, Selection};
use std::sync::atomic::{AtomicUsize, Ordering};

fn add_plots(app: &mut App) -> Result<(Id, Id), String> {
    // `cargo test` runs these tests as threads of one process, so each call needs
    // its own folder or one test removes the folder another is writing into.
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("pcbcraftrows-{}-{call}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    app.make_dir = folder.to_string_lossy().into_owned();
    app.run(
        "artifact.add",
        json!({"name": "Top copper plot", "kind": "copper_plot", "path": "pcb-F.Cu.gbr", "layers": ["F.Cu"]}),
    );
    app.run(
        "artifact.add",
        json!({"name": "Bottom placement", "kind": "placement", "path": "placement.txt", "settings": {"side": "bottom"}}),
    );
    app.refresh();
    let copper = app
        .project
        .artifacts
        .iter()
        .find(|a| a.kind == "copper_plot")
        .map(|a| a.id)
        .ok_or("the copper plot record should exist")?;
    let place = app
        .project
        .artifacts
        .iter()
        .find(|a| a.kind == "placement")
        .map(|a| a.id)
        .ok_or("the placement record should exist")?;
    Ok((copper, place))
}

fn tree_rows(app: &App) -> Vec<String> {
    let hidden: Vec<String> = vec![];
    let rel = crate::selection::relations(&app.project, &app.subject);
    let mut view = app.tree.clone();
    let stale = view.stale_ids(&app.project, app.revision);
    let env = layers_tree::Env {
        project: &app.project,
        tab: layers_tree::TreeTab::Layout,
        colours: app.colours(),
        hidden: &hidden,
        focus: None,
        selected: app.selected,
        subject: Some(&app.subject),
        relations: Some(&rel),
        target: app.current_target(),
        revision: app.revision,
        parts_selected: 0,
        show_empty: false,
        stale: Some(&stale),
    };
    layers_tree::rows(&env, &mut view)
        .iter()
        .map(|r| r.key.clone())
        .collect()
}

#[test]
fn a_newcomer_sees_which_files_a_layer_makes() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (copper, place) = add_plots(&mut app)?;
    app.tree.expanded.insert("side:bottom/components".into());
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let keys = tree_rows(&app);
    let want_copper = format!("side:top/copper/artifact:copper_plot:{copper}");
    let want_place = format!("side:bottom/components/artifact:placement:{place}");
    assert!(
        keys.contains(&want_copper),
        "the copper plot sits under top copper: {keys:?}"
    );
    assert!(
        keys.contains(&want_place),
        "the bottom placement file sits under the bottom parts: {keys:?}"
    );
    assert!(
        !keys
            .iter()
            .any(|k| k.starts_with("side:top/components/artifact:")),
        "nothing is listed under the top parts: {keys:?}"
    );
    assert!(
        paints_text(&ctx, &mut app, "Top copper plot")?,
        "the row is on screen: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Out of date")?,
        "a file never made reads out of date: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_an_artifact_go_stale_after_moving_a_track() -> Result<(), String> {
    // The plot stamps a creation time, so the clock is pinned to compare files.
    pcbcraft_io::with_fixed_clock(1_800_000_000, stale_story)?;
    Ok(())
}

fn stale_story() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (copper, _) = add_plots(&mut app)?;
    tap_id(&ctx, &mut app, "button:Top copper plot, Out of date")?;
    assert_eq!(
        app.subject,
        Selection::Artifact(format!("copper_plot:{copper}")),
        "pressing the row picks the artifact"
    );
    for words in ["Copper plot", "pcb-F.Cu.gbr", "Out of date"] {
        assert!(
            scrolled_to(&ctx, &mut app, words)?,
            "Properties shows {words:?}: {}",
            app.message
        );
    }
    authoring::tests::tap(&ctx, &mut app, "Make this file")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    app.refresh();
    assert!(
        app.project
            .artifacts
            .iter()
            .any(|a| a.generated_hash.is_some()),
        "making the file stamps the record: {}",
        app.message
    );
    assert_eq!(
        app.subject,
        Selection::Artifact(format!("copper_plot:{copper}"))
    );
    assert!(
        scrolled_to(&ctx, &mut app, "Up to date")?,
        "Properties says the file is up to date: {}",
        app.message
    );
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice design should have a net")?;
    app.run(
        "track.add",
        json!({"net": net, "start": [3.0, 3.0], "end": [9.0, 3.0], "width": 0.3, "layer": "F.Cu"}),
    );
    app.refresh();
    app.select_subject(Selection::Artifact(format!("copper_plot:{copper}")));
    assert!(
        scrolled_to(&ctx, &mut app, "Out of date")?,
        "a new track on the plotted layer marks the file out of date: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Make this file")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        scrolled_to(&ctx, &mut app, "Up to date")?,
        "making the file again clears the mark: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_a_layers_drill_file_from_the_tree() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (copper, _) = add_plots(&mut app)?;
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice design should have a net")?;
    app.run(
        "via.place",
        json!({"net": net, "position": {"x": 12.0, "y": 12.0}, "diameter": 0.7, "drill": 0.3}),
    );
    app.select(None);
    app.refresh();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let drill = tree_rows(&app)
        .into_iter()
        .find(|k| k.starts_with("drills/artifact:drill:"))
        .ok_or("the drills row lists the drill file")?;
    let rest = drill.trim_start_matches("drills/artifact:").to_owned();
    assert!(
        paints_text(&ctx, &mut app, "Drill L1 to L2")?,
        "the drill file row is on screen: {}",
        app.message
    );
    // Pick the copper plot, then show it in Manufacture.
    tap_id(&ctx, &mut app, "button:Top copper plot, Out of date")?;
    authoring::tests::tap(&ctx, &mut app, "Show in Manufacture")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.tab, Tab::PlotFiles, "the Manufacture tab is open");
    assert_eq!(
        app.subject,
        Selection::Artifact(format!("copper_plot:{copper}")),
        "the pick follows to Manufacture"
    );
    assert!(
        paints_text(&ctx, &mut app, "Output files")?,
        "Manufacture lists the output files: {}",
        app.message
    );
    let record = app
        .project
        .artifacts
        .iter()
        .find(|a| a.id == copper)
        .ok_or("the record should exist")?;
    assert_eq!(
        crate::artifact_rows::level_for(&app.project, &app.subject, record, None),
        Level::Strong,
        "its Manufacture row is lit"
    );
    tap_id(&ctx, &mut app, "button:Output Top copper plot")?;
    // The drill file row is picked from the Manufacture list of holes.
    app.select_subject(Selection::Artifact(rest.clone()));
    let rel = crate::selection::relations(&app.project, &app.subject);
    assert!(
        rel.layers.is_some(),
        "a drill file reaches the layers of its span"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_which_side_a_placement_file_is_for() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (copper, place) = add_plots(&mut app)?;
    // Pick the bottom placement file.
    app.select_subject(Selection::Artifact(crate::artifact_rows::rest_of(
        app.project
            .artifacts
            .iter()
            .find(|a| a.id == place)
            .ok_or("the placement record should exist")?,
    )));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Bottom")?,
        "the placement Properties card shows its side is Bottom: {}",
        app.message
    );
    assert!(
        scrolled_to(&ctx, &mut app, "Side")?,
        "the placement Properties card shows a Side row: {}",
        app.message
    );
    // Pick the copper plot.
    app.select_subject(Selection::Artifact(crate::artifact_rows::rest_of(
        app.project
            .artifacts
            .iter()
            .find(|a| a.id == copper)
            .ok_or("the copper plot record should exist")?,
    )));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Top")?,
        "the copper plot Properties card shows its side is Top: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_a_stale_output_and_regenerates_it() -> Result<(), String> {
    pcbcraft_io::with_fixed_clock(1_800_000_000, stale_outputs_story)?;
    Ok(())
}

fn stale_outputs_story() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (copper, _) = add_plots(&mut app)?;
    tap_id(&ctx, &mut app, "tab:Manufacture")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Regenerate Top copper plot")?;
    assert!(
        app.fabrication_export_confirm.open,
        "Regenerate asks about the open nets before it writes a file: {}",
        app.message
    );
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Regenerate Bottom placement")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !paints_text(&ctx, &mut app, "Out of date")?,
        "both outputs must be current before the edit: {}",
        app.message
    );
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice design should have a net")?;
    app.run(
        "track.add",
        json!({"net": net, "start": [3.0, 3.0], "end": [9.0, 3.0], "width": 0.3, "layer": "F.Cu"}),
    );
    app.refresh();
    app.select_subject(Selection::Artifact(format!("copper_plot:{copper}")));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to(&ctx, &mut app, "Out of date")?,
        "an edit on the plotted layer keeps the copper output out of date: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "button:Regenerate Top copper plot")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        scrolled_to(&ctx, &mut app, "Up to date")?,
        "regenerate clears the out of date mark on the copper output: {}",
        app.message
    );
    assert!(
        !paints_text(&ctx, &mut app, "Out of date")?,
        "no output may stay out of date after the copper plot is regenerated: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_a_mask_plot_makes_every_file_and_removes_it() -> Result<(), String> {
    pcbcraft_io::with_fixed_clock(1_800_000_000, add_and_remove_story)?;
    Ok(())
}

fn add_and_remove_story() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    add_plots(&mut app)?;
    tap_id(&ctx, &mut app, "tab:Manufacture")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    choose_combo_option(&ctx, &mut app, "combobox:Kind", "Solder mask plot")?;
    tap_id(&ctx, &mut app, "button:Add output")?;
    assert!(
        app.project.artifacts.iter().any(|a| a.kind == "mask_plot"),
        "Add output adds a file of the picked kind: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "button:Regenerate all")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        waits_until(&ctx, &mut app, |app| app.sheet.output_run.is_none()),
        "the run ends once every file is written: {}",
        app.message
    );
    assert!(
        app.project
            .artifacts
            .iter()
            .all(|a| a.generated_hash.is_some()),
        "Regenerate all makes every file in the list: {}",
        app.message
    );
    let folder = std::path::PathBuf::from(&app.make_dir);
    std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())?;
    tap_id(&ctx, &mut app, "button:Export Solder mask plot")?;
    confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        std::fs::read_dir(&folder).is_ok_and(|mut files| files.next().is_some()),
        "Export writes the file into the make folder: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "button:Remove Solder mask plot")?;
    assert!(
        !app.project.artifacts.iter().any(|a| a.kind == "mask_plot"),
        "Remove takes the output out of the design: {}",
        app.message
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

fn add_bom(app: &mut App) -> Result<Id, String> {
    app.run(
        "artifact.add",
        json!({"name": "Bill of materials", "kind": "bom", "path": "bom.csv"}),
    );
    app.refresh();
    app.project
        .artifacts
        .iter()
        .find(|a| a.kind == "bom")
        .map(|a| a.id)
        .ok_or_else(|| "the bill of materials record should exist".to_owned())
}

#[test]
fn a_newcomer_previews_the_copper_before_sending_it() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (_copper, _) = add_plots(&mut app)?;
    let bom = add_bom(&mut app)?;
    // The practice board has pads only; give the plot a track to draw as a line.
    let net = app
        .project
        .nets
        .first()
        .map(|n| n.id)
        .ok_or("the practice design should have a net")?;
    app.run(
        "track.add",
        json!({"net": net, "start": [3.0, 3.0], "end": [9.0, 3.0], "width": 0.3, "layer": "F.Cu"}),
    );
    app.refresh();
    tap_id(&ctx, &mut app, "tab:Manufacture")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Output Top copper plot")?;
    app.change_tab(Tab::Pcb);
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let marks = canvas_marks_of(
        &app,
        &output,
        crate::artifact_output_preview::PLOT_PREVIEW_RGB,
    );
    assert!(
        !marks.is_empty(),
        "the layout canvas should show the copper plot preview overlay"
    );
    tap_id(&ctx, &mut app, "tab:Manufacture")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Output Bill of materials")?;
    app.select_subject(Selection::Artifact(format!("bom:{bom}")));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Output preview")?,
        "the text pane titles the preview: {}",
        app.message
    );
    // The practice design's connector: J1, value "5V input".
    let line = app
        .artifact_preview_text
        .as_deref()
        .and_then(|csv| {
            csv.lines()
                .find(|l| l.contains("J1") && l.contains("5V input"))
        })
        .map(str::to_owned)
        .ok_or("the bill of materials should have a line for connector J1")?;
    assert!(
        scrolled_to(&ctx, &mut app, &line)?,
        "the preview shows the connector's line of the bill of materials: {line}"
    );
    Ok(())
}

/// The Properties card of a plot file says what the file would draw.
#[test]
fn a_newcomer_sees_what_a_copper_plot_contains() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (copper, _place) = add_plots(&mut app)?;
    app.select_subject(Selection::Artifact(crate::artifact_rows::rest_of(
        app.project
            .artifacts
            .iter()
            .find(|a| a.id == copper)
            .ok_or("the copper plot record should exist")?,
    )));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Contents")?,
        "the copper plot Properties card shows a Contents row: {}",
        app.message
    );
    Ok(())
}
