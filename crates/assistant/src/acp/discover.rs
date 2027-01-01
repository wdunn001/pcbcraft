//! Which ACP agents are installed here (desktop only). A desktop app often starts without the
//! shell's PATH, so the usual install folders are searched too. Detection never starts a login
//! or a session: each agent found is asked for `--version` (with a time limit), and whether it
//! looks logged in comes only from whether its own credentials file exists.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// An agent PCBCraft knows how to start in ACP mode.
pub struct Known {
    pub id: &'static str,
    pub name: &'static str,
    /// Program names to look for, in order of preference.
    pub programs: &'static [&'static str],
    /// Arguments that put it in ACP mode.
    pub args: &'static [&'static str],
    /// Its one-line install hint.
    pub install: &'static str,
    /// Its own credentials file, relative to the home folder (`None`: can't tell), and the
    /// variable that moves its settings folder (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`) with the file's
    /// name inside it.
    pub credentials: Option<&'static str>,
    pub config_dir_var: Option<(&'static str, &'static str)>,
    /// Variables holding a key it uses instead of a login.
    pub key_vars: &'static [&'static str],
    /// Retired by its maker: still used when it is installed, never offered for install.
    pub retired: bool,
    /// Whether `--version` prints its version. Antigravity's server prints its build date and takes
    /// seconds to start, so it is not asked.
    pub reports_version: bool,
}

/// The agents shown in the picker. The first one found is the default.
pub const KNOWN: &[Known] = &[
    Known {
        id: "claude",
        name: "Claude Code",
        programs: &["claude-agent-acp", "claude-code-acp"],
        args: &[],
        install: "npm install -g @agentclientprotocol/claude-agent-acp",
        credentials: Some(".claude/.credentials.json"),
        config_dir_var: Some(("CLAUDE_CONFIG_DIR", ".credentials.json")),
        key_vars: &["ANTHROPIC_API_KEY"],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "codex",
        name: "Codex",
        programs: &["codex-acp"],
        args: &[],
        install: "npm install -g @agentclientprotocol/codex-acp",
        credentials: Some(".codex/auth.json"),
        config_dir_var: Some(("CODEX_HOME", "auth.json")),
        key_vars: &["OPENAI_API_KEY", "CODEX_API_KEY"],
        retired: false,
        reports_version: true,
    },
    // Google's `agy` command line has no ACP mode; its ACP server is a separate download that the
    // ACP registry lists (`agy_acp_server.par`, `agy_acp_server.exe` on Windows).
    Known {
        id: "antigravity",
        name: "Google Antigravity",
        programs: &["agy_acp_server.par", "agy_acp_server"],
        args: &[],
        install: "download the Antigravity ACP server for your system (see agentclientprotocol.com/registry), unzip it and put agy_acp_server.par on your PATH",
        credentials: Some(".gemini/antigravity-acp/acp_token.json"),
        config_dir_var: None,
        key_vars: &["GEMINI_API_KEY"],
        retired: false,
        reports_version: false,
    },
    // Google retired it on 18 June 2026 in favour of Antigravity (#1790). Enterprise licences may
    // still work, so an installed one is found, but nobody is sent to install it.
    Known {
        id: "gemini",
        name: "Gemini CLI",
        programs: &["gemini"],
        args: &["--acp"],
        install: "npm install -g @google/gemini-cli",
        credentials: Some(".gemini/oauth_creds.json"),
        config_dir_var: None,
        key_vars: &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        retired: true,
        reports_version: true,
    },
    Known {
        id: "opencode",
        name: "OpenCode",
        programs: &["opencode"],
        args: &["acp"],
        install: "npm install -g opencode-ai",
        credentials: Some(".local/share/opencode/auth.json"),
        config_dir_var: None,
        key_vars: &[],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "grok",
        name: "XAI Grok",
        programs: &["grok"],
        args: &["agent", "stdio"],
        install: "see https://docs.x.ai/build/overview (Grok Build installer); then run grok login",
        credentials: Some(".grok/auth.json"),
        config_dir_var: None,
        key_vars: &["XAI_API_KEY"],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "copilot",
        name: "GitHub Copilot CLI",
        programs: &["copilot"],
        args: &["--acp"],
        install: "npm install -g @github/copilot",
        credentials: None,
        config_dir_var: None,
        key_vars: &["GH_TOKEN", "GITHUB_TOKEN"],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "qwen",
        name: "Qwen Code",
        programs: &["qwen"],
        args: &["--acp"],
        install: "npm install -g @qwen-code/qwen-code",
        credentials: Some(".qwen/oauth_creds.json"),
        config_dir_var: None,
        key_vars: &["DASHSCOPE_API_KEY"],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "goose",
        name: "goose",
        programs: &["goose"],
        args: &["acp"],
        install: "see block.github.io/goose (installer script or Homebrew)",
        credentials: None,
        config_dir_var: None,
        key_vars: &[],
        retired: false,
        reports_version: true,
    },
];

