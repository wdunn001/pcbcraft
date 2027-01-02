//! CI `cargo xtask` subcommands. Replay any workflow job locally.
//!
//! CI filters tests with `package(xtask)`; cargo-nextest builds each selected package with
//! `--lib` and `--bins`. The dispatcher stays in this file; `main.rs` is the binary entry only.
//!
//! # Rules
//! - One subcommand per CI job, added before the job. Print the command and exit non-zero on failure.
//!
//! # Dependencies
//! - .github/workflows/ci.yml
//! - docs/ci.md
//! - xtask/src/ci_contract.rs
//! - xtask/src/coverage.rs
//! - xtask/src/doc_check.rs
//! - xtask/src/guide_check.rs
//! - xtask/src/tooltips.rs
//! - xtask/src/status_data.rs
//! - xtask/src/status_refresh_doc.rs
//! - xtask/src/status_git.rs
//! - xtask/src/i18n.rs
//! - xtask/src/a11y.rs
//! - xtask/src/commands.rs
//! - xtask/src/test_partition.rs
//! - xtask/src/third_party_licenses.rs
//! - xtask/src/e2e_budget.rs
//! - xtask/src/time_limits.rs
//! - xtask/src/main.rs
//!
//! # Do not
//! - Add a CI step with no matching `cargo xtask` subcommand.
mod a11y;
mod changeset;
mod ci_contract;
mod ci_select;
#[cfg(test)]
mod commands;
mod coverage;
mod doc_check;
mod doc_cosim_interface;
mod doc_cosim_protocol;
mod doc_hitl_serial_usb;
mod doc_issue_refs;
mod doc_simulation_decision;
mod e2e;
mod e2e_budget;
mod guide_check;
mod guide_reference;
mod i18n;
mod lint;
mod package_helpers;
mod packaging_id;
mod release_signing;
mod status_data;
mod status_git;
mod status_refresh_doc;
mod status_schema;
mod test_partition;
mod test_standards;
mod third_party_licenses;
mod time_limits;
mod tooltips;
mod wcag_doc;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::Duration;

pub(crate) const USAGE: &str = "usage: cargo xtask <command>

  ci           policy, fmt, clippy, test, wasm and docs (run before committing)
  lint         stage 1: conflict markers, workflow files, ci-contract, fmt, policy, layers, docs check, strings check [--json]
  policy       dependency layers and lint configuration
  layers       dependency layers only
  fmt          rustfmt check
  clippy       clippy on all targets with warnings denied
  ci-select    <changed-files> [--full] [--baseline <file>] what a pull request tests and builds, as CI reads it
  test         [--without-stories] workspace tests (cargo-nextest when installed), datasheet-spike tests, and doctests
  datasheet-spike  cargo test in examples/datasheet-spike (issue #368 harness)
  bench        timed large-board bench (release, ignored tests)
  wasm         [--optimize] wasm-check, then wasm-bundle
  wasm-check   WebAssembly check of the shared UI and browser entry point, and wasm clippy
  wasm-bundle  [--optimize] trunk release build (wasm-opt only with --optimize or PCBCRAFT_WASM_OPT=1) and browser smoke
  sim-wasm     run a simulation transient as wasm under node; needs wasm-bindgen-test-runner
  wasm-deps    the portable crates must pass cargo check for wasm32; reports the craft-libs revision
  tooltips     [--strict] check tooltip text against docs/tooltips.md
  docs         rustdoc with warnings denied
  docs check   documentation standard: paths, trait implementation lists, AGENTS.md, missing-docs ratchet
  guide-check  user guide: ui directives, shots, prose, links, coverage ratchet; --write-reference regenerates reference pages
  deny         cargo-deny licenses, advisories, bans and sources
  third-party-licenses  check | write: THIRD-PARTY-LICENSES.txt vs Cargo.lock, or regenerate from metadata
  msrv         check the workspace with the declared rust-version toolchain
  bless-parity regenerate the reference-project parity goldens
  strings      extract | check: list text catalog keys, or fail on a bad catalog
  a11y         accessibility gate: names, duplicates, target size, keyboard reach, contrast, motion
  i18n         [--write] localization gate: key parity, placeholders, literals, pseudo-locale, fonts
  coverage     [--bless] [--base REF] [--no-run] tests under cargo-llvm-cov, per-crate table, gate and ratchet
  e2e          full a_newcomer suite plus the tooltip and story coverage gate
  time-limits  fail on every test time limit the CI test jobs went over (a CI job that does not block)
  changeset    check | require | list: judge a pull request's change file, require one for product changes, or print them as JSON
  changelog    [--version X] print the unreleased change files as a changelog section, or archive them
  showcase     regenerate the sample projects in examples/ from engine commands
  test-standards [--bless] test hygiene ratchet over crates/ and apps/ against ci/test-standards-baseline.txt
  screenshots  [--out DIR] [--bin PATH] [--window] [--sheet PAGE] run the shot catalog (default) or window smoke captures
  board3d-bench  run the six-hundred-part 3D render regression test
  status-data  [--refresh] [--no-network] [--check FILE] write site/src/data/status.json from the cached tracker snapshot
";

/// Packages built for wasm32. Kept in one place so `ci` and `wasm` agree.
const WASM_PACKAGES: [&str; 2] = ["pcbcraft-ui-egui", "pcbcraft-web"];

/// Lints in the workspace table that AGENTS.md requires. A crate that opts
/// out of `[lints] workspace = true`, or source that allows one of these, fails.
const REQUIRED_DENY: [&str; 6] = [
    "unwrap_used",
    "expect_used",
    "panic",
    "unimplemented",
    "todo",
    "unreachable",
];

/// Window size of every capture. The site crops are cut from this size.
const CAPTURE_SIZE: &str = "1920x1240";

/// Legacy window captures for `--window` smoke tests (stems match the first catalog entries).
const WINDOW_SMOKE: [(&str, &[&str]); 3] = [
    ("schematic", &["--sample", "--tab", "schematic"]),
    ("layout", &["--sample", "--tab", "pcb"]),
    ("files", &["--sample", "--tab", "files"]),
];

/// Legacy full capture list kept for tests until every stem lives in `docs/shots/catalog.toml`.
#[cfg(test)]
const VIEWS: [(&str, &[&str]); 24] = [
    ("schematic", &["--sample", "--tab", "schematic"]),
    (
        "schematic-tree",
        &["--sample", "--tab", "schematic", "--left", "layers"],
    ),
    (
        "schematic-light",
        &["--sample", "--tab", "schematic", "--light"],
    ),
    ("layout", &["--sample", "--tab", "pcb"]),
    ("layout-sheet", &["--sample", "--tab", "pcb", "--sheet"]),
    (
        "layout-library",
        &["--sample", "--tab", "pcb", "--left", "library"],
    ),
    (
        "layout-search",
        &[
            "--sample", "--tab", "pcb", "--left", "library", "--search", "resistor",
        ],
    ),
    (
        "layout-online",
        &[
            "--sample", "--tab", "pcb", "--left", "library", "--search", "LQFP-64",
        ],
    ),
    (
        "layout-silk",
        &["--sample", "--tab", "pcb", "--target", "silk"],
    ),
    (
        "layout-part-menu",
        &[
            "--sample",
            "--tab",
            "pcb",
            "--select",
            "R1",
            "--context-menu",
        ],
    ),
    ("files", &["--sample", "--tab", "files"]),
    ("library", &["--sample", "--tab", "library"]),
    (
        "library-sources",
        &["--sample", "--tab", "library", "--show", "library-sources"],
    ),
    (
        "preferences-libraries",
        &[
            "--sample",
            "--tab",
            "pcb",
            "--show",
            "preferences-libraries",
        ],
    ),
    (
        "manufacture",
        &[
            "--project",
            "examples/showcase.pcbcraft",
            "--tab",
            "plots",
            "--show",
            "export-dialog",
        ],
    ),
    (
        "rules-dialog",
        &["--sample", "--tab", "pcb", "--show", "settings-rules"],
    ),
    ("symbol-editor", &["--sample", "--tab", "symbol-editor"]),
    (
        "footprint-editor",
        &["--sample", "--tab", "footprint-editor"],
    ),
    (
        "showcase-layout",
        &["--project", "examples/showcase.pcbcraft", "--tab", "pcb"],
    ),
    (
        "3d",
        &[
            "--project",
            "examples/showcase.pcbcraft",
            "--tab",
            "3d",
            "--left",
            "layers",
        ],
    ),
    (
        "showcase-schematic",
        &[
            "--project",
            "examples/showcase.pcbcraft",
            "--tab",
            "schematic",
        ],
    ),
    (
        "showcase-schematic-probes",
        &[
            "--project",
            "examples/showcase.pcbcraft",
            "--tab",
            "schematic",
            "--select",
            "page:Power",
        ],
    ),
    (
        "showcase-analyze",
        &[
            "--project",
            "examples/showcase.pcbcraft",
            "--tab",
            "analyze",
            "--select",
            "analyze:scope",
        ],
    ),
    (
        "dual-amplifier-layout",
        &[
            "--project",
            "examples/dual-amplifier.pcbcraft",
            "--tab",
            "pcb",
        ],
    ),
];

/// Prints and runs a program, returning its exit status.
fn status(program: &str, args: &[&str], envs: &[(&str, &str)]) -> Result<ExitStatus, String> {
    println!("+ {program} {}", args.join(" "));
    let mut command = Command::new(program);
    command.args(args);
    for (key, value) in envs {
        command.env(key, value);
    }
    command
        .status()
        .map_err(|e| format!("{program} {}: {e}", args.join(" ")))
}

/// Runs a program with extra environment variables and fails on a non-zero exit.
fn run_env(program: &str, args: &[&str], envs: &[(&str, &str)]) -> Result<(), String> {
    if status(program, args, envs)?.success() {
        Ok(())
    } else {
        Err(format!("{program} {} failed", args.join(" ")))
    }
}

/// Runs cargo with the given arguments.
fn cargo(args: &[&str]) -> Result<(), String> {
    run_env("cargo", args, &[])
}

/// True when `cargo <name> --version` succeeds.
fn has_cargo_subcommand(name: &str) -> bool {
    Command::new("cargo")
        .args([name, "--version"])
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Runs one task of `xtask-data`, the tasks that build the app's crates.
fn data_task(task: &str) -> Result<(), String> {
    cargo(&["run", "--locked", "--quiet", "-p", "xtask-data", "--", task])
}

/// Checks formatting of the whole workspace.
fn fmt() -> Result<(), String> {
    cargo(&["fmt", "--all", "--", "--check"])
}

/// Six-hundred-part 3D software render gate (issue 721).
fn board3d_bench() -> Result<(), String> {
    hard_limits(
        &[
            "test",
            "-p",
            "pcbcraft-ui-egui",
            "--test",
            "board3d_perf",
            "--",
            "six_hundred_parts_render_stays_within_the_baseline",
            "--nocapture",
        ],
        &[("CARGO_BUILD_JOBS", "4")],
    )
}

/// Runs clippy on all targets with warnings denied.
fn clippy() -> Result<(), String> {
    cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ])
}

