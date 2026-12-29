//! Library tab companion CAD actions on the 3D model page.
use super::super::*;
use super::support::*;
use crate::library_workspace::Page;
use serde_json::json;
use std::path::Path;

const RESISTOR_CARD: &str = "button:Resistor, Built in \u{b7} MIT OR Apache-#.#";

struct CompanionLauncherOverrideGuard;

impl Drop for CompanionLauncherOverrideGuard {
    fn drop(&mut self) {
        pcbcraft_engine::set_companion_cad_launcher_override(None);
    }
}

fn resolved_companion_path(app: &App, model_path: &str) -> Result<String, String> {
    let session = app
        .session
        .lock()
        .map_err(|_| "session unavailable".to_string())?;
    let design_dir = Path::new(&app.path).parent();
    Ok(pcbcraft_io::resolve_model_path(
        &session.project,
        model_path,
        None,
        design_dir,
    ))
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

#[test]
fn a_newcomer_sees_companion_cad_actions_on_the_model_page() -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let file = tmp
        .path()
        .join(format!("pcbcraft-e2e-cad-{}.pcbcraft", std::process::id()))
        .to_string_lossy()
        .into_owned();
    app.path = file;
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    let card = app
        .libws
        .parts
        .first()
        .ok_or("a pick opens one part tab")?
        .card
        .clone();
    let def = app
        .dock_card_footprint(&card)
        .ok_or("the resistor card carries a footprint")?;
    let definition = serde_json::to_value(&def).map_err(|e| e.to_string())?;
    assert!(
        app.tool_call(
            "library.footprint.upsert",
            json!({"definition": definition})
        ),
        "the footprint is saved in the project library"
    );
    app.refresh();
    app.libws.page = Page::Model;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Replace with part")?,
        "the Library model page offers Replace with part"
    );
    let rev_before_export = app.libws.model_rev;
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Replace with part",
        egui::Modifiers::NONE,
    )?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.libws.model_rev > rev_before_export,
        "Replace with part bumps the model revision so the viewport reloads"
    );
    assert_eq!(
        app.libws.model_view.model_status(1),
        Some(pcbcraft_io::ModelStatus::Loaded),
        "the Library model viewport loads the folder-relative companion export"
    );
    assert!(
        paints_text(&ctx, &mut app, "Open in the CAD app")?,
        "after export the page offers Open in the CAD app"
    );
    assert!(
        paints_text(&ctx, &mut app, "Reimport")?,
        "after export the page offers Reimport"
    );
    let fp_name = def.name.clone();
    let model_path = {
        let session = app
            .session
            .lock()
            .map_err(|_| "session unavailable".to_string())?;
        session
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == fp_name)
            .and_then(|f| f.model.as_ref())
            .map(|m| m.path.clone())
            .ok_or("export attaches a companion model to the footprint")?
    };
    let on_disk = resolved_companion_path(&app, &model_path)?;
    let stub_before = pcbcraft_io::parse_stub(&std::fs::read(&on_disk).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let sidecar = stub_before
        .step_sidecar
        .as_deref()
        .ok_or("companion stub names its STEP sidecar")?;
    let step_path = Path::new(&on_disk)
        .parent()
        .ok_or("companion project has a parent folder")?
        .join(sidecar);
    let mut step_bytes = std::fs::read(&step_path).map_err(|e| e.to_string())?;
    step_bytes.push(b' ');
    std::fs::write(&step_path, &step_bytes).map_err(|e| e.to_string())?;
    let want_step =
        pcbcraft_io::content_sha256_hex(&std::fs::read(&step_path).map_err(|e| e.to_string())?);
    let rev_before_reimport = app.libws.model_rev;
    tap_named_holding(&ctx, &mut app, "Button Reimport", egui::Modifiers::NONE)?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.libws.model_rev > rev_before_reimport,
        "Reimport bumps the model revision so the viewport reloads"
    );
    assert_eq!(
        app.libws.model_view.model_status(1),
        Some(pcbcraft_io::ModelStatus::Loaded),
        "the viewport stays on the reimported companion mesh"
    );
    let stub = pcbcraft_io::parse_stub(
        &std::fs::read(resolved_companion_path(&app, &model_path)?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(
        stub.step_sha256.as_deref(),
        Some(want_step.as_str()),
        "reimport through the button restamps the STEP digest after a sidecar edit"
    );
    assert!(
        paints_text(&ctx, &mut app, "Open in the CAD app")?,
        "companion actions stay available after reimport"
    );
    let marker = tmp
        .path()
        .join(format!("pcbcraft-e2e-cad-open-{}.txt", std::process::id()));
    let launcher = tmp.path().join(format!(
        "pcbcraft-e2e-cad-launcher-{}.sh",
        std::process::id()
    ));
    let marker_text = marker.to_string_lossy();
    std::fs::write(
        &launcher,
        format!("#!/bin/sh\nprintf '%s' \"$1\" > '{marker_text}'\n"),
    )
    .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let launcher_text = launcher.to_string_lossy().into_owned();
    let resolved = {
        let session = app
            .session
            .lock()
            .map_err(|_| "session unavailable".to_string())?;
        let design_dir = Path::new(&app.path).parent();
        pcbcraft_io::resolve_model_path(&session.project, &model_path, None, design_dir)
    };
    pcbcraft_engine::set_companion_cad_launcher_override(Some(launcher_text));
    let _launcher_guard = CompanionLauncherOverrideGuard;
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Open in the CAD app",
        egui::Modifiers::NONE,
    )?;
    let mut opened = String::new();
    for _ in 0..100 {
        if let Ok(text) = std::fs::read_to_string(&marker)
            && text == resolved
        {
            opened = text;
            break;
        }
        app.refresh();
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert_eq!(
        opened, resolved,
        "Open in the CAD app passes the resolved companion project path to the launcher"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_companion_cad_actions_on_the_footprint_placement_panel() -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (_shared, mut app, ctx) = crate::authoring::tests::editor("footprint-editor")?;
    app.path = tmp
        .path()
        .join(format!(
            "pcbcraft-e2e-fp-panel-{}.pcbcraft",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    crate::authoring::tests::tap(&ctx, &mut app, "Save footprint to project library")?;
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Replace with part",
        egui::Modifiers::NONE,
    )?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    // The tap leaves the short screen behind; the panel sits below its fold.
    let _tall = crate::e2e::support::TallScope::enter();
    assert!(
        paints_text(&ctx, &mut app, "Open in the CAD app")?,
        "the footprint placement panel offers Open in the CAD app after export"
    );
    assert!(
        paints_text(&ctx, &mut app, "Reimport")?,
        "the footprint placement panel offers Reimport after export"
    );
    Ok(())
}

#[test]
fn a_newcomer_attaches_a_companion_project_through_use_file() -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let file = tmp
        .path()
        .join(format!(
            "pcbcraft-e2e-usefile-{}.pcbcraft",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    app.path = file;
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    let card = app
        .libws
        .parts
        .first()
        .ok_or("a pick opens one part tab")?
        .card
        .clone();
    let def = app
        .dock_card_footprint(&card)
        .ok_or("the resistor card carries a footprint")?;
    let definition = serde_json::to_value(&def).map_err(|e| e.to_string())?;
    assert!(
        app.tool_call(
            "library.footprint.upsert",
            json!({"definition": definition})
        ),
        "the footprint is saved in the project library"
    );
    app.refresh();
    app.libws.page = Page::Model;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Replace with part",
        egui::Modifiers::NONE,
    )?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let fp_name = def.name.clone();
    let (model_path, want_body, want_part) = {
        let session = app
            .session
            .lock()
            .map_err(|_| "session unavailable".to_string())?;
        let model = session
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == fp_name)
            .and_then(|f| f.model.as_ref())
            .ok_or("export attaches a companion model")?;
        (
            model.path.clone(),
            model.body_id.clone(),
            model.cad_part.clone(),
        )
    };
    type_into(&ctx, &mut app, "spinbutton:Offset X", "0.25")?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, "button:Use file")?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let session = app
        .session
        .lock()
        .map_err(|_| "session unavailable".to_string())?;
    let model = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == fp_name)
        .and_then(|f| f.model.as_ref())
        .ok_or("Use file reattaches the companion project")?;
    assert_eq!(
        model.path, model_path,
        "Use file keeps the companion project path"
    );
    assert_eq!(
        model.offset[0], 0.25,
        "Use file with the same path keeps the model offset"
    );
    assert_eq!(
        model.body_id, want_body,
        "Use file keeps the stable body id"
    );
    assert_eq!(
        model.cad_part, want_part,
        "Use file keeps the export part slug when the path is unchanged"
    );
    Ok(())
}

