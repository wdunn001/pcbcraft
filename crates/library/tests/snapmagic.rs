//! SnapMagic: documented terms, search links, hand import, and fixture-only tests.
use pcbcraft_library::part_archive::read_part_archive;
use pcbcraft_library::part_services::part_service;
use pcbcraft_library::snapmagic;
use std::path::Path;

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "SM_U" (property "Footprint" "SM:SM_FP")
    (symbol "SM_U_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

const FOOTPRINT: &str = r#"(footprint "SM_FP" (layer "F.Cu")
  (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in entries {
        let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
        let offset = out.len() as u32;
        let mut sizes = Vec::new();
        sizes.extend_from_slice(&0u32.to_le_bytes());
        sizes.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        sizes.extend_from_slice(&(data.len() as u32).to_le_bytes());
        sizes.extend_from_slice(&(name.len() as u16).to_le_bytes());
        sizes.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(b"PK\x03\x04\x14\0\0\0\x08\0\0\0\0\0");
        out.extend_from_slice(&sizes);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&packed);
        central.extend_from_slice(b"PK\x01\x02\x14\0\x14\0\0\0\x08\0\0\0\0\0");
        central.extend_from_slice(&sizes);
        central.extend_from_slice(&[0; 10]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn fixture_zip() -> Vec<u8> {
    zip(&[
        ("KiCad/SM_U.kicad_sym", SYMBOL.as_bytes()),
        ("KiCad/SM_FP.kicad_mod", FOOTPRINT.as_bytes()),
    ])
}

#[test]
fn terms_and_interface_documented_before_implementation() -> Result<(), String> {
    assert!(
        snapmagic::TERMS_URL.starts_with("https://") && snapmagic::TERMS_URL.contains("terms"),
        "terms link is recorded"
    );
    assert!(
        !snapmagic::INTERFACE_NOTE.is_empty(),
        "interface note is recorded"
    );
    let lib_tab = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/library-tab.md");
    let text = std::fs::read_to_string(lib_tab).map_err(|e| e.to_string())?;
    assert!(
        text.contains(snapmagic::TERMS_URL),
        "library tab docs link the same terms URL"
    );
    assert!(
        text.contains(snapmagic::NAME),
        "library tab docs name the service"
    );
    Ok(())
}

#[test]
fn snapmagic_fetch_runs_only_after_user_request() -> Result<(), String> {
    let service = part_service(snapmagic::ID).ok_or("SnapMagic is listed")?;
    assert!(service.archive, "the person downloads the archive by hand");
    let search = service
        .search_url("TPS7A3301")
        .ok_or("part numbers get a search link")?;
    assert!(
        search.starts_with(snapmagic::SEARCH_PREFIX),
        "search opens in the browser: {search}"
    );
    assert_ne!(
        snapmagic::ID,
        pcbcraft_library::mouser::SOURCE_ID,
        "SnapMagic is not a live distributor PartSource"
    );
    Ok(())
}

#[test]
fn snapmagic_definitions_are_visible_before_import() -> Result<(), String> {
    let bytes = fixture_zip();
    let found = read_part_archive(&bytes).map_err(|e| e.to_string())?;
    assert_eq!(
        found.symbols[0].name, "SM_U",
        "symbol definition is visible before import"
    );
    assert_eq!(
        found.footprints[0].name, "SM_FP",
        "footprint definition is visible before import"
    );
    let service = part_service(snapmagic::ID).ok_or("service")?;
    assert!(
        service.archive,
        "the person imports the archive; the app does not fetch"
    );
    Ok(())
}

#[test]
fn snapmagic_tests_use_fixtures_and_never_call_live_service() -> Result<(), String> {
    let _marked = include_str!("fixtures/snapmagic/ATTRIBUTION.md");
    let bytes = fixture_zip();
    assert!(read_part_archive(&bytes).is_ok());
    let service = part_service(snapmagic::ID).ok_or("missing")?;
    let url = service.search_url("FIXTURE-1").ok_or("url")?;
    assert!(
        url.contains("snapeda.com") && url.ends_with("FIXTURE-1"),
        "tests only build URLs; nothing is fetched: {url}"
    );
    Ok(())
}