/// Whether an installed agent looks signed in on this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Login {
    /// Its credentials file is there.
    LooksLoggedIn,
    /// No login file, but one of its key variables is set.
    KeyInEnvironment,
    /// Its credentials file is missing (it may still use a key from the environment).
    NotLoggedIn,
    /// It keeps no file we can look at (system keychain, or unknown).
    Unknown,
}

impl Login {
    /// Stable tag for UI and persistence.
    pub fn id(self) -> &'static str {
        match self {
            Login::LooksLoggedIn => "signed_in",
            Login::KeyInEnvironment => "key",
            Login::NotLoggedIn => "signed_out",
            Login::Unknown => "unknown",
        }
    }
}

/// A known agent that isn't installed, with its one-line install hint.
#[derive(Clone, Debug)]
pub struct Missing {
    /// Stable id from the catalog.
    pub id: &'static str,
    /// Display name from the catalog.
    pub name: &'static str,
    /// One-line install hint for Settings.
    pub install: &'static str,
}

/// One coding agent found on disk.
#[derive(Clone, Debug)]
pub struct Found {
    /// Stable id shared with [`KNOWN`](self::KNOWN) and custom entries.
    pub id: &'static str,
    /// Display name from the catalog.
    pub name: &'static str,
    /// The full command: the program's path and its ACP arguments.
    pub argv: Vec<String>,
    /// Version string when the probe read one.
    pub version: Option<String>,
    /// Sign-in state from local files or environment.
    pub login: Login,
}

/// Result of a full scan for installed agents.
#[derive(Clone, Debug, Default)]
pub struct Detection {
    /// Agents that answered the probe.
    pub found: Vec<Found>,
    /// Known agents not found.
    pub missing: Vec<Missing>,
    /// Wall time for the scan in milliseconds.
    pub took_ms: u64,
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// PATH, then the usual places npm, Homebrew, nvm, Volta, bun, pipx, OpenCode and Grok put commands.
pub fn search_dirs() -> Vec<PathBuf> {
    search_dirs_in(std::env::var_os("PATH").as_deref(), home().as_deref())
}

fn search_dirs_in(path: Option<&std::ffi::OsStr>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = path
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    if let Some(prefix) = std::env::var_os("NPM_CONFIG_PREFIX").map(PathBuf::from) {
        dirs.push(if cfg!(windows) {
            prefix.clone()
        } else {
            prefix.join("bin")
        });
    }
    if let Some(h) = home {
        for d in [
            ".local/bin",
            ".npm-global/bin",
            ".npm-packages/bin",
            ".volta/bin",
            ".bun/bin",
            ".cargo/bin",
            // OpenCode's own installer.
            ".opencode/bin",
            ".grok/bin",
            "bin",
        ] {
            dirs.push(h.join(d));
        }
        // nvm: every installed Node version's bin.
        if let Ok(rd) = std::fs::read_dir(h.join(".nvm/versions/node")) {
            let mut v: Vec<PathBuf> = rd
                .flatten()
                .take(64)
                .map(|e| e.path().join("bin"))
                .collect();
            v.sort();
            dirs.extend(v.into_iter().rev());
        }
    }
    if cfg!(windows) {
        if let Some(a) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(a).join("npm"));
        }
    } else {
        for d in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/home/linuxbrew/.linuxbrew/bin",
            "/usr/bin",
        ] {
            dirs.push(PathBuf::from(d));
        }
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| d.is_absolute() && seen.insert(d.clone()));
    dirs
}

