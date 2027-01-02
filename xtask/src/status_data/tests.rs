//! Tests for `status_data`. Every input is the recorded snapshot under
//! xtask/tests/fixtures/status; nothing here calls the network.
//!
//! # Rules
//! - The golden file is rewritten only with `STATUS_BLESS=1`; review the diff before committing it.
use super::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/status")
}

fn load(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap_or_default()
}

fn snapshot() -> Value {
    let mut snap: Value = serde_json::from_str(&load("snapshot.json")).unwrap_or(Value::Null);
    let runs: Value = serde_json::from_str(&load("ci-runs.json")).unwrap_or(Value::Null);
    if let Some(obj) = snap.as_object_mut() {
        obj.insert("runs".to_string(), runs);
    }
    snap
}

fn schema() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(SCHEMA_PATH);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_default()).unwrap_or(Value::Null)
}

fn make(snap: &Value) -> Result<Value, String> {
    let tests = scan_tests(&dir().join("repo"));
    generate(
        snap,
        &load("features.yaml"),
        &load("ROADMAP.md"),
        &tests,
        false,
    )
}

fn minimal_generate(snap: &Value) -> Result<Value, String> {
    let features = "features:\n  - name: Placeholder\n    area: core\n    status: planned\n    issues: [625]\n";
    generate(
        snap,
        features,
        "# Roadmap\n",
        &scan_tests(&dir().join("repo")),
        false,
    )
}

/// Returns `Ok` when `doc` looks like output from [`generate`], not a null placeholder on error.
fn status_document_exists(doc: &Value) -> Result<(), String> {
    if doc.is_null() {
        return Err("expected status document, got null".into());
    }
    let version = doc
        .get("schema_version")
        .and_then(Value::as_u64)
        .ok_or_else(|| "status document missing schema_version".to_string())?;
    if version != 1 {
        return Err(format!("unexpected schema_version {version}"));
    }
    doc.get("issues")
        .and_then(Value::as_array)
        .filter(|issues| !issues.is_empty())
        .ok_or_else(|| "status document missing issues".to_string())?;
    doc.get("warnings")
        .and_then(Value::as_array)
        .ok_or_else(|| "status document missing warnings".to_string())?;
    Ok(())
}

fn ambiguity_overlap_snapshot() -> Value {
    json!({
        "fetched_at": "2026-10-29T23:00:00Z",
        "repo": DEFAULT_REPO,
        "issues": [
            {"number": 625, "title": "Migrated", "url": "u", "state": "open",
             "tags_line": "**Tags:** `status:open`", "migrated_from": 782, "depends_line": ""},
            {"number": 782, "title": "Current", "url": "u2", "state": "open",
             "tags_line": "**Tags:** `status:open`", "migrated_from": null, "depends_line": ""},
        ],
        "pulls": [],
        "runs": [],
    })
}

fn ambiguity_warnings(doc: &Value) -> Vec<String> {
    doc["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| w.as_str().map(str::to_string))
        .filter(|w| w.contains("both a current issue"))
        .collect()
}

/// Adds an issue whose unknown tag text survives into warnings after scrub and makes [`generate`] refuse output.
fn push_unpublishable_unknown_tag_issue(snap: &mut Value) {
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({
            "number": 9005,
            "title": "unknown tag carries internal path",
            "url": "https://example.test/9005",
            "state": "open",
            "tags_line": "**Tags:** `status:open` `secret:/home/leak`",
            "migrated_from": null,
            "depends_line": ""
        }));
    }
}

fn tags(line: &str) -> Tags {
    parse_tags(line).unwrap_or_default()
}

fn feature<'a>(doc: &'a Value, title: &str) -> &'a Value {
    doc["features"]
        .as_array()
        .and_then(|l| l.iter().find(|f| f["title"] == title))
        .unwrap_or(&Value::Null)
}

fn issue(doc: &Value, number: u64) -> &Value {
    doc["issues"]
        .as_array()
        .and_then(|l| l.iter().find(|i| i["number"] == number))
        .unwrap_or(&Value::Null)
}

const NONE: Evidence = Evidence {
    merged: false,
    green: false,
    released: false,
};

#[test]
fn state_ready_needs_the_bare_ready_tag() {
    assert_eq!(
        state_of(&tags("**Tags:** `status:open`"), &NONE),
        State::Planned
    );
    assert_eq!(
        state_of(&tags("**Tags:** `status:open` `ready`"), &NONE),
        State::Ready
    );
    assert_eq!(
        state_of(&tags("**Tags:** `status:ready`"), &NONE),
        State::Ready
    );
    for status in ["claimed", "in-progress", "pr-open", "review"] {
        assert_eq!(
            state_of(
                &tags(&format!("**Tags:** `status:{status}` `ready`")),
                &NONE
            ),
            State::InProgress,
            "{status}"
        );
    }
}

#[test]
fn needs_owner_test_without_a_merge_is_awaiting_test() {
    let t = tags("**Tags:** `status:needs-owner-test` `ready`");
    assert_eq!(state_of(&t, &NONE), State::AwaitingTest);
    assert_eq!(
        state_of(
            &t,
            &Evidence {
                merged: true,
                green: false,
                released: false
            }
        ),
        State::AwaitingTest
    );
}

#[test]
fn blocked_is_a_flag_not_a_state() {
    let t = tags("**Tags:** `status:blocked` `ready`");
    assert!(t.blocked());
    assert_eq!(state_of(&t, &NONE), State::Ready);
    assert_eq!(
        state_of(&tags("**Tags:** `status:blocked`"), &NONE),
        State::Planned
    );
}

#[test]
fn unknown_tag_warns_and_continues() -> Result<(), String> {
    let mut snap = snapshot();
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({"number": 9001, "title": "odd", "url": "u", "state": "open",
            "tags_line": "**Tags:** `status:open` `flavour:spicy` `status:weird`", "migrated_from": null, "depends_line": ""}));
        list.push(
            json!({"number": 9002, "title": "no tags", "url": "u", "state": "open",
            "tags_line": "Just prose", "migrated_from": null, "depends_line": ""}),
        );
    }
    let doc = make(&snap)?;
    let warnings = doc["warnings"].to_string();
    assert!(
        warnings.contains("unknown tag `flavour:spicy`"),
        "{warnings}"
    );
    assert!(
        warnings.contains("unknown tag `status:weird`"),
        "{warnings}"
    );
    assert!(
        warnings.contains("1 issues have no Tags line (#9002)"),
        "{warnings}"
    );
    assert_eq!(issue(&doc, 9001)["state"], "planned");
    Ok(())
}

#[test]
fn pull_requests_are_dropped() -> Result<(), String> {
    let raw = json!({"number": 5, "title": "t", "pull_request": {"url": "x"}, "body": "**Tags:** `status:open`"});
    assert!(trim_issue(&raw).is_none());
    let mut snap = snapshot();
    let before = snap["issues"].as_array().map(Vec::len).unwrap_or(0);
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({"number": 9003, "title": "a pr", "pull_request": {}, "tags_line": "", "url": "u"}));
    }
    assert_eq!(
        make(&snap)?["issues"].as_array().map(Vec::len),
        Some(before)
    );
    Ok(())
}

#[test]
fn trimming_keeps_tags_origin_and_dependencies() {
    let raw = json!({"number": 7, "title": "T", "html_url": "https://example.test/7", "state": "open",
        "body": "**Tags:** `status:open`\n\nMigrated from `tangency-labs/pcbcraft#42`. Opened.\n\n## Depends on\nDepends on #3 and #4\n"});
    let t = trim_issue(&raw).unwrap_or(Value::Null);
    assert_eq!(t["migrated_from"], 42);
    assert_eq!(t["tags_line"], "**Tags:** `status:open`");
    assert_eq!(refs(s(&t, "depends_line")), vec![3, 4]);
    assert_eq!(refs("{{PCBREF:762}}, {{PCBREF:765}}"), vec![762, 765]);
}

