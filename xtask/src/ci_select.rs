//! Which tests and builds a pull request needs, decided from the files it changes.
//!
//! Runs of `main`, the merge queue and manual runs always need everything, and so
//! does every path this module does not recognise. A pull request runs the test
//! packages that depend on what it changed, and inside `ui-egui` only the story
//! modules of the source files listed in [`STORY_MAP`].
//!
//! # Rules
//! - The answer depends only on the changed paths, the workspace dependency graph,
//!   the pull request labels and whether a story baseline exists.
//! - When in doubt, run everything.
//!
//! # Dependencies
//! - .github/workflows/ci.yml
//!
//! # Do not
//! - Add a source file to [`STORY_MAP`] unless its feature is exercised by the listed
//!   story modules alone.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const UI: &str = "pcbcraft-ui-egui";
const WEB: &str = "pcbcraft-web";

/// Crates whose change runs everything: the shared document and geometry types, the
/// clock, and the text catalog with its string gates.
const CORE: [&str; 4] = [
    "pcbcraft-doc",
    "pcbcraft-geom",
    "pcbcraft-clock",
    "pcbcraft-text",
];

/// Packages every run tests: they read the source of other crates and the repository.
const ALWAYS: [&str; 2] = ["pcbcraft-text", "xtask"];

/// Repository paths the shot harness tests read (`shots::docs` in `pcbcraft-ui-egui`).
pub const GUIDE_TEST_PREFIXES: [&str; 2] = ["docs/guide/", "docs/shots/"];

/// Crates outside the app workspace; `cargo xtask test` runs them with `datasheet_spike`.
pub const STANDALONE_TEST_PACKAGES: [&str; 1] = ["datasheet-spike"];

/// Story modules every run with stories includes: the frame of the app and the walks
/// over every screen. The control coverage gate reads the walk of `audit`.
pub const SMOKE: [&str; 4] = ["a11y_gate", "audit", "i18n", "shell"];

/// Story modules that the check of the real configuration folders runs.
pub const CONFIG_PROOF_COVERS: [&str; 8] = [
    "board3d",
    "datasheet",
    "files_home",
    "library",
    "library_dock",
    "online",
    "settings",
    "tours_progress",
];

const LIBRARY: &[&str] = &[
    "connector_series",
    "datasheet",
    "digikey",
    "inventree",
    "library",
    "library_browser",
    "library_datasheet",
    "library_dock",
    "library_drop",
    "library_online_update",
    "library_part_3d",
    "library_real_part",
    "library_sources",
    "library_workspace",
    "machine_library",
    "online",
    "pads",
    "part_listing",
    "passive_cards",
    "pin_map",
    "samtec_cards",
    "samtec_manufacturer",
    "samtec_partnumber",
    "schematic_add",
    "sourcing",
    "web_library",
    "webfs",
];
const SOURCING: &[&str] = &[
    "bom_flavours",
    "digikey",
    "inventree",
    "library_sources",
    "online",
    "sourcing",
    "web_library",
];
const EXPORT: &[&str] = &[
    "bom_flavours",
    "builds",
    "drill_table",
    "export",
    "export_packages",
    "sourcing",
];
const RULES: &[&str] = &[
    "acute_corner_drc",
    "checks",
    "findings_counts",
    "impedance_target",
    "net_class_si",
    "pairs",
    "rules",
    "rules_dialog",
];
const ANALYZE: &[&str] = &[
    "analyze",
    "impedance_target",
    "net_class_si",
    "probes",
    "sim",
];
const ANALYZE_RULES: &[&str] = &[
    "analyze",
    "board",
    "checks",
    "impedance_target",
    "import_dialog",
    "layout",
    "net_class_si",
    "nets",
    "pours",
    "probes",
    "rules",
    "settings",
    "sim",
    "workbench",
];
const VIAS: &[&str] = &[
    "copper_layers",
    "layer_shape",
    "layers",
    "via_backdrill",
    "via_covering",
    "vias",
];

