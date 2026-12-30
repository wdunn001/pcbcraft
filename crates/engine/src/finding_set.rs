//! Engine-side [`FindingSet`] and fabrication export finding counts.

use crate::Session;
use pcbcraft_doc::Project;
use pcbcraft_library::FindingSeverity;
use pcbcraft_rules::SeverityFilter;
use pcbcraft_rules::{Airwire, FindingSet};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Errors, warnings and distinct nets still open, shown before fabrication export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FabricationFindingCounts {
    /// Board and library findings at error severity.
    pub errors: usize,
    /// Board and library findings at warning severity.
    pub warnings: usize,
    /// Distinct nets that still have an airwire.
    pub unrouted_nets: usize,
}

impl FabricationFindingCounts {
    /// True when the person must choose to export or go back.
    pub fn needs_confirm(self) -> bool {
        self.errors > 0 || self.unrouted_nets > 0
    }

    /// JSON object for command and MCP export results.
    pub fn as_json(self) -> Value {
        json!({
            "errors": self.errors,
            "warnings": self.warnings,
            "unrouted_nets": self.unrouted_nets,
        })
    }
}

/// Counts for fabrication export from board checks and library findings.
pub fn fabrication_finding_counts(
    project: &Project,
    drc: &[Value],
    airwires: &[Airwire],
) -> FabricationFindingCounts {
    let checks = json!({
        "erc": pcbcraft_rules::erc(project),
        "drc": drc,
        "airwires": airwires,
    });
    let mut library = Vec::new();
    for def in &project.library.footprints {
        let findings = pcbcraft_library::check_footprint(def);
        if findings.is_empty() {
            continue;
        }
        library.push((def.name.clone(), findings));
    }
    let refs: Vec<(&str, &[pcbcraft_library::FootprintFinding])> = library
        .iter()
        .map(|(name, rows)| (name.as_str(), rows.as_slice()))
        .collect();
    let set = FindingSet::build(&checks, &refs);
    let counts = set.counts();
    let mut nets = BTreeSet::new();
    for wire in airwires {
        nets.insert(wire.net);
    }
    FabricationFindingCounts {
        errors: counts.errors,
        warnings: counts.warnings,
        unrouted_nets: nets.len(),
    }
}

/// Merges `finding_counts` into an export command result.
pub fn attach_finding_counts(project: &Project, mut body: Value) -> Value {
    let ran = Session::compute_board_checks(project);
    let counts = fabrication_finding_counts(project, &ran.findings, &ran.airwires);
    if let Some(map) = body.as_object_mut() {
        map.insert("finding_counts".into(), counts.as_json());
    }
    body
}

impl Session {
    /// Findings of the open design: wiring and board checks plus every project
    /// library footprint check, sorted for display.
    ///
    /// # Rules
    /// The one place engine and tests derive counts from; UI should mirror this.
    pub fn finding_set(&self) -> FindingSet {
        let checks = self.checks();
        let mut library = Vec::new();
        for def in &self.project.library.footprints {
            let mut findings = pcbcraft_library::check_footprint(def);
            findings.extend(pcbcraft_library::check_footprint_drawing_view(def));
            if findings.is_empty() {
                continue;
            }
            library.push((def.name.clone(), findings));
        }
        let refs: Vec<(&str, &[pcbcraft_library::FootprintFinding])> = library
            .iter()
            .map(|(name, rows)| (name.as_str(), rows.as_slice()))
            .collect();
        FindingSet::build(&checks, &refs)
    }

    /// Errors, warnings and unrouted nets for fabrication export prompts and results.
    pub fn fabrication_finding_counts(&self) -> FabricationFindingCounts {
        let (drc, airwires) = self.board_check_results();
        fabrication_finding_counts(&self.project, &drc, &airwires)
    }
}

#[allow(dead_code)]
fn counts_by_hand(checks: &Value, project: &pcbcraft_doc::Project) -> (usize, usize, usize) {
    let mut c = (0usize, 0usize, 0usize);
    for key in ["erc", "drc"] {
        for f in checks
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match f.get("severity").and_then(Value::as_str) {
                Some("error") => c.0 += 1,
                Some("warning") => c.1 += 1,
                _ => c.2 += 1,
            }
        }
    }
    for def in &project.library.footprints {
        let mut findings = pcbcraft_library::check_footprint(def);
        findings.extend(pcbcraft_library::check_footprint_drawing_view(def));
        for f in findings {
            match f.severity {
                FindingSeverity::Error => c.0 += 1,
                FindingSeverity::Warning => c.1 += 1,
            }
        }
    }
    c
}