#[test]
fn output_is_byte_identical_across_runs() -> Result<(), String> {
    let a = render(&make(&snapshot())?).unwrap_or_default();
    let b = render(&make(&snapshot())?).unwrap_or_default();
    assert!(!a.is_empty());
    assert_eq!(a, b);
    assert!(a.ends_with("}\n"));
    Ok(())
}

#[test]
fn output_validates_against_schema() -> Result<(), String> {
    let problems = status_schema::validate(&schema(), &make(&snapshot())?);
    assert!(problems.is_empty(), "{problems:?}");
    let mut broken = make(&snapshot())?;
    broken["features"][0]["state"] = json!("shipped");
    broken["extra"] = json!(1);
    assert_eq!(status_schema::validate(&schema(), &broken).len(), 2);
    Ok(())
}

#[test]
fn blocked_by_follows_the_depends_lines() -> Result<(), String> {
    let doc = make(&snapshot())?;
    // Fork issue 607 (old 766) depends on old 762 and 765, which are not in the fixture.
    assert_eq!(issue(&doc, 607)["blocked_by"], json!([]));
    let mut snap = snapshot();
    if let Some(list) = snap["issues"].as_array_mut() {
        for i in list.iter_mut().filter(|i| i["number"] == 607) {
            i["depends_line"] = json!("Depends on {{PCBREF:781}} and {{PCBREF:782}}");
        }
    }
    assert_eq!(issue(&make(&snap)?, 607)["blocked_by"], json!([624, 625]));
    Ok(())
}

#[test]
fn named_platforms_override_defaults_only() -> Result<(), String> {
    let snap = snapshot();
    let tests = scan_tests(&dir().join("repo"));
    let yaml = "- area: layout\n  name: Partial platforms\n  status: desktop\n  maturity: alpha\n  issues: []\n  evidence: []\n  platforms: [desktop:tier-2]\n";
    let doc = generate(&snap, yaml, "", &tests, false)?;
    let platforms = &feature(&doc, "Partial platforms")["platforms"];
    assert_eq!(platforms["desktop"], "tier-2");
    assert_eq!(platforms["browser"], "tier-3");
    let yaml_browser = "- area: layout\n  name: Browser partial\n  status: browser\n  maturity: alpha\n  issues: []\n  evidence: []\n  platforms: [browser:tier-3]\n";
    let doc2 = generate(&snap, yaml_browser, "", &tests, false)?;
    let platforms2 = &feature(&doc2, "Browser partial")["platforms"];
    assert_eq!(platforms2["desktop"], "tier-1");
    assert_eq!(platforms2["browser"], "tier-3");
    Ok(())
}

#[test]
fn golden_for_the_recorded_snapshot() -> Result<(), String> {
    let got = render(&make(&snapshot())?).unwrap_or_default();
    let path = dir().join("golden.json");
    if std::env::var("STATUS_BLESS").is_ok() {
        assert!(std::fs::write(&path, &got).is_ok());
    }
    assert_eq!(
        got,
        load("golden.json"),
        "rerun with STATUS_BLESS=1 and review the diff"
    );
    Ok(())
}

#[test]
fn available_status_defaults_differ_from_desktop_only() -> Result<(), String> {
    let doc = make(&snapshot())?;
    for f in doc["features"].as_array().into_iter().flatten() {
        let status = f["listed_status"].as_str().unwrap_or("");
        let platforms = &f["platforms"];
        if status == "available" {
            assert_eq!(platforms["desktop"], "tier-1");
            assert_eq!(platforms["browser"], "tier-2");
        }
        if status == "desktop" {
            assert_eq!(platforms["browser"], "tier-3");
        }
    }
    Ok(())
}

#[test]
fn counts_equal_the_lists_beside_them() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let total: u64 = doc["counts"]["issues_by_state"]
        .as_object()
        .map(|m| m.values().filter_map(Value::as_u64).sum())
        .unwrap_or(0);
    assert_eq!(Some(total as usize), doc["issues"].as_array().map(Vec::len));
    for (state, n) in doc["counts"]["issues_by_state"]
        .as_object()
        .cloned()
        .unwrap_or_default()
    {
        let listed = doc["issues"]
            .as_array()
            .map(|l| l.iter().filter(|i| i["state"] == state.as_str()).count());
        assert_eq!(listed.map(|c| c as u64), n.as_u64(), "{state}");
    }
    let proof = &doc["counts"]["features_by_proof"];
    assert_eq!(
        proof["tested"].as_u64().unwrap_or(0) + proof["no-test"].as_u64().unwrap_or(0),
        doc["features"].as_array().map(Vec::len).unwrap_or(0) as u64
    );
    Ok(())
}

#[test]
fn a_feature_with_no_proving_test_is_reported_as_such() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let none = feature(&doc, "Keyboard map");
    assert_eq!(none["proof"], "no-test");
    assert_eq!(none["tests"], json!([]));
    assert_eq!(none["state"], "unlinked");
    // A test name that matches no #[test] function proves nothing either.
    let dialog = feature(&doc, "Planned dialog");
    assert_eq!(dialog["proof"], "no-test");
    assert_eq!(
        dialog["missing_tests"],
        json!(["a_newcomer_opens_the_planned_dialog"])
    );
    // A feature with one real and one unmatched name is tested and lists the miss.
    let spans = feature(&doc, "Span-aware pours");
    assert_eq!(spans["proof"], "tested");
    assert_eq!(spans["tests"][0]["file"], "crates/demo/src/lib.rs");
    assert_eq!(
        spans["missing_tests"],
        json!(["a_name_that_matches_nothing"])
    );
    assert_eq!(
        feature(&doc, "Part search without a test")["proof"],
        "no-test"
    );
    Ok(())
}

#[test]
fn issues_line_beats_subject_number() -> Result<(), String> {
    let mut snap = snapshot();
    snap["pulls"] = json!([{"number": 1, "title": "Fix (#781)", "url": "p", "merged_at": "2026-10-29T16:00:00Z",
        "merge_sha": "189779d", "issues_line": "Issues: #782"}]);
    let doc = make(&snap)?;
    assert_eq!(issue(&doc, 625)["merges"].as_array().map(Vec::len), Some(1));
    assert_eq!(issue(&doc, 624)["merges"], json!([]));
    Ok(())
}

#[test]
fn a_current_number_that_is_also_an_old_number_resolves_to_the_current_issue() -> Result<(), String>
{
    let mut snap = snapshot();
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({
            "number": 782,
            "title": "Overlap case: current fork number",
            "url": "https://github.com/wdunn001/pcbcraft/issues/782",
            "state": "open",
            "tags_line": "**Tags:** `status:open` `ready`",
            "migrated_from": null,
            "depends_line": ""
        }));
    }
    if let Some(list) = snap["pulls"].as_array_mut() {
        list.push(json!({
            "number": 99,
            "title": "Work for current #782",
            "url": "https://github.com/wdunn001/pcbcraft/pull/99",
            "merged_at": "2026-12-30T12:00:00Z",
            "merge_sha": "189779d7fdc173d3f1a089b67af5537408f11fe8",
            "issues_line": "Issues: #782"
        }));
    }
    if let Some(runs) = snap["runs"].as_array_mut() {
        runs.insert(
            0,
            json!({
                "conclusion": "success",
                "created_at": "2026-12-30T13:00:00Z",
                "head_sha": "189779d7fdc173d3f1a089b67af5537408f11fe8",
                "url": "https://github.com/wdunn001/pcbcraft/actions/runs/90000000001"
            }),
        );
    }
    let doc = make(&snap)?;
    assert!(
        issue(&doc, 625)["merges"]
            .as_array()
            .is_some_and(|m| !m.is_empty()),
        "pre-move pull 58 still credits fork #625"
    );
    assert_eq!(issue(&doc, 782)["merges"].as_array().map(Vec::len), Some(1));
    assert_eq!(issue(&doc, 782)["state"], "built");
    Ok(())
}

