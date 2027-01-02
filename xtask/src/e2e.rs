//! The e2e gate (issue #393): compare the controls the app paints with the
//! controls the `a_newcomer_*` stories touch.
//!
//! The UI crate writes two plain-text logs (see
//! `crates/ui-egui/src/e2e/audit.rs`); this module only reads text, so the
//! rules are unit tested without a window.
//!
//! Walk log lines: `P<TAB>id<TAB>page` painted, `T<TAB>id<TAB>page` painted with no
//! tooltip, `N<TAB>description` painted with no usable id. Repeated `P` or `N`
//! lines for the same id or description count once in the gate report. Touch log lines:
//! one control id each.
//!
//! Exemptions live in `e2e-exemptions.txt` at the repository root, one per
//! line: `kind | id | reason`, kind being `tooltip`, `story` or `name`. An id
//! ending in `*` matches by prefix. Blank lines and lines starting with `#`
//! are ignored. Every entry needs a reason.
use std::collections::BTreeSet;

#[derive(Debug, Default, PartialEq)]
pub struct Exemptions {
    entries: Vec<(String, String)>,
}

impl Exemptions {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut entries = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.splitn(3, '|').map(str::trim).collect();
            let [kind, id, reason] = parts[..] else {
                return Err(format!(
                    "e2e-exemptions.txt line {}: expected `kind | id | reason`",
                    number + 1
                ));
            };
            if !matches!(kind, "tooltip" | "story" | "name") {
                return Err(format!(
                    "e2e-exemptions.txt line {}: kind must be tooltip, story or name",
                    number + 1
                ));
            }
            if id.is_empty() || reason.is_empty() {
                return Err(format!(
                    "e2e-exemptions.txt line {}: id and reason are required",
                    number + 1
                ));
            }
            entries.push((kind.to_owned(), id.to_owned()));
        }
        Ok(Self { entries })
    }

    pub fn skips(&self, kind: &str, id: &str) -> bool {
        self.entries.iter().any(|(k, pattern)| {
            k == kind
                && match pattern.strip_suffix('*') {
                    Some(prefix) => id.starts_with(prefix),
                    None => pattern == id,
                }
        })
    }

    /// Entries that match nothing, so the list can only shrink.
    pub fn stale(&self, seen: &[(&str, &str)]) -> Vec<String> {
        self.entries
            .iter()
            .filter(|(kind, pattern)| {
                !seen.iter().any(|(k, id)| {
                    k == kind
                        && match pattern.strip_suffix('*') {
                            Some(prefix) => id.starts_with(prefix),
                            None => pattern == id,
                        }
                })
            })
            .map(|(kind, pattern)| format!("{kind} | {pattern}"))
            .collect()
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// Painted controls with no tooltip, as `id (page)`.
    pub no_tooltip: Vec<String>,
    /// Painted controls no story pressed or typed into.
    pub no_story: Vec<String>,
    /// Painted widgets with no label or icon id to name them.
    pub no_name: Vec<String>,
    /// Exemption entries that match nothing painted any more.
    pub stale: Vec<String>,
    pub painted: usize,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.no_tooltip.is_empty()
            && self.no_story.is_empty()
            && self.no_name.is_empty()
            && self.stale.is_empty()
    }

    /// One line per offending control, naming its id verbatim.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        out.extend(self.no_tooltip.iter().map(|c| format!("no tooltip: {c}")));
        out.extend(
            self.no_story
                .iter()
                .map(|c| format!("no a_newcomer story: {c}")),
        );
        out.extend(self.no_name.iter().map(|c| format!("no control id: {c}")));
        out.extend(
            self.stale
                .iter()
                .map(|c| format!("stale exemption (remove it): {c}")),
        );
        out
    }
}

pub fn diff(walk: &str, touched: &str, exempt: &Exemptions) -> Report {
    let touched: BTreeSet<&str> = touched
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let mut report = Report::default();
    let mut seen: Vec<(&str, &str)> = Vec::new();
    let mut painted_ids: BTreeSet<&str> = BTreeSet::new();
    let mut no_name_seen: BTreeSet<&str> = BTreeSet::new();
    for line in walk.lines() {
        let mut cols = line.split('\t');
        match (cols.next(), cols.next(), cols.next()) {
            (Some("P"), Some(id), _) => {
                // An id cut at a fixed length can end in a space; the touch log is trimmed.
                let id = id.trim_end();
                if !painted_ids.insert(id) {
                    continue;
                }
                report.painted += 1;
                seen.push(("story", id));
                if !touched.contains(id) && !exempt.skips("story", id) {
                    report.no_story.push(id.to_owned());
                }
            }
            (Some("T"), Some(id), page) => {
                seen.push(("tooltip", id));
                if !exempt.skips("tooltip", id) {
                    report
                        .no_tooltip
                        .push(format!("{id} (page {})", page.unwrap_or("?")));
                }
            }
            (Some("N"), Some(what), _) => {
                if !no_name_seen.insert(what) {
                    continue;
                }
                seen.push(("name", what));
                if !exempt.skips("name", what) {
                    report.no_name.push(what.to_owned());
                }
            }
            _ => {}
        }
    }
    report.stale = exempt.stale(&seen);
    report
}