fn bench() -> Result<(), String> {
    hard_limits(
        &[
            "test",
            "--release",
            "--locked",
            "-p",
            "pcbcraft-ui-egui",
            "--lib",
            "--",
            "--ignored",
            "large_board_",
        ],
        &[],
    )
}

/// Runs a bench: its time limits are hard, because a person runs it on a quiet machine.
fn hard_limits(args: &[&str], envs: &[(&str, &str)]) -> Result<(), String> {
    let slow_log = time_limits::fresh_log(&root()?.join("target").join("slow"))?;
    let mut envs = envs.to_vec();
    envs.push((pcbcraft_clock::SLOW_LOG, &slow_log));
    run_env("cargo", args, &envs)?;
    time_limits::fail_on(&time_limits::read_log(&slow_log))
}

/// Runs `cargo test` in the standalone datasheet spike crate (issue #368).
fn datasheet_spike() -> Result<(), String> {
    let root = root()?;
    let dir = root.join("examples/datasheet-spike");
    if !dir.is_dir() {
        return Err("examples/datasheet-spike is missing".into());
    }
    run_in_dir("cargo", &["test", "--locked"], &dir)
}

/// Runs workspace tests with nextest when installed, plus doctests.
///
/// # Rules
/// - `without_stories` leaves the `ui-egui` stories to `cargo xtask e2e`. CI passes it, so each
///   story runs once per run. It needs nextest, and writes the lists `CI result` compares.
fn test(without_stories: bool) -> Result<(), String> {
    // Exports stamp the creation time to the second, so tests that compare two
    // exports fail when the clock ticks between them. A fixed source date, the
    // standard reproducible-build setting, makes every test run see one time.
    let programs = if without_stories {
        None
    } else {
        Some(build_story_programs()?)
    };
    let mut pinned = vec![SOURCE_DATE];
    if let Some(programs) = &programs {
        pinned.push((STORY_PROGRAMS, programs.as_str()));
    }
    // Only CI passes a plan; `cargo xtask test` without the flag runs everything.
    let mut plan = if without_stories {
        ci_plan()?
    } else {
        ci_select::Plan::full("local run")
    };
    plan.strip_standalone_packages();
    if has_cargo_subcommand("nextest") {
        let filter = test_partition::unit_filter(&plan);
        let mut args = vec![
            "nextest",
            "run",
            "--workspace",
            "--locked",
            "--no-fail-fast",
        ];
        if without_stories {
            args.extend(["-E", &filter]);
        }
        println!("plan: {}", plan.reason);
        let slow_log = time_limits::fresh_log(&root()?.join("target").join("slow"))?;
        let mut envs = pinned.clone();
        envs.push((pcbcraft_clock::SLOW_LOG, &slow_log));
        let ran = run_env("cargo", &args, &envs);
        time_limits::warn(&time_limits::read_log(&slow_log));
        if without_stories {
            record_tests("unit.txt")?;
            record_all_tests(&test_partition::scope_filter(&plan))?;
        }
        ran?;
        // nextest does not run doctests. Only libraries have them.
        let mut doc = vec!["test", "--locked", "--doc"];
        if plan.full {
            doc.push("--workspace");
        } else {
            let metadata = workspace_metadata()?;
            for package in &plan.packages {
                if package_has_lib_target(&metadata, package) {
                    doc.extend(["-p", package]);
                }
            }
        }
        run_env("cargo", &doc, &pinned)?;
    } else if without_stories {
        return Err("--without-stories needs cargo-nextest".into());
    } else {
        run_env("cargo", &["test", "--workspace", "--locked"], &pinned)?
    }
    if plan.runs_shots_harness() {
        shots_tests()?;
    }
    datasheet_spike()
}

/// Headless GPU shot harness tests (`pcbcraft-ui-egui` with feature `shots`).
///
/// # Rules
/// - One test thread so `a_render_never_reads_user_state` may probe process `HOME` safely.
fn shots_tests() -> Result<(), String> {
    let pinned = [SOURCE_DATE, ("WGPU_BACKEND", "vulkan")];
    run_env(
        "cargo",
        &[
            "test",
            "-p",
            "pcbcraft-ui-egui",
            "--locked",
            "--features",
            "shots",
            "--",
            "--test-threads=1",
            "shots::",
            "shots::tests::",
            "shots::docs::",
            "shots::swatch_page::",
        ],
        &pinned,
    )
}

