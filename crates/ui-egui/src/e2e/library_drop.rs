//! Stories: a symbol or footprint file is imported with the button or dropped on the app.
use super::super::*;
use super::audit;
use super::library::{chooser_goes_to, story_folder};
use super::support::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "Drop_S"
    (symbol "Drop_S_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

const FOOTPRINT: &str = r#"(footprint "Drop_R" (layer "F.Cu")
  (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste"))
  (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;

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

fn drop_file(ctx: &egui::Context, app: &mut App, name: &str, text: &'static str) {
    drop_bytes(ctx, app, name, text.as_bytes());
}

fn drop_bytes(ctx: &egui::Context, app: &mut App, name: &str, bytes: &'static [u8]) {
    let file: egui::DroppedFileHandle = Arc::new(Dropped(PathBuf::from(name), bytes));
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
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

fn on_screen_names(ctx: &egui::Context, app: &App) -> Vec<String> {
    audit::controls(ctx, app)
        .into_iter()
        .filter_map(|c| c.id)
        .collect()
}

fn footprint_named(app: &App, name: &str) -> bool {
    app.project
        .library
        .footprints
        .iter()
        .any(|f| f.name == name)
}

#[test]
fn a_newcomer_adds_a_downloaded_footprint_file_by_dropping_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    // A file that is not a library file is refused in plain words.
    drop_file(&ctx, &mut app, "notes.txt", "hello");
    assert!(
        app.message.contains("not a library file"),
        "{}",
        app.message
    );
    assert!(app.project.library.footprints.is_empty());

    drop_file(&ctx, &mut app, "Drop_R.kicad_mod", FOOTPRINT);
    assert!(footprint_named(&app, "Drop_R"), "{}", app.message);
    assert!(
        app.project
            .library
            .notices
            .iter()
            .any(|n| n.contains("Added by hand")),
        "{:?}",
        app.project.library.notices
    );

    // The newcomer opens the import dialog with no part open, writes their own note over
    // the default, closes it and drops a symbol.
    tap_id(&ctx, &mut app, "button:Import symbol/footprint file")?;
    assert!(
        paints_text(
            &ctx,
            &mut app,
            "The file is added to the library of this project. Choose a symbol or footprint \
             file, or drop one on the Library tab."
        )?,
        "the dialog says what happens to the file"
    );
    let field = on_screen_names(&ctx, &app)
        .into_iter()
        .find(|n| n.starts_with("textinput:") && n.contains("Licence note"))
        .ok_or("no licence note field")?;
    type_into(&ctx, &mut app, &field, "Bought from the maker")?;
    tap_id(&ctx, &mut app, "button:Cancel")?;
    drop_file(&ctx, &mut app, "Drop_S.kicad_sym", SYMBOL);
    assert!(
        app.project
            .library
            .symbols
            .iter()
            .any(|d| d.name == "Drop_S"),
        "{}",
        app.message
    );
    assert!(
        app.project
            .library
            .notices
            .iter()
            .any(|n| n == "Bought from the maker"),
        "{:?}",
        app.project.library.notices
    );
    Ok(())
}

const BINARY_SYMBOLS: &[u8] =
    include_bytes!("../../../library/tests/fixtures/binary_library/IC_16PIN.SchLib");
const BINARY_FOOTPRINTS: &[u8] =
    include_bytes!("../../../library/tests/fixtures/binary_library/PAD_HOLE_TYPES.PcbLib");

#[test]
fn a_newcomer_drops_binary_library_files_and_reads_what_was_left_out() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    drop_bytes(&ctx, &mut app, "IC_16PIN.SCHLIB", BINARY_SYMBOLS);
    let symbol = app
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == "IC_16PIN")
        .ok_or_else(|| app.message.clone())?;
    assert_eq!(symbol.pins.len(), 16);
    assert!(
        app.project
            .library
            .notices
            .iter()
            .any(|n| n.contains("Added by hand")),
        "{:?}",
        app.project.library.notices
    );

    drop_bytes(&ctx, &mut app, "holes.PcbLib", BINARY_FOOTPRINTS);
    assert_eq!(app.project.library.footprints.len(), 1, "{}", app.message);
    assert!(app.message.contains("square hole"), "{}", app.message);

    // A file with the right ending and the wrong contents says so and changes nothing.
    drop_bytes(&ctx, &mut app, "holes.SchLib", BINARY_FOOTPRINTS);
    assert!(app.message.contains("Could not read"), "{}", app.message);
    assert_eq!(app.project.library.symbols.len(), 1);
    Ok(())
}

#[test]
fn a_newcomer_imports_a_binary_library_file_by_its_path() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("IC_16PIN.SchLib");
    std::fs::write(&path, BINARY_SYMBOLS).map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    assert!(
        app.import_binary_library_path(&path.to_string_lossy()),
        "{}",
        app.message
    );
    assert_eq!(app.project.library.symbols.len(), 1);
    assert!(!app.import_binary_library_path("/nowhere/none.SchLib"));
    assert!(app.message.contains("Could not read"), "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_imports_a_binary_symbol_file_with_the_button() -> Result<(), String> {
    let folder = story_folder("import-binary-part")?;
    std::fs::write(folder.join("IC_16PIN.SchLib"), BINARY_SYMBOLS).map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Library);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Import symbol/footprint file")?;
    tap_id(&ctx, &mut app, "button:Choose file")?;
    chooser_goes_to(&ctx, &mut app, &folder)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let row = on_screen_names(&ctx, &app)
        .into_iter()
        .find(|n| n.starts_with("button:") && n.ends_with(".SchLib"))
        .ok_or("the chooser does not list the binary symbol file")?;
    tap_id(&ctx, &mut app, &row)?;
    tap_id(&ctx, &mut app, "button:Add this file")?;
    assert!(
        app.project
            .library
            .symbols
            .iter()
            .any(|s| s.name == "IC_16PIN"),
        "{}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

#[test]
fn a_newcomer_drops_a_part_model_file_and_reads_what_it_lacks() -> Result<(), String> {
    const FULL: &str = include_str!("../../../library/tests/fixtures/part_model/current.xml");
    const OLD: &str = include_str!("../../../library/tests/fixtures/part_model/first_edition.xml");
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    drop_file(&ctx, &mut app, "TEST100.xml", FULL);
    assert_eq!(app.project.library.symbols.len(), 1, "{}", app.message);
    assert_eq!(app.project.library.footprints.len(), 1);
    drop_file(&ctx, &mut app, "OLD7.xml", OLD);
    assert_eq!(app.project.library.symbols.len(), 2);
    assert!(
        app.message.contains("No footprint for package X2"),
        "{}",
        app.message
    );
    Ok(())
}

#[test]
fn import_message_shows_new_name_when_reader_notes_and_rename() -> Result<(), String> {
    const FULL: &str = include_str!("../../../library/tests/fixtures/part_model/current.xml");
    let file = pcbcraft_library::part_model::read_part_model(FULL).map_err(|e| e.to_string())?;
    let mut decoy = file
        .footprints
        .first()
        .ok_or("fixture part model has no footprint")?
        .clone();
    decoy
        .pads
        .get_mut(0)
        .ok_or("fixture footprint has no pads")?
        .position
        .x = 999.0;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    shared
        .lock()
        .map_err(|_| "session lock".to_string())?
        .project
        .library
        .footprints
        .push(decoy);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    drop_file(&ctx, &mut app, "TEST100.xml", FULL);
    assert_eq!(app.project.library.footprints.len(), 2, "{}", app.message);
    assert!(
        app.message.contains("DR5_2"),
        "the first note should name the stored footprint: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_imports_a_part_model_file_with_the_button() -> Result<(), String> {
    const FULL: &str = include_str!("../../../library/tests/fixtures/part_model/current.xml");
    let folder = story_folder("import-part-model")?;
    std::fs::write(folder.join("Maker.xml"), FULL).map_err(|e| e.to_string())?;
    std::fs::write(folder.join("Parts.SchLib"), BINARY_SYMBOLS).map_err(|e| e.to_string())?;
    std::fs::write(folder.join("Pads.PcbLib"), BINARY_FOOTPRINTS).map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Library);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Import symbol/footprint file")?;
    tap_id(&ctx, &mut app, "button:Choose file")?;
    chooser_goes_to(&ctx, &mut app, &folder)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let names = on_screen_names(&ctx, &app);
    for row in ["button:Parts.SchLib", "button:Pads.PcbLib"] {
        assert!(
            names.iter().any(|n| n == row),
            "the chooser lists binary library files too, but {row} is missing: {names:?}"
        );
    }
    tap_id(&ctx, &mut app, "button:Maker.xml")?;
    tap_id(&ctx, &mut app, "button:Add this file")?;
    assert_eq!(
        app.project.library.symbols.len(),
        1,
        "the pin table arrives as a symbol: {}",
        app.message
    );
    assert!(
        app.message.contains("power pins"),
        "the message says what the file leaves open: {}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

#[test]
fn a_newcomer_imports_a_footprint_file_with_the_button() -> Result<(), String> {
    let folder = story_folder("import-part")?;
    std::fs::write(folder.join("Drop_R.kicad_mod"), FOOTPRINT).map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::Library);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Import symbol/footprint file")?;
    assert!(app.dock.drop.open, "the button opens the import dialog");
    key(&ctx, &mut app, egui::Key::Escape);
    assert!(!app.dock.drop.open, "Escape closes the import dialog");
    tap_id(&ctx, &mut app, "button:Import symbol/footprint file")?;
    tap_id(&ctx, &mut app, "button:Choose file")?;
    assert!(app.chooser_open(), "Choose file opens the chooser");
    chooser_goes_to(&ctx, &mut app, &folder)?;
    tap_id(&ctx, &mut app, "button:Drop_R.kicad_mod")?;
    tap_id(&ctx, &mut app, "button:Add this file")?;
    assert!(footprint_named(&app, "Drop_R"), "{}", app.message);
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}