#[test]
fn a_newcomer_alignment_edit_keeps_companion_body_id_and_part() -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let file = tmp
        .path()
        .join(format!(
            "pcbcraft-e2e-align-{}.pcbcraft",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    app.path = file;
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    let card = app
        .libws
        .parts
        .first()
        .ok_or("a pick opens one part tab")?
        .card
        .clone();
    let def = app
        .dock_card_footprint(&card)
        .ok_or("the resistor card carries a footprint")?;
    let definition = serde_json::to_value(&def).map_err(|e| e.to_string())?;
    assert!(
        app.tool_call(
            "library.footprint.upsert",
            json!({"definition": definition})
        ),
        "the footprint is saved in the project library"
    );
    app.refresh();
    app.libws.page = Page::Model;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Replace with part",
        egui::Modifiers::NONE,
    )?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let fp_name = def.name.clone();
    let (want_body, want_part) = {
        let session = app
            .session
            .lock()
            .map_err(|_| "session unavailable".to_string())?;
        let model = session
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == fp_name)
            .and_then(|f| f.model.as_ref())
            .ok_or("export attaches a companion model")?;
        (model.body_id.clone(), model.cad_part.clone())
    };
    type_into(&ctx, &mut app, "spinbutton:Offset X", "0.25")?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let revision = |app: &App| {
        app.session
            .lock()
            .map(|s| s.revision)
            .map_err(|_| "session unavailable".to_string())
    };
    let typed = revision(&app)?;
    type_into(&ctx, &mut app, "spinbutton:Offset X", "0.25")?;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        revision(&app)?,
        typed,
        "typing the value the field already has adds no undo step"
    );
    let session = app
        .session
        .lock()
        .map_err(|_| "session unavailable".to_string())?;
    let model = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == fp_name)
        .and_then(|f| f.model.as_ref())
        .ok_or("alignment edit keeps the model attached")?;
    assert_eq!(
        model.offset[0], 0.25,
        "typing an offset updates the companion model"
    );
    assert_eq!(
        model.body_id, want_body,
        "alignment edits must keep the stable body id"
    );
    assert_eq!(
        model.cad_part, want_part,
        "alignment edits must keep the export part slug"
    );
    Ok(())
}

