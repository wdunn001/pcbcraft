//! Wall-clock limits of tests: warnings in the test jobs, failures in a job that does not block.
//!
//! A slow hosted runner must not fail good code. A test notes a step over its limit
//! with [`pcbcraft_clock::time_limit`], `xtask` collects the notes of a run in one
//! log and prints them as warnings, and `cargo xtask time-limits` fails on them and
//! on slow E2E tests. A hung test is still stopped by `.config/nextest.toml`.
//!
//! # Contract
//! - A run's log is `slow.log`. The CI test jobs upload it, and the `Time limits`
//!   job downloads the logs and the E2E JUnit reports under [`CI_LOGS`].
//!
//! # Dependencies
//! - crates/clock/src/lib.rs
//! - xtask/src/e2e_budget.rs
//! - .github/workflows/ci.yml
use crate::e2e::join_logs;
use std::path::Path;

/// The name of a run's log of slow steps.
pub const LOG: &str = "slow.log";

/// Where the `Time limits` job puts what the test jobs uploaded, under `target/`.
pub const CI_LOGS: &str = "slow-logs";

/// Removes the log of an earlier run in `folder` and returns the path for this one.
pub fn fresh_log(folder: &Path) -> Result<String, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let log = folder.join(LOG);
    match std::fs::remove_file(&log) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", log.display()))
        }
        _ => Ok(log.to_string_lossy().into_owned()),
    }
}

/// The lines of the log `path` names; none when nothing was slow.
pub fn read_log(path: &str) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// Prints each slow step as a warning, which GitHub shows on the run and the pull request.
pub fn warn(slow: &[String]) {
    for line in slow {
        println!("{}", annotation(line));
    }
}

fn annotation(line: &str) -> String {
    let escaped = line
        .replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A");
    format!("::warning title=Time limit::{escaped}")
}

/// Fails with the slow steps, one a line. For the runs where a time limit is hard.
pub fn fail_on(slow: &[String]) -> Result<(), String> {
    if slow.is_empty() {
        Ok(())
    } else {
        Err(format!("over the time limit:\n{}", slow.join("\n")))
    }
}

/// Every slow step the test jobs left under `target/slow-logs`.
pub fn noted(folder: &Path) -> Result<Vec<String>, String> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    Ok(join_logs(folder, LOG)?.lines().map(str::to_owned).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_log_forgets_the_run_before() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let log = fresh_log(dir.path())?;
        std::fs::write(&log, "old\n").map_err(|e| e.to_string())?;
        assert_eq!(read_log(&fresh_log(dir.path())?), Vec::<String>::new());
        Ok(())
    }

    #[test]
    fn slow_steps_of_every_job_are_found_and_fail_the_hard_check() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        for (job, line) in [("e2e", "walk took 7s\n"), ("unit", "parse took 3s\n")] {
            let folder = dir.path().join(job);
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            std::fs::write(folder.join(LOG), line).map_err(|e| e.to_string())?;
        }
        let slow = noted(dir.path())?;
        assert_eq!(slow, ["walk took 7s", "parse took 3s"]);
        assert_eq!(
            fail_on(&slow),
            Err("over the time limit:\nwalk took 7s\nparse took 3s".to_owned())
        );
        assert_eq!(fail_on(&noted(&dir.path().join("none"))?), Ok(()));
        Ok(())
    }

    #[test]
    fn a_warning_stays_on_one_line() {
        assert_eq!(
            annotation("50%\nmore"),
            "::warning title=Time limit::50%25%0Amore"
        );
    }
}
