//! Keeps release signing docs and workflow wiring aligned with repository secrets.
//!
//! # Rules
//! - Every secret declared in `.github/workflows/build-dist.yml` must appear in `docs/ci.md`.
//! - Signing secrets may only reach steps through step `env`, never inside a `run:` script.
//! - Signing helper scripts must not enable shell tracing (`set -x`).
//!
//! # Dependencies
//! - .github/workflows/build-dist.yml
//! - docs/ci.md
//! - .github/scripts/sign-macos.sh
//! - .github/scripts/sign-windows.ps1
//! - xtask/src/lint.rs
//!
//! # Do not
//! - Add a YAML parser; line rules are enough for workflow files.
use std::path::Path;

const WORKFLOW: &str = ".github/workflows/build-dist.yml";
const CI_DOC: &str = "docs/ci.md";
const MACOS_SCRIPT: &str = ".github/scripts/sign-macos.sh";
const WINDOWS_SCRIPT: &str = ".github/scripts/sign-windows.ps1";

const DOC_PHRASES: [&str; 5] = [
    "stapled",
    "signtool verify /pa",
    "codesign --verify --deep --strict",
    "spctl --assess",
    "xcrun stapler validate",
];

/// Fails when signing docs or workflow wiring drift from the rules above.
pub fn run(root: &Path) -> Result<(), String> {
    let workflow = read(root, WORKFLOW)?;
    let docs = read(root, CI_DOC)?;
    let macos = read(root, MACOS_SCRIPT)?;
    let windows = read(root, WINDOWS_SCRIPT)?;
    let problems = check_all(
        &docs,
        &workflow,
        &[
            MACOS_SCRIPT,
            macos.as_str(),
            WINDOWS_SCRIPT,
            windows.as_str(),
        ],
    );
    if problems.is_empty() {
        println!("release signing docs and workflow check passed");
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    std::fs::read_to_string(&path).map_err(|e| format!("{rel}: {e}"))
}

/// Collects every problem in one pass so callers can unit-test the logic.
pub fn check_all(docs: &str, workflow: &str, scripts: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    if !docs.contains("## Signing") && !docs.contains("### Signing") {
        out.push("docs/ci.md needs a Signing section (## or ###)".into());
    }
    for phrase in DOC_PHRASES {
        if !docs.contains(phrase) {
            out.push(format!("docs/ci.md must mention `{phrase}`"));
        }
    }
    if !docs.to_lowercase().contains("tarball") || !docs.contains("staple") {
        out.push(
            "docs/ci.md must say tarball release binaries are signed but cannot be stapled".into(),
        );
    }
    let secrets = signing_secret_names(workflow);
    for name in &secrets {
        if !docs.contains(name) {
            out.push(format!(
                "docs/ci.md must name the repository secret `{name}` used by {WORKFLOW}"
            ));
        }
    }
    out.extend(secrets_in_run_scripts(workflow));
    out.extend(shell_tracing_in_scripts(scripts));
    out
}

/// Reads secret ids under `workflow_call` → `secrets:` in the workflow file.
pub fn signing_secret_names(workflow: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_call = false;
    let mut in_secrets = false;
    let mut secrets_indent: Option<usize> = None;
    for line in workflow.lines() {
        if line.starts_with("  workflow_call:") {
            in_call = true;
            in_secrets = false;
            secrets_indent = None;
            continue;
        }
        if in_call && line.starts_with("on:") && !line.contains("workflow_call") {
            break;
        }
        if !in_call {
            continue;
        }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if trimmed.starts_with("secrets:") && trimmed == "secrets:" {
            in_secrets = true;
            secrets_indent = Some(indent);
            continue;
        }
        if in_secrets && secrets_indent.is_some_and(|base| indent <= base && !trimmed.is_empty()) {
            in_secrets = false;
            continue;
        }
        if in_secrets
            && !trimmed.contains(' ')
            && let Some(name) = trimmed.strip_suffix(':').filter(|s| {
                !s.is_empty()
                    && s.chars()
                        .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
            })
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Flags `${{ secrets.NAME }}` that appears inside a step `run:` block.
pub fn secrets_in_run_scripts(workflow: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut in_run = false;
    let mut run_indent = 0usize;
    for (number, line) in workflow.lines().enumerate() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let run_key = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        if run_key.starts_with("run:") {
            in_run = true;
            run_indent = indent;
            let rest = run_key.strip_prefix("run:").unwrap_or_default().trim();
            let block_scalar = rest.is_empty() || rest.starts_with('|') || rest.starts_with('>');
            if !block_scalar {
                if rest.contains("${{ secrets.") {
                    problems.push(format!(
                        "{WORKFLOW}:{}: signing secret interpolated in one-line run script",
                        number + 1
                    ));
                }
                in_run = false;
            }
            continue;
        }
        if in_run && !trimmed.is_empty() && indent <= run_indent {
            in_run = false;
        } else if in_run && line.contains("${{ secrets.") {
            problems.push(format!(
                "{WORKFLOW}:{}: signing secret interpolated inside a run script",
                number + 1
            ));
            in_run = false;
        }
    }
    problems
}

/// Fails when a signing shell script turns tracing on with `set -x` or `set -o xtrace`.
pub fn shell_tracing_in_scripts(scripts: &[&str]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut i = 0usize;
    while i + 1 < scripts.len() {
        let path = scripts[i];
        let text = scripts[i + 1];
        i += 2;
        if path.ends_with(".sh") {
            for (number, line) in text.lines().enumerate() {
                if line_enables_shell_tracing(line) {
                    problems.push(format!(
                        "{path}:{}: signing script must not enable shell tracing (set -x or set -o xtrace)",
                        number + 1
                    ));
                }
            }
        }
    }
    problems
}

/// True when a bash `set` line turns xtrace on, not off with `set +x`.
fn line_enables_shell_tracing(line: &str) -> bool {
    let line = line.split('#').next().unwrap_or("").trim();
    let Some(after_set) = line.strip_prefix("set") else {
        return false;
    };
    if let Some(next) = after_set.chars().next()
        && (next.is_ascii_alphanumeric() || next == '_')
    {
        return false;
    }
    let after_set = after_set.trim_start();
    let after_lower = after_set.to_lowercase();
    if after_lower.starts_with("-o") {
        let opt = after_lower
            .strip_prefix("-o")
            .unwrap_or_default()
            .trim_start();
        return opt.starts_with("xtrace");
    }
    if after_lower.starts_with("+o") {
        return false;
    }
    if let Some(rest) = after_set.strip_prefix('-') {
        let flags: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        return flags.contains('x');
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_WORKFLOW_CLEAN: &str = r#"on:
  workflow_call:
    secrets:
      WINDOWS_CERTIFICATE:
        required: false
      APPLE_TEAM_ID:
        required: false
jobs:
  native:
    steps:
      - name: Sign Windows binaries
        env:
          WINDOWS_CERTIFICATE: ${{ secrets.WINDOWS_CERTIFICATE }}
        run: ./sign.ps1
"#;

    const SAMPLE_WORKFLOW_SECRET_IN_RUN: &str = r#"on:
  workflow_call:
    secrets:
      WINDOWS_CERTIFICATE:
        required: false
jobs:
  native:
    steps:
      - run: echo ${{ secrets.WINDOWS_CERTIFICATE }}
"#;

    const SAMPLE_DOC: &str = r#"
### Signing

Repository secrets: WINDOWS_CERTIFICATE, WINDOWS_CERTIFICATE_PASSWORD, APPLE_CERTIFICATE,
APPLE_CERTIFICATE_PASSWORD, APPLE_CODESIGN_IDENTITY, APPLE_ID, APPLE_APP_SPECIFIC_PASSWORD,
APPLE_TEAM_ID, APPLE_NOTARY_KEY, APPLE_NOTARY_KEY_ID, APPLE_NOTARY_ISSUER_ID.

The macOS tarball carries signed binaries; a tarball cannot be stapled. Only the dmg is stapled.

On a clean machine: signtool verify /pa, codesign --verify --deep --strict, spctl --assess,
xcrun stapler validate.
"#;

    #[test]
    fn every_declared_secret_must_appear_in_the_docs() {
        let bad_doc = SAMPLE_DOC.replace("APPLE_TEAM_ID", "");
        let problems = check_all(&bad_doc, SAMPLE_WORKFLOW_CLEAN, &[]);
        assert!(
            problems.iter().any(|p| p.contains("APPLE_TEAM_ID")),
            "{problems:?}"
        );
    }

    #[test]
    fn secrets_inside_a_run_block_are_rejected() {
        let problems = secrets_in_run_scripts(SAMPLE_WORKFLOW_SECRET_IN_RUN);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("run script"), "{}", problems[0]);
    }

    const SAMPLE_WORKFLOW_SECRET_IN_FOLDED_RUN: &str = r#"on:
  workflow_call:
    secrets:
      APPLE_CERTIFICATE:
        required: false
jobs:
  native:
    steps:
      - run: |-
          echo ${{ secrets.APPLE_CERTIFICATE }}
"#;

    #[test]
    fn a_signing_shell_script_with_set_x_is_rejected() {
        let script = "#!/bin/bash\nset -euo pipefail\nset -x\necho hi\n";
        let problems = shell_tracing_in_scripts(&[MACOS_SCRIPT, script]);
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn a_signing_shell_script_with_set_euxo_pipefail_is_rejected() {
        let script = "#!/bin/bash\nset -euxo pipefail\necho hi\n";
        let problems = shell_tracing_in_scripts(&[MACOS_SCRIPT, script]);
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn set_plus_x_does_not_count_as_tracing() {
        let script = "#!/bin/bash\nset +x\necho hi\n";
        let problems = shell_tracing_in_scripts(&[MACOS_SCRIPT, script]);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn secrets_inside_a_folded_run_block_are_rejected() {
        let problems = secrets_in_run_scripts(SAMPLE_WORKFLOW_SECRET_IN_FOLDED_RUN);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("run script"), "{}", problems[0]);
    }

    #[test]
    fn secrets_inside_a_folded_run_gt_block_are_rejected() {
        let workflow = r#"jobs:
  j:
    steps:
      - run: >-
          echo ${{ secrets.APPLE_CERTIFICATE }}
"#;
        let problems = secrets_in_run_scripts(workflow);
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn set_o_xtrace_is_rejected() {
        let script = "#!/bin/bash\nset -o xtrace\necho hi\n";
        let problems = shell_tracing_in_scripts(&[MACOS_SCRIPT, script]);
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn a_complete_doc_and_workflow_passes() {
        let secrets = signing_secret_names(SAMPLE_WORKFLOW_CLEAN);
        assert!(secrets.contains(&"WINDOWS_CERTIFICATE".to_string()));
        let problems = check_all(SAMPLE_DOC, SAMPLE_WORKFLOW_CLEAN, &[]);
        assert!(problems.is_empty(), "{problems:?}");
    }
}
