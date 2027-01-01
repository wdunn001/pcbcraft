//! Built-in shop machine presets import through `machine.import` and validate.
//!
//! Context: issue #243. Each file under `machine-profiles/` must load into a design
//! through the same command the window and MCP tools use.
//!
//! # Dependencies
//! - machine-profiles/
//! - crates/engine/src/lib.rs
//! - `machine.import`
use pcbcraft_engine::{Error, Session};
use serde_json::json;

fn presets_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../machine-profiles")
}

#[test]
fn each_shop_preset_imports_via_machine_import() -> Result<(), Error> {
    for id in pcbcraft_io::builtin_machine_profile_ids() {
        let path = presets_dir().join(format!("{id}.toml"));
        if !path.is_file() {
            return Err(Error::Invalid(format!("missing preset file for {id}")));
        }
        let mut s = Session::sample()?;
        s.execute(
            "machine.import",
            json!({"path": path.to_string_lossy()}),
            None,
        )?;
        let profile = s
            .project
            .machine_profiles
            .iter()
            .find(|m| m.id == *id)
            .ok_or_else(|| Error::Invalid(format!("import did not store {id}")))?;
        profile.validate().map_err(Error::Invalid)?;
    }
    Ok(())
}

#[test]
fn machine_import_then_export_matches_golden() -> Result<(), Error> {
    let mut s = Session::sample()?;
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../io/tests/fixtures/machine-profiles/commarker-b6-mopa.toml");
    let golden_text =
        std::fs::read_to_string(&golden).map_err(|e| Error::Invalid(e.to_string()))?;
    let expected = pcbcraft_io::machine_profile_from_toml(&golden_text).map_err(Error::Invalid)?;
    s.execute(
        "machine.import",
        json!({"path": golden.to_string_lossy()}),
        None,
    )?;
    let out_path = std::env::temp_dir().join(format!(
        "pcbcraft-machine-export-{}.toml",
        std::process::id()
    ));
    s.execute(
        "machine.export",
        json!({"id":"commarker-b6-mopa","path": out_path.to_string_lossy()}),
        None,
    )?;
    let exported = std::fs::read_to_string(&out_path).map_err(|e| Error::Invalid(e.to_string()))?;
    let round = pcbcraft_io::machine_profile_from_toml(&exported).map_err(Error::Invalid)?;
    if round != expected {
        return Err(Error::Invalid(
            "exported profile did not match the golden".into(),
        ));
    }
    let _ = std::fs::remove_file(&out_path);
    Ok(())
}