#[test]
fn overlapping_issue_number_emits_one_ambiguity_warning() -> Result<(), String> {
    let mut snap = ambiguity_overlap_snapshot();
    if let Some(list) = snap["issues"].as_array_mut()
        && let Some(row) = list.iter_mut().find(|i| i["number"] == 625)
    {
        row["depends_line"] = json!("Depends on: #782");
    }
    let ambig = ambiguity_warnings(&minimal_generate(&snap)?);
    assert_eq!(ambig.len(), 1);
    assert!(ambig[0].contains("#782"));
    Ok(())
}

#[test]
fn plain_issue_number_does_not_emit_ambiguity_warning() -> Result<(), String> {
    let doc = make(&snapshot())?;
    status_document_exists(&doc)?;
    assert!(ambiguity_warnings(&doc).is_empty());
    Ok(())
}

#[test]
fn plain_issue_number_status_document_exists_before_no_ambiguity_warning() -> Result<(), String> {
    status_document_exists(&make(&snapshot())?)?;
    Ok(())
}

#[test]
fn plain_issue_number_fails_when_generate_returns_error() -> Result<(), String> {
    let mut snap = snapshot();
    push_unpublishable_unknown_tag_issue(&mut snap);
    assert!(make(&snap).is_err());
    Ok(())
}

#[test]
fn merge_issues_line_with_current_numbers_does_not_emit_ambiguity_warning() -> Result<(), String> {
    let mut snap = ambiguity_overlap_snapshot();
    snap["pulls"] = json!([{
        "number": 1,
        "title": "PR",
        "url": "p",
        "merged_at": "2026-12-30T12:00:00Z",
        "merge_sha": "abc",
        "issues_line": "Issues: #782"
    }]);
    let doc = minimal_generate(&snap)?;
    status_document_exists(&doc)?;
    assert!(ambiguity_warnings(&doc).is_empty());
    Ok(())
}

#[test]
fn merge_issues_line_status_document_exists_before_no_ambiguity_warning() -> Result<(), String> {
    let mut snap = ambiguity_overlap_snapshot();
    snap["pulls"] = json!([{
        "number": 1,
        "title": "PR",
        "url": "p",
        "merged_at": "2026-12-30T12:00:00Z",
        "merge_sha": "abc",
        "issues_line": "Issues: #782"
    }]);
    status_document_exists(&minimal_generate(&snap)?)?;
    Ok(())
}

#[test]
fn merge_issues_line_fails_when_generate_returns_error() -> Result<(), String> {
    let mut snap = ambiguity_overlap_snapshot();
    snap["pulls"] = json!([{
        "number": 1,
        "title": "PR",
        "url": "p",
        "merged_at": "2026-12-30T12:00:00Z",
        "merge_sha": "abc",
        "issues_line": "Issues: #782"
    }]);
    push_unpublishable_unknown_tag_issue(&mut snap);
    assert!(minimal_generate(&snap).is_err());
    Ok(())
}

#[test]
fn ambiguous_reference_still_resolves_to_migrated_issue() -> Result<(), String> {
    let mut snap = ambiguity_overlap_snapshot();
    snap["pulls"] = json!([{
        "number": 58,
        "title": "Pre-move",
        "url": "p",
        "merged_at": "2026-10-29T16:00:00Z",
        "merge_sha": "189779d",
        "issues_line": "Issues: #782"
    }]);
    let doc = minimal_generate(&snap)?;
    assert_eq!(issue(&doc, 625)["merges"].as_array().map(Vec::len), Some(1));
    assert_eq!(issue(&doc, 782)["merges"], json!([]));
    let ambig = ambiguity_warnings(&doc);
    assert_eq!(ambig.len(), 1);
    Ok(())
}

#[test]
fn subject_number_is_the_fallback() -> Result<(), String> {
    let mut snap = snapshot();
    snap["pulls"] = json!([{"number": 1, "title": "Fix (#781)", "url": "p", "merged_at": "2026-10-29T16:00:00Z",
        "merge_sha": "189779d", "issues_line": ""}]);
    assert_eq!(
        issue(&make(&snap)?, 624)["merges"].as_array().map(Vec::len),
        Some(1)
    );
    Ok(())
}

#[test]
fn two_issues_in_one_merge_share_the_same_sha_and_run() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let a = &issue(&doc, 644)["merges"];
    let b = &issue(&doc, 648)["merges"];
    let shared = |m: &Value, pr: u64| {
        m.as_array()
            .and_then(|l| l.iter().find(|x| x["pr"] == pr))
            .cloned()
    };
    assert!(shared(a, 70).is_some());
    assert_eq!(shared(a, 70), shared(b, 70));
    Ok(())
}

#[test]
fn first_green_run_after_a_red_merge_counts() {
    let runs = vec![
        json!({"url": "r1", "head_sha": "aaa", "conclusion": "failure", "created_at": "2026-01-01T10:00:00Z"}),
        json!({"url": "r2", "head_sha": "bbb", "conclusion": "cancelled", "created_at": "2026-01-01T11:00:00Z"}),
        json!({"url": "r3", "head_sha": "ccc", "conclusion": "success", "created_at": "2026-01-01T12:00:00Z"}),
        json!({"url": "r4", "head_sha": "ddd", "conclusion": "success", "created_at": "2026-01-01T13:00:00Z"}),
    ];
    let run = first_green(&runs, "aaa", "2026-01-01T09:59:00Z").unwrap_or(Value::Null);
    assert_eq!(run["url"], "r3");
    assert_eq!(run["head_sha"], "ccc");
    assert!(first_green(&runs, "eee", "2026-01-01T14:00:00Z").is_none());
    // A green run on the merge commit itself wins over an earlier green run elsewhere.
    assert_eq!(
        first_green(&runs, "ddd", "2026-01-01T09:00:00Z").map(|r| r["url"].clone()),
        Some(json!("r4"))
    );
}

#[test]
fn a_red_merge_is_built_at_the_later_run_in_the_fixture() -> Result<(), String> {
    let doc = make(&snapshot())?;
    // Pull request 64 merged as e67723c, a cancelled run; the next green run proves it.
    let merge = &issue(&doc, 640)["merges"][0];
    assert_eq!(merge["pr"], 64);
    assert_ne!(merge["ci"]["head_sha"], merge["merge_sha"]);
    assert_eq!(issue(&doc, 640)["state"], "built");
    Ok(())
}

#[test]
fn merged_needs_owner_test_is_built_not_owner_tested() -> Result<(), String> {
    let mut snap = snapshot();
    if let Some(list) = snap["issues"].as_array_mut() {
        for i in list.iter_mut().filter(|i| i["number"] == 642) {
            i["tags_line"] = json!("**Tags:** `kind:feature` `status:needs-owner-test` `ready`");
        }
    }
    let doc = make(&snap)?;
    assert_eq!(issue(&doc, 642)["state"], "built");
    assert_eq!(issue(&doc, 642)["owner_tested"], false);
    Ok(())
}

