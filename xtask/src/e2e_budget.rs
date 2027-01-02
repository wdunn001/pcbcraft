//! Hosted E2E slow tests must finish within half of their nextest slow timeout.
//!
//! The E2E gate reads JUnit reports the shards left under `target/e2e-shards`.
//!
//! # Contract
//! - `.config/nextest.toml` `[profile.ci]` slow limits and overrides for each slow test.
//! - `crates/ui-egui/src/e2e/audit.rs` and `config_proof.rs` name the slow tests.
//!
//! # Do not
//! - Infer runtime from page counts or story filters alone.
use crate::ci_select::{Plan, Stories};
use crate::e2e::join_logs;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const HOSTED_SLOW_PERIOD_SECS: u64 = 60;

/// The page walks, by full test path: nextest writes that path as the JUnit `name`
/// and matches it in `test(=...)` filters.
const SLOW_WALK: &[&str] = &[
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

/// The configuration folder proofs, by full test path.
const SLOW_CONFIG_PROOF: &[&str] = &[
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_board3d",
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_files_settings",
    "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_datasheet_online_tours",
    "e2e::config_proof::the_library_stories_leave_the_real_configuration_folder_untouched",
];

/// The tests the split replaced, by full test path.
const RETIRED_SLOW: &[&str] = &[
    "e2e::audit::e2e_audit_walk",
    "e2e::audit::e2e_audit_walk_tabs",
    "tests::the_ui_suite_leaves_the_real_configuration_folder_untouched",
];

struct SlowOverride {
    filter: String,
    terminate_after: u32,
}

fn repo_root() -> Result<PathBuf, String> {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .map_err(|e| e.to_string())
}

fn profile_ci_overrides(text: &str) -> Vec<SlowOverride> {
    let mut out = Vec::new();
    let mut in_override = false;
    let mut filter = String::new();
    let mut terminate_after = None::<u32>;
    for line in text.lines() {
        let line = line.trim();
        if line == "[[profile.ci.overrides]]" {
            if in_override && let Some(periods) = terminate_after {
                out.push(SlowOverride {
                    filter: filter.clone(),
                    terminate_after: periods,
                });
            }
            in_override = true;
            filter.clear();
            terminate_after = None;
            continue;
        }
        if in_override {
            if let Some(rest) = line.strip_prefix("filter = ") {
                filter = rest.trim().trim_matches('"').to_owned();
            } else if let Some(rest) = line.strip_prefix("slow-timeout = ") {
                let after = rest.split("terminate-after").nth(1).unwrap_or_default();
                let digits: String = after.chars().filter(|c| c.is_ascii_digit()).collect();
                terminate_after = digits.parse().ok();
            } else if line.starts_with('[') {
                if let Some(periods) = terminate_after {
                    out.push(SlowOverride {
                        filter: filter.clone(),
                        terminate_after: periods,
                    });
                }
                in_override = false;
            }
        }
    }
    if in_override && let Some(periods) = terminate_after {
        out.push(SlowOverride {
            filter,
            terminate_after: periods,
        });
    }
    out
}

fn slow_kill_secs(test: &str, overrides: &[SlowOverride]) -> Result<u64, String> {
    let want = format!("test(={test})");
    let entry = overrides
        .iter()
        .find(|o| o.filter == want)
        .ok_or_else(|| format!("missing nextest ci override for slow test {test}"))?;
    Ok(u64::from(entry.terminate_after) * HOSTED_SLOW_PERIOD_SECS)
}

fn testcase_times(junit: &str) -> Result<BTreeMap<String, f64>, String> {
    let mut out = BTreeMap::new();
    for line in junit.lines() {
        let Some(attributes) = line.trim_start().strip_prefix("<testcase ") else {
            continue;
        };
        let name = attribute(attributes, "name")?;
        let time: f64 = attribute(attributes, "time")?
            .parse()
            .map_err(|_| format!("bad time on {name}: {attributes}"))?;
        out.insert(name, time);
    }
    Ok(out)
}

fn attribute(attributes: &str, key: &str) -> Result<String, String> {
    attributes
        .split_once(&format!("{key}=\""))
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(value, _)| value.to_string())
        .ok_or_else(|| format!("a test case without {key}: {attributes}"))
}

fn required_slow_tests(plan: &Plan) -> Vec<&'static str> {
    if plan.stories == Stories::None {
        return Vec::new();
    }
    let mut names: Vec<&str> = SLOW_WALK.to_vec();
    if plan.stories == Stories::All {
        names.extend(SLOW_CONFIG_PROOF);
        return names;
    }
    // Stories::Some: configuration proofs run when a touched module is in CONFIG_PROOF_COVERS.
    if crate::ci_select::CONFIG_PROOF_COVERS
        .iter()
        .any(|module| plan_story_modules(plan).contains(module))
    {
        names.extend(SLOW_CONFIG_PROOF);
    }
    names
}

fn plan_story_modules(plan: &Plan) -> Vec<&str> {
    match &plan.stories {
        Stories::Some(modules) => modules.iter().map(String::as_str).collect(),
        Stories::All | Stories::None => Vec::new(),
    }
}

