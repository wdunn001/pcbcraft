//! Checks that the CI/CD workflows match the documented local commands.
//!
//! # Rules
//! - Every `cargo xtask` invocation in `ci.yml` and `nightly.yml` is named in `docs/ci.md`.
//! - `ci.yml` ends with one aggregating job named `CI result`.
//! - Tagged releases are created with `gh release create --draft`; nightly packages reuse `build-dist.yml`.
//! - `ci/standalone-test-packages.txt` lists the same names as [`crate::ci_select::STANDALONE_TEST_PACKAGES`].
//! - The Changes job enables Rust stages for [`crate::ci_select::GUIDE_TEST_PREFIXES`] the same way selection sets [`crate::ci_select::Plan::guide`].
//! - When CI installs Clippy and `docs/ci.md` mentions it, `rust-toolchain.toml` must list `clippy` in the `components` of its `toolchain` table; comment lines do not count.
//! - `docs/ci.md` must name `site/scripts/reshoot.sh` for the site screenshot flow.
//! - `docs/ci.md` must document `docs/shots/guide.scenes` and `PCBCRAFT_DOC_OUT` for user guide pictures and must not name `guide-shots.json`.
//! - Each `guide/` row in `site/src/assets/screens/MANIFEST.md` must match the PNG size under `site/src/assets/guide/`.
//!
//! # Dependencies
//! - ci/standalone-test-packages.txt
//! - .github/workflows/ci.yml
//! - .github/workflows/nightly.yml
//! - .github/workflows/release.yml
//! - .github/workflows/build-dist.yml
//! - docs/ci.md
//! - rust-toolchain.toml
//!
//! # Do not
//! - Pull in a YAML parser; use the same line-based style as the workflow lint.
use std::collections::BTreeSet;
use std::path::Path;

const GATE_WORKFLOW: &str = ".github/workflows/ci.yml";
const NIGHTLY_WORKFLOW: &str = ".github/workflows/nightly.yml";
const RELEASE_WORKFLOW: &str = ".github/workflows/release.yml";
const DIST_WORKFLOW: &str = ".github/workflows/build-dist.yml";
const CI_DOC: &str = "docs/ci.md";
const LOCAL_TOOLCHAIN: &str = "rust-toolchain.toml";

/// Runs the pipeline contract against the repository root.
pub fn check(root: &Path) -> Result<(), String> {
    for relative in [
        GATE_WORKFLOW,
        NIGHTLY_WORKFLOW,
        RELEASE_WORKFLOW,
        DIST_WORKFLOW,
        CI_DOC,
    ] {
        let path = root.join(relative);
        if !path.is_file() {
            return Err(format!("missing pipeline file: {relative}"));
        }
    }
    let ci_doc = read(root, CI_DOC)?;
    let ci_yml = read(root, GATE_WORKFLOW)?;
    let nightly_yml = read(root, NIGHTLY_WORKFLOW)?;
    let release_yml = read(root, RELEASE_WORKFLOW)?;

    gate_job(&ci_yml)?;
    document_xtask_steps(&ci_doc, &ci_yml, GATE_WORKFLOW)?;
    document_xtask_steps(&ci_doc, &nightly_yml, NIGHTLY_WORKFLOW)?;
    nightly_packages(&nightly_yml)?;
    nightly_screenshots(&nightly_yml)?;
    draft_tag_release(&release_yml)?;
    local_toolchain_lists_clippy(root)?;
    local_toolchain_lists_rustfmt(root)?;
    standalone_test_packages_file(root)?;
    site_screenshot_doc(&ci_doc)?;
    guide_screenshot_doc(&ci_doc)?;
    guide_manifest_image_sizes(root)?;
    guide_test_paths_in_changes(&ci_yml)?;

    println!(
        "ci-contract: gate, nightly packages, screenshots, draft release, site reshoot doc, guide manifest sizes and local toolchain match docs"
    );
    Ok(())
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(relative)).map_err(|error| format!("{relative}: {error}"))
}

const STANDALONE_PACKAGES_FILE: &str = "ci/standalone-test-packages.txt";