/// The plan `cargo xtask ci-select` made for this CI run. Without one, everything runs.
fn ci_plan() -> Result<ci_select::Plan, String> {
    match std::env::var("PCB_CI_PLAN") {
        Ok(text) if !text.trim().is_empty() => {
            let mut plan: ci_select::Plan =
                serde_json::from_str(&text).map_err(|e| format!("PCB_CI_PLAN: {e}"))?;
            plan.strip_standalone_packages();
            Ok(plan)
        }
        _ => Ok(ci_select::Plan::full("no plan given")),
    }
}

/// Prints the plan of a pull request and hands it to the later jobs.
///
/// The first argument is a file with one changed path per line. `--full` asks for
/// everything. `--baseline <file>` says a list of the controls touched on `main`
/// exists; the file has the paths changed since the commit it was made from.
fn ci_select_run(args: &[String]) -> Result<(), String> {
    let root = root()?;
    let list = args
        .first()
        .ok_or("ci-select needs the file of changed paths")?;
    let lines = |file: &String| -> Result<Vec<String>, String> {
        Ok(std::fs::read_to_string(file)
            .map_err(|e| format!("{file}: {e}"))?
            .lines()
            .map(str::to_owned)
            .collect())
    };
    let changed = lines(list)?;
    let baseline = match args.iter().position(|a| a == "--baseline") {
        Some(at) => Some(lines(args.get(at + 1).ok_or("--baseline needs a file")?)?),
        None => None,
    };
    let plan = if args.iter().any(|a| a == "--full") {
        ci_select::Plan::full("asked for")
    } else {
        let output = Command::new("cargo")
            .args(["metadata", "--no-deps", "--format-version", "1", "--locked"])
            .current_dir(&root)
            .stderr(std::process::Stdio::inherit())
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !output.status.success() {
            return Err("cargo metadata failed".into());
        }
        let json = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
        ci_select::select(
            &changed,
            &ci_select::Graph::from_metadata(&json)?,
            &ci_select::story_modules(&root)?,
            baseline.as_deref(),
        )
    };
    let mut plan = plan;
    plan.strip_standalone_packages();
    let text = serde_json::to_string(&plan).map_err(|e| e.to_string())?;
    println!("{text}");
    if let Some(path) = std::env::var_os("GITHUB_OUTPUT") {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(|e| format!("GITHUB_OUTPUT: {e}"))?;
        writeln!(
            file,
            "plan={text}\nwasm={}\nstories={}\nshards={:?}",
            plan.wasm,
            plan.stories != ci_select::Stories::None,
            plan.shards(true),
        )
        .map_err(|e| format!("GITHUB_OUTPUT: {e}"))?;
    }
    Ok(())
}

/// The time every test run sees. See `test`.
const SOURCE_DATE: (&str, &str) = ("SOURCE_DATE_EPOCH", "1700000000");

/// Writes the list of the tests the last nextest run ran to `target/partition/<name>`.
fn record_tests(name: &str) -> Result<(), String> {
    let profile = std::env::var("NEXTEST_PROFILE").unwrap_or_default();
    // Only the `ci` profile writes a report, so a local run has nothing to record.
    if profile != "ci" {
        return Ok(());
    }
    // nextest writes its reports under the workspace even when `CARGO_TARGET_DIR` points elsewhere.
    let junit = root()?
        .join("target")
        .join("nextest")
        .join(&profile)
        .join("junit.xml");
    test_partition::record_ran(&junit, &root()?.join("target").join("partition"), name)
}

/// Writes the list of the tests the run must run to `target/partition/all.txt`.
fn record_all_tests(filter: &str) -> Result<(), String> {
    let output = Command::new("cargo")
        .args([
            "nextest",
            "list",
            "--workspace",
            "--locked",
            "--message-format",
            "json",
            "-E",
            filter,
        ])
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| format!("cargo nextest list: {e}"))?;
    if !output.status.success() {
        return Err("cargo nextest list failed".into());
    }
    let json = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    test_partition::record_all(&json, &root()?.join("target").join("partition"))
}

fn run_in_dir(bin: &str, args: &[&str], dir: &Path) -> Result<(), String> {
    let status = Command::new(bin)
        .args(args)
        .current_dir(dir)
        .status()
        .map_err(|e| format!("{bin} in {}: {e}", dir.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "{bin} {:?} failed in {} (exit {:?})",
            args,
            dir.display(),
            status.code()
        ))
    }
}

/// Run every `a_newcomer_*` story and walk the whole UI, then fail on any
/// control without a tooltip, a story or an id that is not exempted.
///
/// CI splits this: `--shard k/n` runs one part of the stories the plan chose, and
/// `--gate` checks the logs the shards left under `target/e2e-shards`.
fn e2e(args: &[String]) -> Result<(), String> {
    match args {
        [] => {
            let stories = e2e_stories(&ci_select::Plan::full("local run"), None);
            let gate = e2e_gate(&root()?.join("target").join("e2e"), None);
            stories.and(gate)
        }
        [flag, part] if flag == "--shard" => e2e_stories(&ci_plan()?, Some(part)),
        [flag] if flag == "--gate" => e2e_merged_gate(&ci_plan()?),
        _ => Err("usage: cargo xtask e2e [--shard k/n | --gate]".into()),
    }
}

/// Names the folder [`build_story_programs`] filled, for the story that starts them.
const STORY_PROGRAMS: &str = "PCBCRAFT_STORY_PROGRAMS";

/// Builds the two programs the coding agent story starts and returns their folder.
///
/// # Rules
/// - Every run that includes the assistant stories calls this first and passes the folder
///   on as [`STORY_PROGRAMS`]. `cargo test` builds no program of another package.
///
/// # Dependencies
/// - crates/ui-egui/src/e2e/assistant.rs
pub(crate) fn build_story_programs() -> Result<String, String> {
    // Both programs are named: `--bin` filters over all the selected packages.
    cargo(&[
        "build",
        "--locked",
        "-p",
        "pcbcraft-cli",
        "-p",
        "pcbcraft-ui-egui",
        "--bin",
        "pcbcraft-cli",
        "--bin",
        "acp_test_agent",
    ])?;
    let root = root()?;
    let target = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => root.join(dir),
        None => root.join("target"),
    };
    Ok(target.join("debug").to_string_lossy().into_owned())
}

