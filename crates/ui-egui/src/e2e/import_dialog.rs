//! Stories for the Import window: it stays inside the screen, a file is chosen with
//! the picker or by dropping it, and every entry brings its file in.
//!
//! Context: `file_dialogs.rs`. The browser stories run with `browser` set and an
//! in-memory provider, so bytes stand in for the browser's file picker.
use super::super::*;
use super::support::*;
use pcbcraft_mcp::{MemHost, ProjectHost};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

const DXF: &[u8] = b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nF_Silk\n10\n1\n20\n5\n11\n11\n21\n5\n0\nENDSEC\n0\nEOF\n";
const SVG: &[u8] =
    br#"<svg width="20mm" height="20mm"><line x1="1mm" y1="1mm" x2="9mm" y2="1mm"/></svg>"#;
const SHEET: &[u8] = br#"{"components":[{"kind":"resistor","reference":"R91","value":"10k","position":{"x":10,"y":20}}]}"#;
const SYMBOL: &[u8] = br#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "Pick_S"
    (symbol "Pick_S_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;
const FOOTPRINT: &[u8] = br#"(footprint "Pick_R" (layer "F.Cu")
  (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste"))
  (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;
const BOARD: &[u8] =
    include_bytes!("../../../io/tests/fixtures/board_import_simple_2layer.kicad_pcb");
const SCHEMATIC: &[u8] =
    include_bytes!("../../../io/tests/fixtures/schematic_import_flat.kicad_sch");
const PART_MODEL: &[u8] = include_bytes!("../../../library/tests/fixtures/part_model/current.xml");
const MACHINE: &[u8] =
    include_bytes!("../../../io/tests/fixtures/machine-profiles/commarker-b6-mopa.toml");

/// Files the "user" will choose: names and bytes.
type Staged = Rc<RefCell<Vec<(String, Vec<u8>)>>>;

/// The browser's provider: files reach the app only once it asks for a picker.
#[derive(Clone, Default)]
struct Shared {
    host: Rc<RefCell<MemHost>>,
    staged: Staged,
    /// The file endings each picker was asked to offer.
    asked: Rc<RefCell<Vec<String>>>,
}

impl Shared {
    fn stage(&self, name: &str, bytes: &[u8]) {
        self.staged
            .borrow_mut()
            .push((name.to_owned(), bytes.to_vec()));
    }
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
    fn request_open_types(&mut self, accept: &str) {
        self.asked.borrow_mut().push(accept.to_owned());
        self.request_open();
    }
    fn pick_open(&mut self) -> Option<(String, Vec<u8>)> {
        self.host.borrow_mut().pick_open()
    }
    fn save_download(&mut self, filename: &str, bytes: &[u8]) -> Result<(), String> {
        self.host.borrow_mut().save_download(filename, bytes)
    }
}

fn settle(ctx: &egui::Context, app: &mut App) {
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

fn sample_app() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    (egui::Context::default(), app)
}

fn browser_app(host: &Shared) -> (egui::Context, App) {
    let (ctx, app) = sample_app();
    let mut app = app.with_project_host(Box::new(host.clone()));
    app.browser = true;
    settle(&ctx, &mut app);
    (ctx, app)
}

fn tap(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    authoring::tests::tap(ctx, app, label)?;
    settle(ctx, app);
    Ok(())
}

/// File > Import > More…, then the entry named `entry`.
fn open_import(ctx: &egui::Context, app: &mut App, entry: &str) -> Result<(), String> {
    tap(ctx, app, "File")?;
    tap(ctx, app, "Import")?;
    tap(ctx, app, "More…")?;
    tap(ctx, app, entry)
}

/// Choose a staged file with the picker button and press Import.
fn pick_and_import(entry: &str, name: &str, bytes: &[u8]) -> Result<(App, Project), String> {
    let host = Shared::default();
    host.stage(name, bytes);
    let (ctx, mut app) = browser_app(&host);
    let before = app.project.clone();
    open_import(&ctx, &mut app, entry)?;
    tap(&ctx, &mut app, "Choose file…")?;
    assert!(
        paints_text(&ctx, &mut app, name)?,
        "the window names the chosen file"
    );
    let ending = name.rsplit('.').next().unwrap_or_default();
    assert!(
        host.asked.borrow().iter().any(|a| a.contains(ending)),
        "the picker offers .{ending}: {:?}",
        host.asked.borrow()
    );
    tap(&ctx, &mut app, "Import")?;
    assert!(!app.edit.dialog.open, "{entry}: {}", app.message);
    assert!(app.message.contains(name), "{entry}: {}", app.message);
    Ok((app, before))
}

#[test]
fn a_newcomer_imports_a_board_file_in_the_browser() -> Result<(), String> {
    let (app, _) = pick_and_import("Board interchange file", "one.kicad_pcb", BOARD)?;
    assert_eq!(app.project.components.len(), 1, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_imports_a_schematic_file_in_the_browser() -> Result<(), String> {
    let (app, _) = pick_and_import("Schematic interchange file", "flat.kicad_sch", SCHEMATIC)?;
    assert_eq!(app.project.components.len(), 2, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_imports_a_dxf_drawing_in_the_browser() -> Result<(), String> {
    let (app, before) = pick_and_import("DXF drawing", "art.dxf", DXF)?;
    assert!(app.project.graphics.len() > before.graphics.len());
    Ok(())
}

#[test]
fn a_newcomer_imports_an_svg_drawing_in_the_browser() -> Result<(), String> {
    let (app, before) = pick_and_import("SVG drawing", "art.svg", SVG)?;
    assert!(app.project.graphics.len() > before.graphics.len());
    Ok(())
}

#[test]
fn a_newcomer_imports_a_schematic_sheet_in_the_browser() -> Result<(), String> {
    let (app, before) = pick_and_import("Schematic sheet", "power.json", SHEET)?;
    assert_eq!(app.project.sheets.len(), before.sheets.len() + 1);
    assert!(app.project.sheets.iter().any(|s| s.name == "power"));
    Ok(())
}

#[test]
fn a_newcomer_imports_a_symbol_library_file_in_the_browser() -> Result<(), String> {
    let (app, _) = pick_and_import("Symbol library file", "parts.kicad_sym", SYMBOL)?;
    assert!(
        app.project
            .library
            .symbols
            .iter()
            .any(|s| s.name == "Pick_S")
    );
    Ok(())
}

#[test]
fn a_newcomer_imports_a_footprint_file_in_the_browser() -> Result<(), String> {
    let (app, _) = pick_and_import("Footprint file", "Pick_R.kicad_mod", FOOTPRINT)?;
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == "Pick_R")
    );
    Ok(())
}

#[test]
fn a_newcomer_imports_a_part_model_file_in_the_browser() -> Result<(), String> {
    let (app, _) = pick_and_import("PartModel file (JEP30)", "TEST100.xml", PART_MODEL)?;
    let library = &app.project.library;
    assert!(
        library.symbols.iter().any(|s| s.name == "TEST100"),
        "the pin table arrives as a symbol: {}",
        app.message
    );
    assert!(
        library.footprints.iter().any(|f| f.name == "DR5"),
        "the land pattern arrives as a footprint: {}",
        app.message
    );
    assert!(
        app.message.contains("power pins"),
        "the message says what the file leaves open: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_imports_a_machine_profile_in_the_browser() -> Result<(), String> {
    let (app, before) = pick_and_import("Machine profile", "laser.toml", MACHINE)?;
    assert!(app.project.machine_profiles.len() > before.machine_profiles.len());
    Ok(())
}

#[test]
fn a_newcomer_is_told_in_the_window_why_an_import_failed() -> Result<(), String> {
    let host = Shared::default();
    host.stage("broken.svg", b"not a drawing");
    let (ctx, mut app) = browser_app(&host);
    let before = app.revision;
    open_import(&ctx, &mut app, "SVG drawing")?;
    tap(&ctx, &mut app, "Import")?;
    assert!(app.edit.dialog.open);
    assert!(paints_text(&ctx, &mut app, "Choose a file first.")?);
    tap(&ctx, &mut app, "Choose file…")?;
    tap(&ctx, &mut app, "Import")?;
    assert!(app.edit.dialog.open, "a failed import keeps the window");
    assert!(paints_text(&ctx, &mut app, "not an SVG drawing")?);
    assert_eq!(app.revision, before, "the design is untouched");
    tap(&ctx, &mut app, "Close")?;
    assert!(!app.edit.dialog.open);
    Ok(())
}

/// A file as the window system hands it over.
#[derive(Debug)]
struct Dropped(PathBuf, &'static [u8]);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.1.to_vec())
    }
}

#[test]
fn a_newcomer_drops_a_file_on_the_import_window() -> Result<(), String> {
    let host = Shared::default();
    let (ctx, mut app) = browser_app(&host);
    open_import(&ctx, &mut app, "DXF drawing")?;
    let file: egui::DroppedFileHandle = Arc::new(Dropped(PathBuf::from("art.svg"), SVG));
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
    settle(&ctx, &mut app);
    assert_eq!(app.edit.dialog.format, "svg_drawing", "the entry follows");
    let before = app.project.graphics.len();
    tap(&ctx, &mut app, "Import")?;
    assert!(app.project.graphics.len() > before, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_on_the_desktop_browses_for_the_file_to_import() -> Result<(), String> {
    let (ctx, mut app) = sample_app();
    settle(&ctx, &mut app);
    open_import(&ctx, &mut app, "SVG drawing")?;
    tap(&ctx, &mut app, "Choose file…")?;
    assert!(app.chooser_open(), "a window lists the files");
    Ok(())
}

#[test]
fn the_import_window_is_as_tall_as_its_content_and_stays_on_screen() -> Result<(), String> {
    for (width, height) in [(800.0, 520.0), (1280.0, 720.0), (1920.0, 1300.0)] {
        for format in pcbcraft_io::formats::listed(
            pcbcraft_io::formats::Direction::Import,
            pcbcraft_io::formats::Scope::Parts,
        ) {
            let (ctx, mut app) = sample_app();
            REPLAY_SCREEN.with(|cell| cell.set(Some((width, height))));
            app.open_dialog(file_dialogs::Mode::Import, Some(format.id), None, vec![]);
            settle(&ctx, &mut app);
            settle(&ctx, &mut app);
            REPLAY_SCREEN.with(|cell| cell.set(None));
            let rect = ctx
                .memory(|m| m.area_rect(egui::Id::new("file-dialog")))
                .ok_or("the window registers an area")?;
            let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
            assert!(
                screen.contains_rect(rect),
                "{} at {width} by {height}: {rect:?}",
                format.id
            );
            assert!(
                rect.height() <= 520.0,
                "{}: taller than its content: {rect:?}",
                format.id
            );
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_loads_a_rule_profile_file_in_the_browser() -> Result<(), String> {
    let host = Shared::default();
    host.stage(
        "mine.toml",
        include_bytes!("../../../engine/profiles/usb2.toml"),
    );
    let (ctx, mut app) = browser_app(&host);
    for net in ["USB_D+", "USB_D-"] {
        app.tool_call("net.create", json!({"name": net}));
    }
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    tap_id(&ctx, &mut app, "button:Add profile")?;
    tap_id(&ctx, &mut app, "button:From a file")?;
    settle(&ctx, &mut app);
    assert!(
        paints_text_tall(&ctx, &mut app, "Pair USB: USB_D+ and USB_D-")?,
        "the file is previewed: {}",
        app.message
    );
    Ok(())
}