#[test]
fn no_tag_means_no_release() -> Result<(), String> {
    let doc = make(&snapshot())?;
    assert_eq!(doc["source"]["latest_release"], Value::Null);
    assert!(
        doc["issues"]
            .as_array()
            .map(|l| l.iter().all(|i| i["state"] != "released"))
            .unwrap_or(false)
    );
    Ok(())
}

#[test]
fn a_release_published_after_the_merge_releases_it() -> Result<(), String> {
    let mut snap = snapshot();
    snap["releases"] = json!([{"tag": "v0.1.0", "published_at": "2026-10-29T16:00:00Z"}]);
    let doc = make(&snap)?;
    assert_eq!(doc["source"]["latest_release"], "v0.1.0");
    assert_eq!(issue(&doc, 642)["state"], "released");
    // Merged after the release: still only built.
    assert_eq!(issue(&doc, 640)["state"], "built");
    Ok(())
}

#[test]
fn roadmap_subset_sets_scope() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let lines = doc["roadmap"].as_array().cloned().unwrap_or_default();
    let subset = lines
        .iter()
        .find(|l| {
            l["text"]
                .as_str()
                .unwrap_or("")
                .contains("partial interface")
        })
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(subset["scope"], "subset");
    assert_eq!(subset["checked"], true);
    assert_eq!(lines.iter().filter(|l| l["scope"] == "subset").count(), 1);
    // The generator reports the line but never changes the checkbox.
    assert!(!doc["warnings"].to_string().contains("partial interface"));
    Ok(())
}

#[test]
fn timeline_counts_match_fixture() -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("pcbcraft_status_timeline_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let git = |args: &[&str], date: Option<&str>| -> Result<(), String> {
        let mut cmd = std::process::Command::new("git");
        cmd.args(args).current_dir(&tmp).env("TZ", "UTC");
        if let Some(d) = date {
            cmd.env("GIT_AUTHOR_DATE", d).env("GIT_COMMITTER_DATE", d);
        }
        let out = cmd.output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    };
    git(&["init"], None)?;
    git(&["config", "user.name", "fixture"], None)?;
    git(&["config", "user.email", "fixture@example.invalid"], None)?;

    let write_roadmap = |body: &str| -> Result<(), String> {
        std::fs::write(tmp.join("ROADMAP.md"), body).map_err(|e| e.to_string())
    };

    // Day 1: two in-scope lines, none checked.
    write_roadmap("# Roadmap\n\n## M1: One\n\n- [ ] First line (#1)\n- [ ] Second line (#2)\n")?;
    git(&["add", "ROADMAP.md"], None)?;
    git(&["commit", "-m", "day one"], Some("2026-01-01T10:00:00Z"))?;

    // Day 2 morning: three in-scope lines, one checked.
    write_roadmap(
        "# Roadmap\n\n## M1: One\n\n- [x] First line (#1)\n- [ ] Second line (#2)\n- [ ] Third line (#3)\n",
    )?;
    git(&["add", "ROADMAP.md"], None)?;
    git(
        &["commit", "-m", "day two morning"],
        Some("2026-01-02T09:00:00Z"),
    )?;

    // Day 2 evening: last commit of the day. Two checked. One subset line is out of scope.
    write_roadmap(
        "# Roadmap\n\n## M1: One\n\n- [x] First line (#1)\n- [x] Second line (#2)\n- [ ] Third line (#3)\n- [x] Partial work (#4 subset)\n",
    )?;
    git(&["add", "ROADMAP.md"], None)?;
    git(
        &["commit", "-m", "day two evening"],
        Some("2026-01-02T18:00:00Z"),
    )?;

    let timeline = crate::status_git::roadmap_timeline(&tmp).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&tmp);

    // Hand count: two days, and day 2 uses the evening commit.
    assert_eq!(timeline["point_count"], 2, "{timeline}");
    let points = timeline["points"].as_array().ok_or("points")?;
    assert_eq!(points.len(), 2);
    assert_eq!(points[0]["date"], "2026-01-01");
    assert_eq!(points[0]["in_scope"], 2);
    assert_eq!(points[0]["checked"], 0);
    assert_eq!(points[1]["date"], "2026-01-02");
    assert_eq!(points[1]["in_scope"], 3);
    assert_eq!(points[1]["checked"], 3);
    Ok(())
}

#[test]
fn issues_line_in_a_merge_body_names_both_issues() {
    let nums = crate::status_git::issues_from_message(
        "Merge pull request #12 from example/branch",
        "Work\n\nIssues: wdunn001/pcbcraft-fork-archive#7, wdunn001/pcbcraft-fork-archive#9\n",
    );
    assert_eq!(nums, vec![7, 9]);
}

#[test]
fn subject_paren_number_is_the_fallback_for_git() {
    let nums = crate::status_git::issues_from_message("Fix cache (#781)", "");
    assert_eq!(nums, vec![781]);
    let merge_subject =
        crate::status_git::issues_from_message("Merge pull request #753 from wdunn001/feat", "");
    assert!(merge_subject.is_empty());
}

#[test]
fn no_git_tag_means_no_release_from_git() -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("pcbcraft_status_tags_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let out = std::process::Command::new("git")
        .args(["init"])
        .current_dir(&tmp)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let tags = crate::status_git::release_tags(&tmp)?;
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(tags.is_empty());
    Ok(())
}

#[test]
fn roadmap_drift_is_a_warning() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let warnings = doc["warnings"].to_string();
    assert!(
        warnings.contains(
            "roadmap drift: checked but not built: Checked line whose issue is still planned"
        ),
        "{warnings}"
    );
    assert!(
        warnings.contains("roadmap drift: every issue built but unchecked: Online library sources"),
        "{warnings}"
    );
    Ok(())
}

#[test]
fn old_tracker_numbers_resolve_to_fork_issues() -> Result<(), String> {
    let doc = make(&snapshot())?;
    assert_eq!(feature(&doc, "Layer record")["issues"], json!([642]));
    assert_eq!(
        feature(&doc, "Online part sources")["issues"],
        json!([624, 625, 627, 629])
    );
    assert_eq!(doc["source"]["repo"], DEFAULT_REPO);
    Ok(())
}

#[test]
fn feature_state_is_least_advanced_issue() -> Result<(), String> {
    let doc = make(&snapshot())?;
    assert_eq!(feature(&doc, "Span-aware pours")["state"], "built");
    assert_eq!(feature(&doc, "Planned dialog")["state"], "in-progress");
    Ok(())
}

#[test]
fn internal_hosts_and_paths_never_reach_the_output() -> Result<(), String> {
    let mut snap = snapshot();
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({"number": 9004, "title": "Build on 192.168.1.57 in /srv/data/build and /home/me/x", "url": "https://git.quasarke.net/x",
            "state": "open", "tags_line": "**Tags:** `status:open`", "migrated_from": null, "depends_line": ""}));
    }
    let doc = make(&snap)?;
    let text = render(&doc).unwrap_or_default();
    for bad in ["192.168.", "/srv/", "/home/", "quasarke", "@local"] {
        assert!(!text.contains(bad), "{bad}");
    }
    assert_eq!(
        issue(&doc, 9004)["title"],
        "Build on [removed] in [removed] and [removed]"
    );
    assert!(
        doc["warnings"]
            .to_string()
            .contains("had internal hosts, addresses or paths removed")
    );
    Ok(())
}

#[test]
fn the_golden_snapshot_itself_is_clean() {
    let text = load("snapshot.json");
    for bad in [
        "192.168.",
        "/srv/",
        "/home/",
        "quasarke",
        "tangency-labs/pcbcraft/issues",
    ] {
        assert!(!text.contains(bad), "{bad}");
    }
}

