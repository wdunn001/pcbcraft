use pcbcraft_engine::{Session, user_config::UserConfig};
use serde_json::json;
use std::path::PathBuf;

fn session_with_lists_dir() -> Result<(Session, PathBuf), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let directory = std::env::temp_dir().join(format!(
        "pcbcraft-compliance-lists-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(directory.join("pcbcraft"));
    Ok((session, directory))
}

#[test]
fn a_newcomer_imports_a_newer_list_and_sees_what_changed() -> Result<(), String> {
    let (mut session, directory) = session_with_lists_dir()?;
    let result = (|| {
        let before = session
            .execute("compliance.lists", json!({}), None)
            .map_err(|e| e.to_string())?;
        assert!(
            before["result"]["count"].as_u64().unwrap_or(0) >= 1,
            "bundled lists are visible before import"
        );
        let newer = include_str!(
            "../../io/tests/fixtures/compliance-lists/synthetic-demo-entities-v2.toml"
        );
        let updated = session
            .execute("compliance.lists_update", json!({"text": newer}), None)
            .map_err(|e| e.to_string())?;
        let added = updated["result"]["entities_added"]
            .as_array()
            .ok_or("entities_added array")?;
        assert!(
            added
                .iter()
                .any(|v| v.as_str() == Some("Synthetic Entity Delta")),
            "the update summary lists new entities"
        );
        let stale = session
            .execute(
                "compliance.list_staleness",
                json!({"list_id": "synthetic-demo-entities", "today": "2027-01-01"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        assert!(
            stale["result"]["stale"].as_bool() == Some(true),
            "staleness is reported after cadence"
        );
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&directory);
    result
}
