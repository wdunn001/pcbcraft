//! Static and behavioural checks that Gerber exports never live under this crate.
//!
//! # Contract
//! - `crates/ui-egui/outputs/` is not tracked in git and holds no generated plots.
//! - Rust sources and test configs never name `ui-egui/outputs` as a write target.
//! - Every e2e story that runs a fabrication export sets an explicit make folder first.
//!
//! # Dependencies
//! - crates/mcp/src/lib.rs (`call_tool`, `shared`)
//! - crates/engine/src/lib.rs (`Session::sample`)

#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const FORBIDDEN: &str = "ui-egui/outputs";

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn repo_root() -> Result<PathBuf, String> {
    manifest_dir()
        .join("../..")
        .canonicalize()
        .map_err(|e| e.to_string())
}

fn git_ls_files(root: &Path, pathspec: &str) -> Result<Vec<String>, String> {
    let out = Command::new("git")
        .args(["ls-files", "--", pathspec])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git ls-files {pathspec}: {}", err.trim()));
    }
    Ok(String::from_utf8(out.stdout)
        .map_err(|e| format!("git stdout: {e}"))?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

fn rust_and_config_sources(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "target" || name == ".git" {
                continue;
            }
            rust_and_config_sources(&path, out)?;
        } else {
            let is_source = path
                .extension()
                .is_some_and(|x| x == "rs" || x == "yml" || x == "yaml")
                || path
                    .file_name()
                    .is_some_and(|n| n == "Cargo.toml" || n == "nextest.toml");
            if is_source {
                out.push(path);
            }
        }
    }
    Ok(())
}

fn e2e_stories_that_export_without_make_dir() -> Result<Vec<String>, String> {
    let e2e = manifest_dir().join("src/e2e");
    let mut hits = Vec::new();
    for entry in std::fs::read_dir(&e2e).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        for chunk in text.split("#[test]").skip(1) {
            let triggers_export = chunk.contains("confirm_fabrication_export_if_blocked")
                || chunk.contains("\"Generate fabrication files\")");
            if !triggers_export {
                continue;
            }
            let sets_folder = chunk.contains("app.make_dir")
                || chunk.contains("add_plots(")
                || chunk.contains("board(")
                || chunk.contains("manufacture_app(")
                || chunk.contains("browser_app(")
                || chunk.contains("textinput:folder for the files");
            if sets_folder {
                continue;
            }
            let name = chunk
                .split("fn ")
                .nth(1)
                .and_then(|rest| rest.split('(').next())
                .unwrap_or("?");
            hits.push(format!(
                "{}::{name}",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("?")
            ));
        }
    }
    Ok(hits)
}

fn files_naming_forbidden_write_target(root: &Path) -> Result<Vec<String>, String> {
    let mut paths = Vec::new();
    rust_and_config_sources(root, &mut paths)?;
    let mut hits = Vec::new();
    for path in paths {
        if path
            .file_name()
            .is_some_and(|n| n == "gerber_output_hygiene.rs")
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        if text.contains(FORBIDDEN) {
            hits.push(
                path.strip_prefix(root)
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
            );
        }
    }
    Ok(hits)
}

#[test]
fn pcb_fc_gu_is_not_in_the_repository() -> Result<(), String> {
    let root = repo_root()?;
    let tracked = git_ls_files(&root, "crates/ui-egui/outputs")?;
    if !tracked.is_empty() {
        return Err(format!(
            "these paths must not be tracked in git: {}",
            tracked.join(", ")
        ));
    }
    let leftover = manifest_dir().join("outputs/pcb-F.Cu.gbr");
    if leftover.exists() {
        return Err(format!(
            "{} should not exist in a clean checkout",
            leftover.display()
        ));
    }
    Ok(())
}

#[test]
fn gerber_export_writes_to_a_temporary_directory_not_ui_egui_outputs() -> Result<(), String> {
    let root = repo_root()?;
    let writers = files_naming_forbidden_write_target(&root)?;
    if !writers.is_empty() {
        return Err(format!(
            "no Rust source or test config may name {FORBIDDEN} as a path; found in: {}",
            writers.join(", ")
        ));
    }
    let bare_exports = e2e_stories_that_export_without_make_dir()?;
    if !bare_exports.is_empty() {
        return Err(format!(
            "e2e stories that export must set app.make_dir or use add_plots(), board(), \
             manufacture_app(), browser_app(), or the project-settings folder field; missing in: {}",
            bare_exports.join(", ")
        ));
    }

    let crate_outputs = manifest_dir().join("outputs");
    let before: Vec<String> = if crate_outputs.is_dir() {
        std::fs::read_dir(&crate_outputs)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    } else {
        Vec::new()
    };

    let session =
        pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
    pcbcraft_mcp::call_tool(&session, "sample_design", &serde_json::json!({}));
    let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
    let export = pcbcraft_mcp::call_tool(
        &session,
        "gerber.export",
        &serde_json::json!({"path": directory.path()}),
    );
    if export.get("isError") != Some(&serde_json::json!(false)) {
        return Err(format!("gerber.export failed: {export}"));
    }
    let front = directory.path().join("pcb-F.Cu.gbr");
    if !front.is_file() {
        return Err("gerber.export should write pcb-F.Cu.gbr into the given folder".into());
    }

    let after: Vec<String> = if crate_outputs.is_dir() {
        std::fs::read_dir(&crate_outputs)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    } else {
        Vec::new()
    };
    if before != after {
        return Err(format!(
            "export to a temp folder must not change {}: before {:?}, after {:?}",
            crate_outputs.display(),
            before,
            after
        ));
    }
    Ok(())
}
