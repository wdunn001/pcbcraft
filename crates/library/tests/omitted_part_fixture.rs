//! Fixture JSON for omitted-part records (issue 1345).

use pcbcraft_library::OmittedPartRecord;
use std::path::PathBuf;

#[test]
fn fixture_record_round_trips_through_serde() -> Result<(), String> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/omitted_part/record.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path:?}: {e}"))?;
    let record: OmittedPartRecord = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if !record.valid() {
        return Err("fixture record should pass validation".into());
    }
    let again = serde_json::to_string(&record).map_err(|e| e.to_string())?;
    let parsed: OmittedPartRecord = serde_json::from_str(&again).map_err(|e| e.to_string())?;
    if parsed != record {
        return Err("serde round trip changed the record".into());
    }
    Ok(())
}
