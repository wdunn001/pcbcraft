//! Part service archives read whatever folders they use, and search links are safe.
use pcbcraft_library::part_archive::read_part_archive;
use pcbcraft_library::part_services::{PART_SERVICES, part_service};

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "ZIP_U" (property "Footprint" "Maker:ZIP_FP")
    (symbol "ZIP_U_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

const FOOTPRINT: &str = r#"(module "ZIP_FP" (layer F.Cu)
  (pad 1 smd rect (at 0 0) (size 1 1) (layers F.Cu F.Mask F.Paste)))"#;

/// A ZIP with every entry deflated, as the services send them.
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

#[test]
fn a_deflated_archive_reads_and_links_the_symbol_to_its_footprint() -> Result<(), String> {
    let found = read_part_archive(&zip(&[
        ("LIB_ZIP/readme.txt", b"hi"),
        ("LIB_ZIP/KiCad/ZIP_U.kicad_sym", SYMBOL.as_bytes()),
        ("LIB_ZIP/KiCad/ZIP_FP.kicad_mod", FOOTPRINT.as_bytes()),
        ("LIB_ZIP/KiCad/old.mod", b"not read"),
        ("LIB_ZIP/3D/ZIP_U.stp", b"STEP"),
    ]))?;
    assert_eq!(found.symbols.len(), 1);
    assert_eq!(found.symbols[0].footprint, "ZIP_FP");
    assert_eq!(found.footprints.len(), 1);
    assert_eq!(
        found.model,
        Some(("ZIP_U.stp".to_owned(), b"STEP".to_vec()))
    );
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    Ok(())
}

#[test]
fn a_bad_file_is_named_and_an_archive_with_no_definitions_is_refused() -> Result<(), String> {
    let found = read_part_archive(&zip(&[
        ("a.kicad_mod", FOOTPRINT.as_bytes()),
        ("b.kicad_sym", b"nonsense"),
    ]))?;
    assert!(found.problems[0].starts_with("b.kicad_sym"));
    assert!(read_part_archive(&zip(&[("readme.txt", b"hi")])).is_err());
    assert!(read_part_archive(b"not a zip").is_err());
    let mut cut = zip(&[("a.kicad_mod", FOOTPRINT.as_bytes())]);
    cut.drain(10..40);
    assert!(read_part_archive(&cut).is_err());
    Ok(())
}

#[test]
fn search_links_carry_the_part_number_encoded() -> Result<(), String> {
    let service = part_service("component-search-engine").ok_or("missing")?;
    assert_eq!(
        service.search_url(" ESP32-WROOM-32E ").as_deref(),
        Some("https://componentsearchengine.com/search?term=ESP32-WROOM-32E")
    );
    assert_eq!(
        service.search_url("a b&c/d#").as_deref(),
        Some("https://componentsearchengine.com/search?term=a%20b%26c%2Fd%23")
    );
    for each in &PART_SERVICES {
        assert_eq!(each.search_url("  "), None);
        assert!(
            each.search_url("x")
                .is_some_and(|u| u.starts_with("https://"))
        );
    }
    Ok(())
}