/// Runs the stories of the plan, or the `k/n` part of them.
fn e2e_stories(plan: &ci_select::Plan, shard: Option<&String>) -> Result<(), String> {
    let dir = root()?.join("target").join("e2e");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let touch = dir.join("touched.log");
    let walk = dir.join("walk.log");
    let _ = std::fs::remove_file(&touch);
    let _ = std::fs::remove_file(&walk);
    // Beside the other logs, so the upload of a shard's logs takes it along.
    let slow_log = time_limits::fresh_log(&dir)?;
    let touch_log = touch.to_string_lossy();
    let walk_log = walk.to_string_lossy();
    let mut envs = vec![
        SOURCE_DATE,
        ("PCBCRAFT_E2E_TOUCH_LOG", &*touch_log),
        ("PCBCRAFT_E2E_WALK_LOG", &*walk_log),
        (pcbcraft_clock::SLOW_LOG, &slow_log),
    ];
    let Some(filter) = test_partition::e2e_filter(plan) else {
        println!("e2e: this change needs no story");
        return Ok(());
    };
    let programs = if ["assistant", "assistant_agents"]
        .iter()
        .any(|module| test_partition::runs_story_module(plan, module))
    {
        Some(build_story_programs()?)
    } else {
        None
    };
    if let Some(programs) = &programs {
        envs.push((STORY_PROGRAMS, programs.as_str()));
    }
    if !has_cargo_subcommand("nextest") {
        if shard.is_some() {
            return Err("--shard needs cargo-nextest".into());
        }
        let ran = run_env(
            "cargo",
            &[
                "test",
                "-p",
                "pcbcraft-ui-egui",
                "--locked",
                "--",
                "a_newcomer_",
                "e2e_audit_walk_",
                "the_ui_suite_leaves_the_real_configuration_folder_untouched_",
                "the_library_stories_leave_the_real_configuration_folder_untouched",
                "the_library_editor_stories_leave_the_real_configuration_folder_untouched",
                "the_library_dock_stories_leave_the_real_configuration_folder_untouched",
            ],
            &envs,
        );
        time_limits::warn(&time_limits::read_log(&slow_log));
        return ran;
    }
    let mut args = vec![
        "nextest",
        "run",
        "-p",
        "pcbcraft-ui-egui",
        "--locked",
        "--no-fail-fast",
        "-E",
        &filter,
    ];
    let partition = shard.map(|part| format!("count:{part}"));
    if let Some(partition) = &partition {
        args.extend(["--partition", partition]);
    }
    let ran = run_env("cargo", &args, &envs);
    time_limits::warn(&time_limits::read_log(&slow_log));
    if let Some(part) = shard {
        let number = part.split('/').next().unwrap_or_default();
        record_tests(&format!("e2e-{number}.txt"))?;
        if std::env::var("NEXTEST_PROFILE").as_deref() == Ok("ci") {
            let profile = "ci";
            let src = root()?
                .join("target")
                .join("nextest")
                .join(profile)
                .join("junit.xml");
            let dst = dir.join("junit.xml");
            if src.is_file() {
                std::fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
            }
        }
    }
    ran
}

/// Joins the logs of the shards, adds the controls touched on `main` when only some
/// stories ran, and checks the result.
fn e2e_merged_gate(plan: &ci_select::Plan) -> Result<(), String> {
    let target = root()?.join("target");
    let dir = target.join("e2e");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for name in ["touched.log", "walk.log"] {
        let joined = e2e::join_logs(&target.join("e2e-shards"), name)?;
        std::fs::write(dir.join(name), joined).map_err(|e| format!("{name}: {e}"))?;
    }
    let baseline = match &plan.stories {
        ci_select::Stories::Some(_) => Some(target.join("e2e-baseline").join("touched.log")),
        ci_select::Stories::All | ci_select::Stories::None => None,
    };
    time_limits::warn(&e2e_budget::check_gate(plan, &target.join("e2e-shards"))?);
    e2e_gate(&dir, baseline.as_deref())
}

/// Fails on every time limit the test jobs went over. CI runs this in a job that does
/// not block a merge.
fn time_limits_gate(plan: &ci_select::Plan) -> Result<(), String> {
    let logs = root()?.join("target").join(time_limits::CI_LOGS);
    let mut slow = time_limits::noted(&logs)?;
    // A shard that failed may have left no report; the E2E gate answers for that.
    let e2e = logs.join("e2e");
    if e2e.is_dir() {
        slow.extend(e2e_budget::check_gate(plan, &e2e)?);
    }
    time_limits::fail_on(&slow)
}

/// The control coverage gate over `touched.log` and `walk.log` of `dir`.
fn e2e_gate(dir: &Path, baseline: Option<&Path>) -> Result<(), String> {
    let walk = dir.join("walk.log");
    let walk_text = std::fs::read_to_string(&walk)
        .ok()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("the UI walk wrote no log ({})", walk.display()))?;
    let mut touch_text = std::fs::read_to_string(dir.join("touched.log")).unwrap_or_default();
    if let Some(path) = baseline {
        let main = std::fs::read_to_string(path).map_err(|e| {
            format!(
                "the list of controls touched on main ({}): {e}",
                path.display()
            )
        })?;
        touch_text.push('\n');
        touch_text.push_str(&main);
    }
    let exempt_path = root()?.join("e2e-exemptions.txt");
    let exemptions = match std::fs::read_to_string(&exempt_path) {
        Ok(text) => e2e::Exemptions::parse(&text)?,
        Err(_) => e2e::Exemptions::default(),
    };
    let report = e2e::diff(&walk_text, &touch_text, &exemptions);
    let lines = report.lines();
    let summary = dir.join("report.txt");
    let _ = std::fs::write(&summary, lines.join("\n"));
    println!(
        "e2e gate: {} controls painted, {} gaps (report: {})",
        report.painted,
        lines.len(),
        summary.display()
    );
    for line in &lines {
        eprintln!("{line}");
    }
    if report.is_clean() {
        return Ok(());
    }
    Err(format!(
        "{} controls lack a tooltip, a story or an id; fix them or add a reviewed entry to e2e-exemptions.txt",
        lines.len()
    ))
}