/// `ui-egui/src` files (or folders, ending in `/`) and the story modules that cover
/// them. A file that is not listed runs every story.
pub const STORY_MAP: &[(&str, &[&str])] = &[
    ("analyze/net_classes.rs", ANALYZE_RULES),
    ("analyze/rules.rs", ANALYZE_RULES),
    ("analyze/", ANALYZE),
    (
        "assistant/",
        &[
            "assistant",
            "assistant_agents",
            "assistant_browser",
            "collab",
        ],
    ),
    (
        "board3d.rs",
        &[
            "board3d",
            "board_side",
            "hide_board",
            "layers",
            "library_part_3d",
            "view_side",
        ],
    ),
    (
        "board3d/",
        &[
            "board3d",
            "board_side",
            "hide_board",
            "layers",
            "library_part_3d",
            "view_side",
        ],
    ),
    ("bom_export.rs", EXPORT),
    (
        "cutout_edit.rs",
        &["board_shape", "cutout_holes", "cutout_shapes"],
    ),
    ("datasheet/", &["datasheet", "images", "library_datasheet"]),
    ("datasheet_reader.rs", &["datasheet", "library_datasheet"]),
    ("distributors.rs", SOURCING),
    ("drill_table.rs", EXPORT),
    (
        "fiber_laser_ui.rs",
        &["export", "export_packages", "fiber_laser"],
    ),
    (
        "files_home.rs",
        &[
            "artifacts",
            "files_home",
            "files_shape",
            "showcase",
            "tree_rows",
        ],
    ),
    (
        "files_home/",
        &[
            "artifacts",
            "files_home",
            "files_shape",
            "showcase",
            "tree_rows",
        ],
    ),
    ("footprint_wizard.rs", LIBRARY),
    ("impedance_panel.rs", ANALYZE),
    ("library.rs", LIBRARY),
    ("library_builtin.rs", LIBRARY),
    ("library_collection_file.rs", LIBRARY),
    ("library_dock.rs", LIBRARY),
    ("library_dock_passive.rs", LIBRARY),
    ("library_dock_series.rs", LIBRARY),
    ("library_drop.rs", LIBRARY),
    ("library_online.rs", LIBRARY),
    ("library_online_update.rs", LIBRARY),
    ("library_quality.rs", LIBRARY),
    ("library_rank.rs", LIBRARY),
    ("library_workspace/", LIBRARY),
    ("mcu_pin_table.rs", LIBRARY),
    ("minimap.rs", &["minimap"]),
    ("plugins_panel.rs", &["plugins_panel"]),
    ("pour_panel.rs", &["checks", "pours"]),
    (
        "preferences/",
        &["keymap", "modifiers", "preferences", "settings"],
    ),
    ("probe_tool.rs", ANALYZE),
    ("rule_profiles.rs", RULES),
    ("rules_dialog.rs", RULES),
    ("rules_fab.rs", RULES),
    ("sourcing_panel.rs", SOURCING),
    ("tour/", &["tours", "tours_progress", "tours_replay"]),
    ("via_backdrill.rs", VIAS),
    ("via_covering.rs", VIAS),
    ("via_span.rs", VIAS),
    ("via_tool.rs", VIAS),
];

/// The story modules a run needs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stories {
    #[default]
    All,
    None,
    Some(BTreeSet<String>),
}

/// What one run tests and builds. The jobs read it from `PCB_CI_PLAN`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// Everything, as on `main`. The other fields then say the same.
    pub full: bool,
    /// Why, in one line, for the job log.
    pub reason: String,
    /// Test packages of a run that is not full.
    pub packages: BTreeSet<String>,
    pub stories: Stories,
    /// Whether the wasm jobs run.
    pub wasm: bool,
    /// A change touched [`GUIDE_TEST_PREFIXES`].
    #[serde(default)]
    pub guide: bool,
}

impl Plan {
    pub fn full(reason: &str) -> Self {
        Self {
            full: true,
            reason: reason.to_owned(),
            packages: BTreeSet::new(),
            stories: Stories::All,
            wasm: true,
            guide: true,
        }
    }

    /// Drops [`STANDALONE_TEST_PACKAGES`]: nextest only builds workspace members.
    pub fn strip_standalone_packages(&mut self) {
        self.packages
            .retain(|name| !STANDALONE_TEST_PACKAGES.contains(&name.as_str()));
    }