// --- Issue #297: status data caching, stale fallback, CI integration ---

struct RecordedCall {
    path: String,
    etag: Option<String>,
}

struct ScriptClient {
    calls: Vec<RecordedCall>,
    fail: bool,
    releases: String,
}

impl ScriptClient {
    fn new() -> Self {
        Self {
            calls: Vec::new(),
            fail: false,
            releases: "[]".to_string(),
        }
    }
}

impl ApiClient for ScriptClient {
    fn get(&mut self, path: &str, etag: Option<&str>) -> Result<ApiReply, String> {
        self.calls.push(RecordedCall {
            path: path.to_string(),
            etag: etag.map(str::to_string),
        });
        if self.fail {
            return Err("network blocked".to_string());
        }
        if etag.is_some() {
            return Ok(ApiReply {
                status: 304,
                body: String::new(),
                etag: etag.map(str::to_string),
                rate_remaining: Some(4990),
                link: None,
            });
        }
        let body = if path.contains("/issues?") && path.contains("since=") {
            "[]".to_string()
        } else if path.contains("/issues?") {
            r#"[{"number":1,"title":"One","html_url":"https://github.com/wdunn001/pcbcraft/issues/1","state":"open","body":"**Tags:** `status:open`","updated_at":"2026-10-29T23:00:00Z"}]"#.to_string()
        } else if path.contains("/pulls?") {
            "[]".to_string()
        } else if path.contains("/actions/") {
            r#"{"workflow_runs":[]}"#.to_string()
        } else if path.contains("/releases?") {
            self.releases.clone()
        } else if path.contains("/branches/main") {
            r#"{"commit":{"sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}"#.to_string()
        } else {
            return Err(format!("unexpected path {path}"));
        };
        Ok(ApiReply {
            status: 200,
            body,
            etag: Some(format!("W/\"{}\"", path.len())),
            rate_remaining: Some(4999),
            link: None,
        })
    }
}

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::copy(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
    Ok(())
}