/// Every file called `name` under `folder`, one after the other. Each E2E shard
/// uploads its own.
pub fn join_logs(folder: &std::path::Path, name: &str) -> Result<String, String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut paths: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    let mut out = String::new();
    for path in paths {
        if path.is_dir() {
            out.push_str(&join_logs(&path, name)?);
        } else if path.file_name().is_some_and(|n| n == name) {
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            out.push_str(&text);
            if !out.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALK: &str =
        "P\tbutton:Save\nP\tbutton:Route\nT\tbutton:Route\tpcb\nN\tsmall on pcb at 4,9\n";

    #[test]
    fn shard_logs_are_joined() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        for (shard, text) in [("e2e-shard-1", "a"), ("e2e-shard-2", "b\n")] {
            let folder = dir.path().join(shard);
            std::fs::create_dir(&folder).map_err(|e| e.to_string())?;
            std::fs::write(folder.join("touched.log"), text).map_err(|e| e.to_string())?;
        }
        assert_eq!(join_logs(dir.path(), "touched.log")?, "a\nb\n");
        Ok(())
    }

    #[test]
    fn missing_tooltip_lists_control_id() {
        let report = diff(WALK, "button:Save\nbutton:Route\n", &Exemptions::default());
        assert_eq!(report.no_tooltip, vec!["button:Route (page pcb)"]);
        assert!(report.lines().iter().any(|l| l.contains("button:Route")));
    }

    #[test]
    fn missing_story_lists_control_id() {
        let report = diff(WALK, "button:Save\n", &Exemptions::default());
        assert_eq!(report.no_story, vec!["button:Route"]);
        assert!(
            report
                .lines()
                .iter()
                .any(|l| l == "no a_newcomer story: button:Route")
        );
    }

    #[test]
    fn exemption_file_skips_listed_control_ids() -> Result<(), String> {
        let exempt = Exemptions::parse(
            "# gaps tracked in the issue\nstory | button:Route | no story yet\ntooltip | button:R* | prefix\nname | small on pcb* | icon\n",
        )?;
        let report = diff(WALK, "button:Save\n", &exempt);
        assert!(report.is_clean(), "{:?}", report.lines());
        Ok(())
    }

    #[test]
    fn exemption_without_reason_is_rejected_and_stale_entries_reported() -> Result<(), String> {
        assert!(Exemptions::parse("story | button:Route |").is_err());
        let exempt = Exemptions::parse("story | button:Gone | was removed")?;
        let report = diff("P\tbutton:Save\n", "button:Save\n", &exempt);
        assert_eq!(report.stale, vec!["story | button:Gone"]);
        Ok(())
    }

    #[test]
    fn a_control_id_on_several_p_lines_counts_painted_once() {
        let walk = "P\tbutton:Save\tschematic\nP\tbutton:Save\tschematic\n";
        let report = diff(walk, "button:Save\n", &Exemptions::default());
        assert_eq!(report.painted, 1);
        assert!(report.no_story.is_empty());
    }

    #[test]
    fn a_missing_story_is_reported_once_per_control_id() {
        let walk = "P\tbutton:Route\tpcb\nP\tbutton:Route\tschematic\n";
        let report = diff(walk, "button:Save\n", &Exemptions::default());
        assert_eq!(report.painted, 1);
        assert_eq!(report.no_story, vec!["button:Route"]);
    }

    #[test]
    fn an_unnamed_widget_with_same_description_on_several_n_lines_is_reported_once() {
        let walk = "N\tsmall on pcb at 4,9\nN\tsmall on pcb at 4,9\n";
        let report = diff(walk, "", &Exemptions::default());
        assert_eq!(report.no_name, vec!["small on pcb at 4,9"]);
    }

    #[test]
    fn repeated_p_and_n_lines_match_count_and_both_report_lists() {
        let walk = concat!(
            "P\tbutton:Save\tschematic\n",
            "P\tbutton:Save\tschematic_rest\n",
            "P\tbutton:Route\tpcb\n",
            "P\tbutton:Route\tpcb\n",
            "N\tglyph at 1,2\n",
            "N\tglyph at 1,2\n",
        );
        let report = diff(walk, "button:Save\n", &Exemptions::default());
        assert_eq!(report.painted, 2);
        assert_eq!(report.no_story, vec!["button:Route"]);
        assert_eq!(report.no_name, vec!["glyph at 1,2"]);
    }

    #[test]
    fn repository_e2e_exemptions_lists_no_gaps() -> Result<(), String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../e2e-exemptions.txt");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let file = Exemptions::parse(&text)?;
        assert!(
            file.stale(&[]).is_empty(),
            "e2e-exemptions.txt must hold only comments"
        );
        Ok(())
    }
}