/// The standalone harness list must match what CI selection strips from nextest.
fn standalone_test_packages_file(root: &Path) -> Result<(), String> {
    let text = read(root, STANDALONE_PACKAGES_FILE)?;
    let from_file: BTreeSet<String> = text
        .lines()
        .map(|line| line.split('#').next().unwrap_or(line).trim())
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let from_rust: BTreeSet<String> = crate::ci_select::STANDALONE_TEST_PACKAGES
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    if from_file == from_rust {
        Ok(())
    } else {
        Err(format!(
            "{STANDALONE_PACKAGES_FILE} ({from_file:?}) must match ci_select::STANDALONE_TEST_PACKAGES ({from_rust:?})"
        ))
    }
}

/// The workflow must treat guide and shot paths like `Plan::guide`, not as documentation-only.
fn guide_test_paths_in_changes(ci_yml: &str) -> Result<(), String> {
    let needle = "^docs/(guide|shots)/";
    if !ci_yml.contains(needle) {
        let prefixes: Vec<&str> = crate::ci_select::GUIDE_TEST_PREFIXES.to_vec();
        return Err(format!(
            "{GATE_WORKFLOW} must enable Rust stages for paths under {}",
            prefixes.join(" or ")
        ));
    }
    for prefix in crate::ci_select::GUIDE_TEST_PREFIXES {
        let segment = prefix
            .strip_prefix("docs/")
            .and_then(|rest| rest.strip_suffix('/'))
            .ok_or_else(|| format!("unexpected guide prefix: {prefix}"))?;
        if !ci_yml.contains(segment) {
            return Err(format!(
                "{GATE_WORKFLOW} must mention `{segment}` so {prefix} changes run the guide tests"
            ));
        }
    }
    Ok(())
}

fn gate_job(ci_yml: &str) -> Result<(), String> {
    let has_result_id = ci_yml.lines().any(|line| line.trim() == "result:");
    let has_name = ci_yml.contains("name: CI result");
    if has_result_id && has_name {
        Ok(())
    } else {
        Err(format!(
            "{GATE_WORKFLOW} must define job result: with name: CI result (result={has_result_id}, name={has_name})"
        ))
    }
}

fn xtask_commands(text: &str) -> BTreeSet<String> {
    let mut commands = BTreeSet::new();
    for line in text.lines() {
        let mut tail = line;
        while let Some(offset) = tail.find("cargo xtask ") {
            let rest = &tail[offset + "cargo xtask ".len()..];
            if rest.starts_with("changeset require") {
                commands.insert("changeset require".into());
            } else if rest.starts_with("changeset check") {
                commands.insert("changeset check".into());
            } else {
                let name: String = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
                    .collect();
                if !name.is_empty() {
                    commands.insert(name);
                }
            }
            tail = rest;
        }
    }
    commands
}

fn document_xtask_steps(ci_doc: &str, workflow: &str, label: &str) -> Result<(), String> {
    let mut missing = Vec::new();
    for command in xtask_commands(workflow) {
        let needle = format!("cargo xtask {command}");
        if !ci_doc.contains(&needle) {
            missing.push(needle);
        }
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{CI_DOC} must document every xtask step in {label}; missing: {}",
            missing.join(", ")
        ))
    }
}

fn nightly_packages(nightly_yml: &str) -> Result<(), String> {
    if nightly_yml.contains("uses: ./.github/workflows/build-dist.yml") {
        Ok(())
    } else {
        Err(format!(
            "{NIGHTLY_WORKFLOW} must call {DIST_WORKFLOW} for platform packages"
        ))
    }
}

/// The CI doc must describe the headless site reshoot script, not the old xvfb capture flow.
fn site_screenshot_doc(ci_doc: &str) -> Result<(), String> {
    const RESHOOT: &str = "site/scripts/reshoot.sh";
    if ci_doc.contains(RESHOOT) {
        Ok(())
    } else {
        Err(format!(
            "{CI_DOC} must document the site screenshot flow (`{RESHOOT}`)"
        ))
    }
}

const GUIDE_MANIFEST: &str = "site/src/assets/screens/MANIFEST.md";
const GUIDE_ASSETS: &str = "site/src/assets/guide";

