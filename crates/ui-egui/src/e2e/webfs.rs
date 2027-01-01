//! Stories for Open, Save and Export through the project host (the browser flow).
//!
//! Context: `webfs.rs`. The app runs with `browser` set and the in-memory provider,
//! so bytes stand in for the browser's file picker and downloads. Every story clicks
//! the real File menu entries.
use super::super::*;
use super::support::*;
use pcbcraft_mcp::{MemHost, ProjectHost};
use std::cell::RefCell;
use std::rc::Rc;

/// A file the "user" picked: its name and bytes.
type Picked = (String, Vec<u8>);

/// A provider that shares its queues with the story so it can feed and read them.
#[derive(Clone, Default)]
struct Shared {
    host: Rc<RefCell<MemHost>>,
    /// Files the "user" will choose; they reach the app only once it asks for a picker.
    staged: Rc<RefCell<Vec<Picked>>>,
    /// When true, the next `take_open_cancelled` reports a dismissed picker.
    pick_cancelled: Rc<RefCell<bool>>,
}

/// Contract: crates/mcp/src/project_host.rs
impl ProjectHost for Shared {
    fn takes_bytes(&self) -> bool {
        true
    }
    fn request_open(&mut self) {
        let staged: Vec<_> = self.staged.borrow_mut().drain(..).collect();
        self.host.borrow_mut().open_queue.extend(staged);
    }
    fn pick_open(&mut self) -> Option<(String, Vec<u8>)> {
        self.host.borrow_mut().pick_open()
    }
    fn take_open_cancelled(&mut self) -> bool {
        std::mem::take(&mut *self.pick_cancelled.borrow_mut())
    }
    fn save_download(&mut self, filename: &str, bytes: &[u8]) -> Result<(), String> {
        self.host.borrow_mut().save_download(filename, bytes)
    }
}

fn browser_app(host: &Shared) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_project_host(Box::new(host.clone()));
    app.browser = true;
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    (ctx, app)
}

/// Loading status lines in the order the Files view shows them while a design opens.
const DESIGN_OPEN_STATUS_LINES: [&str; 4] = [
    "Reading the file",
    "Building the design",
    "Preparing the board",
    "Drawing",
];

/// The loading status line painted in these shapes, if any.
fn loading_status_in_shapes(shapes: &[egui::epaint::ClippedShape]) -> Option<&'static str> {
    for shape in shapes {
        if let egui::Shape::Text(text) = &shape.shape {
            let painted = text.galley.text();
            for line in DESIGN_OPEN_STATUS_LINES {
                if painted.contains(line) {
                    return Some(line);
                }
            }
        }
    }
    None
}

/// The sample board as the bytes of a project file.
fn sample_bytes() -> Result<Vec<u8>, String> {
    pcbcraft_io::save_bytes(
        &pcbcraft_engine::Session::sample()
            .map_err(|e| e.to_string())?
            .project,
    )
}