#[test]
fn a_newcomer_model_page_leaves_mirrored_scale_unchanged() -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let file = tmp
        .path()
        .join(format!(
            "pcbcraft-e2e-mirror-{}.pcbcraft",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    app.path = file;
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    let card = app
        .libws
        .parts
        .first()
        .ok_or("a pick opens one part tab")?
        .card
        .clone();
    let def = app
        .dock_card_footprint(&card)
        .ok_or("the resistor card carries a footprint")?;
    let definition = serde_json::to_value(&def).map_err(|e| e.to_string())?;
    assert!(
        app.tool_call(
            "library.footprint.upsert",
            json!({"definition": definition})
        ),
        "the footprint is saved in the project library"
    );
    app.refresh();
    app.libws.page = Page::Model;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Replace with part",
        egui::Modifiers::NONE,
    )?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let fp_name = def.name.clone();
    assert!(
        app.tool_call(
            "library.footprint.set_model_transform",
            json!({"name": fp_name, "preset": "mirror"}),
        ),
        "the mirror preset flips the model scale on X"
    );
    assert!(
        app.tool_call(
            "library.footprint.embed_model",
            json!({"name": fp_name, "design_path": app.path}),
        ),
        "the footprint carries an embedded mesh copy"
    );
    let (want_scale, want_embedded) = {
        let session = app
            .session
            .lock()
            .map_err(|_| "session unavailable".to_string())?;
        let model = session
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == fp_name)
            .and_then(|f| f.model.as_ref())
            .ok_or("export leaves a model on the footprint")?;
        if model.scale[0] >= 0.0 {
            return Err("mirror preset should negate X scale".into());
        }
        if model.embedded.is_empty() {
            return Err("embed model should store a compact copy".into());
        }
        (model.scale, model.embedded.clone())
    };
    app.libws.page = Page::Model;
    for _ in 0..20 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let session = app
        .session
        .lock()
        .map_err(|_| "session unavailable".to_string())?;
    let model = session
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == fp_name)
        .and_then(|f| f.model.as_ref())
        .ok_or("model still attached after viewing the page")?;
    assert_eq!(
        model.scale, want_scale,
        "opening the model page must not rewrite mirrored scale"
    );
    assert_eq!(
        model.embedded, want_embedded,
        "opening the model page must not clear the embedded mesh"
    );
    Ok(())
}

