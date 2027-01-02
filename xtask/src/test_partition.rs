//! Which tests each CI job ran, as plain lists the `CI result` job compares.
//!
//! The unit job leaves the `ui-egui` stories to the E2E jobs. The jobs select
//! their tests apart from each other, so CI proves that every test of the run ran
//! in exactly one of them: the unit job lists every test the run must run, each
//! test job lists what its JUnit report says ran, and the lists of what ran must
//! together equal the first one. On `main` the run must run every test of the
//! workspace; a pull request runs what [`crate::ci_select`] chose.
//!
//! One line per test: the nextest binary id, a tab, the test name.
//!
//! # Dependencies
//! - .github/workflows/ci.yml
//!
//! # Do not
//! - Build a list of what ran from a filter expression. It comes from the report.
use crate::ci_select::{CONFIG_PROOF_COVERS, Plan, STANDALONE_TEST_PACKAGES, Stories, UI};
use std::path::Path;

/// The `ui-egui` tests that drive the window like a user.
const STORY_TESTS: &str = "test(a_newcomer_) | test(e2e_audit_walk)";

/// The configuration proof tests that run story modules again against sentinel
/// folders. They take minutes, so they run with the stories.
const CONFIG_PROOF: &str = "(test(=e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_board3d) | test(=e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_files_settings) | test(=e2e::config_proof::the_ui_suite_leaves_the_real_configuration_folder_untouched_datasheet_online_tours) | test(=e2e::config_proof::the_library_stories_leave_the_real_configuration_folder_untouched) | test(=e2e::config_proof::the_library_editor_stories_leave_the_real_configuration_folder_untouched) | test(=e2e::config_proof::the_library_dock_stories_leave_the_real_configuration_folder_untouched))";

fn module_tests<'a>(modules: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<&str> = modules.map(String::as_str).collect();
    format!("test(/^e2e::({})::/)", names.join("|"))
}

/// Every test the run must run.
pub fn scope_filter(plan: &Plan) -> String {
    if plan.full {
        return "all()".to_owned();
    }
    let mut plan = plan.clone();
    plan.strip_standalone_packages();
    let mut parts: Vec<String> = plan
        .packages
        .iter()
        .filter(|p| *p != UI && !STANDALONE_TEST_PACKAGES.contains(&p.as_str()))
        .map(|p| format!("package({p})"))
        .collect();
    if plan.packages.contains(UI) {
        parts.push(match &plan.stories {
            Stories::All => format!("package({UI})"),
            Stories::None => format!("(package({UI}) & not test(/^e2e::/))"),
            Stories::Some(modules) => {
                let proof = if proves_config(&plan) {
                    String::new()
                } else {
                    format!(" & not {CONFIG_PROOF}")
                };
                let e2e_pick = if proves_config(&plan) {
                    format!("({} | {CONFIG_PROOF})", module_tests(modules.iter()))
                } else {
                    module_tests(modules.iter())
                };
                format!("(package({UI}) & (not test(/^e2e::/) | {e2e_pick}){proof})")
            }
        });
    }
    parts.join(" | ")
}

fn proves_config(plan: &Plan) -> bool {
    match &plan.stories {
        Stories::All => true,
        Stories::None => false,
        Stories::Some(modules) => CONFIG_PROOF_COVERS.iter().any(|m| modules.contains(*m)),
    }
}

/// True when the run includes the stories of `module`.
pub fn runs_story_module(plan: &Plan, module: &str) -> bool {
    match &plan.stories {
        Stories::All => true,
        Stories::None => false,
        Stories::Some(modules) => modules.contains(module),
    }
}

/// The tests the E2E jobs run, or `None` when the run has no stories.
pub fn e2e_filter(plan: &Plan) -> Option<String> {
    let stories = match &plan.stories {
        Stories::None => return None,
        Stories::All => STORY_TESTS.to_owned(),
        Stories::Some(modules) => {
            format!("({} & ({STORY_TESTS}))", module_tests(modules.iter()))
        }
    };
    let proof = if proves_config(plan) {
        format!(" | {CONFIG_PROOF}")
    } else {
        String::new()
    };
    Some(format!("package({UI}) & ({stories}{proof})"))
}

/// The nextest filter of the unit job: the run's tests that the E2E jobs leave.
pub fn unit_filter(plan: &Plan) -> String {
    match e2e_filter(plan) {
        Some(stories) => format!("({}) & not ({stories})", scope_filter(plan)),
        None => scope_filter(plan),
    }
}

/// The tests a JUnit report of nextest names, in report order.
fn ran(junit: &str) -> Result<Vec<String>, String> {
    junit
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("<testcase "))
        .map(|attributes| {
            let value = |key: &str| {
                attributes
                    .split_once(&format!("{key}=\""))
                    .and_then(|(_, rest)| rest.split_once('"'))
                    .map(|(value, _)| value.to_string())
                    .ok_or_else(|| format!("a test case without {key}: {attributes}"))
            };
            Ok(format!("{}\t{}", value("classname")?, value("name")?))
        })
        .collect()
}

/// The tests `cargo nextest list --message-format json` says a run would run.
/// Ignored tests and tests the filter leaves out run in no job.
fn listed(json: &str) -> Result<Vec<String>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("nextest list: {e}"))?;
    let suites = value["rust-suites"]
        .as_object()
        .ok_or("nextest list: no rust-suites")?;
    let mut out = Vec::new();
    for (binary, suite) in suites {
        let cases = suite["testcases"]
            .as_object()
            .ok_or_else(|| format!("nextest list: no testcases for {binary}"))?;
        for (name, case) in cases {
            if case["ignored"].as_bool() != Some(true)
                && case["filter-match"]["status"].as_str() != Some("mismatch")
            {
                out.push(format!("{binary}\t{name}"));
            }
        }
    }
    Ok(out)
}