#[test]
fn a_newcomer_opens_a_design_in_the_browser() -> Result<(), String> {
    let host = Shared::default();
    host.staged
        .borrow_mut()
        .push(("board.pcbcraft".into(), sample_bytes()?));
    let (ctx, mut app) = browser_app(&host);
    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    assert_ne!(app.project, sample, "starts on a different design");
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Open…")?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(app.project, sample, "the parts appear: {}", app.message);
    assert!(
        app.message.contains("Opened board.pcbcraft"),
        "{}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_the_opening_loading_view_while_a_design_opens_in_the_browser()
-> Result<(), String> {
    let host = Shared::default();
    host.staged
        .borrow_mut()
        .push(("board.pcbcraft".into(), sample_bytes()?));
    let (ctx, mut app) = browser_app(&host);
    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Open…")?;
    let mut status_sequence: Vec<&str> = Vec::new();
    for _ in 0..12 {
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        if let Some(line) = loading_status_in_shapes(&output.shapes)
            && status_sequence.last() != Some(&line)
        {
            status_sequence.push(line);
        }
        if app.project == sample {
            break;
        }
    }
    assert_eq!(
        status_sequence,
        DESIGN_OPEN_STATUS_LINES.as_slice(),
        "the loading view should step through each status line in order"
    );
    assert_eq!(
        app.project, sample,
        "the design still opens: {}",
        app.message
    );
    assert!(
        app.files_home.loading_step.is_none(),
        "the loading view hides once opening finishes"
    );
    Ok(())
}

#[test]
fn a_newcomer_is_told_when_a_browser_open_is_dropped_because_the_design_changed_during_loading()
-> Result<(), String> {
    let host = Shared::default();
    host.staged
        .borrow_mut()
        .push(("board.pcbcraft".into(), sample_bytes()?));
    let (ctx, mut app) = browser_app(&host);
    app.tool_call("sample_design", json!({}));
    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    let r1_id = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .ok_or("the worked example should include R1")?
        .id;
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Open…")?;
    let mut edited_during_open = false;
    let mut expected_after_edit = None;
    for _ in 0..12 {
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        if !edited_during_open && loading_status_in_shapes(&output.shapes) == Some("Drawing") {
            app.run("component.value", json!({"id": r1_id, "value": "470"}));
            edited_during_open = true;
            expected_after_edit = Some(app.project.clone());
        }
        if app.files_home.loading_step.is_none() && edited_during_open {
            break;
        }
    }
    assert!(
        edited_during_open,
        "the story should edit the design while the loading view is still up"
    );
    let expected =
        expected_after_edit.ok_or("the story should record the design after the edit")?;
    assert_eq!(
        app.project, expected,
        "the open design should stay when the load is abandoned: {}",
        app.message
    );
    assert_ne!(
        app.project, sample,
        "the picked file should not replace the design"
    );
    assert!(
        app.message.contains("Could not open board.pcbcraft"),
        "the failure names the file: {}",
        app.message
    );
    assert!(
        app.message
            .contains("the design changed while the file was loading"),
        "the failure says why the open stopped: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_is_told_when_a_file_is_not_a_design() -> Result<(), String> {
    let host = Shared::default();
    host.staged
        .borrow_mut()
        .push(("junk.pcbcraft".into(), b"not json".to_vec()));
    let (ctx, mut app) = browser_app(&host);
    let before = app.revision;
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Open…")?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.message.contains("Could not open junk.pcbcraft"),
        "{}",
        app.message
    );
    assert_eq!(app.revision, before, "the design is untouched");
    assert!(
        app.files_home.loading_step.is_none(),
        "the loading view hides after a failed open"
    );
    Ok(())
}

#[test]
fn a_newcomer_saves_a_design_as_a_download() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    app.tool_call("sample_design", json!({}));
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Save")?;
    let downloads = host.host.borrow().downloads.clone();
    let (name, bytes) = downloads.last().ok_or("nothing was downloaded")?;
    assert_eq!(name, "design.pcbcraft");
    match pcbcraft_io::open_document(bytes, name)? {
        pcbcraft_io::OpenKind::Project(project) => {
            assert_eq!(*project, app.project, "the file reopens equal");
        }
        _ => return Err("the download was not a project".into()),
    }
    Ok(())
}

#[test]
fn a_newcomer_downloads_panel_files_in_the_browser() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    app.tool_call("sample_design", json!({}));
    app.panel_enabled = true;
    app.run("panel.set", app.panel_set_params());
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    authoring::tests::tap(&ctx, &mut app, "Export panel files")?;
    super::export::confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    let downloads = host.host.borrow().downloads.clone();
    let (name, bytes) = downloads.last().ok_or("nothing was downloaded")?;
    assert!(
        name.ends_with("-panel.zip"),
        "panel export should download one zip: {name}"
    );
    let placement = pcbcraft_library::zip_read::read_zip(bytes, |n| n == "panel-placement.txt")?
        .into_iter()
        .next()
        .ok_or("panel-placement.txt missing from zip")?;
    let text = String::from_utf8(placement.data).map_err(|e| e.to_string())?;
    assert!(
        text.contains("J1_1"),
        "placement should suffix panel copy references: {text}"
    );
    Ok(())
}

#[test]
fn a_newcomer_downloads_a_bill_of_materials_in_the_browser() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    app.tool_call("sample_design", json!({}));
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    authoring::tests::tap(&ctx, &mut app, "Bill of materials")?;
    authoring::tests::tap(&ctx, &mut app, "Download")?;
    let downloads = host.host.borrow().downloads.clone();
    let (name, bytes) = downloads.last().ok_or("nothing was downloaded")?;
    assert!(name.ends_with(".csv"), "a table file: {name}");
    assert!(!bytes.is_empty(), "the file has rows: {}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_compares_with_a_picked_file_in_the_browser() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    app.tool_call("sample_design", json!({}));
    let baseline = pcbcraft_io::save_bytes(&app.project)?;
    let r1_id = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .ok_or("the worked example should include R1")?
        .id;
    app.run("component.value", json!({"id": r1_id, "value": "470"}));
    host.staged
        .borrow_mut()
        .push(("yesterday.pcbcraft".into(), baseline));
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Compare with another design\u{2026}")?;
    let edited = app.project.clone();
    authoring::tests::tap(&ctx, &mut app, "Choose baseline file\u{2026}")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.compare_tint.contains_key(&r1_id),
        "the edited part is highlighted: {}",
        app.message
    );
    assert_eq!(app.project, edited, "the open design is not replaced");
    Ok(())
}