/// Each `guide/` row in the screenshot manifest must match the committed guide PNG dimensions.
fn guide_manifest_image_sizes(root: &Path) -> Result<(), String> {
    let text = read(root, GUIDE_MANIFEST)?;
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with("| guide/") {
            continue;
        }
        let cells: Vec<&str> = line
            .split('|')
            .map(str::trim)
            .filter(|cell| !cell.is_empty())
            .collect();
        if cells.len() != 3 {
            return Err(format!("{GUIDE_MANIFEST}: malformed guide row: {line}"));
        }
        let id = cells[0];
        let size = cells[2];
        let Some(name) = id.strip_prefix("guide/") else {
            return Err(format!("{GUIDE_MANIFEST}: expected guide/ prefix on {id}"));
        };
        let path = root.join(GUIDE_ASSETS).join(format!("{name}.png"));
        let (width, height) = png_pixel_size(&path)?;
        let expected = format!("{width} x {height}");
        if size != expected {
            return Err(format!(
                "{GUIDE_MANIFEST}: {id} lists {size}, {} is {expected}",
                path.display()
            ));
        }
    }
    Ok(())
}

fn png_pixel_size(path: &Path) -> Result<(u32, u32), String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || bytes[..8] != SIG[..] {
        return Err(format!("{}: not a PNG", path.display()));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Ok((width, height))
}

/// The CI doc must describe guide pictures through `guide.scenes` and `PCBCRAFT_DOC_OUT`, not the removed crop catalog.
fn guide_screenshot_doc(ci_doc: &str) -> Result<(), String> {
    const SCENES: &str = "docs/shots/guide.scenes";
    const DOC_OUT: &str = "PCBCRAFT_DOC_OUT";
    const OLD: &str = "guide-shots.json";
    if !ci_doc.contains(SCENES) {
        return Err(format!(
            "{CI_DOC} must document user guide pictures (`{SCENES}`)"
        ));
    }
    if !ci_doc.contains(DOC_OUT) {
        return Err(format!(
            "{CI_DOC} must document how guide pictures are built (`{DOC_OUT}`)"
        ));
    }
    if ci_doc.contains(OLD) {
        return Err(format!(
            "{CI_DOC} must not document `{OLD}` as the guide picture flow"
        ));
    }
    Ok(())
}

fn nightly_screenshots(nightly_yml: &str) -> Result<(), String> {
    let captures = nightly_yml.contains("cargo xtask screenshots");
    let uploads =
        nightly_yml.contains("name: screenshots") && nightly_yml.contains("upload-artifact");
    if captures && uploads {
        Ok(())
    } else {
        Err(format!(
            "{NIGHTLY_WORKFLOW} must capture UI screenshots and upload them (capture={captures}, upload={uploads})"
        ))
    }
}

fn active_line(line: &str) -> &str {
    line.split('#').next().unwrap_or(line)
}

