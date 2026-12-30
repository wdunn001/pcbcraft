//! Checks that the CI/CD workflows match the documented local commands.
//!
//! # Rules
//! - Every `cargo xtask` invocation in `ci.yml` and `nightly.yml` is named in `docs/ci.md`.
//! - `ci.yml` ends with one aggregating job named `CI result`.
//! - Tagged releases are created with `gh release create --draft`; nightly packages reuse `build-dist.yml`.
//! - `ci/standalone-test-packages.txt` lists the same names as [`crate::ci_select::STANDALONE_TEST_PACKAGES`].
//! - When CI installs Clippy and `docs/ci.md` mentions it, `rust-toolchain.toml` must list `clippy`; comment lines do not count.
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
    standalone_test_packages_file(root)?;

    println!(
        "ci-contract: gate, nightly packages, screenshots, draft release and local toolchain match docs"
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

/// True when a non-comment line names the Clippy rustup component.
fn toolchain_text_lists_clippy(toolchain: &str) -> bool {
    toolchain.lines().any(|line| {
        let active = line.split('#').next().unwrap_or(line).trim();
        if active.is_empty() {
            return false;
        }
        let compact: String = active.split_whitespace().collect();
        compact.contains("clippy")
    })
}

/// `rust-toolchain.toml` must list Clippy when CI installs it and docs say locals get the same lints.
fn local_toolchain_lists_clippy(root: &Path) -> Result<(), String> {
    let ci_yml = read(root, GATE_WORKFLOW)?;
    if !ci_yml.contains("components: clippy") {
        return Ok(());
    }
    let ci_doc = read(root, CI_DOC)?;
    if !ci_doc.contains("Clippy") && !ci_doc.contains("clippy") {
        return Ok(());
    }
    let toolchain = read(root, LOCAL_TOOLCHAIN)?;
    if toolchain_text_lists_clippy(&toolchain) {
        Ok(())
    } else {
        Err(format!(
            "{LOCAL_TOOLCHAIN} must list components that include clippy so rustup matches CI (docs/ci.md and {GATE_WORKFLOW})"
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
    fn toolchain_text_detects_clippy_component() {
        let with = "[toolchain]\nchannel = \"1.99.1\"\ncomponents = [\"clippy\"]\n";
        let without = "[toolchain]\nchannel = \"1.99.1\"\n";
        let commented = "[toolchain]\nchannel = \"1.99.1\"\n# components = [\"clippy\"]\n";
        assert!(toolchain_text_lists_clippy(with));
        assert!(!toolchain_text_lists_clippy(without));
        assert!(!toolchain_text_lists_clippy(commented));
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
