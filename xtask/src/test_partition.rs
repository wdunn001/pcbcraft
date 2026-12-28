//! Which tests each CI job ran, as plain lists the `CI result` job compares.
//!
//! The unit job leaves the `ui-egui` stories to the E2E job. The two jobs select
//! their tests apart from each other, so CI proves that every test ran in exactly
//! one of them: the unit job lists every test of the workspace, both jobs list
//! what their JUnit report says ran, and the two lists together must equal the
//! first one.
//!
//! One line per test: the nextest binary id, a tab, the test name.
//!
//! # Dependencies
//! - .github/workflows/ci.yml
//!
//! # Do not
//! - Build a list from a filter expression. A list of what ran comes from the report.
use std::path::Path;

/// The `ui-egui` tests that the E2E job runs and the unit job leaves out.
pub const STORY_TESTS: &str = "test(a_newcomer_) | test(e2e_audit_walk)";

/// The nextest filter of the unit job: everything that is not a `ui-egui` story.
pub fn unit_filter() -> String {
    format!("not (package(pcbcraft-ui-egui) & ({STORY_TESTS}))")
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

/// The tests `cargo nextest list --message-format json` says a full run would run.
/// Ignored tests run in neither job, so they are left out.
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
            if case["ignored"].as_bool() != Some(true) {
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

/// Writes `<dir>/all.txt` from the JSON test list of the whole workspace.
pub fn record_all(json: &str, dir: &Path) -> Result<(), String> {
    write(dir, "all.txt", listed(json)?)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_list_leaves_out_ignored_tests() -> Result<(), String> {
        let json = r#"{"rust-suites":{"a":{"testcases":{"one":{"ignored":false},"two":{"ignored":true}}}}}"#;
        assert_eq!(listed(json)?, ["a\tone"]);
        Ok(())
    }

    #[test]
    fn an_empty_list_is_an_error() {
        let dir = std::env::temp_dir().join("partition-empty");
        assert!(record_all(r#"{"rust-suites":{}}"#, &dir).is_err());
    }

    #[test]
    fn the_unit_filter_leaves_out_exactly_the_stories() {
        assert_eq!(
            unit_filter(),
            "not (package(pcbcraft-ui-egui) & (test(a_newcomer_) | test(e2e_audit_walk)))"
        );
    }
}