fn bracket_depth_delta(fragment: &str) -> i32 {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;
    for ch in fragment.chars() {
        if escape {
            escape = false;
            continue;
        }
        if in_string {
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn tom_table_name(active: &str) -> Option<&str> {
    let s = active.trim();
    if !s.starts_with('[') || !s.ends_with(']') {
        return None;
    }
    let inner = s[1..s.len() - 1].trim();
    let name = if inner.starts_with('[') && inner.ends_with(']') {
        inner[1..inner.len() - 1].trim()
    } else {
        inner
    };
    Some(name)
}

fn line_assigns_components(active: &str) -> Option<&str> {
    let key = "components";
    let bytes = active.as_bytes();
    let mut offset = 0usize;
    while let Some(rel) = active[offset..].find(key) {
        let at = offset + rel;
        let before_ok = at == 0 || !bytes[at - 1].is_ascii_alphanumeric() && bytes[at - 1] != b'_';
        if before_ok {
            let rest = active[at + key.len()..].trim_start();
            if let Some(after_eq) = rest.strip_prefix('=') {
                return Some(after_eq.trim_start());
            }
        }
        offset = at + 1;
    }
    None
}

/// True when a line above every table header assigns the toolchain table or its components.
///
/// Covers `toolchain = { components = [...] }` and `toolchain.components = [...]`.
fn root_line_assigns_toolchain(active: &str) -> bool {
    active
        .split_once('=')
        .is_some_and(|(key, _)| matches!(key.trim(), "toolchain" | "toolchain.components"))
}

/// The text of the `components` array that belongs to the `toolchain` table.
///
/// Arrays under any other table, header or inline, are skipped (issue 3083).
fn toolchain_components_array_text(toolchain: &str) -> Option<String> {
    let mut table: Option<&str> = None;
    let mut collecting = false;
    let mut depth = 0i32;
    let mut buf = String::new();
    for line in toolchain.lines() {
        let active = active_line(line).trim();
        if active.is_empty() {
            continue;
        }
        if let Some(name) = tom_table_name(active) {
            table = Some(name);
            collecting = false;
            continue;
        }
        let in_toolchain = match table {
            Some(name) => name == "toolchain",
            None => collecting || root_line_assigns_toolchain(active),
        };
        if !in_toolchain {
            continue;
        }
        if !collecting {
            let Some(after_eq) = line_assigns_components(active) else {
                continue;
            };
            if !after_eq.contains('[') {
                continue;
            }
            collecting = true;
            buf = after_eq.to_owned();
            depth = bracket_depth_delta(after_eq);
            if depth == 0 {
                return Some(buf);
            }
        } else {
            buf.push('\n');
            buf.push_str(active);
            depth += bracket_depth_delta(active);
            if depth == 0 {
                return Some(buf);
            }
        }
    }
    None
}

/// The `[` … `]` slice of a components array, stopping at the matching `]`.
///
/// Trailing inline-table `}` after the array is ignored (issue 3082).
fn balanced_components_array(text: &str) -> Option<&str> {
    let start = text.find('[')?;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;
    for (offset, ch) in text[start..].char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if in_string {
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    let end = start + offset + ch.len_utf8();
                    return Some(&text[start..end]);
                }
            }
            _ => {}
        }
    }
    None
}

fn components_array_lists_component(array_text: &str, component: &str) -> bool {
    let Some(literal) = balanced_components_array(array_text) else {
        return false;
    };
    for line in literal.lines() {
        let active = active_line(line);
        for part in active.split(',') {
            let token = part
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .trim_matches(&['"', '\''][..]);
            if token == component {
                return true;
            }
        }
    }
    false
}

fn components_array_lists_clippy(array_text: &str) -> bool {
    components_array_lists_component(array_text, "clippy")
}

/// True when the toolchain `components` array lists the Clippy rustup component.
fn toolchain_text_lists_clippy(toolchain: &str) -> bool {
    let Some(array_text) = toolchain_components_array_text(toolchain) else {
        return false;
    };
    components_array_lists_clippy(&array_text)
}

/// True when the toolchain `components` array lists the named rustup component.
fn toolchain_text_lists_component(toolchain: &str, component: &str) -> bool {
    if component == "clippy" {
        toolchain_text_lists_clippy(toolchain)
    } else {
        let Some(array_text) = toolchain_components_array_text(toolchain) else {
            return false;
        };
        components_array_lists_component(&array_text, component)
    }
}

/// `rust-toolchain.toml` must list Clippy when CI installs it and docs say locals get the same lints.
fn local_toolchain_lists_clippy(root: &Path) -> Result<(), String> {
    local_toolchain_lists_component(root, "clippy", "Clippy", "clippy", "lints")
}

/// `rust-toolchain.toml` must list rustfmt when CI installs it and docs say locals run the same format checks.
fn local_toolchain_lists_rustfmt(root: &Path) -> Result<(), String> {
    local_toolchain_lists_component(root, "rustfmt", "rustfmt", "rustfmt", "format checks")
}

