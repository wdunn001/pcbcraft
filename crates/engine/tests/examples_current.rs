//! Guard for the files under `examples/`: each one is what the app writes today.
//!
//! # Rules
//! - A design or library file holds the current format version and the same
//!   fields a save of it would write, so opening it rewrites nothing.
//! - The checks report only the findings listed here, and the exports run.
//! - Any file under `examples/`, including nested paths, that no list here
//!   names fails the test. The `datasheet-spike` tree is out of scope.
//! - `PCBCRAFT_BLESS=1` rewrites the saved designs and the library collection
//!   through the app's own code. The showcase files come from
//!   `cargo xtask showcase`, and the command scripts are edited by hand.
//!
//! # Dependencies
//! - crates/io/src/lib.rs (`load`, `save_bytes`)
//! - crates/testkit/src/lib.rs (`blessing`)

use pcbcraft_doc::Project;
use pcbcraft_engine::{Command, Session};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Saved designs, each with the finding codes it is meant to show.
const DESIGNS: [(&str, &[&str]); 4] = [
    ("dual-amplifier.pcbcraft", &["missing_decoupling"]),
    ("kicad-library-rc.pcbcraft", &[]),
    ("showcase.pcbcraft", &[]),
    (
        "showcase-with-findings.pcbcraft",
        &[
            "airwire",
            "airwire",
            "silk_over_pad",
            "unrouted",
            "unrouted",
        ],
    ),
];

/// Command scripts, run in the order listed against one project per row.
const SCRIPTS: [(&[&str], &[&str]); 2] = [
    (&["led-indicator.json", "route-led.json"], &[]),
    (&["shaped-pads.json"], &[]),
];

const LIBRARY: &str = "dual-amplifier.pcbcraft-lib";

/// The datasheet harness is a crate of its own, run by `cargo xtask datasheet-spike`.
const NOT_DESIGN_FILES: [&str; 1] = ["datasheet-spike"];

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

fn read_json(name: &str) -> Result<Value, String> {
    let text =
        std::fs::read_to_string(examples().join(name)).map_err(|e| format!("{name}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))
}

/// The first place two documents differ. Numbers within 1e-9 are equal, because
/// reading a long decimal does not always give back the same last digit.
fn first_difference(file: &Value, saved: &Value, at: &str) -> Option<String> {
    match (file, saved) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64()?, b.as_f64()?);
            ((a - b).abs() > 1e-9).then(|| format!("{at}: file {a}, app writes {b}"))
        }
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys().chain(b.keys()) {
                let path = format!("{at}.{key}");
                match (a.get(key), b.get(key)) {
                    (Some(x), Some(y)) => {
                        if let Some(found) = first_difference(x, y, &path) {
                            return Some(found);
                        }
                    }
                    (None, _) => return Some(format!("{path}: missing from the file")),
                    (_, None) => return Some(format!("{path}: the app no longer writes it")),
                }
            }
            None
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
            .iter()
            .zip(b)
            .enumerate()
            .find_map(|(i, (x, y))| first_difference(x, y, &format!("{at}[{i}]"))),
        _ => (file != saved).then(|| format!("{at}: differs from what the app writes")),
    }
}

/// Compare a file with what the app writes for it, or rewrite it when blessing.
fn current(name: &str, bytes: &[u8]) -> Result<(), String> {
    let saved: Value = serde_json::from_slice(bytes).map_err(|e| format!("{name}: {e}"))?;
    let Some(difference) = first_difference(&read_json(name)?, &saved, "") else {
        return Ok(());
    };
    if pcbcraft_testkit::blessing() && !name.starts_with("showcase") {
        return std::fs::write(examples().join(name), bytes).map_err(|e| format!("{name}: {e}"));
    }
    Err(format!(
        "examples/{name} is out of date ({difference}); see docs/validation.md"
    ))
}

/// Every finding code the app reports, sorted, with one `airwire` per airwire.
fn findings(session: &Session) -> Vec<String> {
    let checks = session.checks();
    let mut codes: Vec<String> = ["erc", "drc", "peripheral", "compliance"]
        .iter()
        .flat_map(|key| checks[*key].as_array().into_iter().flatten())
        .map(|f| f["code"].as_str().unwrap_or("uncoded").to_string())
        .collect();
    let airwires = checks["airwires"].as_array().map_or(0, Vec::len);
    codes.extend(std::iter::repeat_n("airwire".to_string(), airwires));
    codes.sort();
    codes
}