/// True when a program is on PATH.
fn has_program(name: &str) -> bool {
    Command::new(name)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Runs a program in a working directory with extra environment variables.
fn run_env_in(
    dir: &Path,
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
) -> Result<(), String> {
    println!("+ (cd {}) {program} {}", dir.display(), args.join(" "));
    let mut command = Command::new(program);
    command.current_dir(dir).args(args);
    for (key, value) in envs {
        command.env(key, value);
    }
    if command
        .status()
        .map_err(|e| format!("{program} {}: {e}", args.join(" ")))?
        .success()
    {
        Ok(())
    } else {
        Err(format!("{program} {} failed", args.join(" ")))
    }
}

/// The check, the lint, the trunk build and the browser smoke of the browser app.
///
/// # Rules
/// - `--optimize` (or `PCBCRAFT_WASM_OPT=1`) builds the bundle that ships; see `wasm_bundle`.
fn wasm(args: &[String]) -> Result<(), String> {
    wasm_check()?;
    wasm_bundle(args)
}

/// Checks the wasm packages for the wasm32 target and lints them. Dev builds only.
fn wasm_check() -> Result<(), String> {
    let mut args = vec!["check", "--locked", "--target", "wasm32-unknown-unknown"];
    for package in WASM_PACKAGES {
        args.extend(["-p", package]);
    }
    cargo(&args)?;

    let conf = root()?.join("clippy-wasm");
    let mut clippy_args = vec!["clippy", "--locked", "--target", "wasm32-unknown-unknown"];
    for package in WASM_PACKAGES {
        clippy_args.extend(["-p", package]);
    }
    clippy_args.extend(["--lib", "--bins", "--", "-D", "warnings"]);
    run_env(
        "cargo",
        &clippy_args,
        &[("CLIPPY_CONF_DIR", conf.to_str().ok_or("clippy-wasm path")?)],
    )
}

/// Runs a transient of the simulation engine as wasm, under node.
fn sim_wasm() -> Result<(), String> {
    if !has_program("wasm-bindgen-test-runner") {
        return Err("wasm-bindgen-test-runner is not installed: see docs/ci.md".into());
    }
    run_env(
        "cargo",
        &[
            "test",
            "--locked",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "pcbcraft-sim",
            "--test",
            "engine_wasm",
        ],
        &[(
            "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER",
            "wasm-bindgen-test-runner",
        )],
    )
}

/// The attributes of the rust link in `index.html` that pick the shipped profile and turn wasm-opt on.
const OPTIMIZED_ATTRS: &str =
    r#"data-cargo-profile-release="wasm-release" data-wasm-opt-params="-O --all-features""#;
/// What the quick build puts in their place: the cheap profile and no wasm-opt.
const QUICK_ATTRS: &str = r#"data-cargo-profile-release="wasm-quick" data-wasm-opt="0""#;

/// Builds the web bundle with trunk and smoke-tests the page.
///
/// # Rules
/// - By default the bundle is not run through wasm-opt: the pull request job proves that the
///   app builds for wasm32 and starts, and wasm-opt alone took half an hour of it.
/// - `--optimize` or `PCBCRAFT_WASM_OPT=1` builds the optimized bundle exactly as `index.html`
///   describes it. Release, deploy and the nightly use that.
///
/// # Do not
/// - Do not ship the bundle of a default run; it is several times larger.
fn wasm_bundle(args: &[String]) -> Result<(), String> {
    if !has_program("trunk") {
        return Err("trunk is not installed: see apps/pcbcraft-web and docs/ci.md".into());
    }
    let optimize = args.iter().any(|a| a == "--optimize")
        || std::env::var("PCBCRAFT_WASM_OPT").is_ok_and(|v| !v.is_empty() && v != "0");
    let web = root()?.join("apps/pcbcraft-web");
    let build = ["build", "--release", "--public-url", "./"];
    if optimize {
        run_env_in(&web, "trunk", &build, &[])?;
    } else {
        // Trunk reads the wasm-opt switch from the page, so the quick build uses a copy of the
        // page with wasm-opt off. The copy sits next to the page because its links are relative.
        let page = std::fs::read_to_string(web.join("index.html"))
            .map_err(|e| format!("apps/pcbcraft-web/index.html: {e}"))?;
        if !page.contains(OPTIMIZED_ATTRS) {
            return Err(format!(
                "index.html no longer carries {OPTIMIZED_ATTRS}; update xtask"
            ));
        }
        let quick = web.join("index.quick.html");
        std::fs::write(&quick, page.replace(OPTIMIZED_ATTRS, QUICK_ATTRS))
            .map_err(|e| format!("{}: {e}", quick.display()))?;
        let mut quick_args = build.to_vec();
        quick_args.push("index.quick.html");
        let built = run_env_in(&web, "trunk", &quick_args, &[]);
        let _ = std::fs::remove_file(&quick);
        built?;
    }

    if !has_program("node") {
        return Err("node is not installed".into());
    }
    if !web.join("node_modules/playwright").is_dir() {
        run_env_in(&web, "npm", &["ci", "--no-audit", "--no-fund"], &[])?;
        run_env_in(&web, "npx", &["playwright", "install", "chromium"], &[])?;
    }
    run_env_in(&web, "node", &["scripts/smoke-first-frame.mjs"], &[])?;
    Ok(())
}

/// Builds rustdoc with warnings denied. The documentation standard check is `doc_check::run`.
fn docs() -> Result<(), String> {
    run_env(
        "cargo",
        &["doc", "--workspace", "--no-deps", "--locked"],
        &[("RUSTDOCFLAGS", "-D warnings")],
    )
}

/// Runs cargo-deny for licenses, advisories, bans and sources.
fn deny() -> Result<(), String> {
    third_party_licenses::check(&root()?)?;
    if !has_cargo_subcommand("deny") {
        return Err("cargo-deny is not installed: cargo install --locked cargo-deny".into());
    }
    cargo(&["deny", "--workspace", "--all-features", "check"])
}

/// True when the named workspace package has a library target (doctests apply).
fn package_has_lib_target(metadata: &serde_json::Value, package: &str) -> bool {
    let Some(packages) = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
    else {
        return false;
    };
    let Some(entry) = packages
        .iter()
        .find(|p| p.get("name").and_then(serde_json::Value::as_str) == Some(package))
    else {
        return false;
    };
    entry
        .get("targets")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .any(|target| {
            target
                .get("kind")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .any(|kind| kind.as_str() == Some("lib"))
        })
}

/// Reads `cargo metadata` for the workspace without dependencies.
fn workspace_metadata() -> Result<serde_json::Value, String> {
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("cargo metadata failed".into());
    }
    serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
}

fn str_field<'a>(value: &'a serde_json::Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("missing metadata field {key}"))
}

/// Checks that every crate inherits the workspace rust-version and builds with that toolchain.
fn msrv() -> Result<(), String> {
    let metadata = workspace_metadata()?;
    let manifest =
        std::fs::read_to_string(root()?.join("Cargo.toml")).map_err(|e| e.to_string())?;
    let version = manifest
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("rust-version")
                .and_then(|rest| rest.trim().strip_prefix('='))
                .map(|rest| rest.trim().trim_matches('"').to_string())
        })
        .ok_or("workspace Cargo.toml has no rust-version")?;
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing metadata packages")?;
    for package in packages {
        let name = str_field(package, "name")?;
        let declared = package
            .get("rust_version")
            .and_then(serde_json::Value::as_str);
        if name != "xtask" && declared != Some(version.as_str()) {
            return Err(format!(
                "{name} must inherit rust-version {version} from the workspace"
            ));
        }
    }
    let toolchain = format!("+{version}");
    cargo(&[
        &toolchain,
        "check",
        "--workspace",
        "--all-targets",
        "--locked",
    ])
}

/// Fails when a crate depends on a higher layer or a UI crate from below the UI layer.
fn layers() -> Result<(), String> {
    let metadata = workspace_metadata()?;
    let layer = |name: &str| -> Option<u8> {
        match name {
            "pcbcraft-geom" | "pcbcraft-text" | "pcbcraft-calc" | "pcbcraft-clock"
            | "pcbcraft-platform" => Some(0),
            "pcbcraft-doc" | "pcbcraft-library" | "pcbcraft-sim" => Some(1),
            "pcbcraft-rules" | "pcbcraft-io" | "pcbcraft-plugin" => Some(2),
            "pcbcraft-engine" => Some(3),
            "pcbcraft-mcp" | "pcbcraft-ui-egui" => Some(4),
            "pcbcraft" | "pcbcraft-cli" | "pcbcraft-web" => Some(5),
            _ => None,
        }
    };
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing metadata packages")?;
    for package in packages {
        let name = str_field(package, "name")?;
        let Some(level) = layer(name) else {
            continue;
        };
        for dependency in package
            .get("dependencies")
            .and_then(serde_json::Value::as_array)
            .ok_or("missing dependencies")?
        {
            let dep = str_field(dependency, "name")?;
            // Test-only dependencies may reach upward; they never ship.
            if dependency.get("kind").and_then(serde_json::Value::as_str) == Some("dev") {
                continue;
            }
            if layer(dep).is_some_and(|target| target > level)
                || (level < 4
                    && ["egui", "eframe", "wgpu", "winit", "rfd", "craft-ui"].contains(&dep))
            {
                return Err(format!("layer violation: {name} depends on {dep}"));
            }
        }
    }
    println!("dependency layers passed");
    Ok(())
}

/// The repository root, one level above the xtask manifest directory.
fn root() -> Result<PathBuf, String> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?;
    Path::new(&manifest_dir)
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "xtask has no parent directory".into())
}

