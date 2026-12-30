//! Story: a newcomer drops the archive downloaded from a part service on the Library tab.
use super::super::*;
use super::support::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "ZIP_U"
    (symbol "ZIP_U_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

const FOOTPRINT: &str = r#"(footprint "ZIP_FP" (layer "F.Cu")
  (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;

/// A file as the window system hands it over.
#[derive(Debug)]
struct Dropped(PathBuf, Vec<u8>);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.1.clone())
    }
}

#[test]
fn a_newcomer_drops_a_part_download_and_gets_symbol_and_footprint() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    let zip = pcbcraft_io::zip_entries(&[
        ("ZIP_U.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        ("ZIP_FP.kicad_mod".into(), FOOTPRINT.as_bytes().to_vec()),
    ])?;
    let file: egui::DroppedFileHandle = Arc::new(Dropped(PathBuf::from("ZIP_U.zip"), zip));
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
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

    assert!(
        app.project
            .library
            .symbols
            .iter()
            .any(|s| s.name == "ZIP_U"),
        "{}",
        app.message
    );
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == "ZIP_FP")
    );
    assert!(app.message.contains("no 3D model"), "{}", app.message);
    Ok(())
}
