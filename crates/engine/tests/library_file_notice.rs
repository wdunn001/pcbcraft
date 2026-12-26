//! The library file imports take a path or the text, and keep a licence note.
use pcbcraft_engine::{Error, Session};
use serde_json::json;

const FOOTPRINT: &str = r#"(footprint "Drop_R" (layer "F.Cu")
  (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste"))
  (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "Drop_S"
    (symbol "Drop_S_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

#[test]
fn import_footprint_file_records_the_given_notice() -> Result<(), Error> {
    let mut s = Session::default();
    let before = s.project.library.clone();
    s.execute(
        "library.import_footprint_file",
        json!({"text":FOOTPRINT,"notice":"From a download"}),
        None,
    )?;
    assert_eq!(s.project.library.notices, ["From a download"]);
    assert_eq!(
        s.project.library.footprints.len(),
        before.footprints.len() + 1
    );
    s.undo()?;
    assert_eq!(s.project.library, before, "one undo removes the import");
    Ok(())
}

#[test]
fn import_symbol_file_records_the_given_notice() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute(
        "library.import_symbol_file",
        json!({"text":SYMBOL,"notice":"From a download"}),
        None,
    )?;
    assert_eq!(s.project.library.notices, ["From a download"]);
    assert!(s.project.library.symbols.iter().any(|d| d.name == "Drop_S"));
    Ok(())
}

#[test]
fn a_bad_file_or_bad_parameters_change_nothing() {
    let mut s = Session::default();
    let before = s.inspect();
    for params in [
        json!({"text":"not a library"}),
        json!({}),
        json!({"text":FOOTPRINT,"path":"x.kicad_mod"}),
        json!({"text":FOOTPRINT,"notice":" "}),
        json!({"text":FOOTPRINT,"notice":"n".repeat(1025)}),
    ] {
        assert!(
            s.execute("library.import_footprint_file", params, None)
                .is_err()
        );
    }
    assert_eq!(s.inspect(), before);
}