    /// Whether the unit job runs the `pcbcraft-ui-egui` shot harness, including
    /// `shots::docs` on guide paths.
    pub fn runs_shots_harness(&self) -> bool {
        self.full || self.guide || self.packages.contains(UI)
    }

    /// E2E jobs to split the stories over. `main` has one runner for them.
    pub fn shards(&self, pull_request: bool) -> Vec<u8> {
        if pull_request && self.stories == Stories::All {
            vec![1, 2]
        } else {
            vec![1]
        }
    }
}

/// The workspace: each package's folder and the workspace packages it depends on.
#[derive(Debug, Default)]
pub struct Graph {
    /// Folder relative to the repository root, without a trailing slash, to package.
    folders: BTreeMap<String, String>,
    deps: BTreeMap<String, BTreeSet<String>>,
}

impl Graph {
    pub fn add(&mut self, folder: &str, name: &str, deps: &[&str]) {
        self.folders.insert(folder.to_owned(), name.to_owned());
        self.deps.insert(
            name.to_owned(),
            deps.iter().map(|d| (*d).to_owned()).collect(),
        );
    }

    /// Reads `cargo metadata --no-deps --format-version 1`. Dev and build dependencies
    /// count.
    pub fn from_metadata(json: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("cargo metadata: {e}"))?;
        let root = value["workspace_root"]
            .as_str()
            .ok_or("cargo metadata: no workspace_root")?;
        let packages = value["packages"]
            .as_array()
            .ok_or("cargo metadata: no packages")?;
        let names: BTreeSet<&str> = packages.iter().filter_map(|p| p["name"].as_str()).collect();
        let mut graph = Self::default();
        for package in packages {
            let name = package["name"]
                .as_str()
                .ok_or("cargo metadata: a package without a name")?;
            if STANDALONE_TEST_PACKAGES.contains(&name) {
                continue;
            }
            let folder = package["manifest_path"]
                .as_str()
                .and_then(|p| p.strip_prefix(root))
                .and_then(|p| p.strip_suffix("Cargo.toml"))
                .ok_or_else(|| format!("cargo metadata: no folder for {name}"))?
                .trim_matches(['/', '\\'])
                .replace('\\', "/");
            let deps: Vec<&str> = package["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| d["name"].as_str())
                .filter(|d| names.contains(d) && *d != name)
                .collect();
            graph.add(&folder, name, &deps);
        }
        Ok(graph)
    }

    fn owner<'a>(&'a self, path: &'a str) -> Option<(&'a str, &'a str)> {
        self.folders
            .iter()
            .filter_map(|(folder, name)| {
                let rest = path.strip_prefix(folder.as_str())?.strip_prefix('/')?;
                Some((folder.len(), name.as_str(), rest))
            })
            .max_by_key(|(len, _, _)| *len)
            .map(|(_, name, rest)| (name, rest))
    }

    /// The package and every package that depends on it, directly or not.
    fn dependents(&self, name: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::from([name.to_owned()]);
        loop {
            let next: Vec<String> = self
                .deps
                .iter()
                .filter(|(n, deps)| !found.contains(*n) && !deps.is_disjoint(&found))
                .map(|(n, _)| n.clone())
                .collect();
            if next.is_empty() {
                return found;
            }
            found.extend(next);
        }
    }
}

/// Paths of the standalone datasheet spike harness under `examples/`.
fn is_datasheet_spike_path(path: &str) -> bool {
    path == "examples/datasheet-spike" || path.starts_with("examples/datasheet-spike/")
}