#[test]
fn a_newcomer_opens_a_dropped_design_after_cancelled_baseline_pick() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    app.tool_call("sample_design", json!({}));
    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    app.run(
        "component.value",
        json!({"id": app.project.components.iter().find(|c| c.reference == "R1").ok_or("R1")?.id, "value": "470"}),
    );
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Compare with another design\u{2026}")?;
    authoring::tests::tap(&ctx, &mut app, "Choose baseline file\u{2026}")?;
    *host.pick_cancelled.borrow_mut() = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    host.host
        .borrow_mut()
        .open_queue
        .push(("board.pcbcraft".into(), sample_bytes()?));
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project, sample,
        "a dropped design should open normally after cancel: {}",
        app.message
    );
    assert!(
        app.compare_tint.is_empty(),
        "cancelled baseline pick must not compare the drop: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_a_dropped_design_after_closing_compare_while_waiting() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    app.tool_call("sample_design", json!({}));
    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    app.run(
        "component.value",
        json!({"id": app.project.components.iter().find(|c| c.reference == "R1").ok_or("R1")?.id, "value": "470"}),
    );
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Compare with another design\u{2026}")?;
    authoring::tests::tap(&ctx, &mut app, "Choose baseline file\u{2026}")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Stop comparing")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    host.host
        .borrow_mut()
        .open_queue
        .push(("board.pcbcraft".into(), sample_bytes()?));
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project, sample,
        "a dropped design should open after compare closes: {}",
        app.message
    );
    assert!(
        app.compare_tint.is_empty(),
        "closing compare must not leave baseline routing on the drop: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_a_dropped_design_after_cancelled_library_pick() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    app.tool_call("sample_design", json!({}));
    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    app.open_library_sources();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, "button:Load library")?;
    *host.pick_cancelled.borrow_mut() = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    host.host
        .borrow_mut()
        .open_queue
        .push(("board.pcbcraft".into(), sample_bytes()?));
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project, sample,
        "a dropped design should open after a cancelled library pick: {}",
        app.message
    );
    Ok(())
}

/// A collection file as bytes: one symbol saved the way Save library writes it.
fn collection_bytes() -> Result<Vec<u8>, String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    {
        let mut s = shared.lock().map_err(|_| "session unavailable")?;
        s.execute(
            "library.symbol.upsert",
            serde_json::json!({"definition": {
                "name": "BrowserSymbol", "reference": "R", "value": "R", "description": "",
                "keywords": "", "footprint": "",
                "pins": [{"number": "1", "name": "~", "position": {"x": 0.0, "y": 0.0}, "angle": 0.0,
                          "length": 2.54, "electrical_type": "passive", "unit": 1, "body_style": 1,
                          "graphical_style": "line", "visible": true}],
                "graphics": [], "raw_source": "", "unsupported": []
            }}),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    let files = pcbcraft_mcp::write_tool_files(
        &shared,
        "library.save",
        &serde_json::json!({"path": "browser.pcbcraft-lib"}),
    )?;
    files
        .into_iter()
        .next()
        .map(|(_, bytes)| bytes)
        .ok_or_else(|| "no collection bytes".to_owned())
}

#[test]
fn a_newcomer_loads_and_saves_a_library_collection_in_the_browser() -> Result<(), String> {
    let host = Shared::default();
    host.staged
        .borrow_mut()
        .push(("browser.pcbcraft-lib".into(), collection_bytes()?));
    let (ctx, mut app) = browser_app(&host);
    app.open_library_sources();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, "button:Load library")?;
    assert!(
        !app.chooser_open(),
        "the browser uses its own picker, not the chooser"
    );
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project.library.symbols.len(),
        1,
        "the picked collection loads: {:?}",
        app.library.editor.notice
    );
    let said = app.library.editor.notice.clone().unwrap_or_default();
    assert!(
        said.contains("Loaded browser.pcbcraft-lib"),
        "the page says so: {said}"
    );
    tap_id(&ctx, &mut app, "button:Save library")?;
    let downloads = host.host.borrow().downloads.clone();
    assert_eq!(
        downloads.first().map(|(name, _)| name.as_str()),
        Some("library.pcbcraft-lib"),
        "Save library downloads the collection"
    );
    Ok(())
}