/// Every aggregate agrees with the hand count and with each other filter.
#[allow(dead_code)]
pub(crate) fn assert_finding_counts_agree(session: &Session, set: &FindingSet, what: &str) {
    let (e, w, n) = counts_by_hand(&session.checks(), &session.project);
    let all = set.counts();
    assert_eq!(
        (all.errors, all.warnings, all.notes),
        (e, w, n),
        "{what}: set vs hand count"
    );
    assert_eq!(all.strip(), (e, w + n), "{what}: status strip");
    assert_eq!(all.total(), e + w + n, "{what}: badge");
    for filter in [
        SeverityFilter::All,
        SeverityFilter::Errors,
        SeverityFilter::Warnings,
        SeverityFilter::Notes,
    ] {
        let shown = set.visible_counts(filter);
        let listed = set.visible(filter).count();
        assert_eq!(shown.total(), listed, "{what}: {filter:?} list length");
        let want = match filter {
            SeverityFilter::All => (e, w, n),
            SeverityFilter::Errors => (e, 0, 0),
            SeverityFilter::Warnings => (0, w, 0),
            SeverityFilter::Notes => (0, 0, n),
        };
        assert_eq!(
            (shown.errors, shown.warnings, shown.notes),
            want,
            "{what}: {filter:?}"
        );
    }
    let mut last = 0;
    for row in set.visible(SeverityFilter::All) {
        let rank = row.loudness as u8;
        assert!(rank >= last, "{what}: errors sort above warnings");
        last = rank;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use pcbcraft_rules::Loudness;
    use serde_json::json;
    use std::path::PathBuf;

    const FILTERS: [SeverityFilter; 4] = [
        SeverityFilter::All,
        SeverityFilter::Errors,
        SeverityFilter::Warnings,
        SeverityFilter::Notes,
    ];

    fn examples_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples")
    }

    fn example_projects() -> Result<Vec<PathBuf>, String> {
        let dir = examples_dir();
        let mut found: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "pcbcraft"))
            .collect();
        found.sort();
        if found.is_empty() {
            return Err("no example projects found".into());
        }
        Ok(found)
    }

    fn load_session(path: &std::path::Path) -> Result<Session, String> {
        let project = pcbcraft_io::load(path).map_err(|e| e.to_string())?;
        let mut session = Session::default();
        session.replace(project).map_err(|e| e.to_string())?;
        Ok(session)
    }

    #[test]
    fn finding_counts_agree_on_every_example() -> Result<(), String> {
        for path in example_projects()? {
            let mut s = load_session(&path)?;
            let set = s.finding_set();
            assert_finding_counts_agree(&s, &set, &path.display().to_string());
            for filter in FILTERS {
                let _ = set.visible(filter).count();
            }
            let before = set.counts().total();
            let target = ["erc", "drc"].iter().find_map(|key| {
                s.checks()
                    .get(*key)
                    .and_then(Value::as_array)
                    .and_then(|list| {
                        list.iter().find_map(|f| {
                            let ids = f.get("objects")?.as_array()?.clone();
                            let code = f.get("code")?.as_str()?.to_owned();
                            (!ids.is_empty()).then_some((code, ids))
                        })
                    })
            });
            if let Some((code, ids)) = target {
                s.execute("rules.exclude", json!({"code": code, "ids": ids}), None)
                    .map_err(|e| e.to_string())?;
                let after = s.finding_set();
                assert_finding_counts_agree(
                    &s,
                    &after,
                    &format!("{} after hiding {code}", path.display()),
                );
                assert!(
                    after.counts().total() < before,
                    "{}: hiding {code} removes it from every count",
                    path.display()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn artifact_export_returns_the_finding_counts() -> Result<(), String> {
        let path = examples_dir().join("showcase-with-findings.pcbcraft");
        let mut s = load_session(&path)?;
        let dir =
            std::env::temp_dir().join(format!("pcbcraft-artifact-counts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let id = s
            .execute(
                "artifact.add",
                json!({
                    "name": "front copper",
                    "kind": "copper_plot",
                    "path": "pcb-F.Cu.gbr",
                    "layers": ["F.Cu"],
                }),
                None,
            )
            .map_err(|e| e.to_string())?["result"]["id"]
            .as_u64()
            .ok_or("artifact id")?;
        let out = s
            .execute(
                "artifact.export",
                json!({"id": id, "directory": dir.to_string_lossy()}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let counts = out["result"]["finding_counts"]
            .as_object()
            .ok_or("finding_counts object")?;
        assert!(
            counts["errors"].as_u64().is_some_and(|n| n >= 1),
            "the sample carries errors"
        );
        let session_counts = s.fabrication_finding_counts();
        assert_eq!(
            counts["errors"].as_u64().map(|n| n as usize),
            Some(session_counts.errors)
        );
        assert_eq!(
            counts["warnings"].as_u64().map(|n| n as usize),
            Some(session_counts.warnings)
        );
        assert_eq!(
            counts["unrouted_nets"].as_u64().map(|n| n as usize),
            Some(session_counts.unrouted_nets)
        );
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn a_newcomer_sees_the_same_finding_counts_everywhere() -> Result<(), String> {
        let path = examples_dir().join("showcase-with-findings.pcbcraft");
        let s = load_session(&path)?;
        let set = s.finding_set();
        assert_finding_counts_agree(&s, &set, "showcase-with-findings");
        let counts = set.counts();
        assert!(counts.errors >= 1, "the sample carries an error");
        let rows: Vec<_> = set.visible(SeverityFilter::All).collect();
        assert_eq!(rows.len(), counts.total(), "the list has as many rows");
        let first = rows.first().ok_or("the list has rows")?;
        assert_eq!(
            first.loudness,
            Loudness::Error,
            "the list starts with the error"
        );
        Ok(())
    }
}