/// Collects every `.rs` file under a directory, skipping `target`.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// AGENTS.md forbids unsafe and production unwrap/expect/panic/todo/
/// unimplemented/unreachable. The workspace lint table enforces that through
/// clippy; this check makes sure nothing quietly opts out of it.
fn lint_policy() -> Result<(), String> {
    let root = root()?;
    data_task("compliance-lists")?;
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).map_err(|e| e.to_string())?;
    if !manifest.contains("unsafe_code = \"forbid\"") {
        return Err("workspace lints must keep unsafe_code = \"forbid\"".into());
    }
    for lint in REQUIRED_DENY {
        if !manifest.contains(&format!("{lint} = \"deny\"")) {
            return Err(format!(
                "workspace clippy lints must keep {lint} = \"deny\""
            ));
        }
    }
    // The browser has no standard-library clock (issue 750): clippy.toml must
    // keep banning the two calls that panic there, and only crates/clock may opt out.
    let clippy_config = std::fs::read_to_string(root.join("clippy.toml")).unwrap_or_default();
    for banned in ["std::time::SystemTime::now", "std::time::Instant::now"] {
        if !clippy_config.contains(banned) {
            return Err(format!(
                "clippy.toml must keep banning {banned} in disallowed-methods (it panics in the browser)"
            ));
        }
    }
    let metadata = workspace_metadata()?;
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing metadata packages")?;
    let mut problems = Vec::new();
    for package in packages {
        let name = str_field(package, "name")?;
        let path = str_field(package, "manifest_path")?;
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let inherits = text
            .split("[lints]")
            .nth(1)
            .is_some_and(|rest| rest.trim_start().starts_with("workspace = true"));
        if !inherits {
            problems.push(format!("{name}: Cargo.toml needs [lints] workspace = true"));
        }
    }
    let mut files = Vec::new();
    for dir in ["crates", "apps", "xtask"] {
        rust_files(&root.join(dir), &mut files)?;
    }
    for file in files {
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        for (number, line) in text.lines().enumerate() {
            let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            let attribute = compact.starts_with("#[") || compact.starts_with("#![");
            let opts_out = attribute
                && (compact.contains("allow(") || compact.contains("expect("))
                && (compact.contains("unsafe_code")
                    || REQUIRED_DENY
                        .iter()
                        .any(|lint| compact.contains(&format!("clippy::{lint}"))));
            let clock_opt_out = attribute
                && compact.contains("allow(")
                && compact.contains("clippy::disallowed_methods")
                && !file.ends_with("crates/clock/src/lib.rs");
            if opts_out || clock_opt_out {
                problems.push(format!(
                    "{}:{}: lint opt-out is not allowed: {}",
                    file.strip_prefix(&root).unwrap_or(&file).display(),
                    number + 1,
                    line.trim()
                ));
            }
        }
    }
    if problems.is_empty() {
        println!("lint policy passed");
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

/// The value after a `--key` argument, if present.
fn option_value(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// App arguments for one screenshot view, forwarding `--sheet PAGE` to schematic captures.
fn view_capture_args(view_args: &[&str], sheet: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = view_args.iter().map(|s| (*s).to_string()).collect();
    let schematic = view_args
        .windows(2)
        .any(|w| w[0] == "--tab" && w[1] == "schematic");
    let has_sheet_page = view_args
        .iter()
        .enumerate()
        .any(|(i, a)| *a == "--sheet" && view_args.get(i + 1).is_some_and(|n| !n.starts_with('-')));
    if schematic
        && sheet.is_some()
        && !has_sheet_page
        && let Some(page) = sheet
    {
        out.push("--sheet".into());
        out.push(page.into());
    }
    out
}

/// Capture UI shots: headless catalog runner by default; `--window` keeps a
/// short real-window smoke path that needs a display (Xvfb in CI).
fn screenshots(args: &[String]) -> Result<(), String> {
    let root = root()?;
    let out = option_value(args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target").join("screenshots"));
    let out = if out.is_absolute() {
        out
    } else {
        root.join(out)
    };
    if !args.iter().any(|a| a == "--window") {
        cargo(&["build", "--locked", "-p", "pcbcraft", "--features", "shots"])?;
        let target = std::env::var("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| root.join("target"));
        let bin = option_value(args, "--bin")
            .map(PathBuf::from)
            .unwrap_or_else(|| target.join("debug").join("pcbcraft"));
        let out_arg = out.to_string_lossy().into_owned();
        println!("+ {} --shot-run --out {}", bin.display(), out_arg);
        let status = Command::new(&bin)
            .args(["--shot-run", "--out", &out_arg])
            .current_dir(&root)
            .env("WGPU_BACKEND", "vulkan")
            .status()
            .map_err(|e| format!("{}: {e}", bin.display()))?;
        if status.success() {
            return Ok(());
        }
        return Err(format!("shot-run exited with {status}"));
    }
    let sheet = option_value(args, "--sheet");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let bin = match option_value(args, "--bin") {
        Some(bin) => PathBuf::from(bin),
        None => {
            cargo(&["build", "--locked", "-p", "pcbcraft"])?;
            let target = std::env::var("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| root.join("target"));
            target.join("debug").join("pcbcraft")
        }
    };
    let mut failed = Vec::new();
    for (stem, view_args) in WINDOW_SMOKE {
        let png = out.join(format!("{stem}.png"));
        let _ = std::fs::remove_file(&png);
        let png_arg = png.to_string_lossy().into_owned();
        let mut full = view_capture_args(view_args, sheet.as_deref());
        full.extend(
            ["--size", CAPTURE_SIZE, "--capture", &png_arg]
                .into_iter()
                .map(str::to_owned),
        );
        // A fresh configuration folder per view, so saved preferences (left tab, recents)
        // never leak from one capture into the next or from the person running this.
        let scratch = out.join(".config").join(stem);
        let (config, data) = (scratch.join("config"), scratch.join("data"));
        let _ = std::fs::remove_dir_all(&scratch);
        for dir in [&config, &data] {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        println!("+ {} {}", bin.display(), full.join(" "));
        let mut child = Command::new(&bin)
            .args(full)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_DATA_HOME", &data)
            .current_dir(&root)
            .spawn()
            .map_err(|e| format!("{}: {e}", bin.display()))?;
        let started = pcbcraft_clock::instant_now();
        let finished = loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => break Some(status),
                None if started.elapsed() > Duration::from_secs(90) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                None => std::thread::sleep(Duration::from_millis(200)),
            }
        };
        match finished {
            Some(status) if status.success() && png.is_file() => {
                println!("captured {}", png.display());
            }
            Some(status) => failed.push(format!("{stem}: exited with {status} and no image")),
            None => failed.push(format!("{stem}: timed out after 90 s")),
        }
    }
    let _ = std::fs::remove_dir_all(out.join(".config"));
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("\n"))
    }
}

/// Portable crates that must build for wasm32 (short names; the package is
/// `pcbcraft-<name>`).
const PORTABLE_CRATES: [&str; 15] = [
    "geom",
    "doc",
    "calc",
    "rules",
    "sim",
    "text",
    "clock",
    "io",
    "engine",
    "mcp",
    "ui-egui",
    "library",
    "plugin",
    "portal",
    "publication",
];

/// Reads the revision of the shared `craft-libs` git dependency from a workspace manifest.
fn craft_libs_rev(manifest: &str) -> Option<String> {
    let line = manifest
        .lines()
        .find(|l| l.contains("craft-libs") && l.contains("rev"))?;
    let after = line.split("rev").nth(1)?;
    let start = after.find('"')? + 1;
    let len = after.get(start..)?.find('"')?;
    Some(after.get(start..start + len)?.to_string())
}

/// The portable crates must keep building for the browser. Also reports the shared
/// library revision and warns when a sibling checkout pins a different one.
fn wasm_deps() -> Result<(), String> {
    let root = root()?;
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).map_err(|e| e.to_string())?;
    match craft_libs_rev(&manifest) {
        Some(rev) => {
            println!("craft-libs revision pinned here: {rev}");
            let sibling = match std::env::var("SOLIDCRAFT_DIR") {
                Ok(dir) => PathBuf::from(dir),
                Err(_) => root.join("..").join("solidcraft"),
            };
            if let Ok(other) = std::fs::read_to_string(sibling.join("Cargo.toml")) {
                match craft_libs_rev(&other) {
                    Some(theirs) if theirs != rev => println!(
                        "warning: craft-libs revision differs from the sibling checkout ({theirs}); align them"
                    ),
                    Some(_) => println!("craft-libs revision matches the sibling checkout"),
                    None => {}
                }
            }
        }
        None => println!("warning: no craft-libs revision found in Cargo.toml"),
    }
    // A crate that is not in this checkout yet is skipped, so the list can name
    // crates that land on other branches first.
    let names: Vec<String> = PORTABLE_CRATES
        .iter()
        .filter(|name| root.join("crates").join(name).join("Cargo.toml").is_file())
        .map(|name| format!("pcbcraft-{name}"))
        .collect();
    let mut args = vec!["check", "--locked", "--target", "wasm32-unknown-unknown"];
    for name in &names {
        args.extend(["-p", name]);
    }
    cargo(&args)
}

/// Stage 1 of CI: the cheap checks in order, one result per step. `--json` adds the
/// result array as the last line. Every step runs; the exit code is non-zero if any failed.
fn lint_stage(args: &[String]) -> Result<(), String> {
    let root = root()?;
    let results = vec![
        lint::timed("conflict-markers", || lint::conflict_markers(&root)),
        lint::timed("workflows", || lint::workflows(&root)),
        lint::timed("release-signing", || release_signing::run(&root)),
        lint::timed("status-refresh-doc", || status_refresh_doc::run(&root)),
        lint::timed("ci-contract", || ci_contract::check(&root)),
        lint::timed("releasing-guide", || lint::releasing_guide(&root)),
        lint::timed("fmt", fmt),
        lint::timed("policy", lint_policy),
        lint::timed("packaging-id", || packaging_id::run(&root)),
        lint::timed("layers", layers),
        lint::timed("docs-check", || doc_check::run(&[])),
        lint::timed("guide-check", || guide_check::run(&[])),
        lint::timed("strings-check", || strings(Some("check"))),
        lint::timed("tooltips", || tooltips::run(&[String::from("--strict")])),
    ];
    if args.iter().any(|a| a == "--json") {
        println!("{}", lint::to_json(&results));
    }
    let failed: Vec<&str> = results
        .iter()
        .filter(|r| !r.ok)
        .map(|r| r.step.as_str())
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("lint failed: {}", failed.join(", ")))
    }
}

