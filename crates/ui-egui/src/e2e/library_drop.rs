//! Story: a part file downloaded by hand is dropped on the Library aside.
use super::super::*;
use super::audit;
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
struct Dropped(PathBuf, &'static str);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.1.as_bytes().to_vec())
    }
}

fn drop_file(ctx: &egui::Context, app: &mut App, name: &str, text: &'static str) {
    let file: egui::DroppedFileHandle = Arc::new(Dropped(PathBuf::from(name), text));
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

#[test]
fn a_newcomer_adds_a_downloaded_footprint_file_by_dropping_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    // The newcomer sees the area and opens it to read what to do.
    let names = on_screen_names(&ctx, &app);
    let title = names
        .iter()
        .find(|n| n.contains("Add a downloaded file"))
        .ok_or_else(|| format!("no drop area among {names:?}"))?
        .clone();
    tap_id(&ctx, &mut app, &title)?;

    // A file that is not a library file is refused in plain words.
    drop_file(&ctx, &mut app, "notes.txt", "hello");
    assert!(
        app.message.contains("not a library file"),
        "{}",
        app.message
    );
    assert!(app.project.library.footprints.is_empty());

    drop_file(&ctx, &mut app, "Drop_R.kicad_mod", FOOTPRINT);
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == "Drop_R"),
        "{}",
        app.message
    );
    assert!(
        app.project
            .library
            .notices
            .iter()
            .any(|n| n.contains("Added by hand")),
        "{:?}",
        app.project.library.notices
    );

    // The newcomer writes their own note over the default, then drops a symbol.
    let field = on_screen_names(&ctx, &app)
        .into_iter()
        .find(|n| n.starts_with("textinput:") && n.contains("Licence note"))
        .ok_or("no licence note field")?;
    type_into(&ctx, &mut app, &field, "Bought from the maker")?;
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