#[test]
fn a_newcomer_compares_parts_after_a_folder_relative_companion_export() -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let file = tmp
        .path()
        .join(format!(
            "pcbcraft-e2e-compare-cad-{}.pcbcraft",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    app.path = file;
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    let card = app
        .libws
        .parts
        .first()
        .ok_or("a pick opens one part tab")?
        .card
        .clone();
    let part_key = card.key();
    let def = app
        .dock_card_footprint(&card)
        .ok_or("the resistor card carries a footprint")?;
    let definition = serde_json::to_value(&def).map_err(|e| e.to_string())?;
    assert!(
        app.tool_call(
            "library.footprint.upsert",
            json!({"definition": definition})
        ),
        "the footprint is saved in the project library"
    );
    app.refresh();
    app.libws.page = Page::Model;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Replace with part",
        egui::Modifiers::NONE,
    )?;
    app.refresh();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.libws.model_view.model_status(1),
        Some(pcbcraft_io::ModelStatus::Loaded),
        "export on a saved design loads the companion mesh on the model page"
    );
    tap_id(
        &ctx,
        &mut app,
        "button:LED, Built in \u{b7} MIT OR Apache-#.#",
    )?;
    assert_eq!(app.libws.parts.len(), 2, "two parts are open as tabs");
    tap_id(&ctx, &mut app, "tab:Compare")?;
    assert!(
        paints_text(&ctx, &mut app, "Footprint and 3D previews")?,
        "Compare shows matched footprint and 3D previews"
    );
    let loaded = waits_until(&ctx, &mut app, |app| {
        !matches!(
            app.libws.compare_3d.model_status_for(&part_key, 1),
            None | Some(pcbcraft_io::ModelStatus::Loading)
        )
    });
    assert!(
        loaded,
        "the Compare 3D preview should finish loading the folder-relative companion"
    );
    assert_eq!(
        app.libws.compare_3d.model_status_for(&part_key, 1),
        Some(pcbcraft_io::ModelStatus::Loaded),
        "Compare resolves the companion export against the saved design folder"
    );
    Ok(())
}

#[test]
fn a_newcomer_must_save_the_design_before_companion_export() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    let card = app
        .libws
        .parts
        .first()
        .ok_or("a pick opens one part tab")?
        .card
        .clone();
    let def = app
        .dock_card_footprint(&card)
        .ok_or("the resistor card carries a footprint")?;
    let definition = serde_json::to_value(&def).map_err(|e| e.to_string())?;
    assert!(
        app.tool_call(
            "library.footprint.upsert",
            json!({"definition": definition})
        ),
        "the footprint is saved in the project library"
    );
    app.refresh();
    app.libws.page = Page::Model;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Replace with part",
        egui::Modifiers::NONE,
    )?;
    app.refresh();
    let want = pcbcraft_text::t!("library.model_transform.save_design_for_companion");
    assert_eq!(
        app.message, want,
        "Replace with part on an unsaved design asks to save first"
    );
    Ok(())
}

const LED_CARD: &str = "button:LED, Built in \u{b7} MIT OR Apache-#.#";

#[test]
fn a_newcomer_compares_parts_with_a_folder_relative_companion_model() -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let file = tmp
        .path()
        .join(format!(
            "pcbcraft-e2e-compare-{}.pcbcraft",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    app.path = file.clone();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    let card = app
        .libws
        .parts
        .first()
        .ok_or("a pick opens one part tab")?
        .card
        .clone();
    let resistor_key = card.key();
    let def = app
        .dock_card_footprint(&card)
        .ok_or("the resistor card carries a footprint")?;
    let definition = serde_json::to_value(&def).map_err(|e| e.to_string())?;
    assert!(
        app.tool_call(
            "library.footprint.upsert",
            json!({"definition": definition})
        ),
        "the footprint is saved in the project library"
    );
    app.refresh();
    app.libws.page = Page::Model;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Replace with part",
        egui::Modifiers::NONE,
    )?;
    app.refresh();
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let model_path = {
        let session = app
            .session
            .lock()
            .map_err(|_| "session unavailable".to_string())?;
        session
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == def.name)
            .and_then(|f| f.model.as_ref())
            .map(|m| m.path.clone())
            .ok_or("companion export attaches a folder-relative model")?
    };
    assert!(
        Path::new(&model_path).is_relative(),
        "compare expects a folder-relative companion path: {model_path}"
    );
    tap_id(&ctx, &mut app, LED_CARD)?;
    assert_eq!(app.libws.parts.len(), 2, "two parts are open as tabs");
    tap_id(&ctx, &mut app, "tab:Compare")?;
    assert!(
        paints_text(&ctx, &mut app, "Footprint and 3D previews")?,
        "the compare page shows the matched 3D previews: {}",
        painted(&ctx, &mut app)
    );
    for _ in 0..10 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.libws.compare_3d.model_status_for(&resistor_key, 1),
        Some(pcbcraft_io::ModelStatus::Loaded),
        "the compare preview loads the folder-relative companion model"
    );
    Ok(())
}