fn scratch(name: &str) -> Result<PathBuf, String> {
    let root = std::env::temp_dir().join(format!("pcbcraft-status-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("site/src/data"))
        .map_err(|e| format!("{}: {e}", root.display()))?;
    let repo = workspace();
    copy_file(&repo.join("ROADMAP.md"), &root.join("ROADMAP.md"))?;
    copy_file(
        &repo.join("site/src/data/features.yaml"),
        &root.join("site/src/data/features.yaml"),
    )?;
    copy_file(
        &repo.join("site/src/data/status.schema.json"),
        &root.join("site/src/data/status.schema.json"),
    )?;
    copy_file(
        &dir().join("snapshot.json"),
        &root.join("site/src/data/status-snapshot.json"),
    )?;
    Ok(root)
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

#[test]
fn warm_cache_sends_if_none_match() -> Result<(), String> {
    let root = scratch("warm-cache")?;
    let mut cold = ScriptClient::new();
    run_with_client(&["--refresh".to_string()], &root, &mut cold)?;
    let cache = EtagCache::load(&root)?;
    if cache.issues_etag.is_none() {
        return Err("a cold refresh stores the issues ETag".to_string());
    }

    let mut warm = ScriptClient::new();
    run_with_client(&["--refresh".to_string()], &root, &mut warm)?;
    let first = warm
        .calls
        .first()
        .ok_or("the warm run makes at least one request")?;
    if first.etag.is_none() {
        return Err("the warm run sends If-None-Match on the issues list".to_string());
    }
    if !warm.calls.iter().any(|c| c.path.contains("since=")) {
        return Err("after the first full pass the warm run sends since=".to_string());
    }
    let counted = warm.calls.iter().filter(|c| c.etag.is_none()).count();
    if counted > 2 {
        return Err(format!(
            "a warm run with no tracker changes counted {counted} requests, more than 2"
        ));
    }
    let snap = read_json(&root.join("site/src/data/status-snapshot.json"))?;
    if snap["api_requests"].as_u64().unwrap_or(99) > 2 {
        return Err("the warm snapshot records more than 2 counted requests".to_string());
    }
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn failure_reuses_last_snapshot_and_marks_stale() -> Result<(), String> {
    let root = scratch("stale-fallback")?;
    run_with_client(&[], &root, &mut ScriptClient::new())?;
    let before = std::fs::read_to_string(root.join("site/src/data/status-snapshot.json"))
        .map_err(|e| format!("snapshot: {e}"))?;

    let mut blocked = ScriptClient::new();
    blocked.fail = true;
    run_with_client(&["--refresh".to_string()], &root, &mut blocked)?;
    let after = std::fs::read_to_string(root.join("site/src/data/status-snapshot.json"))
        .map_err(|e| format!("snapshot: {e}"))?;
    if before != after {
        return Err("a failed refresh keeps the last good snapshot".to_string());
    }
    let doc = read_json(&root.join("site/src/data/status.json"))?;
    if doc["stale"] != true {
        return Err("a failed refresh marks status.json stale".to_string());
    }
    if blocked.calls.is_empty() {
        return Err("the refresh path actually attempted a request".to_string());
    }
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn old_stale_snapshot_fails_the_run() -> Result<(), String> {
    let root = scratch("old-stale")?;
    let mut snap = snapshot();
    snap["fetched_at"] = json!("2020-01-01T00:00:00Z");
    std::fs::write(
        root.join("site/src/data/status-snapshot.json"),
        render(&snap)?,
    )
    .map_err(|e| format!("snapshot: {e}"))?;
    run_with_client(&[], &root, &mut ScriptClient::new())?;

    let mut blocked = ScriptClient::new();
    blocked.fail = true;
    run_with_client(&["--refresh".to_string()], &root, &mut blocked)?;
    let first = read_json(&root.join("site/src/data/status.json"))?;
    if first["stale"] != true {
        return Err("the first failure still writes a stale snapshot".to_string());
    }

    let second = run_with_client(&["--refresh".to_string()], &root, &mut blocked);
    if second.is_ok() {
        return Err(
            "a second failure on a snapshot older than 7 days must fail the run".to_string(),
        );
    }
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn numbered_v_releases_ignore_rolling_and_prerelease_tags() -> Result<(), String> {
    let mut snap = snapshot();
    snap["releases"] = json!([
        {"tag": "main-latest", "published_at": "2026-10-30T16:00:00Z"},
        {"tag": "v0.1.0", "published_at": "2026-10-29T16:00:00Z"}
    ]);
    let doc = make(&snap)?;
    assert_eq!(doc["source"]["latest_release"], "v0.1.0");
    assert_eq!(issue(&doc, 642)["state"], "released");
    Ok(())
}

#[test]
fn a_refresh_keeps_only_numbered_releases() -> Result<(), String> {
    let root = scratch("numbered-releases")?;
    let mut client = ScriptClient::new();
    client.releases = r#"[
        {"tag_name":"main-latest","published_at":"2026-10-30T16:00:00Z","draft":false,"prerelease":true},
        {"tag_name":"v0.1.0","published_at":"2026-10-29T16:00:00Z","draft":false,"prerelease":false},
        {"tag_name":"nightly","published_at":"2026-10-30T12:00:00Z","draft":false,"prerelease":false}
    ]"#
    .to_string();
    run_with_client(&["--refresh".to_string()], &root, &mut client)?;
    let snap = read_json(&root.join("site/src/data/status-snapshot.json"))?;
    let tags: Vec<&str> = snap["releases"]
        .as_array()
        .ok_or("releases missing")?
        .iter()
        .filter_map(|r| r["tag"].as_str())
        .collect();
    if tags != ["v0.1.0"] {
        return Err(format!("snapshot kept {tags:?}, expected only v0.1.0"));
    }
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn a_cache_that_does_not_match_the_snapshot_is_dropped() -> Result<(), String> {
    let root = scratch("cache-pair")?;
    run_with_client(&["--refresh".to_string()], &root, &mut ScriptClient::new())?;
    let mut snap = read_json(&root.join("site/src/data/status-snapshot.json"))?;
    snap["fetched_at"] = json!("2020-01-01T00:00:00Z");
    std::fs::write(
        root.join("site/src/data/status-snapshot.json"),
        render(&snap)?,
    )
    .map_err(|e| format!("snapshot: {e}"))?;

    let mut warm = ScriptClient::new();
    run_with_client(&["--refresh".to_string()], &root, &mut warm)?;
    let first = warm
        .calls
        .first()
        .ok_or("the refresh makes at least one request")?;
    if first.etag.is_some() {
        return Err("a cache from another snapshot must not send If-None-Match".to_string());
    }
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn an_offset_commit_date_is_converted_to_utc() -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("pcbcraft_status_offset_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let git = |args: &[&str]| -> Result<(), String> {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&tmp)
            .env("GIT_COMMITTER_DATE", "2026-10-29T23:30:00-05:00")
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        Ok(())
    };
    git(&["init"])?;
    git(&["commit", "--allow-empty", "-m", "late evening"])?;
    git(&["tag", "-a", "v0.1.0", "-m", "first"])?;
    let merges = crate::status_git::first_parent_merges(&tmp)?;
    let tags = crate::status_git::release_tags(&tmp)?;
    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(merges[0].merged_at, "2026-10-30T04:30:00Z");
    assert_eq!(tags[0]["published_at"], "2026-10-30T04:30:00Z");
    Ok(())
}

#[test]
fn a_rolling_v_name_in_git_is_not_a_release() -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("pcbcraft_status_rolling_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let git = |args: &[&str]| -> Result<(), String> {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&tmp)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        Ok(())
    };
    git(&["init"])?;
    git(&["commit", "--allow-empty", "-m", "work (#1)"])?;
    git(&["tag", "vnext"])?;
    let mut rolling = json!({});
    apply_git_evidence(&tmp, &mut rolling)?;
    git(&["tag", "v0.1.0"])?;
    let mut numbered = json!({});
    apply_git_evidence(&tmp, &mut numbered)?;
    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(rolling["pulls"][0]["in_release"], false);
    assert_eq!(rolling["releases"], json!([]));
    assert_eq!(numbered["pulls"][0]["in_release"], true);
    assert_eq!(numbered["releases"][0]["tag"], "v0.1.0");
    Ok(())
}

/// Serves numbered one item pages that are only reachable through the `Link` header.
struct CursorClient {
    pages: usize,
    host: &'static str,
    calls: Vec<String>,
}

impl ApiClient for CursorClient {
    fn get(&mut self, path: &str, _etag: Option<&str>) -> Result<ApiReply, String> {
        self.calls.push(path.to_string());
        let page = self.calls.len();
        let expected = format!("list?after=c{}", page - 1);
        if page > 1 && path != expected {
            return Err(format!("unexpected path {path}"));
        }
        let link = (page < self.pages).then(|| {
            format!(
                "<{}list?after=c0>; rel=\"prev\", <{}list?after=c{page}>; rel=\"next\"",
                self.host, self.host
            )
        });
        Ok(ApiReply {
            status: 200,
            body: format!("[{page}]"),
            etag: None,
            rate_remaining: None,
            link,
        })
    }
}

fn read_cursor_list(pages: usize, host: &'static str) -> (Result<usize, String>, usize) {
    let mut client = CursorClient {
        pages,
        host,
        calls: Vec::new(),
    };
    let got = api_pages(&mut client, &mut RequestStats::default(), "list", None)
        .map(|(items, _)| items.map_or(0, |list| list.len()));
    (got, client.calls.len())
}

#[test]
fn pages_reachable_only_by_cursor_are_all_read() {
    let (got, calls) = read_cursor_list(12, "https://api.github.com/");
    assert_eq!(got, Ok(12));
    assert_eq!(calls, 12);
}

#[test]
fn hitting_the_page_limit_fails_the_refresh() {
    let (got, calls) = read_cursor_list(MAX_PAGES + 1, "https://api.github.com/");
    assert_eq!(got, Err(format!("list has more than {MAX_PAGES} pages")));
    assert_eq!(calls, MAX_PAGES);
}

#[test]
fn a_next_link_to_another_host_is_refused() {
    let (got, calls) = read_cursor_list(2, "https://example.com/");
    assert!(got.is_err_and(|e| e.contains("another host")));
    assert_eq!(calls, 1);
}

#[test]
fn next_path_reads_next_when_link_commas_have_no_space() -> Result<(), String> {
    let link = concat!(
        "<https://api.github.com/list?after=c0>; rel=\"prev\",",
        "<https://api.github.com/list?after=c1>; rel=\"next\""
    );
    assert_eq!(next_path(link)?, Some("list?after=c1".to_string()));
    Ok(())
}

#[test]
fn next_path_reads_next_when_the_url_contains_a_comma() -> Result<(), String> {
    let link = r#"<https://api.github.com/list?q=a,b&after=c1>; rel="next""#;
    assert_eq!(next_path(link)?, Some("list?q=a,b&after=c1".to_string()));
    Ok(())
}

struct CommaInNextUrlClient {
    calls: Vec<String>,
}

impl ApiClient for CommaInNextUrlClient {
    fn get(&mut self, path: &str, _etag: Option<&str>) -> Result<ApiReply, String> {
        self.calls.push(path.to_string());
        if self.calls.len() == 1 {
            Ok(ApiReply {
                status: 200,
                body: "[1]".to_string(),
                etag: None,
                rate_remaining: None,
                link: Some(
                    r#"<https://api.github.com/list?q=a,b&after=c1>; rel="next""#.to_string(),
                ),
            })
        } else if path == "list?q=a,b&after=c1" {
            Ok(ApiReply {
                status: 200,
                body: "[2]".to_string(),
                etag: None,
                rate_remaining: None,
                link: None,
            })
        } else {
            Err(format!("unexpected path {path}"))
        }
    }
}

#[test]
fn a_next_link_with_a_comma_in_the_url_is_followed() -> Result<(), String> {
    let mut client = CommaInNextUrlClient { calls: Vec::new() };
    let (items, _) = api_pages(&mut client, &mut RequestStats::default(), "list", None)?;
    assert_eq!(items.map(|list| list.len()), Some(2));
    assert_eq!(client.calls.len(), 2);
    assert_eq!(client.calls[1].as_str(), "list?q=a,b&after=c1");
    Ok(())
}

#[test]
fn api_pages_stops_when_link_has_no_next_not_on_short_page() -> Result<(), String> {
    struct OneFullPageNoLink;
    impl ApiClient for OneFullPageNoLink {
        fn get(&mut self, _path: &str, _etag: Option<&str>) -> Result<ApiReply, String> {
            Ok(ApiReply {
                status: 200,
                body: format!(
                    "[{}]",
                    (0..100)
                        .map(|i| i.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                etag: None,
                rate_remaining: None,
                link: None,
            })
        }
    }
    let mut client = OneFullPageNoLink;
    let (items, _) = api_pages(&mut client, &mut RequestStats::default(), "list", None)?;
    assert_eq!(items.map(|list| list.len()), Some(100));
    Ok(())
}

fn check_doc(yaml: &str, doc: &Value) -> Result<Vec<String>, String> {
    check_feature_rules(yaml, doc)
}

#[test]
fn missing_issue_fails_with_feature_id() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let yaml = format!(
        "{}\n- area: test\n  id: missing-link\n  name: Missing link\n  summary: x\n  status: browser\n  issues: [99999]\n  evidence: [command:layer.record]\n",
        load("features.yaml")
    );
    assert!(check_doc(&yaml, &doc).is_err_and(|err| {
        err.contains("feature `missing-link` lists issue #99999 missing from snapshot")
    }));
    Ok(())
}

#[test]
fn features_list_their_issues() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let yaml = format!(
        "{}\n- area: test\n  id: no-issues\n  name: No issues\n  summary: x\n  status: browser\n  issues: []\n  evidence: [command:layer.record]\n",
        load("features.yaml")
    );
    assert!(
        check_doc(&yaml, &doc)
            .is_err_and(|err| { err.contains("feature `no-issues` lists no issues") })
    );
    Ok(())
}

#[test]
fn beta_with_built_owner_tested_link_and_unbuilt_epic_passes() {
    let doc = json!({
        "issues": [
            {
                "number": 9001,
                "state": "built",
                "owner_tested": true,
                "tags_line": "**Tags:** `kind:feature` `status:open`",
                "migrated_from": null
            },
            {
                "number": 9002,
                "state": "planned",
                "owner_tested": false,
                "tags_line": "**Tags:** `kind:epic` `status:open`",
                "migrated_from": null
            }
        ],
        "features": [{"id": "beta-mix", "state": "built", "issues": [9001, 9002]}]
    });
    let yaml = "- area: test\n  id: beta-mix\n  name: Beta mix\n  summary: x\n  status: browser\n  maturity: beta\n  issues: [9001, 9002]\n  evidence: [command:layer.record]\n";
    assert!(
        check_doc(yaml, &doc).is_ok(),
        "unbuilt epic must not block beta when a built owner-tested issue is linked"
    );
}

#[test]
fn beta_with_only_linked_epics_fails_no_non_epic_links() {
    let doc = json!({
        "issues": [{
            "number": 9003,
            "state": "planned",
            "owner_tested": false,
            "tags_line": "**Tags:** `kind:epic` `status:open`",
            "migrated_from": null
        }],
        "features": [{"id": "beta-epics", "state": "planned", "issues": [9003]}]
    });
    let yaml = "- area: test\n  id: beta-epics\n  name: Beta epics\n  summary: x\n  status: browser\n  maturity: beta\n  issues: [9003]\n  evidence: [command:layer.record]\n";
    assert!(check_doc(yaml, &doc).is_err_and(|err| {
        err.contains("feature `beta-epics` is beta but lists no linked non-epic issues")
    }));
}

#[test]
fn beta_needs_owner_tested() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let yaml = "- area: test\n  id: beta-item\n  name: Beta item\n  summary: x\n  status: browser\n  maturity: beta\n  issues: [642]\n  evidence: [command:layer.record]\n";
    assert!(check_doc(yaml, &doc).is_err_and(|err| {
        err.contains("feature `beta-item` is beta but issue #642 is not owner-tested")
    }));
    Ok(())
}

#[test]
fn listed_issue_numbers_combines_explicit_issues_and_issue_evidence() {
    let entry = FeatureEntry {
        id: String::new(),
        area: "test".into(),
        name: "Demo".into(),
        status: "browser".into(),
        maturity: String::new(),
        claim: String::new(),
        evidence: vec!["command:layer.record".into(), "issue:#100".into()],
        issues: vec![642],
        platforms: BTreeMap::new(),
    };
    assert_eq!(listed_issue_numbers(&entry), vec![642, 100]);
}

#[test]
fn beta_issue_evidence_must_resolve() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let yaml = "- area: test\n  id: beta-evidence\n  name: Beta evidence\n  summary: x\n  status: browser\n  maturity: beta\n  issues: [99999]\n  evidence: [command:layer.record]\n";
    assert!(check_doc(yaml, &doc).is_err_and(|err| {
        err.contains("feature `beta-evidence` lists issue #99999 missing from snapshot")
    }));
    Ok(())
}

#[test]
fn beta_follows_an_old_number_to_the_issue_generate_links() -> Result<(), String> {
    let yaml = "- area: test\n  id: beta-old\n  name: Beta old\n  summary: x\n  status: browser\n  maturity: beta\n  issues: [798]\n  evidence: [command:layer.record]\n";
    let want = "feature `beta-old` is beta but issue #642 is not owner-tested";
    // 798 is only the old number of 642.
    let doc = make(&snapshot())?;
    let found = check_doc(yaml, &doc);
    assert!(
        found.as_ref().is_err_and(|err| err == want),
        "old number: {found:?}"
    );
    // 798 is also another current issue. Evidence may be old, so the old number still wins there;
    // an explicit `issues:` list is written against this tracker and means issue 798.
    let mut snap = snapshot();
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({"number": 798, "title": "Another", "url": "https://example.com/798",
            "state": "open", "tags_line": "**Tags:** `status:open`", "migrated_from": null, "depends_line": ""}));
    }
    let doc = make(&snap)?;
    assert_eq!(issue(&doc, 798)["number"], 798);
    let evidence = yaml
        .replace("issues: [798]", "issues: [607]")
        .replace("command:layer.record", "issue:#798");
    let both = format!("feature `beta-old` is beta but issue #607 is not owner-tested\n{want}");
    let found = check_doc(&evidence, &doc);
    assert!(
        found.as_ref().is_err_and(|err| *err == both),
        "shared number: {found:?}"
    );
    let found = check_doc(yaml, &doc);
    assert!(
        found.as_ref().is_err_and(
            |err| err == "feature `beta-old` is beta but issue #798 is not owner-tested"
        ),
        "listed number: {found:?}"
    );
    Ok(())
}

#[test]
fn stable_needs_a_release() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let yaml = "- area: layout\n  id: layout-layer-record\n  name: Layer record\n  summary: x\n  status: browser\n  maturity: stable\n  issues: [642]\n  evidence: [command:layer.record]\n";
    assert!(check_doc(yaml, &doc).is_err_and(|err| {
        err.contains("feature `layout-layer-record` is stable but state is built")
    }));
    Ok(())
}

