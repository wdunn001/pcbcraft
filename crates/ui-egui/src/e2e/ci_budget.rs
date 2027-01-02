//! Static checks that slow E2E tests stay split.
//!
//! # Contract
//! - `.config/nextest.toml` lists a `[[profile.ci.overrides]]` row per slow test.
//! - `xtask/src/e2e_budget.rs` names the slow tests and their time budgets.
use super::audit::{WalkShard, walk_page_specs};

const WALK_TESTS: [&str; 10] = [
    "e2e::audit::e2e_audit_walk_files",
    "e2e::audit::e2e_audit_walk_schematic",
    "e2e::audit::e2e_audit_walk_schematic_rest",
    "e2e::audit::e2e_audit_walk_pcb",
    "e2e::audit::e2e_audit_walk_board",
    "e2e::audit::e2e_audit_walk_checks",
    "e2e::audit::e2e_audit_walk_analyze_scope",
    "e2e::audit::e2e_audit_walk_analyze_rest",
    "e2e::audit::e2e_audit_walk_library",
    "e2e::audit::e2e_audit_walk_preferences",
];

const CONFIG_PROOF_TESTS: [&str; 6] = [
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_board3d",
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_files_settings",
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_datasheet_online_tours",
    "e2e::config_proof::the_library_stories_leave_the_real_configuration_folder_untouched",
    "e2e::config_proof::the_library_editor_stories_leave_the_real_configuration_folder_untouched",
    "e2e::config_proof::the_library_dock_stories_leave_the_real_configuration_folder_untouched",
];

const RETIRED_SLOW_TESTS: [&str; 3] = [
    "tests::the_ui_suite_leaves_the_real_configuration_folder_untouched",
    "e2e_audit_walk",
    "e2e::audit::e2e_audit_walk_tabs",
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
fn walk_shards_keep_files_then_schematic_first_with_one_page_each() -> Result<(), String> {
    let specs = walk_page_specs();
    let first = specs.first().ok_or("walk_page_specs is empty")?;
    let second = specs
        .get(1)
        .ok_or("walk_page_specs has fewer than two pages")?;
    if first.0 != "files" {
        return Err(format!("first walk page is `{}`, want files", first.0));
    }
    if second.0 != "schematic" {
        return Err(format!(
            "second walk page is `{}`, want schematic",
            second.0
        ));
    }
    if WalkShard::Files.page_count() != 1 {
        return Err(format!(
            "Files shard paints {} pages, want 1",
            WalkShard::Files.page_count()
        ));
    }
    if WalkShard::Schematic.page_count() != 1 {
        return Err(format!(
            "Schematic shard paints {} pages, want 1",
            WalkShard::Schematic.page_count()
        ));
    }
    Ok(())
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

#[test]
fn library_editor_config_proof_list_matches_library_stories() -> Result<(), String> {
    let root = repo_root()?;
    let library_rs = std::fs::read_to_string(root.join("crates/ui-egui/src/e2e/library.rs"))
        .map_err(|e| e.to_string())?;
    for full in super::LIBRARY_EDITOR_STORIES {
        let name = full.strip_prefix("e2e::library::").ok_or_else(|| {
            format!("library editor story path must start with e2e::library::: {full}")
        })?;
        let needle = format!("fn {name}(");
        if !library_rs.contains(&needle) {
            return Err(format!(
                "library.rs has no story fn for editor config proof entry {full}; update LIBRARY_EDITOR_STORIES or the story name"
            ));
        }
    }
    Ok(())
}