fn write(dir: &Path, name: &str, mut tests: Vec<String>) -> Result<(), String> {
    if tests.is_empty() {
        return Err(format!("no tests to record in {name}"));
    }
    tests.sort();
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(name);
    tests.push(String::new());
    std::fs::write(&path, tests.join("\n")).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `<dir>/<name>` from the JUnit report a job just produced.
pub fn record_ran(junit: &Path, dir: &Path, name: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(junit).map_err(|e| format!("{}: {e}", junit.display()))?;
    write(dir, name, ran(&text)?)
}

/// Writes `<dir>/all.txt` from the JSON test list of the run.
pub fn record_all(json: &str, dir: &Path) -> Result<(), String> {
    write(dir, "all.txt", listed(json)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn selected(packages: &[&str], stories: Stories) -> Plan {
        Plan {
            full: false,
            reason: String::new(),
            packages: packages.iter().map(|p| (*p).to_owned()).collect(),
            stories,
            wasm: false,
            guide: false,
        }
    }

    fn modules(names: &[&str]) -> Stories {
        Stories::Some(
            names
                .iter()
                .map(|m| (*m).to_owned())
                .collect::<BTreeSet<_>>(),
        )
    }

    #[test]
    fn a_report_names_each_test_with_its_binary() -> Result<(), String> {
        let junit = "<testsuites>\n  <testsuite name=\"a\">\n    <testcase name=\"x::y\" classname=\"a\" time=\"1\"/>\n    <testcase name=\"z\" classname=\"a::bin/a\">\n";
        assert_eq!(ran(junit)?, ["a\tx::y", "a::bin/a\tz"]);
        Ok(())
    }

    #[test]
    fn a_report_line_without_a_binary_is_an_error() {
        assert!(ran("<testcase name=\"x\" time=\"1\"/>").is_err());
    }

    #[test]
    fn the_list_leaves_out_ignored_and_filtered_tests() -> Result<(), String> {
        let json = r#"{"rust-suites":{"a":{"testcases":{
            "one":{"ignored":false,"filter-match":{"status":"matches"}},
            "two":{"ignored":true},
            "three":{"ignored":false,"filter-match":{"status":"mismatch"}}}}}}"#;
        assert_eq!(listed(json)?, ["a\tone"]);
        Ok(())
    }

    #[test]
    fn an_empty_list_is_an_error() {
        let dir = std::env::temp_dir().join("partition-empty");
        assert!(record_all(r#"{"rust-suites":{}}"#, &dir).is_err());
    }

    #[test]
    fn a_full_run_splits_every_test_between_the_two_filters() {
        let plan = Plan::full("main");
        let stories = format!("package({UI}) & ({STORY_TESTS} | {CONFIG_PROOF})");
        assert_eq!(scope_filter(&plan), "all()");
        assert_eq!(e2e_filter(&plan), Some(stories.clone()));
        assert_eq!(unit_filter(&plan), format!("(all()) & not ({stories})"));
    }

    #[test]
    fn a_run_without_stories_is_the_unit_job_alone() {
        let plan = selected(&["pcbcraft-portal", "xtask"], Stories::None);
        assert_eq!(e2e_filter(&plan), None);
        assert_eq!(
            unit_filter(&plan),
            "package(pcbcraft-portal) | package(xtask)"
        );
    }

    #[test]
    fn standalone_packages_never_reach_nextest_filters() {
        let plan = selected(&["datasheet-spike", "pcbcraft-io", "xtask"], Stories::None);
        assert!(!scope_filter(&plan).contains("datasheet-spike"));
        assert_eq!(unit_filter(&plan), "package(pcbcraft-io) | package(xtask)");
    }

    #[test]
    fn selected_modules_bound_both_jobs() {
        let plan = selected(&[UI], modules(&["minimap", "shell"]));
        assert_eq!(
            scope_filter(&plan),
            format!(
                "(package({UI}) & (not test(/^e2e::/) | test(/^e2e::(minimap|shell)::/)) & not {CONFIG_PROOF})"
            )
        );
        assert_eq!(
            e2e_filter(&plan),
            Some(format!(
                "package({UI}) & ((test(/^e2e::(minimap|shell)::/) & ({STORY_TESTS})))"
            ))
        );
    }

    #[test]
    fn a_run_knows_whether_it_includes_a_story_module() {
        let picked = selected(&[UI], modules(&["assistant", "shell"]));
        assert!(runs_story_module(&picked, "assistant"));
        let other = selected(&[UI], modules(&["shell"]));
        assert!(!runs_story_module(&other, "assistant"));
        assert!(runs_story_module(&Plan::full("main"), "assistant"));
        let none = selected(&["xtask"], Stories::None);
        assert!(!runs_story_module(&none, "assistant"));
    }

    #[test]
    fn the_configuration_check_runs_with_the_stories_it_covers() {
        let plan = selected(&[UI], modules(&["library"]));
        assert!(e2e_filter(&plan).is_some_and(|f| f.contains(CONFIG_PROOF)));
        assert!(scope_filter(&plan).contains(CONFIG_PROOF));
    }
}