/// Dispatches the subcommand named on the command line; `ci` is the default.
pub fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let action = args.first().map(String::as_str).unwrap_or("ci");
    match action {
        "ci" => {
            layers()?;
            lint_policy()?;
            fmt()?;
            clippy()?;
            test(false)?;
            wasm(&[])?;
            docs()?;
            doc_check::run(&[])?;
            guide_check::run(&[])?;
            data_task("registry-check")?;
        }
        "policy" => {
            layers()?;
            lint_policy()?;
        }
        "layers" => layers()?,
        "lint" => lint_stage(args.get(1..).unwrap_or(&[]))?,
        "changeset" => changeset::run_changeset(&root()?, args.get(1..).unwrap_or(&[]))?,
        "changelog" => changeset::run_changelog(&root()?, args.get(1..).unwrap_or(&[]))?,
        "wasm-deps" => wasm_deps()?,
        "sim-wasm" => sim_wasm()?,
        "fmt" => fmt()?,
        "clippy" => clippy()?,
        "test" => test(args.iter().any(|a| a == "--without-stories"))?,
        "datasheet-spike" => datasheet_spike()?,
        "bench" => bench()?,
        "coverage" => coverage::run(&root()?, args.get(1..).unwrap_or(&[]))?,
        "e2e" => e2e(args.get(1..).unwrap_or(&[]))?,
        "time-limits" => time_limits_gate(&ci_plan()?)?,
        "ci-select" => ci_select_run(args.get(1..).unwrap_or(&[]))?,
        "test-standards" => test_standards::run(&root()?, args.get(1..).unwrap_or(&[]))?,
        "a11y" => a11y_gate()?,
        "i18n" => i18n_gate(args.get(1..).unwrap_or(&[]))?,
        "wasm" => wasm(args.get(1..).unwrap_or(&[]))?,
        "wasm-check" => wasm_check()?,
        "wasm-bundle" => wasm_bundle(args.get(1..).unwrap_or(&[]))?,
        "docs" if args.get(1).map(String::as_str) == Some("check") => {
            doc_check::run(args.get(2..).unwrap_or(&[]))?;
        }
        "docs" => docs()?,
        "guide-check" => guide_check::run(args.get(1..).unwrap_or(&[]))?,
        "tooltips" => tooltips::run(args.get(1..).unwrap_or(&[]))?,
        "deny" => deny()?,
        "third-party-licenses" => {
            third_party_licenses::run(&root()?, args.get(1..).unwrap_or(&[]))?;
        }
        "msrv" => msrv()?,
        "strings" => strings(args.get(1).map(String::as_str))?,
        "showcase" => data_task("showcase")?,
        "status-data" => status_data::run(args.get(1..).unwrap_or(&[]), &root()?)?,
        "screenshots" => screenshots(args.get(1..).unwrap_or(&[]))?,
        "bless-parity" => {
            run_env(
                "cargo",
                &["test", "-p", "pcbcraft-engine", "--test", "parity"],
                &[("PCBCRAFT_BLESS", "1")],
            )?;
            run_env(
                "cargo",
                &[
                    "test",
                    "-p",
                    "pcbcraft-engine",
                    "--test",
                    "m6_artifact_goldens",
                ],
                &[("PCBCRAFT_BLESS", "1")],
            )?;
        }
        "board3d-bench" => board3d_bench()?,
        "help" | "--help" | "-h" => println!("{USAGE}"),
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// `a11y` runs the accessibility tests of ui-egui and prints the per-screen table.
fn a11y_gate() -> Result<(), String> {
    let dir = root()?.join("target").join("a11y");
    let _ = std::fs::remove_file(dir.join("report.json"));
    let mut args = vec!["test", "-p", "pcbcraft-ui-egui", "--lib", "--"];
    args.extend(a11y::FILTERS);
    let result = run_env(
        "cargo",
        &args,
        &[("PCBCRAFT_A11Y_REPORT", &dir.to_string_lossy())],
    );
    if let Ok(report) = std::fs::read_to_string(dir.join("report.json")) {
        let table = a11y::table(&report)?;
        println!("{table}");
        if let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") {
            let _ = std::fs::write(&path, format!("### Accessibility by screen\n\n{table}\n"));
        }
    }
    result
}

/// `i18n` runs the text checks of `i18n.rs`, then the pseudo-locale and font tests in ui-egui.
fn i18n_gate(args: &[String]) -> Result<(), String> {
    i18n::run(&root()?, args)?;
    if args.iter().any(|a| a == "--write") {
        return Ok(());
    }
    let report = root()?.join("target").join("i18n");
    run_env(
        "cargo",
        &[
            "test",
            "-p",
            "pcbcraft-ui-egui",
            "--lib",
            "--",
            "e2e::i18n::",
        ],
        &[("PCBCRAFT_I18N_REPORT", &report.to_string_lossy())],
    )
}