/// Fails when a slow test that should run exceeded half of its nextest slow cap.
pub fn check_gate(plan: &Plan, shard_dir: &Path) -> Result<(), String> {
    let required = required_slow_tests(plan);
    if required.is_empty() {
        return Ok(());
    }
    let nextest = std::fs::read_to_string(repo_root()?.join(".config/nextest.toml"))
        .map_err(|e| e.to_string())?;
    for name in RETIRED_SLOW {
        if nextest.contains(&format!("test(={name})")) {
            return Err(format!(
                "nextest still lists the retired slow test {name}; use split tests instead"
            ));
        }
    }
    let overrides = profile_ci_overrides(&nextest);
    // One shard's artifact may be unpacked straight into the folder, several into subfolders.
    let reports = join_logs(shard_dir, "junit.xml")?;
    if reports.is_empty() {
        return Err(format!(
            "no JUnit reports under {}; the E2E shards must leave junit.xml with their logs",
            shard_dir.display()
        ));
    }
    let times = testcase_times(&reports)?;
    let mut problems = Vec::new();
    for test in required {
        let Some(&secs) = times.get(test) else {
            problems.push(format!(
                "{test} did not run in this E2E pass but the plan required it"
            ));
            continue;
        };
        let kill_secs = slow_kill_secs(test, &overrides)?;
        let budget = kill_secs / 2;
        if secs > budget as f64 {
            problems.push(format!(
                "{test} took {secs:.1} s on the hosted runner; half of its {kill_secs} s slow cap is {budget} s"
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every slow test of a full run as nextest reports it, with a time inside its budget.
    const WITHIN_BUDGET: [(&str, f64); 14] = [
        ("e2e::audit::e2e_audit_walk_files", 85.0),
        ("e2e::audit::e2e_audit_walk_schematic", 85.0),
        ("e2e::audit::e2e_audit_walk_schematic_rest", 85.0),
        ("e2e::audit::e2e_audit_walk_pcb", 85.0),
        ("e2e::audit::e2e_audit_walk_board", 85.0),
        ("e2e::audit::e2e_audit_walk_checks", 85.0),
        ("e2e::audit::e2e_audit_walk_analyze_scope", 85.0),
        ("e2e::audit::e2e_audit_walk_analyze_rest", 85.0),
        ("e2e::audit::e2e_audit_walk_library", 85.0),
        ("e2e::audit::e2e_audit_walk_preferences", 85.0),
        (
            "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_board3d",
            115.0,
        ),
        (
            "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_files_settings",
            85.0,
        ),
        (
            "e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_datasheet_online_tours",
            85.0,
        ),
        (
            "e2e::config_proof::the_library_stories_leave_the_real_configuration_folder_untouched",
            145.0,
        ),
    ];

    /// Writes a report of `cases` to `folder`, laid out as nextest writes it.
    fn write_report(folder: &Path, cases: &[(&str, f64)]) -> Result<(), String> {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let mut text = String::from("<testsuites>\n  <testsuite name=\"pcbcraft-ui-egui\">\n");
        for (name, secs) in cases {
            text.push_str(&format!(
                "    <testcase name=\"{name}\" classname=\"pcbcraft-ui-egui\" time=\"{secs:.3}\">\n    </testcase>\n"
            ));
        }
        text.push_str("  </testsuite>\n</testsuites>\n");
        std::fs::write(folder.join("junit.xml"), text).map_err(|e| e.to_string())
    }

    /// What the gate of a full run says about one shard that ran `cases`.
    fn gate(cases: &[(&str, f64)]) -> Result<Result<(), String>, String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        write_report(&dir.path().join("e2e-shard-1"), cases)?;
        Ok(check_gate(&Plan::full("test"), dir.path()))
    }

    #[test]
    fn slow_tests_within_half_their_caps_pass() -> Result<(), String> {
        gate(&WITHIN_BUDGET)?
    }

    #[test]
    fn a_slow_test_over_half_the_cap_fails() -> Result<(), String> {
        for at in 0..WITHIN_BUDGET.len() {
            let mut cases = WITHIN_BUDGET;
            // Each time above is 5 s below its budget, so this is 5 s over it.
            cases[at].1 += 10.0;
            let name = cases[at].0;
            let problems = gate(&cases)?.err().unwrap_or_default();
            assert_eq!(problems.lines().count(), 1, "{name}: {problems}");
            assert!(
                problems.starts_with(&format!("{name} took ")),
                "{name}: {problems}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_missing_required_test_is_caught() -> Result<(), String> {
        for (missing, _) in WITHIN_BUDGET {
            let cases: Vec<_> = WITHIN_BUDGET
                .into_iter()
                .filter(|(name, _)| *name != missing)
                .collect();
            let problems = gate(&cases)?.err().unwrap_or_default();
            assert_eq!(problems.lines().count(), 1, "{missing}: {problems}");
            assert!(
                problems.starts_with(&format!("{missing} did not run")),
                "{missing}: {problems}"
            );
        }
        Ok(())
    }

    #[test]
    fn reports_are_found_in_shard_folders_and_at_the_top() -> Result<(), String> {
        let plan = Plan::full("test");
        let (first, second) = WITHIN_BUDGET.split_at(6);
        let shards = tempfile::tempdir().map_err(|e| e.to_string())?;
        write_report(&shards.path().join("e2e-shard-1"), first)?;
        write_report(&shards.path().join("e2e-shard-2"), second)?;
        check_gate(&plan, shards.path())?;

        let top = tempfile::tempdir().map_err(|e| e.to_string())?;
        write_report(top.path(), &WITHIN_BUDGET)?;
        check_gate(&plan, top.path())
    }

    #[test]
    fn a_run_without_reports_fails() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let problem = check_gate(&Plan::full("test"), dir.path())
            .err()
            .unwrap_or_default();
        assert!(problem.starts_with("no JUnit reports"), "{problem}");
        Ok(())
    }
}