/// The first `program` in `dirs` (on Windows with `.exe`/`.cmd`/`.bat`).
pub fn find_in(program: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let names = names_for(program, cfg!(windows));
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// The file names `program` can have. On Windows only ones it can run: npm puts a Unix shell
/// script with the bare name next to the `.cmd` shim, and starting that fails with "not a valid
/// Win32 application".
fn names_for(program: &str, windows: bool) -> Vec<String> {
    if windows {
        [".exe", ".cmd", ".bat"]
            .iter()
            .map(|e| format!("{program}{e}"))
            .collect()
    } else {
        vec![program.to_string()]
    }
}

/// A Windows command saved without an extension (`…\npm\codex-acp`, from an older version's
/// lookup): the `.exe`/`.cmd`/`.bat` beside it, if there is one.
pub fn runnable_sibling(program: &Path) -> Option<PathBuf> {
    if program.extension().is_some() {
        return None;
    }
    let dir = program.parent()?;
    let name = program.file_name()?.to_str()?;
    names_for(name, true)
        .into_iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// Start probes and sessions with the same PATH used for discovery. Desktop launchers often
/// omit Node's install folder even when we found an adapter with a `#!/usr/bin/env node` shebang.
/// Only the child's environment changes; inherited absolute PATH entries keep precedence.
pub(super) fn command_for(program: &Path) -> Command {
    // Older saved Windows commands may name npm's bare Unix script rather than its .cmd shim.
    let shim = if cfg!(windows) {
        runnable_sibling(program)
    } else {
        None
    };
    let program = shim.as_deref().unwrap_or(program);
    let mut cmd = if cfg!(windows)
        && program
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
    {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(program);
        c
    } else {
        Command::new(program)
    };
    if let Ok(path) = std::env::join_paths(search_dirs()) {
        cmd.env("PATH", path);
    }
    cmd
}

/// `program --version`'s first line, or `None` after `limit` (the probe is then stopped).
fn version(program: &Path, limit: Duration) -> Option<String> {
    let mut cmd = command_for(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: probing a console agent doesn't flash a terminal window.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = pcbcraft_clock::instant_now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    let line = out.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(version_of(line))
}

/// The version number in a `--version` line (`codex-cli 0.162.1`, `2.1.295 (Claude Code)`,
/// `@scope/pkg 2.2.2`), else the line itself, cut short.
fn version_of(line: &str) -> String {
    let v = line
        .split_whitespace()
        .find(|w| {
            w.trim_start_matches('v')
                .starts_with(|c: char| c.is_ascii_digit())
        })
        .unwrap_or(line);
    v.chars().take(40).collect()
}

/// Whether `k` looks signed in, from files and variables only: nothing is started or asked.
fn login_of(k: &Known, home: Option<&Path>) -> Login {
    let file = match k.config_dir_var.and_then(|(var, name)| {
        std::env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(|d| PathBuf::from(d).join(name))
    }) {
        Some(p) => Some(p),
        None => k.credentials.zip(home).map(|(rel, h)| h.join(rel)),
    };
    let key = || {
        k.key_vars
            .iter()
            .any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
    };
    match file {
        Some(f) if f.is_file() => Login::LooksLoggedIn,
        _ if key() => Login::KeyInEnvironment,
        // Claude Code keeps its login in the keychain on macOS: the file says nothing there.
        _ if cfg!(target_os = "macos") && k.id == "claude" => Login::Unknown,
        Some(_) => Login::NotLoggedIn,
        None => Login::Unknown,
    }
}

/// Look for every known agent. Blocking (each probe has a time limit): run it off the UI thread.
pub fn detect() -> Detection {
    detect_in(&search_dirs(), home().as_deref())
}

fn detect_in(dirs: &[PathBuf], home: Option<&Path>) -> Detection {
    let t0 = pcbcraft_clock::instant_now();
    let mut d = Detection::default();
    for k in KNOWN {
        let Some(path) = k.programs.iter().find_map(|p| find_in(p, dirs)) else {
            if !k.retired {
                d.missing.push(Missing {
                    id: k.id,
                    name: k.name,
                    install: k.install,
                });
            }
            continue;
        };
        let login = login_of(k, home);
        let mut argv = vec![path.to_string_lossy().into_owned()];
        argv.extend(k.args.iter().map(|a| a.to_string()));
        let version = if k.reports_version {
            version(&path, Duration::from_secs(3))
        } else {
            None
        };
        d.found.push(Found {
            id: k.id,
            name: k.name,
            version,
            argv,
            login,
        });
    }
    d.took_ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
    d
}

/// Query only the endpoint's origin; OpenAI-compatible paths such as `/v1` are unrelated.
#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
fn api_origin(base_url: &str) -> Option<String> {
    let (scheme, rest) = base_url.trim().split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains(['@', ' ']) || authority.len() > 2048 {
        return None;
    }
    Some(format!("{scheme}://{authority}"))
}

/// Blocking, best-effort Ollama probe. Call only on a background thread, without API keys.
#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub(super) fn ollama_tools(
    http: &crate::backend::HttpFn,
    base_url: &str,
    model: &str,
    known_ollama: bool,
) -> Option<bool> {
    use crate::backend::HttpRequest;
    let origin = api_origin(base_url)?;
    let request = |method, path: &str, body| {
        let response = http(&HttpRequest {
            method,
            url: format!("{origin}/api/{path}"),
            headers: if method == "POST" {
                vec![("Content-Type".into(), "application/json".into())]
            } else {
                Vec::new()
            },
            body,
            timeout_s: 5,
            stream_out: None,
            cancel: None,
        })
        .ok()?;
        if !(200..300).contains(&response.status) || response.body.len() > 4 * 1024 * 1024 {
            return None;
        }
        serde_json::from_slice::<serde_json::Value>(&response.body).ok()
    };
    if !known_ollama {
        let version = request("GET", "version", None)?;
        version.get("version")?.as_str()?;
    }
    let body = serde_json::to_vec(&serde_json::json!({"model": model})).ok()?;
    tools_capability(&request("POST", "show", Some(body))?)
}

/// Tool support is unknown unless Ollama returns a capabilities list of strings.
#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub(super) fn tools_capability(value: &serde_json::Value) -> Option<bool> {
    let capabilities = value.get("capabilities")?.as_array()?;
    if capabilities
        .iter()
        .any(|capability| !capability.is_string())
    {
        return None;
    }
    Some(
        capabilities
            .iter()
            .any(|capability| capability.as_str() == Some("tools")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ollama_capabilities_distinguish_tools_chat_and_unknown() -> Result<(), String> {
        use serde_json::json;
        assert_eq!(
            tools_capability(&json!({"capabilities": ["completion", "tools"]})),
            Some(true)
        );
        assert_eq!(
            tools_capability(&json!({"capabilities": ["completion"]})),
            Some(false)
        );
        assert_eq!(tools_capability(&json!({"capabilities": []})), Some(false));
        for value in [
            json!({}),
            json!({"capabilities": null}),
            json!({"capabilities": [false]}),
        ] {
            assert_eq!(tools_capability(&value), None);
        }
        assert_eq!(
            api_origin("http://[::1]:11434/proxy/v1/").as_deref(),
            Some("http://[::1]:11434")
        );
        assert_eq!(api_origin("file:///tmp/model"), None);
        let http: crate::backend::HttpFn = std::sync::Arc::new(|request| {
            assert_eq!(request.timeout_s, 5);
            match request.method {
                "GET" => {
                    assert_eq!(request.url, "http://localhost:11434/api/version");
                    Ok(crate::backend::HttpResponse::ok(
                        br#"{"version":"0.0"}"#.to_vec(),
                    ))
                }
                "POST" => {
                    assert_eq!(request.url, "http://localhost:11434/api/show");
                    assert_eq!(
                        serde_json::from_slice::<serde_json::Value>(
                            request.body.as_ref().ok_or("missing value")?
                        )
                        .map_err(|e| format!("{e:?}"))?,
                        json!({"model":"chat:4b"})
                    );
                    Ok(crate::backend::HttpResponse::ok(
                        br#"{"capabilities":["completion"]}"#.to_vec(),
                    ))
                }
                _ => Err("unexpected HTTP method".into()),
            }
        });
        assert_eq!(
            ollama_tools(&http, "http://localhost:11434/custom/v1", "chat:4b", false),
            Some(false)
        );
        assert_eq!(
            ollama_tools(&http, "http://localhost:11434/v1", "chat:4b", true),
            Some(false)
        );
        let unavailable: crate::backend::HttpFn =
            std::sync::Arc::new(|_| Err("unavailable".into()));
        assert_eq!(
            ollama_tools(&unavailable, "http://localhost:11434/v1", "chat:4b", false),
            None
        );
        Ok(())
    }

    #[test]
    fn a_program_is_found_in_the_first_folder_that_has_it() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("sc-agent-find-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).map_err(|e| format!("{e:?}"))?;
        std::fs::create_dir_all(&b).map_err(|e| format!("{e:?}"))?;
        // A name this platform runs: Windows looks only for `.exe`/`.cmd`/`.bat` (#1554).
        let name = names_for("codex-acp", cfg!(windows)).remove(0);
        std::fs::write(b.join(&name), "").map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            find_in("codex-acp", &[a.clone(), b.clone()]),
            Some(b.join(name))
        );
        assert_eq!(find_in("gemini", &[a, b]), None);
        let _ = std::fs::remove_dir_all(root);
        Ok(())
    }

    #[test]
    fn on_windows_only_runnable_shims_are_candidates() {
        // npm's bare `codex-acp` is a shell script; Windows can't start it (os error 193).
        assert_eq!(
            names_for("codex-acp", true),
            ["codex-acp.exe", "codex-acp.cmd", "codex-acp.bat"]
        );
        assert_eq!(names_for("codex-acp", false), ["codex-acp"]);
    }

    #[test]
    fn a_saved_bare_npm_path_runs_its_cmd_shim() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("sc-agent-shim-{}", std::process::id()));
        std::fs::create_dir_all(&root).map_err(|e| format!("{e:?}"))?;
        std::fs::write(root.join("codex-acp"), "#!/bin/sh").map_err(|e| format!("{e:?}"))?;
        std::fs::write(root.join("codex-acp.cmd"), "@echo off").map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            runnable_sibling(&root.join("codex-acp")),
            Some(root.join("codex-acp.cmd"))
        );
        assert_eq!(runnable_sibling(&root.join("codex-acp.cmd")), None);
        assert_eq!(runnable_sibling(&root.join("gemini")), None);
        let _ = std::fs::remove_dir_all(root);
        Ok(())
    }

    #[test]
    fn the_version_number_is_picked_out_of_the_line() {
        assert_eq!(version_of("@agentclientprotocol/codex-acp 2.2.2"), "2.2.2");
        assert_eq!(version_of("2.1.295 (Claude Code)"), "2.1.295");
        assert_eq!(version_of("goose v1.9.0"), "v1.9.0");
        assert_eq!(version_of("grok 1.0.58 (26283d10dd58) [alpha]"), "1.0.58");
        assert_eq!(version_of("dev build"), "dev build");
    }

    #[test]
    fn signed_in_comes_from_the_agents_own_file_or_a_key_variable() -> Result<(), String> {
        let home = std::env::temp_dir().join(format!("sc-agent-login-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".gemini")).map_err(|e| format!("{e:?}"))?;
        let gemini = KNOWN
            .iter()
            .find(|k| k.id == "gemini")
            .ok_or("missing value")?;
        let qwen = KNOWN
            .iter()
            .find(|k| k.id == "qwen")
            .ok_or("missing value")?;
        let goose = KNOWN
            .iter()
            .find(|k| k.id == "goose")
            .ok_or("missing value")?;
        let grok = KNOWN
            .iter()
            .find(|k| k.id == "grok")
            .ok_or("missing value")?;
        if std::env::var_os("GEMINI_API_KEY").is_none()
            && std::env::var_os("GOOGLE_API_KEY").is_none()
        {
            assert_eq!(login_of(gemini, Some(&home)), Login::NotLoggedIn);
        }
        std::fs::write(home.join(".gemini/oauth_creds.json"), "{}")
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(login_of(gemini, Some(&home)), Login::LooksLoggedIn);
        if std::env::var_os("DASHSCOPE_API_KEY").is_none() {
            assert_eq!(login_of(qwen, Some(&home)), Login::NotLoggedIn);
        }
        assert_eq!(
            login_of(goose, Some(&home)),
            Login::Unknown,
            "keeps no file we know"
        );
        if std::env::var_os("XAI_API_KEY").is_none() {
            assert_eq!(login_of(grok, Some(&home)), Login::NotLoggedIn);
        }
        // Antigravity's server keeps its own login, apart from the retired Gemini CLI's.
        let agy = KNOWN
            .iter()
            .find(|k| k.id == "antigravity")
            .ok_or("missing value")?;
        if std::env::var_os("GEMINI_API_KEY").is_none() {
            assert_eq!(
                login_of(agy, Some(&home)),
                Login::NotLoggedIn,
                "the Gemini CLI's file is not its login"
            );
        }
        std::fs::create_dir_all(home.join(".gemini/antigravity-acp"))
            .map_err(|e| format!("{e:?}"))?;
        std::fs::write(
            home.join(".gemini/antigravity-acp/acp_token.json"),
            "not credential data",
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(login_of(agy, Some(&home)), Login::LooksLoggedIn);
        std::fs::create_dir_all(home.join(".grok")).map_err(|e| format!("{e:?}"))?;
        // Discovery checks only for the file; it never needs to parse the user's tokens.
        std::fs::write(home.join(".grok/auth.json"), "not credential data")
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(login_of(grok, Some(&home)), Login::LooksLoggedIn);
        let _ = std::fs::remove_dir_all(home);
        Ok(())
    }

    /// Google retired the Gemini CLI (#1790): one that is installed is still found, but nobody is
    /// told to install it. Antigravity's ACP server is offered, and found under its file name.
    #[test]
    #[cfg(unix)]
    fn a_retired_agent_is_found_but_not_offered_and_antigravity_is() -> Result<(), String> {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("sc-agent-retired-{}", std::process::id()));
        std::fs::create_dir_all(&root).map_err(|e| format!("{e:?}"))?;
        let run = |name: &str, body: &str| -> Result<(), String> {
            let path = root.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).map_err(|e| format!("{e:?}"))?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("{e:?}"))
        };
        let ids = |d: &Detection| {
            (
                d.found.iter().map(|f| f.id).collect::<Vec<_>>(),
                d.missing.iter().map(|m| m.id).collect::<Vec<_>>(),
            )
        };

        let none = detect_in(std::slice::from_ref(&root), None);
        let (found, missing) = ids(&none);
        assert!(found.is_empty());
        assert!(
            missing.contains(&"antigravity") && !missing.contains(&"gemini"),
            "{missing:?}"
        );
        let hint = none
            .missing
            .iter()
            .find(|m| m.id == "antigravity")
            .map(|m| m.install)
            .unwrap_or_default();
        assert!(
            hint.contains("agy_acp_server.par") && !hint.contains("npm"),
            "{hint}"
        );

        run("gemini", "echo gemini 0.64.0")?;
        // A server that would take seconds to answer `--version`, which Antigravity is never asked.
        run("agy_acp_server.par", "sleep 30")?;
        let both = detect_in(std::slice::from_ref(&root), None);
        let (found, missing) = ids(&both);
        assert_eq!(found, ["antigravity", "gemini"]);
        assert!(
            !missing.contains(&"antigravity") && !missing.contains(&"gemini"),
            "{missing:?}"
        );
        let agy = both.found.iter().find(|f| f.id == "antigravity");
        assert_eq!(
            agy.map(|f| f.version.clone()),
            Some(None),
            "its --version is a build date, not asked"
        );
        assert_eq!(
            agy.and_then(|f| f.argv.get(1)),
            None,
            "the registry starts it without arguments"
        );
        assert!(
            both.took_ms < 5000,
            "Antigravity's server was started to read a version"
        );
        let _ = std::fs::remove_dir_all(root);
        Ok(())
    }

    /// A desktop launcher often passes no useful PATH: OpenCode's own installer folder is still found.
    #[test]
    fn opencode_is_found_in_its_own_folder_without_a_path() -> Result<(), String> {
        let home = std::env::temp_dir().join(format!("pcbcraft-opencode-{}", std::process::id()));
        let bin = home.join(".opencode").join("bin");
        std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
        let program = bin.join(names_for("opencode", cfg!(windows)).remove(0));
        std::fs::write(&program, "#!/bin/sh\necho opencode 1.2.3\n").map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        // Folders outside the fixture could hold this computer's own agents.
        let mut dirs = search_dirs_in(Some(std::ffi::OsStr::new("")), Some(&home));
        dirs.retain(|d| d.starts_with(&home));
        let found = detect_in(&dirs, Some(&home));
        let _ = std::fs::remove_dir_all(&home);
        let agent = found.found.first().ok_or("OpenCode was not found")?;
        assert_eq!(found.found.len(), 1);
        assert_eq!(agent.id, "opencode");
        assert_eq!(
            agent.argv,
            [program.to_string_lossy().into_owned(), "acp".to_string()]
        );
        Ok(())
    }

    #[test]
    fn every_known_agent_has_a_program_and_an_install_hint() {
        for k in KNOWN {
            assert!(!k.programs.is_empty() && !k.install.is_empty(), "{}", k.id);
        }
        assert_eq!(
            KNOWN.first().map(|k| k.id),
            Some("claude"),
            "the Claude Code adapter is the default"
        );
    }

    #[test]
    fn discovery_runs_nothing_but_version() {
        let root =
            std::env::temp_dir().join(format!("pcbcraft-acp-discover-{}", std::process::id()));
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).ok();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let script = bin.join("pcbcraft-fake-agent");
            std::fs::write(
                &script,
                "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo fake 0.1; fi\n",
            )
            .ok();
            let _ = std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755));
        }
        let dirs = vec![bin.clone()];
        let start = pcbcraft_clock::instant_now();
        let _ = find_in("pcbcraft-fake-agent", &dirs);
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "version probe only"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
