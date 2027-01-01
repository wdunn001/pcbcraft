//! Stories for part services: drop a downloaded archive, and list download-by-hand services.
use super::super::*;
use super::support::*;
use pcbcraft_library::sources::PartResult;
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

#[test]
fn a_newcomer_chooses_snapmagic_part_in_library_tab() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.part_search = "TPS7A3301".into();
    let ctx = egui::Context::default();
    assert!(
        waits_for_text(&ctx, &mut app, "SnapMagic")?,
        "the Library tab links to SnapMagic search"
    );
    let snapmagic = leftmost_painted_text_center_filtered(&ctx, &mut app, "SnapMagic", |_| true)?
        .ok_or("the SnapMagic link is on screen")?;
    tap_at(&ctx, &mut app, snapmagic)?;
    let zip = pcbcraft_io::zip_entries(&[
        ("ZIP_U.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        ("ZIP_FP.kicad_mod".into(), FOOTPRINT.as_bytes().to_vec()),
    ])?;
    assert!(
        app.import_part_archive("snapmagic.zip", &zip, None),
        "{}",
        app.message
    );
    assert!(
        app.project
            .library
            .symbols
            .iter()
            .any(|s| s.name == "ZIP_U"),
        "the imported symbol is in the project library"
    );
    let notice = app
        .project
        .library
        .notices
        .first()
        .ok_or("import records a source notice")?;
    assert!(
        notice.contains("SnapMagic") && notice.contains("terms"),
        "the notice names SnapMagic and its terms: {notice}"
    );
    Ok(())
}

#[test]
fn ultra_librarian_listed_in_library_tab() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.part_search = "LM358".into();
    let ctx = egui::Context::default();
    assert!(
        paints_text(&ctx, &mut app, "Ultra Librarian")?,
        "the Library tab should list Ultra Librarian beside other part services"
    );
    Ok(())
}

fn sample_part(mpn: &str) -> PartResult {
    PartResult {
        source: "Mouser".into(),
        mpn: mpn.into(),
        manufacturer: "Sample Maker".into(),
        description: "sample".into(),
        kind: String::new(),
        distributor: "Mouser".into(),
        sku: "1-X".into(),
        stock: 1,
        price_breaks: vec![],
        lifecycle: String::new(),
        datasheet_url: String::new(),
        product_url: String::new(),
        retrieved_at: 0,
        package: String::new(),
    }
}

#[test]
fn a_newcomer_second_archive_import_does_not_reuse_an_earlier_service_pick() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.part_search = "TPS7A3301".into();
    let ctx = egui::Context::default();
    let snapmagic = leftmost_painted_text_center_filtered(&ctx, &mut app, "SnapMagic", |_| true)?
        .ok_or("the SnapMagic link is on screen")?;
    tap_at(&ctx, &mut app, snapmagic)?;
    let zip = |sym: &str, fp: &str| {
        pcbcraft_io::zip_entries(&[
            (
                format!("{sym}.kicad_sym"),
                SYMBOL.replace("ZIP_U", sym).into_bytes(),
            ),
            (
                format!("{fp}.kicad_mod"),
                FOOTPRINT.replace("ZIP_FP", fp).into_bytes(),
            ),
        ])
    };
    assert!(
        app.import_part_archive("first.zip", &zip("ZIP_U", "ZIP_FP")?, None),
        "{}",
        app.message
    );
    assert!(
        app.project
            .library
            .notices
            .iter()
            .any(|n| n.contains("SnapMagic")),
        "the first import names SnapMagic"
    );
    assert!(
        app.import_part_archive("second.zip", &zip("ZIP_V", "ZIP_FP2")?, None),
        "{}",
        app.message
    );
    let other = app
        .project
        .library
        .notices
        .iter()
        .find(|n| n.contains("ZIP_V"))
        .ok_or("the second import records a notice")?;
    assert!(
        !other.contains("SnapMagic"),
        "the second import must not still name SnapMagic: {other}"
    );
    Ok(())
}

#[test]
fn a_newcomer_placing_dialog_import_without_link_keeps_part_mpn() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.distributor_place_open(
        &ctx,
        sample_part("LM358-NOPB"),
        "board",
        pcbcraft_geom::Point::new(20.0, 20.0),
        None,
    );
    let zip = pcbcraft_io::zip_entries(&[
        ("ZIP_U.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        ("ZIP_FP.kicad_mod".into(), FOOTPRINT.as_bytes().to_vec()),
    ])?;
    assert!(
        app.import_part_archive("hand.zip", &zip, None),
        "{}",
        app.message
    );
    let notice = app
        .project
        .library
        .notices
        .first()
        .ok_or("import records a source notice")?;
    assert!(
        notice.contains("LM358-NOPB"),
        "the notice names the distributor part number, not only the symbol: {notice}"
    );
    assert!(
        !notice.contains("SnapMagic"),
        "without a service link the notice must not name a part service: {notice}"
    );
    Ok(())
}

#[test]
fn a_newcomer_part_service_pick_clears_on_new_design() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.part_search = "TPS7A3301".into();
    let ctx = egui::Context::default();
    let snapmagic = leftmost_painted_text_center_filtered(&ctx, &mut app, "SnapMagic", |_| true)?
        .ok_or("the SnapMagic link is on screen")?;
    tap_at(&ctx, &mut app, snapmagic)?;
    assert!(app.tool_call("new_design", json!({})), "{}", app.message);
    let zip = pcbcraft_io::zip_entries(&[
        (
            "ZIP_W.kicad_sym".into(),
            SYMBOL.replace("ZIP_U", "ZIP_W").into_bytes(),
        ),
        (
            "ZIP_FP3.kicad_mod".into(),
            FOOTPRINT.replace("ZIP_FP", "ZIP_FP3").into_bytes(),
        ),
    ])?;
    assert!(
        app.import_part_archive("other.zip", &zip, None),
        "{}",
        app.message
    );
    let notice = app
        .project
        .library
        .notices
        .first()
        .ok_or("import records a notice")?;
    assert!(
        !notice.contains("SnapMagic"),
        "a pick from the previous project must not attribute this import: {notice}"
    );
    Ok(())
}

#[test]
fn ultra_librarian_listed_in_distributor_placing_dialog() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.distributor_place_open(
        &ctx,
        sample_part("LM358"),
        "board",
        pcbcraft_geom::Point::new(20.0, 20.0),
        None,
    );
    assert!(
        paints_text(&ctx, &mut app, "Ultra Librarian")?,
        "Place a distributor part should list Ultra Librarian for the MPN"
    );
    Ok(())
}