fn exports(name: &str, p: &Project) -> Result<(), String> {
    let failed = |what: &str, e: String| format!("{name}: {what}: {e}");
    pcbcraft_io::kicad_board(p).map_err(|e| failed("board export", e))?;
    pcbcraft_io::svg(p, "pcb").map_err(|e| failed("board drawing", e))?;
    pcbcraft_io::svg(p, "schematic").map_err(|e| failed("schematic drawing", e))?;
    pcbcraft_io::gerber_files(p).map_err(|e| failed("gerber files", e))?;
    pcbcraft_io::bom_csv(p, &[], None).map_err(|e| failed("parts list", e))?;
    pcbcraft_io::drill_chart_csv(p).map_err(|e| failed("drill chart", e))?;
    Ok(())
}

#[test]
fn every_saved_design_is_current_and_reports_only_its_known_findings() -> Result<(), String> {
    for (name, expected) in DESIGNS {
        let project = pcbcraft_io::load(&examples().join(name))?;
        current(name, &pcbcraft_io::save_bytes(&project)?)?;
        assert_eq!(
            read_json(name)?["version"],
            json!(pcbcraft_doc::FORMAT_VERSION),
            "{name} needs a migration to open"
        );
        assert!(
            pcbcraft_doc::schematic_wiring_breaks(&project).is_empty(),
            "{name}: drawn wires do not match the netlist"
        );
        exports(name, &project)?;
        let mut session = Session::default();
        session.replace(project).map_err(|e| e.to_string())?;
        assert_eq!(findings(&session), expected, "{name}");
    }
    Ok(())
}

#[test]
fn every_command_script_runs_and_reports_only_its_known_findings() -> Result<(), String> {
    for (files, expected) in SCRIPTS {
        let mut session = Session::default();
        for name in files {
            let commands: Vec<Command> =
                serde_json::from_value(read_json(name)?["commands"].clone())
                    .map_err(|e| format!("{name}: {e}"))?;
            session
                .batch(&commands, None)
                .map_err(|e| format!("{name}: {e}"))?;
        }
        exports(&files.join(" then "), &session.project)?;
        assert_eq!(findings(&session), expected, "{files:?}");
    }
    Ok(())
}

#[test]
fn the_library_collection_is_current() -> Result<(), String> {
    let mut session = Session::default();
    let text = read_json(LIBRARY)?.to_string();
    session
        .execute("library.load", json!({"path": LIBRARY, "text": text}), None)
        .map_err(|e| format!("{LIBRARY}: {e}"))?;
    let saved =
        json!({"format": "pcbcraft-library", "version": 1, "library": session.project.library});
    current(
        LIBRARY,
        &serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())?,
    )
}

fn known_example_paths() -> HashSet<&'static str> {
    let mut known: Vec<&str> = DESIGNS.iter().map(|(name, _)| *name).collect();
    known.extend(SCRIPTS.iter().flat_map(|(files, _)| files.iter().copied()));
    known.push(LIBRARY);
    known.into_iter().collect()
}

/// Paths under `root`, relative with forward slashes, that are not in a guard list.
/// Whole trees named in `NOT_DESIGN_FILES` at the top level are skipped.
fn unguarded_example_paths(root: &Path) -> Result<Vec<String>, String> {
    let known = known_example_paths();
    let mut missing = Vec::new();
    collect_unguarded(root, root, &known, &mut missing)?;
    missing.sort();
    Ok(missing)
}

fn collect_unguarded(
    dir: &Path,
    root: &Path,
    known: &HashSet<&str>,
    missing: &mut Vec<String>,
) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| format!("strip_prefix: {e}"))?;
        if path.is_dir() {
            if rel.components().count() == 1
                && NOT_DESIGN_FILES
                    .iter()
                    .any(|skip| rel.as_os_str() == std::ffi::OsStr::new(skip))
            {
                continue;
            }
            collect_unguarded(&path, root, known, missing)?;
            continue;
        }
        let rel = rel.to_string_lossy().replace('\\', "/");
        if !known.contains(rel.as_str()) {
            missing.push(rel);
        }
    }
    Ok(())
}

#[test]
fn every_example_file_is_covered() -> Result<(), String> {
    let unguarded = unguarded_example_paths(&examples())?;
    if let Some(rel) = unguarded.into_iter().next() {
        return Err(format!(
            "examples/{rel} has no guard; add it to {}",
            file!()
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_adding_a_nested_example_is_told_it_has_no_guard() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = dir.path().join("nested/new-design.pcbcraft");
    let parent = file
        .parent()
        .ok_or("nested example has no parent directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    std::fs::write(&file, b"{}").map_err(|e| e.to_string())?;
    let unguarded = unguarded_example_paths(dir.path())?;
    assert_eq!(unguarded, ["nested/new-design.pcbcraft"]);
    Ok(())
}