/// True when a path is under [`GUIDE_TEST_PREFIXES`].
pub fn is_guide_tested(path: &str) -> bool {
    GUIDE_TEST_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

/// Paths that are documentation only for selection: they do not by themselves select
/// tests, apart from guide and shot paths, which set [`Plan::guide`]. Some tests
/// still read other documents at runtime.
fn is_documentation(path: &str) -> bool {
    if is_guide_tested(path) {
        return false;
    }
    path.ends_with(".md")
        || path.starts_with("docs/")
        || path.starts_with(".github/ISSUE_TEMPLATE/")
        || matches!(path, "LICENSE-APACHE" | "LICENSE-MIT" | "NOTICE")
}

/// The story modules of one changed file under `ui-egui`, or `None` for every story.
fn ui_stories(rest: &str, modules: &BTreeSet<String>) -> Option<BTreeSet<String>> {
    let source = rest.strip_prefix("src/")?;
    if let Some(file) = source.strip_prefix("e2e/") {
        let module = file.strip_suffix(".rs")?;
        // Shared helpers, the module list and the gate itself reach every story.
        if matches!(module, "mod" | "support" | "audit") || !modules.contains(module) {
            return None;
        }
        return Some(BTreeSet::from([module.to_owned()]));
    }
    STORY_MAP
        .iter()
        .find(|(entry, _)| {
            if entry.ends_with('/') {
                source.starts_with(entry)
            } else {
                source == *entry
            }
        })
        .map(|(_, stories)| stories.iter().map(|s| (*s).to_owned()).collect())
}

/// The plan of a pull request that changes `changed`. `modules` are the story modules
/// that exist. `baseline` is `None` without a list of the controls touched on `main`,
/// which the control coverage gate needs when only some stories run; otherwise it is
/// the paths that changed since the commit that list was made from.
pub fn select(
    changed: &[String],
    graph: &Graph,
    modules: &BTreeSet<String>,
    baseline: Option<&[String]>,
) -> Plan {
    let mut packages: BTreeSet<String> = ALWAYS.iter().map(|p| (*p).to_owned()).collect();
    let mut every_story = false;
    let mut stories = BTreeSet::new();
    let mut wasm = false;
    let mut guide = false;
    let shipped_in_web: BTreeSet<String> = {
        // Everything the web app is built from: the packages whose dependents reach it.
        graph
            .deps
            .keys()
            .filter(|name| graph.dependents(name).contains(WEB))
            .cloned()
            .collect()
    };
    for path in changed
        .iter()
        .filter(|p| !p.is_empty() && !is_documentation(p))
    {
        // The website: its data is read by xtask tests, and the Site job builds it.
        if path.starts_with("site/") {
            continue;
        }
        if is_guide_tested(path) {
            guide = true;
            continue;
        }
        // Standalone crate under examples/: `cargo xtask test` runs it with `datasheet_spike`.
        if is_datasheet_spike_path(path) {
            continue;
        }
        let Some((package, rest)) = graph.owner(path) else {
            return Plan::full(&format!("{path} belongs to no package"));
        };
        if rest == "Cargo.toml" || package.starts_with("xtask") || CORE.contains(&package) {
            return Plan::full(&format!("{path} can affect every test"));
        }
        // An integration test file changes only its own package's tests.
        if rest.starts_with("tests/") && rest.ends_with(".rs") {
            packages.insert(package.to_owned());
            continue;
        }
        if package == UI {
            // Stories are test code: they change no build and no other package.
            let test_only = rest.starts_with("src/e2e/");
            match ui_stories(rest, modules) {
                Some(found) => stories.extend(found),
                None => every_story = true,
            }
            if test_only {
                packages.insert(package.to_owned());
                continue;
            }
        }
        let reached = graph.dependents(package);
        every_story |= package != UI && reached.contains(UI);
        wasm |= shipped_in_web.contains(package) || package == WEB;
        packages.extend(reached);
    }
    // A story changed since the list of touched controls was made may be the only one
    // that touches a control the list does not have yet.
    if !stories.is_empty() {
        for path in baseline.into_iter().flatten() {
            if let Some((UI, rest)) = graph.owner(path)
                && rest.starts_with("src/e2e/")
                && let Some(found) = ui_stories(rest, modules)
            {
                stories.extend(found);
            }
        }
    }
    let stories = if every_story || (!stories.is_empty() && baseline.is_none()) {
        packages.insert(UI.to_owned());
        Stories::All
    } else if stories.is_empty() {
        Stories::None
    } else {
        packages.insert(UI.to_owned());
        stories.extend(SMOKE.iter().map(|s| (*s).to_owned()));
        Stories::Some(stories)
    };
    let mut plan = Plan {
        full: false,
        reason: "selected from the changed files".to_owned(),
        packages,
        stories,
        wasm,
        guide,
    };
    plan.strip_standalone_packages();
    plan
}

/// The story module files of a checkout.
pub fn story_modules(root: &std::path::Path) -> Result<BTreeSet<String>, String> {
    let folder = root.join("crates/ui-egui/src/e2e");
    let entries = std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            e.file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".rs"))
                .map(str::to_owned)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn graph() -> Graph {
        let mut g = Graph::default();
        g.add("crates/doc", "pcbcraft-doc", &[]);
        g.add("crates/text", "pcbcraft-text", &[]);
        g.add("crates/io", "pcbcraft-io", &["pcbcraft-doc"]);
        g.add("crates/engine", "pcbcraft-engine", &["pcbcraft-io"]);
        g.add("crates/portal", "pcbcraft-portal", &[]);
        g.add("crates/ui-egui", UI, &["pcbcraft-engine", "pcbcraft-text"]);
        g.add("apps/pcbcraft-web", WEB, &[UI]);
        g.add("apps/pcbcraft-cli", "pcbcraft-cli", &["pcbcraft-engine"]);
        g.add("xtask", "xtask", &["pcbcraft-text"]);
        g
    }

    fn plan(paths: &[&str], baseline: bool) -> Plan {
        let changed: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
        let modules = ["minimap", "nets", "support", "shell"]
            .iter()
            .map(|m| (*m).to_owned())
            .collect();
        let since: &[String] = &[];
        select(&changed, &graph(), &modules, baseline.then_some(since))
    }

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|m| (*m).to_owned()).collect()
    }

    #[test]
    fn shared_files_and_unknown_paths_run_everything() {
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            ".github/workflows/ci.yml",
            ".config/nextest.toml",
            "xtask/src/lib.rs",
            "xtask/src/main.rs",
            "xtask/data/src/main.rs",
            "crates/doc/src/lib.rs",
            "crates/text/strings/en.json",
            "crates/portal/Cargo.toml",
            "examples/showcase.pcbcraft",
            "e2e-exemptions.txt",
            "something/new",
        ] {
            assert!(
                plan(&["crates/portal/src/lib.rs", path], true).full,
                "{path}"
            );
        }
    }

    #[test]
    fn a_stale_ci_plan_json_drops_standalone_packages() -> Result<(), String> {
        let json = r#"{"full":false,"reason":"stale","packages":["datasheet-spike","pcbcraft-io","xtask"],"stories":"none","wasm":false}"#;
        let mut plan: Plan = serde_json::from_str(json).map_err(|e| e.to_string())?;
        plan.strip_standalone_packages();
        assert!(!plan.packages.contains("datasheet-spike"));
        assert_eq!(plan.packages, names(&["pcbcraft-io", "xtask"]));
        Ok(())
    }

    #[test]
    fn standalone_crates_are_omitted_from_the_metadata_graph() -> Result<(), String> {
        let json = r#"{
            "workspace_root":"/repo/",
            "packages":[
                {"name":"datasheet-spike","manifest_path":"/repo/examples/datasheet-spike/Cargo.toml","dependencies":[{"name":"pcbcraft-datasheet"}]},
                {"name":"pcbcraft-datasheet","manifest_path":"/repo/crates/datasheet/Cargo.toml","dependencies":[]},
                {"name":"pcbcraft-text","manifest_path":"/repo/crates/text/Cargo.toml","dependencies":[]},
                {"name":"xtask","manifest_path":"/repo/xtask/Cargo.toml","dependencies":[]}
            ]
        }"#;
        let changed = vec!["crates/datasheet/src/lib.rs".to_owned()];
        let p = select(
            &changed,
            &Graph::from_metadata(json)?,
            &BTreeSet::new(),
            None,
        );
        assert!(!p.packages.contains("datasheet-spike"));
        assert!(p.packages.contains("pcbcraft-datasheet"));
        Ok(())
    }

    #[test]
    fn the_datasheet_spike_harness_is_outside_workspace_selection() {
        let mut g = graph();
        g.add("examples/datasheet-spike", "datasheet-spike", &[]);
        let changed = vec!["examples/datasheet-spike/tests/spike_acceptance.rs".to_owned()];
        let modules = BTreeSet::new();
        let p = select(&changed, &g, &modules, None);
        assert!(!p.full);
        assert!(!p.packages.contains("datasheet-spike"));
        assert_eq!(p.packages, names(&["pcbcraft-text", "xtask"]));
        let mixed = vec![
            "crates/portal/src/lib.rs".to_owned(),
            "examples/datasheet-spike/src/report.rs".to_owned(),
        ];
        let p = select(&mixed, &g, &modules, None);
        assert!(!p.packages.contains("datasheet-spike"));
        assert!(p.packages.contains("pcbcraft-portal"));
    }

    #[test]
    fn a_leaf_crate_runs_its_tests_and_no_story() {
        let p = plan(&["crates/portal/src/lib.rs"], true);
        assert_eq!(
            p.packages,
            names(&["pcbcraft-portal", "pcbcraft-text", "xtask"])
        );
        assert_eq!(
            (p.full, p.stories, p.wasm, p.guide),
            (false, Stories::None, false, false)
        );
    }

    #[test]
    fn a_crate_under_the_app_runs_its_dependents_and_every_story() {
        let p = plan(&["crates/engine/src/lib.rs"], true);
        assert_eq!(
            p.packages,
            names(&[
                "pcbcraft-cli",
                "pcbcraft-engine",
                "pcbcraft-text",
                UI,
                WEB,
                "xtask"
            ])
        );
        assert_eq!((p.stories, p.wasm), (Stories::All, true));
    }

    #[test]
    fn analyze_rules_pages_run_rules_pours_and_nets_stories() -> Result<(), String> {
        for path in [
            "crates/ui-egui/src/analyze/net_classes.rs",
            "crates/ui-egui/src/analyze/rules.rs",
        ] {
            let p = plan(&[path], true);
            let Stories::Some(modules) = p.stories else {
                return Err(format!("{path}: expected a partial story set"));
            };
            for need in ["rules", "pours", "nets"] {
                assert!(
                    modules.contains(need),
                    "{path}: missing story module {need}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn a_mapped_ui_file_runs_its_story_modules_and_the_smoke_set() {
        let p = plan(&["crates/ui-egui/src/minimap.rs"], true);
        assert_eq!(
            p.stories,
            Stories::Some(names(&["a11y_gate", "audit", "i18n", "minimap", "shell"]))
        );
        assert!(p.wasm);
        assert!(!p.packages.contains("pcbcraft-engine"));
        assert!(p.runs_shots_harness());
    }

    #[test]
    fn a_ui_or_engine_change_runs_the_shot_harness_without_guide_paths() {
        for path in ["crates/ui-egui/src/minimap.rs", "crates/engine/src/lib.rs"] {
            let p = plan(&[path], true);
            assert!(!p.guide, "{path}");
            assert!(p.runs_shots_harness(), "{path}");
        }
    }

    #[test]
    fn an_unmapped_ui_file_and_the_story_helpers_run_every_story() {
        for path in [
            "crates/ui-egui/src/lib.rs",
            "crates/ui-egui/src/canvas/sheet.rs",
            "crates/ui-egui/src/e2e/support.rs",
            "crates/ui-egui/src/e2e/mod.rs",
            "crates/ui-egui/src/e2e/fixtures/a.json",
            "crates/ui-egui/tooltip-exemptions.txt",
        ] {
            let p = plan(&["crates/ui-egui/src/minimap.rs", path], true);
            assert_eq!(p.stories, Stories::All, "{path}");
        }
    }

    #[test]
    fn a_changed_story_file_runs_that_module_and_builds_no_wasm() {
        let p = plan(&["crates/ui-egui/src/e2e/nets.rs"], true);
        assert_eq!(
            p.stories,
            Stories::Some(names(&["a11y_gate", "audit", "i18n", "nets", "shell"]))
        );
        assert!(!p.wasm);
    }

    #[test]
    fn without_a_baseline_the_coverage_gate_needs_every_story() {
        assert_eq!(
            plan(&["crates/ui-egui/src/minimap.rs"], false).stories,
            Stories::All
        );
    }

    #[test]
    fn stories_changed_since_the_baseline_run_too() {
        let changed = vec!["crates/ui-egui/src/minimap.rs".to_owned()];
        let since = vec![
            "crates/ui-egui/src/e2e/nets.rs".to_owned(),
            "crates/ui-egui/src/lib.rs".to_owned(),
        ];
        let modules = names(&["minimap", "nets"]);
        assert_eq!(
            select(&changed, &graph(), &modules, Some(&since)).stories,
            Stories::Some(names(&[
                "a11y_gate",
                "audit",
                "i18n",
                "minimap",
                "nets",
                "shell"
            ]))
        );
    }

    #[test]
    fn documentation_site_and_integration_tests_stay_small() {
        let p = plan(
            &["docs/ci.md", "site/src/a.ts", "crates/io/tests/a.rs"],
            true,
        );
        assert_eq!(
            p.packages,
            names(&["pcbcraft-io", "pcbcraft-text", "xtask"])
        );
        assert!(!p.runs_shots_harness());
        assert_eq!((p.stories, p.wasm, p.guide), (Stories::None, false, false));
    }

    #[test]
    fn a_guide_or_scene_change_runs_the_guide_test_without_every_story() {
        for path in [
            "docs/guide/en/start/x.md",
            "docs/shots/guide.scenes",
            "docs/shots/catalog.toml",
        ] {
            let p = plan(&[path], true);
            assert!(p.guide, "{path}");
            assert!(p.runs_shots_harness(), "{path}");
            assert_eq!(
                (p.full, p.stories, p.packages.contains(UI)),
                (false, Stories::None, false)
            );
        }
    }

    #[test]
    fn only_a_pull_request_that_runs_every_story_is_split() {
        assert_eq!(Plan::full("x").shards(true), [1, 2]);
        assert_eq!(Plan::full("x").shards(false), [1]);
        assert_eq!(plan(&["crates/portal/src/lib.rs"], true).shards(true), [1]);
    }

    #[test]
    fn metadata_gives_folders_and_workspace_dependencies() -> Result<(), String> {
        let json = r#"{"workspace_root":"/w","packages":[
            {"name":"a","manifest_path":"/w/crates/a/Cargo.toml","dependencies":[{"name":"serde"}]},
            {"name":"b","manifest_path":"/w/crates/b/Cargo.toml","dependencies":[{"name":"a","kind":"dev"}]}]}"#;
        let g = Graph::from_metadata(json)?;
        assert_eq!(g.owner("crates/a/src/lib.rs"), Some(("a", "src/lib.rs")));
        assert_eq!(g.dependents("a"), names(&["a", "b"]));
        Ok(())
    }

    #[test]
    fn ci_select_inventree_covered_for_library_and_sourcing_paths() {
        assert!(LIBRARY.contains(&"inventree"));
        assert!(SOURCING.contains(&"inventree"));
    }

    fn stories_contain_inventree(p: &Plan, path: &str) -> Result<(), String> {
        let Stories::Some(modules) = &p.stories else {
            return Err(format!("{path}: expected a partial story set"));
        };
        assert!(
            modules.contains("inventree"),
            "{path}: inventree story module not selected"
        );
        Ok(())
    }

    #[test]
    fn changing_only_distributors_rs_selects_inventree_stories() -> Result<(), String> {
        stories_contain_inventree(
            &plan(&["crates/ui-egui/src/distributors.rs"], true),
            "distributors.rs",
        )
    }

    #[test]
    fn changing_only_library_dock_rs_selects_inventree_stories() -> Result<(), String> {
        stories_contain_inventree(
            &plan(&["crates/ui-egui/src/library_dock.rs"], true),
            "library_dock.rs",
        )
    }

    #[test]
    fn the_story_map_names_files_and_modules_that_exist() -> Result<(), String> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let modules = story_modules(&root)?;
        let source = root.join("crates/ui-egui/src");
        for (entry, stories) in STORY_MAP {
            assert!(source.join(entry).exists(), "no such source: {entry}");
            for story in *stories {
                assert!(modules.contains(*story), "{entry}: no story module {story}");
            }
        }
        for module in SMOKE.iter().chain(&CONFIG_PROOF_COVERS) {
            assert!(modules.contains(*module), "no story module {module}");
        }
        Ok(())
    }
}
