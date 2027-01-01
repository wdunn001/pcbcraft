//! LCSC catalogue drawings: terms links, manual import preview, no network.
use pcbcraft_library::lcsc_drawings::{
    self, LcscImportPreview, SERVICE_ID, catalogue_page, catalogue_page_for_row,
    default_import_notice, preview_import, product_page_url,
};
use pcbcraft_library::part_services::part_service;

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "LCSC_U" (property "Footprint" "LCSC_FP")
    (symbol "LCSC_U_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

const FOOTPRINT: &str = r#"(footprint "LCSC_FP" (layer "F.Cu")
  (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;

fn sample_zip() -> Result<Vec<u8>, String> {
    pcbcraft_io::zip_entries(&[
        ("lcsc/LCSC_U.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        (
            "lcsc/LCSC_FP.kicad_mod".into(),
            FOOTPRINT.as_bytes().to_vec(),
        ),
    ])
}

#[test]
fn terms_and_interface_are_documented_before_implementation() -> Result<(), String> {
    assert!(
        lcsc_drawings::documented_terms_url().starts_with("https://"),
        "terms link"
    );
    assert!(
        lcsc_drawings::documented_interface_url().contains("openapi"),
        "interface link"
    );
    let service = lcsc_drawings::service().ok_or("lcsc part service row")?;
    assert!(!service.archive, "LCSC offers search only");
    assert_eq!(service.id, SERVICE_ID);
    Ok(())
}

#[test]
fn lcsc_drawings_import_uses_fixtures_not_network() -> Result<(), String> {
    let zip = sample_zip()?;
    let preview = preview_import("0402WGF5101TCE", &zip)?;
    assert_eq!(preview.symbols, ["LCSC_U"]);
    assert_eq!(preview.footprints, ["LCSC_FP"]);
    assert!(
        read_part_archive_only(&zip).is_ok(),
        "fixtures read locally"
    );
    Ok(())
}

#[test]
fn imported_definition_shows_preview_source_and_licence() -> Result<(), String> {
    let preview = preview_import("C25905", &sample_zip()?)?;
    assert!(preview.notice.contains("LCSC"));
    assert!(preview.notice.contains("C25905"));
    assert!(!preview.licence.is_empty());
    assert_preview_names(&preview);
    let notice = default_import_notice("0402WGF5101TCE");
    assert!(notice.contains("catalogue terms"));
    Ok(())
}

#[test]
fn element14_row_does_not_get_an_lcsc_product_link() -> Result<(), String> {
    assert!(
        catalogue_page("9338900", "").is_some(),
        "a bare code alone would build an LCSC address"
    );
    assert!(
        catalogue_page_for_row("element14", "9338900", "").is_none(),
        "another distributor's order code must not become an LCSC link"
    );
    assert_eq!(
        catalogue_page_for_row(
            "LCSC",
            "C25905",
            "https://www.lcsc.com/product-detail/C25905.html",
        ),
        Some("https://www.lcsc.com/product-detail/C25905.html".into())
    );
    Ok(())
}

#[test]
fn manual_import_path_when_automation_disallowed() -> Result<(), String> {
    let service = part_service(SERVICE_ID).ok_or("lcsc")?;
    assert!(!service.archive);
    assert_eq!(
        service.search_url("C25905").as_deref(),
        Some("https://www.lcsc.com/search?q=C25905")
    );
    assert_eq!(
        catalogue_page("C25905", "https://www.lcsc.com/product-detail/C25905.html"),
        Some("https://www.lcsc.com/product-detail/C25905.html".into())
    );
    assert_eq!(
        product_page_url("C25905").as_deref(),
        Some("https://www.lcsc.com/product-detail/C25905.html")
    );
    Ok(())
}

fn read_part_archive_only(bytes: &[u8]) -> Result<(), String> {
    let found = pcbcraft_library::part_archive::read_part_archive(bytes)?;
    assert!(!found.symbols.is_empty());
    Ok(())
}

fn assert_preview_names(preview: &LcscImportPreview) {
    assert!(!preview.symbols.is_empty() || !preview.footprints.is_empty());
}