/// The host can queue a file before the app asks for a pick; that path opens the design
/// without using a drag-and-drop listener on the page.
#[test]
fn a_newcomer_gets_a_host_queued_design_opened_in_the_browser() -> Result<(), String> {
    let host = Shared::default();
    host.host
        .borrow_mut()
        .open_queue
        .push(("board.pcbcraft".into(), sample_bytes()?));
    let (ctx, mut app) = browser_app(&host);
    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project, sample,
        "the queued file opens like a pick: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_a_design_from_the_browser_start_screen() -> Result<(), String> {
    let host = Shared::default();
    host.staged
        .borrow_mut()
        .push(("board.pcbcraft".into(), sample_bytes()?));
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_project_host(Box::new(host.clone()));
    app.browser = true;
    app.home_open = true;
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !paints_text(&ctx, &mut app, "design file path")?,
        "the browser start screen should not offer a path box"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Open one you worked on recently")?,
        "the browser start screen should not list recent files from disk"
    );
    assert!(
        app.home_open,
        "asking for the picker should keep the start screen up until a file opens"
    );
    authoring::tests::tap(&ctx, &mut app, "Open")?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    assert_eq!(
        app.project, sample,
        "Open loads the picked file: {}",
        app.message
    );
    assert!(
        !app.home_open,
        "opening the file should leave the start screen"
    );
    Ok(())
}

/// A dropped file as the browser window hands it over.
#[derive(Debug)]
struct DroppedBytes {
    path: std::path::PathBuf,
    bytes: Vec<u8>,
}

impl egui::DroppedFile for DroppedBytes {
    fn path(&self) -> &std::path::Path {
        &self.path
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.bytes.clone())
    }
}

fn drop_on_window(ctx: &egui::Context, app: &mut App, name: &str, bytes: Vec<u8>) {
    let file: egui::DroppedFileHandle = std::sync::Arc::new(DroppedBytes {
        path: std::path::PathBuf::from(name),
        bytes,
    });
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 940.0),
            )),
            dropped_files: vec![file],
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    for _ in 0..8 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

#[test]
fn a_newcomer_opens_a_design_by_dropping_it_in_the_browser() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    app.home_open = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    let sample = pcbcraft_engine::Session::sample()
        .map_err(|e| e.to_string())?
        .project;
    assert_ne!(app.project, sample, "starts on a different design");

    // Dropping a design onto the start screen opens it and enters the schematic.
    drop_on_window(&ctx, &mut app, "board.pcbcraft", sample_bytes()?);
    assert_eq!(
        app.project, sample,
        "the dropped design opens: {}",
        app.message
    );
    assert!(!app.home_open, "dropping a design leaves the start screen");
    assert!(
        app.message.contains("Opened board.pcbcraft"),
        "{}",
        app.message
    );

    // Dropping a footprint onto the Library aside in the browser still imports it.
    app.region().left_tab = "library".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let footprint = br#"(footprint "BrowserDrop_R" (layer "F.Cu")
  (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;
    drop_on_window(
        &ctx,
        &mut app,
        "BrowserDrop_R.kicad_mod",
        footprint.to_vec(),
    );
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == "BrowserDrop_R"),
        "library drop still works in the browser: {}",
        app.message
    );

    // Dropping a design while the Library aside is open still opens the design.
    app.tool_call("new_design", json!({}));
    assert_ne!(app.project, sample);
    drop_on_window(&ctx, &mut app, "again.pcbcraft", sample_bytes()?);
    assert_eq!(
        app.project, sample,
        "design drop wins over library drop for design files: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_a_drop_overlay_when_dragging_a_file_over_the_browser() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);

    assert!(
        !paints_text(&ctx, &mut app, "Drop file here")?,
        "no drop overlay when nothing is hovered"
    );

    app.region().left_tab = "library".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    let mut shows_overlay = false;
    let mut shows_library_hint = false;
    for _ in 0..2 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440.0, 940.0),
                )),
                hovered_files: vec![egui::HoveredFile::default()],
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
        shows_overlay = output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                return text.galley.text().contains("Drop file here");
            }
            false
        });
        shows_library_hint = output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                return text.galley.text().contains("part file");
            }
            false
        });
    }
    assert!(
        shows_overlay,
        "drop overlay appears while dragging a file over the browser"
    );
    assert!(
        shows_library_hint,
        "drop overlay mentions part files when the Library aside is open"
    );

    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !paints_text(&ctx, &mut app, "Drop file here")?,
        "drop overlay disappears once the drag leaves"
    );
    Ok(())
}