#[test]
fn inline_evidence_issues_platforms_still_parse() {
    let yaml = "\
- area: test\n  id: inline-list\n  name: Inline\n  status: browser\n\
  issues: [42, 99]\n  evidence: [command:layer.record, test:a_name]\n\
  platforms: [desktop: tier-1, browser: tier-2]\n";
    let entry = parse_features(yaml)
        .into_iter()
        .find(|e| e.id == "inline-list")
        .unwrap_or_default();
    assert_eq!(entry.issues, vec![42, 99]);
    assert_eq!(
        entry.evidence,
        vec![
            "command:layer.record".to_string(),
            "test:a_name".to_string()
        ]
    );
    assert_eq!(
        entry.platforms.get("desktop").map(String::as_str),
        Some("tier-1")
    );
    assert_eq!(
        entry.platforms.get("browser").map(String::as_str),
        Some("tier-2")
    );
}

#[test]
fn available_claim_needs_built_or_released() -> Result<(), String> {
    let doc = make(&snapshot())?;
    let yaml = "- area: access\n  id: access-planned-dialog\n  name: Planned dialog\n  summary: x\n  status: desktop\n  claim: available\n  issues: [607]\n  evidence: [test:a_newcomer_opens_the_planned_dialog]\n";
    assert!(check_doc(yaml, &doc).is_err_and(|err| {
        err.contains("feature `access-planned-dialog` claims available but state is in-progress")
    }));
    let awaiting_yaml = "- area: sim\n  id: sim-dc-solver\n  name: DC solver\n  summary: x\n  status: browser\n  claim: available\n  issues: [596]\n  evidence: [command:layer.record]\n";
    let awaiting_doc = generate(
        &snapshot(),
        awaiting_yaml,
        &load("ROADMAP.md"),
        &scan_tests(&dir().join("repo")),
        false,
    )
    .unwrap_or(Value::Null);
    assert_eq!(
        feature(&awaiting_doc, "DC solver")["state"],
        "awaiting-test"
    );
    assert!(check_doc(awaiting_yaml, &awaiting_doc).is_err_and(|err| {
        err.contains("feature `sim-dc-solver` claims available but state is awaiting-test")
    }));
    let available = "- area: layout\n  id: layout-layer-record\n  name: Layer record\n  summary: x\n  status: browser\n  claim: available\n  issues: [642]\n  evidence: [command:layer.record]\n";
    assert_eq!(feature(&doc, "Layer record")["state"], "built");
    assert!(check_doc(available, &doc).is_ok());
    let mut released_snap = snapshot();
    released_snap["releases"] = json!([{"tag": "v0.1.0", "published_at": "2026-10-29T16:00:00Z"}]);
    let released_doc = make(&released_snap)?;
    assert_eq!(issue(&released_doc, 642)["state"], "released");
    assert_eq!(feature(&released_doc, "Layer record")["state"], "released");
    assert!(
        check_doc(available, &released_doc).is_ok(),
        "available claim must succeed when delivery state is released, not only built"
    );
    Ok(())
}