fn local_toolchain_lists_component(
    root: &Path,
    component: &str,
    doc_needle_a: &str,
    doc_needle_b: &str,
    purpose: &str,
) -> Result<(), String> {
    let ci_yml = read(root, GATE_WORKFLOW)?;
    let ci_marker = format!("components: {component}");
    if !ci_yml.contains(&ci_marker) {
        return Ok(());
    }
    let ci_doc = read(root, CI_DOC)?;
    if !ci_doc.contains(doc_needle_a) && !ci_doc.contains(doc_needle_b) {
        return Ok(());
    }
    let toolchain = read(root, LOCAL_TOOLCHAIN)?;
    if toolchain_text_lists_component(&toolchain, component) {
        Ok(())
    } else {
        Err(format!(
            "{LOCAL_TOOLCHAIN} must list components that include {component} so rustup matches CI {purpose} (docs/ci.md and {GATE_WORKFLOW})"
        ))
    }
}

fn draft_tag_release(release_yml: &str) -> Result<(), String> {
    let creates_draft =
        release_yml.contains("gh release create") && release_yml.contains("--draft");
    let publishes = release_yml.contains("--draft=false");
    if creates_draft && !publishes {
        Ok(())
    } else {
        Err(format!(
            "{RELEASE_WORKFLOW} must create tagged releases as drafts only (draft={creates_draft}, publish={publishes})"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    #[test]
    fn pipeline_contract_holds_on_this_repository() -> Result<(), String> {
        check(&fixture_root())
    }

    #[test]
    fn changes_must_enable_rust_for_guide_test_paths() -> Result<(), String> {
        let root = fixture_root();
        guide_test_paths_in_changes(&read(&root, GATE_WORKFLOW)?)
    }

    #[test]
    fn gate_job_requires_result_name() -> Result<(), String> {
        let Err(err) = gate_job("jobs:\n  done:\n    name: Finished\n") else {
            return Err("expected a refusal".into());
        };
        assert!(err.contains("CI result"), "{err}");
        Ok(())
    }

    #[test]
    fn docs_must_list_every_xtask_step() -> Result<(), String> {
        let workflow = "run: cargo xtask lint\n";
        let docs = "Lint runs cargo xtask fmt only.";
        let Err(err) = document_xtask_steps(docs, workflow, "ci.yml") else {
            return Err("expected a refusal".into());
        };
        assert!(err.contains("cargo xtask lint"), "{err}");
        Ok(())
    }

    #[test]
    fn release_must_stay_draft() {
        let bad = "gh release create v1 --draft=false\n";
        assert!(draft_tag_release(bad).is_err());
        let good = "gh release create v1 --draft --verify-tag\n";
        assert!(draft_tag_release(good).is_ok());
    }

    #[test]
    fn a_multi_byte_character_after_the_command_is_scanned() {
        let text = "note cargo xtask \u{00a3} padding cargo xtask lint\n";
        let commands = xtask_commands(text);
        assert!(commands.contains("lint"), "{commands:?}");
    }

    #[test]
    fn changeset_subcommands_are_still_recognized() {
        let text = "run: cargo xtask changeset require\nrun: cargo xtask changeset check\n";
        let commands = xtask_commands(text);
        assert!(commands.contains("changeset require"));
        assert!(commands.contains("changeset check"));
    }

    #[test]
    fn local_toolchain_must_list_clippy_when_docs_and_ci_do() -> Result<(), String> {
        let root = fixture_root();
        local_toolchain_lists_clippy(&root)
    }

    #[test]
    fn refuses_clippy_only_outside_components() {
        let text = "[toolchain]\nchannel = \"1.99.1\"\nprofile = \"clippy\"\n";
        assert!(!toolchain_text_lists_clippy(text));
    }

    #[test]
    fn refuses_clippy_only_in_components_under_another_table() {
        let text = concat!(
            "[package]\n",
            "components = [\"clippy\"]\n",
            "\n",
            "[toolchain]\n",
            "channel = \"1.99.1\"\n",
        );
        assert!(!toolchain_text_lists_clippy(text));
    }

    #[test]
    fn accepts_clippy_listed_under_toolchain_components() {
        let text = concat!(
            "[package]\n",
            "components = [\"rustc\"]\n",
            "\n",
            "[toolchain]\n",
            "channel = \"1.99.1\"\n",
            "components = [\"clippy\"]\n",
        );
        assert!(toolchain_text_lists_clippy(text));
    }

    #[test]
    fn accepts_single_line_components_including_clippy() {
        let text = "[toolchain]\nchannel = \"1.99.1\"\ncomponents = [\"clippy\"]\n";
        assert!(toolchain_text_lists_clippy(text));
    }

    #[test]
    fn single_quoted_clippy_component_is_accepted() {
        assert!(components_array_lists_clippy("['clippy']"));
    }

    #[test]
    fn double_quoted_clippy_component_is_still_accepted() {
        assert!(components_array_lists_clippy("[\"clippy\"]"));
    }

    #[test]
    fn commented_out_clippy_component_is_still_refused() {
        assert!(!components_array_lists_clippy(
            "[\n  \"rustfmt\",\n  # \"clippy\",\n]"
        ));
    }

    #[test]
    fn accepts_single_quoted_components_including_clippy() {
        let text = "[toolchain]\nchannel = \"1.99.1\"\ncomponents = ['clippy']\n";
        assert!(toolchain_text_lists_clippy(text));
    }

    #[test]
    fn parses_clippy_when_inline_table_brace_follows_the_array() {
        assert!(components_array_lists_clippy("[\"clippy\"] }"));
    }

    #[test]
    fn inline_toolchain_with_only_clippy_is_accepted() {
        let text = "toolchain = { components = [\"clippy\"] }\n";
        assert!(toolchain_text_lists_clippy(text));
    }

    #[test]
    fn inline_toolchain_with_clippy_as_last_of_several_components_is_accepted() {
        let text = "toolchain = { channel = \"1.99.1\", components = [\"rustfmt\", \"clippy\"] }\n";
        assert!(toolchain_text_lists_clippy(text));
    }

    #[test]
    fn inline_toolchain_without_clippy_in_components_is_refused() {
        let text = "toolchain = { components = [\"rustfmt\"] }\n";
        assert!(!toolchain_text_lists_clippy(text));
    }

    #[test]
    fn refuses_clippy_only_in_an_inline_table_that_is_not_toolchain() {
        let text = concat!(
            "package = { components = [\"clippy\"] }\n",
            "toolchain = { components = [\"rustfmt\"] }\n",
        );
        assert!(!toolchain_text_lists_clippy(text));
    }

    #[test]
    fn accepts_multiline_dotted_toolchain_components_including_clippy() {
        let text = "toolchain.components = [\n  \"rustfmt\",\n  \"clippy\",\n]\n";
        assert!(toolchain_text_lists_clippy(text));
    }

    #[test]
    fn accepts_multiline_components_including_clippy() {
        let text =
            "[toolchain]\nchannel = \"1.99.1\"\ncomponents = [\n  \"rustfmt\",\n  \"clippy\",\n]\n";
        assert!(toolchain_text_lists_clippy(text));
    }

    #[test]
    fn refuses_commented_clippy_entry() {
        let without = "[toolchain]\nchannel = \"1.99.1\"\n";
        let commented = "[toolchain]\nchannel = \"1.99.1\"\n# components = [\"clippy\"]\n";
        assert!(!toolchain_text_lists_clippy(without));
        assert!(!toolchain_text_lists_clippy(commented));
    }

    #[test]
    fn local_toolchain_must_list_rustfmt_when_docs_and_ci_do() -> Result<(), String> {
        let root = fixture_root();
        local_toolchain_lists_rustfmt(&root)
    }

    #[test]
    fn toolchain_text_detects_rustfmt_component() {
        let with = "[toolchain]\nchannel = \"1.99.1\"\ncomponents = [\"rustfmt\"]\n";
        let without = "[toolchain]\nchannel = \"1.99.1\"\ncomponents = [\"clippy\"]\n";
        let commented = "[toolchain]\nchannel = \"1.99.1\"\n# components = [\"rustfmt\"]\n";
        let single_quoted = "[toolchain]\nchannel = \"1.99.1\"\ncomponents = ['rustfmt']\n";
        assert!(toolchain_text_lists_component(with, "rustfmt"));
        assert!(toolchain_text_lists_component(single_quoted, "rustfmt"));
        assert!(!toolchain_text_lists_component(without, "rustfmt"));
        assert!(!toolchain_text_lists_component(commented, "rustfmt"));
    }

    #[test]
    fn inline_toolchain_with_rustfmt_as_last_component_is_accepted() {
        let text = "toolchain = { components = [\"clippy\", \"rustfmt\"] }\n";
        assert!(toolchain_text_lists_component(text, "rustfmt"));
    }

    #[test]
    fn refuses_clippy_inside_comment_in_multiline_components_array() {
        let text = "[toolchain]\nchannel = \"1.99.1\"\ncomponents = [\n  \"rustfmt\",\n  # \"clippy\",\n]\n";
        assert!(!toolchain_text_lists_clippy(text));
    }

    #[test]
    fn site_screenshot_doc_requires_reshoot_script() {
        assert!(site_screenshot_doc("Run site/scripts/reshoot.sh after npm ci.\n").is_ok());
        assert!(site_screenshot_doc("xvfb-run cargo xtask screenshots\n").is_err());
    }

    #[test]
    fn guide_screenshot_doc_requires_guide_scenes_not_guide_shots_json() {
        let ok = "User guide images come from docs/shots/guide.scenes via PCBCRAFT_DOC_OUT.\n";
        assert!(guide_screenshot_doc(ok).is_ok());
        assert!(guide_screenshot_doc("See site/src/data/guide-shots.json.\n").is_err());
        assert!(guide_screenshot_doc("Only reshoot.sh builds site images.\n").is_err());
    }

    #[test]
    fn guide_manifest_rows_match_committed_image_sizes() -> Result<(), String> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        guide_manifest_image_sizes(&root)
    }

    #[test]
    fn guide_manifest_image_sizes_catches_a_wrong_row() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let root = dir.path();
        std::fs::create_dir_all(root.join(GUIDE_ASSETS)).map_err(|e| e.to_string())?;
        let png = root.join(GUIDE_ASSETS).join("demo.png");
        std::fs::write(
            &png,
            [
                0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
                0x44, 0x52, 0x00, 0x00, 0x00, 0x0a, 0x00, 0x00, 0x00, 0x14, 0x08, 0x06, 0x00, 0x00,
                0x00,
            ],
        )
        .map_err(|e| e.to_string())?;
        let manifest = root.join(GUIDE_MANIFEST);
        let parent = manifest
            .parent()
            .ok_or_else(|| format!("{GUIDE_MANIFEST}: path has no parent"))?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        std::fs::write(
            &manifest,
            "| guide/demo | docs/shots/guide.scenes | 10 x 99 |\n",
        )
        .map_err(|e| e.to_string())?;
        let Err(err) = guide_manifest_image_sizes(root) else {
            return Err("expected a size mismatch".into());
        };
        assert!(err.contains("guide/demo"), "{err}");
        Ok(())
    }

    #[test]
    fn guide_screenshot_doc_fails_when_guide_picture_paragraph_removed() {
        let bullet_only =
            "- **Guide against the app.** The unit test job runs `docs/shots/guide.scenes`.\n";
        assert!(guide_screenshot_doc(bullet_only).is_err());
    }

    #[test]
    fn guide_screenshot_doc_passes_on_current_docs_ci_md() -> Result<(), String> {
        let root = fixture_root();
        guide_screenshot_doc(&read(&root, CI_DOC)?)
    }

    #[test]
    fn local_toolchain_without_clippy_is_refused_when_ci_and_docs_require_it() -> Result<(), String>
    {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let root = dir.path();
        std::fs::create_dir_all(root.join(".github/workflows")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(root.join("docs")).map_err(|e| e.to_string())?;
        std::fs::write(
            root.join(".github/workflows/ci.yml"),
            "steps:\n  - uses: rust\n    with:\n      components: clippy\n",
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(root.join("docs/ci.md"), "Locals run Clippy like CI.\n")
            .map_err(|e| e.to_string())?;
        std::fs::write(
            root.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.99.1\"\n# components = [\"clippy\"]\n",
        )
        .map_err(|e| e.to_string())?;
        let Err(err) = local_toolchain_lists_clippy(root) else {
            return Err("expected a refusal".into());
        };
        assert!(err.contains("clippy"), "{err}");
        Ok(())
    }
}