/// `strings extract` prints every catalog key with its English text.
/// `strings check` fails on a malformed or duplicated key in en.json, a
/// translation file with unknown keys or changed placeholders, a `t!("key")`
/// in ui-egui that en.json lacks, or a string literal inside a function that
/// strings/converted-fns.txt lists as converted.
fn strings(mode: Option<&str>) -> Result<(), String> {
    use pcbcraft_text::ENGLISH;
    match mode {
        Some("extract") => {
            for line in extract_english_lines(ENGLISH)? {
                println!("{line}");
            }
            Ok(())
        }
        Some("check") => {
            let root = root()?;
            let english_path = root.join("crates/text/strings/en.json");
            let english_json = std::fs::read_to_string(&english_path).map_err(|e| e.to_string())?;
            let strings_dir = root.join("crates/text/strings");
            let ui_src = root.join("crates/ui-egui/src");
            let count = check_strings_with(&english_json, &strings_dir, &ui_src)?;
            println!("strings check: {count} keys, catalog clean");
            Ok(())
        }
        _ => Err("usage: cargo xtask strings extract|check".into()),
    }
}

fn extract_english_lines(english_json: &str) -> Result<Vec<String>, String> {
    let (english, errors) = pcbcraft_text::parse_json(english_json);
    if !errors.is_empty() {
        let msgs: Vec<String> = errors.iter().map(|e| format!("en.json {e}")).collect();
        return Err(msgs.join("\n"));
    }
    Ok(english
        .into_iter()
        .map(|(key, value)| format!("{key} = {value}"))
        .collect())
}

/// Compare locale files and `t!("…")` uses in ui-egui against one English catalog
/// snapshot. `english_json` must be the on-disk `strings/en.json`, not the compile-time
/// embed, so a cached `pcbcraft-text` build cannot drift from the catalog files.
fn check_strings_with(
    english_json: &str,
    strings_dir: &Path,
    ui_src: &Path,
) -> Result<usize, String> {
    use pcbcraft_text::{parse, parse_json, placeholders, scan};
    let (english, errors) = parse_json(english_json);
    let mut problems: Vec<String> = errors.iter().map(|e| format!("en.json {e}")).collect();
    let mut seen = std::collections::BTreeMap::new();
    for (key, value) in &english {
        if seen.insert(key.clone(), value.clone()).is_some() {
            problems.push(format!("en.json: duplicate key `{key}`"));
        }
    }
    let entries = std::fs::read_dir(strings_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".txt") || name == "converted-fns.txt" || name == "i18n-ratchet.txt" {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let (lines, errors) = parse(&text);
        problems.extend(errors.iter().map(|e| format!("{name} {e}")));
        for (key, value) in lines {
            match seen.get(&key) {
                None => problems.push(format!("{name}: key `{key}` is not in en.json")),
                Some(base) if placeholders(base) != placeholders(&value) => {
                    problems.push(format!("{name}: `{key}` changes the placeholders"));
                }
                Some(_) => {}
            }
        }
    }
    let mut files = Vec::new();
    collect_rs(ui_src, ui_src, &mut files)?;
    problems.extend(scan::problems(english_json, &files));
    if problems.is_empty() {
        Ok(english.len())
    } else {
        Err(problems.join("\n"))
    }
}

fn collect_rs(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(base, &path, out)?;
        } else if path.extension().is_some_and(|x| x == "rs") {
            let name = path
                .strip_prefix(base)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .into_owned();
            out.push((
                name,
                std::fs::read_to_string(&path).map_err(|e| e.to_string())?,
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod doctest_package_tests {
    use super::package_has_lib_target;

    const METADATA: &str = r#"{"packages":[
        {"name":"pcbcraft-web","targets":[{"kind":["lib"]},{"kind":["bin"]}]},
        {"name":"pcbcraft-cli","targets":[{"kind":["bin"]}]},
        {"name":"pcbcraft-engine","targets":[{"kind":["lib"]}]}
    ]}"#;

    #[test]
    fn partial_plans_include_apps_with_a_library_target() -> Result<(), String> {
        let metadata: serde_json::Value =
            serde_json::from_str(METADATA).map_err(|e| e.to_string())?;
        assert!(package_has_lib_target(&metadata, "pcbcraft-web"));
        assert!(!package_has_lib_target(&metadata, "pcbcraft-cli"));
        assert!(package_has_lib_target(&metadata, "pcbcraft-engine"));
        Ok(())
    }
}

#[cfg(test)]
mod screenshot_args_tests {
    use super::view_capture_args;

    #[test]
    fn schematic_screenshot_args_forward_each_sheet_page() {
        let schematic = &["--sample", "--tab", "schematic"];
        for page in ["Main", "Compute", "2"] {
            let args = view_capture_args(schematic, Some(page));
            assert!(
                args.windows(2).any(|w| w[0] == "--sheet" && w[1] == page),
                "each page name is forwarded: {args:?}"
            );
        }
    }

    #[test]
    fn layout_screens_keep_a_bare_sheet_flag() {
        let layout = &["--sample", "--tab", "pcb", "--sheet"];
        let args = view_capture_args(layout, Some("ignored"));
        assert!(
            !args.iter().any(|a| a == "ignored"),
            "layout views already name --sheet for the bottom panel"
        );
    }

    #[test]
    fn legacy_view_stems_each_have_a_catalog_shot() -> Result<(), String> {
        let catalog = std::fs::read_to_string(super::root()?.join("docs/shots/catalog.toml"))
            .map_err(|e| e.to_string())?;
        for (stem, _) in super::VIEWS {
            let needle = format!("id = \"{stem}\"");
            assert!(catalog.contains(&needle), "catalog missing shot id {stem}");
        }
        Ok(())
    }

    #[test]
    fn showcase_probe_screenshots_open_analyze_scope_and_the_power_page() -> Result<(), String> {
        let catalog = std::fs::read_to_string(super::root()?.join("docs/shots/catalog.toml"))
            .map_err(|e| e.to_string())?;
        assert!(catalog.contains("id = \"showcase-analyze\""));
        assert!(catalog.contains("analyze:scope"));
        assert!(catalog.contains("id = \"showcase-schematic-probes\""));
        assert!(catalog.contains("page:Power"));
        Ok(())
    }
}

#[cfg(test)]
mod strings_tests {
    use super::{check_strings_with, extract_english_lines};

    #[test]
    fn strings_check_fails_on_a_duplicate_json_key() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dup = r#"{"app.name": "PCBCraft", "app.name": "Duplicate"}"#;
        let err = check_strings_with(dup, dir.path(), dir.path())
            .err()
            .ok_or_else(|| "expected duplicate key to fail".to_string())?;
        assert!(
            err.contains("duplicate key `app.name`"),
            "expected duplicate key error, got: {err}"
        );
        Ok(())
    }

    #[test]
    fn strings_check_fails_on_a_malformed_json_catalog() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let malformed = r#"{"app.name": "PCBCraft""#;
        let err = check_strings_with(malformed, dir.path(), dir.path())
            .err()
            .ok_or_else(|| "expected malformed JSON to fail".to_string())?;
        assert!(
            err.contains("en.json"),
            "expected en.json parse error, got: {err}"
        );
        Ok(())
    }

    #[test]
    fn strings_extract_from_json_matches_the_key_list() -> Result<(), String> {
        let lines = extract_english_lines(pcbcraft_text::ENGLISH)?;
        let keys: Vec<(String, String)> = pcbcraft_text::parse_json(pcbcraft_text::ENGLISH).0;
        assert_eq!(lines.len(), keys.len());
        assert_eq!(
            lines.first().map(String::as_str),
            Some("language.name = English")
        );
        Ok(())
    }
}