#[test]
fn feature_state_skips_epic_issues_for_least_advanced() {
    let mut snap = snapshot();
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({
            "number": 9100,
            "title": "Epic placeholder",
            "url": "https://example.com/9100",
            "state": "open",
            "tags_line": "**Tags:** `kind:epic` `status:open`",
            "migrated_from": null,
            "depends_line": ""
        }));
    }
    let yaml = "- area: test\n  id: epic-skip\n  name: Epic skip\n  summary: x\n  status: browser\n  issues: [9100, 642]\n  evidence: [command:layer.record]\n";
    let doc = generate(
        &snap,
        yaml,
        &load("ROADMAP.md"),
        &scan_tests(&dir().join("repo")),
        false,
    )
    .unwrap_or(Value::Null);
    assert_eq!(issue(&doc, 9100)["state"], "planned");
    assert_eq!(issue(&doc, 642)["state"], "built");
    assert_eq!(
        feature(&doc, "Epic skip")["state"],
        "built",
        "a counted epic would pull state down to planned"
    );
}

#[test]
fn feature_linked_only_to_epics_is_unlinked() {
    let mut snap = snapshot();
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({
            "number": 9200,
            "title": "Epic only one",
            "url": "https://example.com/9200",
            "state": "open",
            "tags_line": "**Tags:** `kind:epic` `status:open`",
            "migrated_from": null,
            "depends_line": ""
        }));
        list.push(json!({
            "number": 9201,
            "title": "Epic only two",
            "url": "https://example.com/9201",
            "state": "open",
            "tags_line": "**Tags:** `kind:epic` `status:ready`",
            "migrated_from": null,
            "depends_line": ""
        }));
    }
    let yaml = "- area: test\n  id: epic-only\n  name: Epic only\n  summary: x\n  status: browser\n  issues: [9200, 9201]\n  evidence: [command:layer.record]\n";
    let doc = generate(
        &snap,
        yaml,
        &load("ROADMAP.md"),
        &scan_tests(&dir().join("repo")),
        false,
    )
    .unwrap_or(Value::Null);
    assert_eq!(
        feature(&doc, "Epic only")["state"],
        "unlinked",
        "epic-linked issues alone must not set feature state"
    );
}

#[test]
fn block_evidence_reads_like_inline() {
    let inline = "\
- area: test\n  id: block-evidence\n  name: Block evidence\n  status: browser\n\
  evidence: [command:layer.record, test:a_name]\n";
    let block = "\
- area: test\n  id: block-evidence\n  name: Block evidence\n  status: browser\n\
  evidence:\n  - command:layer.record\n  - test:a_name\n";
    let want = parse_features(inline)
        .into_iter()
        .find(|e| e.id == "block-evidence")
        .unwrap_or_default()
        .evidence;
    let got = parse_features(block)
        .into_iter()
        .find(|e| e.id == "block-evidence")
        .unwrap_or_default()
        .evidence;
    assert_eq!(got, want);
}

#[test]
fn block_issues_reads_like_inline() {
    let inline = "\
- area: test\n  id: block-issues\n  name: Block issues\n  status: browser\n\
  evidence: [command:layer.record]\n  issues: [642, 800]\n";
    let block = "\
- area: test\n  id: block-issues\n  name: Block issues\n  status: browser\n\
  evidence: [command:layer.record]\n  issues:\n  - 642\n  - 800\n";
    let want = parse_features(inline)
        .into_iter()
        .find(|e| e.id == "block-issues")
        .unwrap_or_default()
        .issues;
    let got = parse_features(block)
        .into_iter()
        .find(|e| e.id == "block-issues")
        .unwrap_or_default()
        .issues;
    assert_eq!(got, want);
}

#[test]
fn block_platforms_reads_like_inline() {
    let inline = "\
- area: test\n  id: block-platforms\n  name: Block platforms\n  status: browser\n\
  evidence: [command:layer.record]\n  platforms: [desktop: tier-1, browser: tier-2]\n";
    let block = "\
- area: test\n  id: block-platforms\n  name: Block platforms\n  status: browser\n\
  evidence: [command:layer.record]\n  platforms:\n  - desktop: tier-1\n  - browser: tier-2\n";
    let inline_entry = parse_features(inline)
        .into_iter()
        .find(|e| e.id == "block-platforms")
        .unwrap_or_default();
    let block_entry = parse_features(block)
        .into_iter()
        .find(|e| e.id == "block-platforms")
        .unwrap_or_default();
    assert_eq!(block_entry.platforms, inline_entry.platforms);
}

#[test]
fn unlisted_built_issue_warns() -> Result<(), String> {
    let doc = json!({
        "issues": [
            {"number": 42, "state": "built", "owner_tested": true, "tags": []}
        ],
        "features": [{"id": "demo", "issues": [], "state": "unlinked"}]
    });
    let yaml = "- area: test\n  name: Demo\n  summary: x\n  status: browser\n  issues: [42]\n  evidence: [command:layer.record]\n";
    let warnings = check_doc(yaml, &doc).unwrap_or_default();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("built issue #42 is not listed by any feature")),
        "{warnings:?}"
    );
    Ok(())
}

#[test]
fn an_explicit_issue_number_is_not_read_as_an_old_tracker_number() {
    let mut snap = snapshot();
    // 798 is the old number of 642; here it is also an issue of this tracker.
    if let Some(list) = snap["issues"].as_array_mut() {
        list.push(json!({"number": 798, "title": "A newer issue", "url": "https://example.com/798",
            "state": "open", "tags_line": "**Tags:** `status:open`", "migrated_from": null, "depends_line": ""}));
    }
    let tests = scan_tests(&dir().join("repo"));
    let yaml = "- area: test\n  name: Newer\n  summary: x\n  status: browser\n  issues: [798]\n  evidence: [command:layer.record]\n";
    let doc = generate(&snap, yaml, &load("ROADMAP.md"), &tests, false).unwrap_or(Value::Null);
    assert_eq!(feature(&doc, "Newer")["issues"], json!([798]));
}
