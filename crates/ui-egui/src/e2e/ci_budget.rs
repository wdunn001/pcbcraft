//! Static checks for split slow E2E tests before the hosted timing gate runs.
//!
//! # Contract
//! - `.config/nextest.toml` lists a `[[profile.ci.overrides]]` row per slow test.
//! - `xtask/src/e2e_budget.rs` reads JUnit reports in the E2E gate against those caps.
use super::audit::WalkShard;

const WALK_TESTS: [&str; 8] = [
    "e2e::audit::e2e_audit_walk_tabs",
    "e2e::audit::e2e_audit_walk_pcb",
    "e2e::audit::e2e_audit_walk_board",
    "e2e::audit::e2e_audit_walk_checks",
    "e2e::audit::e2e_audit_walk_analyze_scope",
    "e2e::audit::e2e_audit_walk_analyze_rest",
    "e2e::audit::e2e_audit_walk_library",
    "e2e::audit::e2e_audit_walk_preferences",
];

const CONFIG_PROOF_TESTS: [&str; 4] = [
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_board3d",
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_files_settings",
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_datasheet_online_tours",
    "e2e::config_proof::the_library_stories_leave_the_real_configuration_folder_untouched",
];

const RETIRED_SLOW_TESTS: [&str; 2] = [
    "tests::the_ui_suite_leaves_the_real_configuration_folder_untouched",
    "e2e_audit_walk",
];

const MAX_PAGES_PER_WALK_SHARD: usize = 12;

fn repo_root() -> Result<std::path::PathBuf, String> {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .map_err(|e| e.to_string())
}

fn expected_filter(full_name: &str) -> String {
    format!("test(={full_name})")
}

#[test]
fn slow_e2e_tests_are_split_with_nextest_overrides_and_walk_shards_fit_pages() -> Result<(), String>
{
    let nextest = std::fs::read_to_string(repo_root()?.join(".config/nextest.toml"))
        .map_err(|e| e.to_string())?;
    for name in RETIRED_SLOW_TESTS {
        if nextest.contains(&format!("test(={name})")) {
            return Err(format!(
                "nextest still lists the retired slow test {name}; use split tests instead"
            ));
        }
    }
    for shard in WalkShard::ALL {
        if shard.page_count() > MAX_PAGES_PER_WALK_SHARD {
            return Err(format!(
                "walk shard {shard:?} paints {} pages; keep each shard at or below {MAX_PAGES_PER_WALK_SHARD}",
                shard.page_count()
            ));
        }
    }
    for test in WALK_TESTS.into_iter().chain(CONFIG_PROOF_TESTS) {
        let want = expected_filter(test);
        if !nextest.contains(&format!("filter = \"{want}\"")) {
            return Err(format!("missing nextest ci override with filter {want}"));
        }
    }
    Ok(())
}
