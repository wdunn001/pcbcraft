//! A downloaded part archive arrives as symbol, footprint and 3D model in one step.
use pcbcraft_engine::{Error, Session};
use serde_json::json;

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "ZIP_U"
    (symbol "ZIP_U_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

const FOOTPRINT: &str = r#"(footprint "ZIP_FP" (layer "F.Cu")
  (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;

const STEP: &[u8] = include_bytes!("../../io/tests/fixtures/box.step");

fn archive(model: &[u8]) -> Result<String, Error> {
    use base64::Engine;
    let zip = pcbcraft_io::zip_entries(&[
        ("P/KiCad/ZIP_U.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        (
            "P/KiCad/ZIP_FP.kicad_mod".into(),
            FOOTPRINT.as_bytes().to_vec(),
        ),
        ("P/3D/ZIP_U.step".into(), model.to_vec()),
    ])
    .map_err(Error::Invalid)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(zip))
}

#[test]
fn snapmagic_import_shows_definition_source_and_licence_before_use() -> Result<(), Error> {
    let zip = pcbcraft_io::zip_entries(&[
        ("P/KiCad/ZIP_U.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        (
            "P/KiCad/ZIP_FP.kicad_mod".into(),
            FOOTPRINT.as_bytes().to_vec(),
        ),
    ])
    .map_err(Error::Invalid)?;
    let preview = pcbcraft_library::part_archive::read_part_archive(&zip)
        .map_err(|e| Error::Invalid(format!("definitions must read before import: {e}")))?;
    assert_eq!(preview.symbols[0].name, "ZIP_U");
    let mut s = Session::default();
    s.execute(
        "library.import_part_archive",
        json!({
            "data": archive(STEP)?,
            "service":"snapmagic",
            "part_number":"ZIP-1",
        }),
        None,
    )?;
    let notice = s
        .project
        .library
        .notices
        .first()
        .ok_or_else(|| Error::Invalid("notice missing".into()))?;
    assert!(
        notice.contains("ZIP-1") && notice.contains("SnapMagic"),
        "{notice}"
    );
    assert!(notice.contains("terms"), "{notice}");
    Ok(())
}

#[test]
fn one_import_brings_symbol_footprint_and_model_and_one_undo_takes_them_back() -> Result<(), Error>
{
    let mut s = Session::default();
    let before = s.project.library.clone();
    let out = s.execute(
        "library.import_part_archive",
        json!({"data":archive(STEP)?,"service":"snapmagic","part_number":"ZIP-1"}),
        None,
    )?;
    let text = out.to_string();
    assert!(
        text.contains("ZIP_U") && text.contains("\"model\":true"),
        "{text}"
    );
    let footprint = s
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == "ZIP_FP");
    let model = footprint.and_then(|f| f.model.as_ref());
    assert!(model.is_some_and(|m| m.path == "ZIP_U.step" && !m.embedded.is_empty()));
    assert!(
        s.project
            .library
            .symbols
            .iter()
            .any(|d| d.name == "ZIP_U" && d.footprint == "ZIP_FP")
    );
    assert!(
        s.project.library.notices[0].starts_with("ZIP-1: downloaded by hand from SnapMagic."),
        "{:?}",
        s.project.library.notices
    );
    s.undo()?;
    assert_eq!(s.project.library, before);
    Ok(())
}

#[test]
fn lcsc_service_sets_the_hand_download_notice() -> Result<(), Error> {
    let mut s = Session::default();
    let _out = s.execute(
        "library.import_part_archive",
        json!({"data":archive(STEP)?,"service":"lcsc","part_number":"0402WGF5101TCE"}),
        None,
    )?;
    assert!(
        s.project.library.notices[0].starts_with("0402WGF5101TCE: downloaded by hand from LCSC."),
        "{:?}",
        s.project.library.notices
    );
    Ok(())
}

#[test]
fn a_model_that_does_not_read_leaves_the_drawings_in() -> Result<(), Error> {
    let mut s = Session::default();
    let out = s.execute(
        "library.import_part_archive",
        json!({"data":archive(b"not a step file")?}),
        None,
    )?;
    let text = out.to_string();
    assert!(
        text.contains("\"model\":false") && text.contains("ZIP_U.step"),
        "{text}"
    );
    assert!(
        s.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == "ZIP_FP" && f.model.is_none())
    );
    Ok(())
}

#[test]
fn component_search_engine_download_keeps_its_source_notice() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute(
        "library.import_part_archive",
        json!({"data":archive(STEP)?,"service":"component-search-engine","part_number":"ESP32-WROOM-32E"}),
        None,
    )?;
    assert!(
        s.project.library.notices[0]
            .starts_with("ESP32-WROOM-32E: downloaded by hand from Component Search Engine."),
        "{:?}",
        s.project.library.notices
    );
    Ok(())
}

#[test]
fn ultra_librarian_import_keeps_a_source_notice() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute(
        "library.import_part_archive",
        json!({"data":archive(STEP)?,"service":"ultra-librarian","part_number":"LM358"}),
        None,
    )?;
    assert!(
        s.project.library.notices[0].starts_with("LM358: downloaded by hand from Ultra Librarian."),
        "{:?}",
        s.project.library.notices
    );
    Ok(())
}

#[test]
fn bad_parameters_change_nothing() -> Result<(), Error> {
    let mut s = Session::default();
    let before = s.inspect();
    for params in [
        json!({}),
        json!({"data":"!!"}),
        json!({"data":"aGk="}),
        json!({"path":"no-such-file.zip"}),
        json!({"data":archive(STEP)?,"path":"x.zip"}),
        json!({"data":archive(STEP)?,"service":"nobody"}),
        json!({"data":archive(STEP)?,"notice":" "}),
    ] {
        assert!(
            s.execute("library.import_part_archive", params, None)
                .is_err()
        );
    }
    assert_eq!(s.inspect(), before);
    Ok(())
}
