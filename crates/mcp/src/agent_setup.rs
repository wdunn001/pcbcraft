//! Adds PCBCraft's MCP server to the AI assistants installed on this computer, for
//! `pcbcraft-cli mcp setup` and the app.
//!
//! Context: ported from SolidCraft (MIT OR Apache-2.0), commit ca999a7d,
//! `crates/engine/src/agent_setup.rs`.
//!
//! # Rules
//! - Only the `pcbcraft` entry changes; every other byte (other servers, settings, comments, key
//!   order) stays as it was.
//! - A changed file is replaced atomically and its previous version kept as `<name>.bak`.
//! - A file that cannot be read as JSON with comments, or as TOML, is left alone. So is an entry
//!   the user changed. An entry that only has an old path to our CLI is updated.
//! - A client counts as installed when its configuration folder exists; no client is run.
//!
//! # Dependencies
//! - crates/engine/src/user_config.rs (`ClientHomes`)
//! - crates/io/src/replace.rs (`replace_with_backup`)
//! - packaging/linux/AppRun (`CLI_MARKER`)
//!
//! # Do not
//! - Read the environment here; a test must be able to name every folder.
use pcbcraft_engine::user_config::ClientHomes;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Why an AppImage run has no lasting CLI path for setup to name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoLastingCliWhy {
    /// Desktop integration did not write `~/.local/bin/pcbcraft-cli`.
    LauncherMissing,
    /// Something else already occupies `~/.local/bin/pcbcraft-cli`.
    LauncherBlocked,
}

/// User-facing text for [`SetupError::NoLastingCli`], shared by the CLI and tests.
pub(crate) fn no_lasting_cli_message(why: NoLastingCliWhy) -> String {
    let lead = match why {
        NoLastingCliWhy::LauncherMissing => {
            "PCBCraft has not written ~/.local/bin/pcbcraft-cli yet (desktop integration may be off)."
        }
        NoLastingCliWhy::LauncherBlocked => {
            "~/.local/bin/pcbcraft-cli exists but is not the launcher PCBCraft writes."
        }
    };
    format!(
        "{lead} Setup needs that launcher, not the copy inside the AppImage mount.\n\n\
        If desktop integration is off: unset PCBCRAFT_NO_DESKTOP_INTEGRATION, remove \
        ~/.local/share/pcbcraft/no-desktop-integration if it exists, then start PCBCraft from the \
        AppImage file once.\n\n\
        If another file is at ~/.local/bin/pcbcraft-cli: rename or remove it, then start \
        PCBCraft from the AppImage file once.\n\n\
        Then run pcbcraft-cli mcp setup again."
    )
}

/// Why an assistant was not set up. Its file is as it was.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    /// The app runs from a place that goes away, and nothing lasting starts its CLI.
    #[error("{0}")]
    NoLastingCli(String),
    /// The file is not what the client writes, or could not be read or replaced.
    #[error("{}: {why}; left unchanged", file.display())]
    File {
        /// The client's configuration file.
        file: PathBuf,
        /// What is wrong with it.
        why: String,
    },
}

/// What a run does with our entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Add it, or correct its path.
    Connect,
    /// Take it out, unless the user changed it.
    Disconnect,
}

/// What happened, or on a dry run would happen, to our entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// It was not there and now is.
    Added,
    /// It had another path to the CLI.
    Updated,
    /// It was already right.
    Unchanged,
    /// It was taken out.
    Removed,
    /// There was nothing to take out.
    Absent,
    /// The user's own entry has our name; it was not touched.
    Custom,
}

/// Where an assistant stands with PCBCraft's server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Our entry is there, for this CLI.
    Connected,
    /// No entry yet.
    NotConnected,
    /// Our entry points at another copy of the CLI.
    Outdated,
    /// The user's own `pcbcraft` entry.
    Custom,
    /// The file cannot be read, and why.
    Unreadable(String),
}

/// One assistant found on this computer (one configuration file of it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    /// The name `--client` takes.
    pub id: &'static str,
    /// The name its maker gives it.
    pub label: &'static str,
    /// The file our entry goes in.
    pub file: PathBuf,
    /// Where it stands now.
    pub state: State,
    shape: Shape,
}

/// The assistants of one user and the command that starts our CLI for them.
#[derive(Clone, Debug)]
pub struct AgentSetup {
    homes: ClientHomes,
    command: String,
}

impl AgentSetup {
    /// Setup for the CLI at `cli`, as something outside the app can start it.
    ///
    /// # Rules
    /// - Refused when nothing lasting starts the CLI (an AppImage without its launcher).
    pub fn new(homes: ClientHomes, cli: &Path) -> Result<Self, SetupError> {
        let command = lasting_cli(&plain_path(cli), &homes)?;
        Ok(Self { homes, command })
    }

    /// The assistants found now, each with its state. Writes nothing.
    pub fn clients(&self) -> Vec<Client> {
        detect(&self.homes)
            .into_iter()
            .map(|t| {
                let state = match self.edit(&t.file, t.shape, Action::Connect) {
                    Ok(edit) => match edit.change {
                        Change::Added => State::NotConnected,
                        Change::Updated => State::Outdated,
                        Change::Unchanged => State::Connected,
                        _ => State::Custom,
                    },
                    Err(why) => State::Unreadable(why),
                };
                let label = CLIENTS
                    .iter()
                    .find(|(id, _)| *id == t.client)
                    .map_or(t.client, |(_, label)| label);
                Client {
                    id: t.client,
                    label,
                    file: t.file,
                    state,
                    shape: t.shape,
                }
            })
            .collect()
    }

    /// Do `action` in one assistant's file and say what changed.
    ///
    /// # Rules
    /// - The file is read again first, so an edit made since [`AgentSetup::clients`] is kept.
    /// - Nothing is written when nothing changes, or when `dry_run` is set.
    pub fn apply(
        &self,
        client: &Client,
        action: Action,
        dry_run: bool,
    ) -> Result<Change, SetupError> {
        let failed = |why: String| SetupError::File {
            file: client.file.clone(),
            why,
        };
        let edit = self
            .edit(&client.file, client.shape, action)
            .map_err(failed)?;
        if !dry_run
            && matches!(
                edit.change,
                Change::Added | Change::Updated | Change::Removed
            )
        {
            pcbcraft_io::replace_with_backup(&client.file, edit.before.as_deref(), &edit.text)
                .map_err(|e| failed(e.to_string()))?;
        }
        Ok(edit.change)
    }

    /// The entry to paste into an assistant that is not found here, in the `mcpServers` form most
    /// of them read.
    pub fn snippet(&self) -> String {
        let args = json!(full_args(&self.command));
        let command = json!(self.command);
        format!(
            "{{\n  \"mcpServers\": {{\n    \"{NAME}\": {{\n      \"command\": {command},\n      \"args\": {args}\n    }}\n  }}\n}}\n"
        )
    }

    fn edit(&self, file: &Path, shape: Shape, action: Action) -> Result<Edit, String> {
        let before = match std::fs::read_to_string(file) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let mut text = before.clone().unwrap_or_default();
        let change = if shape == Shape::Codex {
            edit_toml(&mut text, &self.command, action)?
        } else {
            edit_json(&mut text, shape, &self.command, action)?
        };
        Ok(Edit {
            before,
            text,
            change,
        })
    }
}

/// One file with our entry changed, not written yet.
struct Edit {
    before: Option<String>,
    text: String,
    change: Change,
}

/// Every client setup knows: the name `--client` takes, and its own name.
pub const CLIENTS: [(&str, &str); 12] = [
    ("opencode", "OpenCode"),
    ("claude-desktop", "Claude Desktop"),
    ("claude-code", "Claude Code"),
    ("cursor", "Cursor"),
    ("codex", "Codex"),
    ("gemini", "Gemini CLI"),
    ("copilot", "GitHub Copilot CLI"),
    ("windsurf", "Windsurf"),
    ("zed", "Zed"),
    ("vscode", "VS Code"),
    ("muse", "Muse Code"),
    ("atomcode", "AtomCode"),
];

struct Target {
    client: &'static str,
    file: PathBuf,
    shape: Shape,
}

/// How a client spells a server entry and where its list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// `"mcpServers": {name: {"command": exe, "args": [...]}}` (Claude Desktop, Cursor, Gemini CLI, Windsurf)
    McpServers,
    /// Claude Code's `~/.claude.json`: the same with `"type": "stdio"`.
    ClaudeCode,
    /// GitHub Copilot CLI: the same with `"type": "local"` and `"tools": ["*"]`.
    Copilot,
    /// VS Code's user `mcp.json`: `"servers": {name: {"type": "stdio", ...}}`.
    VsCode,
    /// Zed's `settings.json`: `"context_servers": {name: {"command": exe, "args": [...]}}`.
    Zed,
    /// OpenCode: `"mcp": {name: {"type": "local", "command": [exe, ...], "enabled": true}}`.
    OpenCode,
    /// Codex: `[mcp_servers.name]` with `command` and `args`, in `config.toml`.
    Codex,
    /// Muse Code: `"mcpServers"` with `"type": "stdio"`; a new file also needs `"schema_version": 1`.
    Muse,
    /// AtomCode's `mcp.json`: as `McpServers`. An older file may name the list `"servers"`, and
    /// AtomCode refuses a file that has both, so that list is used when it is there.
    AtomCode,
}

impl Shape {
    fn list_key(self) -> &'static str {
        match self {
            Shape::McpServers
            | Shape::ClaudeCode
            | Shape::Copilot
            | Shape::Muse
            | Shape::AtomCode => "mcpServers",
            Shape::VsCode => "servers",
            Shape::Zed => "context_servers",
            Shape::OpenCode => "mcp",
            Shape::Codex => "mcp_servers",
        }
    }

    fn entry(self, exe: &str) -> Value {
        let args = full_args(exe);
        match self {
            Shape::McpServers | Shape::Zed | Shape::Codex | Shape::AtomCode => {
                json!({"command": exe, "args": args})
            }
            Shape::ClaudeCode | Shape::VsCode | Shape::Muse => {
                json!({"type": "stdio", "command": exe, "args": args})
            }
            Shape::Copilot => {
                json!({"type": "local", "command": exe, "args": args, "tools": ["*"]})
            }
            Shape::OpenCode => {
                let mut cmd = vec![exe];
                cmd.extend(args);
                json!({"type": "local", "command": cmd, "enabled": true})
            }
        }
    }
}

/// The command that starts the Flatpak's CLI from outside its sandbox, where `/app` does not exist.
const FLATPAK: &str = "flatpak";

/// The app's id on Linux (packaging/env.sh).
const APP_ID: &str = "io.github.tangency_labs.pcbcraft";

/// The name of our entry in every client's list.
const NAME: &str = "pcbcraft";

/// The CLI's arguments in an entry.
const ARGS: [&str; 1] = ["mcp"];

/// What [`FLATPAK`] needs before the CLI's own arguments.
const FLATPAK_RUN: [&str; 3] = ["run", "--command=pcbcraft-cli", APP_ID];

/// What the command `exe` needs before the CLI's own arguments.
fn lead(exe: &str) -> &'static [&'static str] {
    if exe == FLATPAK { &FLATPAK_RUN } else { &[] }
}

/// The arguments for the command `exe` that make it run the CLI's MCP server.
fn full_args(exe: &str) -> Vec<&'static str> {
    lead(exe).iter().chain(&ARGS).copied().collect()
}

/// The first line AppRun puts under `#!/bin/sh` in the `pcbcraft-cli` wrapper it writes
/// (packaging/linux/AppRun).
const APPIMAGE_WRAPPER_MARKER: &str = "# pcbcraft-cli wrapper written by the PCBCraft AppImage";

/// The command to write into a client's configuration for the CLI at `cli`.
///
/// # Rules
/// - An AppImage runs from a mount that goes away with the window, so a CLI inside it is replaced
///   by the wrapper AppRun keeps in `~/.local/bin`, which starts the AppImage file itself.
/// - A Flatpak's `/app` exists only inside its sandbox, so programs outside get [`FLATPAK`].
///
/// # Dependencies
/// - packaging/linux/AppRun (`CLI_MARKER`)
fn lasting_cli(cli: &str, env: &ClientHomes) -> Result<String, SetupError> {
    if in_flatpak(cli, env.flatpak) {
        return Ok(FLATPAK.to_owned());
    }
    match lasting_in(cli, env.appdir.as_deref(), env.bin.as_deref()) {
        Ok(command) => Ok(command),
        Err(why) => Err(SetupError::NoLastingCli(no_lasting_cli_message(why))),
    }
}

/// Whether the CLI at `cli` is the one inside a Flatpak's sandbox.
fn in_flatpak(cli: &str, sandboxed: bool) -> bool {
    sandboxed && Path::new(cli).starts_with("/app")
}

fn lasting_in(
    cli: &str,
    appdir: Option<&Path>,
    bin: Option<&Path>,
) -> Result<String, NoLastingCliWhy> {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    if !appdir.is_some_and(|d| real(Path::new(cli)).starts_with(real(d))) {
        return Ok(cli.to_owned());
    }
    let bin = bin.ok_or(NoLastingCliWhy::LauncherMissing)?;
    let wrapper = bin.join("pcbcraft-cli");
    if !wrapper.is_file() {
        return Err(NoLastingCliWhy::LauncherMissing);
    }
    let ours = std::fs::read_to_string(&wrapper)
        .is_ok_and(|t| t.lines().any(|l| l == APPIMAGE_WRAPPER_MARKER));
    if ours {
        Ok(plain_path(&wrapper))
    } else {
        Err(NoLastingCliWhy::LauncherBlocked)
    }
}

/// A path as text, without the `\\?\` prefix of a canonicalized Windows path.
pub fn plain_path(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => rest.to_owned(),
        _ => s,
    }
}

/// Claude Desktop's configuration folders: the regular one, and on Windows the Microsoft Store
/// (MSIX) package's. That one has been in two places: the package's redirected copy of the regular
/// folder, and `%LOCALAPPDATA%\Claude-Data\claude_<package-id>`, the folder a current package reads
/// and its Edit config button opens. Every one that exists gets the entries, so whichever
/// the installed version reads has them.
fn claude_desktop_dirs(env: &ClientHomes) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(a) = &env.appdata {
        dirs.push(a.join("Claude"));
    }
    if cfg!(target_os = "macos")
        && let Some(d) = env.in_home("Library/Application Support/Claude")
    {
        dirs.push(d);
    }
    if cfg!(target_os = "linux")
        && let Some(c) = env.config_home()
    {
        dirs.push(c.join("Claude"));
    }
    if let Some(l) = &env.local_appdata
        && let Ok(rd) = std::fs::read_dir(l.join("Packages"))
    {
        let mut pk: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("Claude_"))
            .map(|e| e.path().join("LocalCache/Roaming/Claude"))
            .collect();
        pk.sort();
        dirs.extend(pk);
    }
    if let Some(l) = &env.local_appdata
        && let Ok(rd) = std::fs::read_dir(l.join("Claude-Data"))
    {
        let mut data: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("claude_"))
            .map(|e| e.path())
            .collect();
        data.sort();
        dirs.extend(data);
    }
    dirs
}

/// The folder VS Code keeps its user settings in.
fn vscode_dir(env: &ClientHomes) -> Option<PathBuf> {
    if cfg!(windows) {
        env.appdata.as_ref().map(|a| a.join("Code/User"))
    } else if cfg!(target_os = "macos") {
        env.in_home("Library/Application Support/Code/User")
    } else {
        env.config_home().map(|c| c.join("Code/User"))
    }
}

/// The clients found on this machine: those whose configuration folder exists.
fn detect(env: &ClientHomes) -> Vec<Target> {
    let mut v = Vec::new();
    fn add(
        v: &mut Vec<Target>,
        client: &'static str,
        dir: Option<PathBuf>,
        file: &str,
        shape: Shape,
    ) {
        if let Some(dir) = dir.filter(|d| d.is_dir()) {
            v.push(Target {
                client,
                file: dir.join(file),
                shape,
            });
        }
    }
    {
        let dir = env.config_home().map(|c| c.join("opencode"));
        // opencode.jsonc is read too (comments allowed); keep to the one the user has.
        let file = if dir
            .as_ref()
            .is_some_and(|d| !d.join("opencode.json").exists() && d.join("opencode.jsonc").exists())
        {
            "opencode.jsonc"
        } else {
            "opencode.json"
        };
        add(&mut v, "opencode", dir, file, Shape::OpenCode);
    }
    for dir in claude_desktop_dirs(env) {
        add(
            &mut v,
            "claude-desktop",
            Some(dir),
            "claude_desktop_config.json",
            Shape::McpServers,
        );
    }
    if let Some(h) = &env.home
        && (h.join(".claude.json").is_file() || h.join(".claude").is_dir())
    {
        v.push(Target {
            client: "claude-code",
            file: h.join(".claude.json"),
            shape: Shape::ClaudeCode,
        });
    }
    add(
        &mut v,
        "cursor",
        env.in_home(".cursor"),
        "mcp.json",
        Shape::McpServers,
    );
    add(
        &mut v,
        "codex",
        env.codex_home.clone().or_else(|| env.in_home(".codex")),
        "config.toml",
        Shape::Codex,
    );
    add(
        &mut v,
        "gemini",
        env.in_home(".gemini"),
        "settings.json",
        Shape::McpServers,
    );
    add(
        &mut v,
        "copilot",
        env.in_home(".copilot"),
        "mcp-config.json",
        Shape::Copilot,
    );
    add(
        &mut v,
        "windsurf",
        env.in_home(".codeium/windsurf"),
        "mcp_config.json",
        Shape::McpServers,
    );
    {
        let dir = if cfg!(windows) {
            env.appdata.as_ref().map(|a| a.join("Zed"))
        } else {
            env.config_home().map(|c| c.join("zed"))
        };
        add(&mut v, "zed", dir, "settings.json", Shape::Zed);
    }
    add(&mut v, "vscode", vscode_dir(env), "mcp.json", Shape::VsCode);
    // Muse Code reads `$XDG_CONFIG_HOME/muse/settings.json`, else `~/.config/muse/settings.json`,
    // on every system: https://meta-models.github.io/muse-code-sdk/next/guides/extend/mcp-servers/
    add(
        &mut v,
        "muse",
        env.config_home().map(|c| c.join("muse")),
        "settings.json",
        Shape::Muse,
    );
    add(
        &mut v,
        "atomcode",
        env.atomcode_home
            .clone()
            .or_else(|| env.in_home(".atomcode")),
        "mcp.json",
        Shape::AtomCode,
    );
    v
}

/// What an existing entry is.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Not there.
    Add,
    /// What setup would write.
    Same,
    /// Ours, with another command for the CLI.
    Stale,
    /// Something the user wrote or changed.
    Custom,
}

/// Whether `command` runs a PCBCraft CLI, or is the app itself, which opens a window instead of
/// serving MCP: an entry with either is ours to correct.
fn is_pcbcraft_cli(command: &str) -> bool {
    let name = command
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(command)
        .to_ascii_lowercase();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    stem == "pcbcraft-cli" || stem == "pcbcraft"
}

/// The command and arguments of an entry, whether it spells them as `command` + `args` or as
/// OpenCode's one `command` array.
fn command_and_args(entry: &Value) -> Option<(String, Vec<String>)> {
    let strings = |v: &Value| {
        v.as_array().map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
    };
    match entry.get("command")? {
        Value::String(c) => Some((
            c.clone(),
            entry.get("args").and_then(strings).unwrap_or_default(),
        )),
        Value::Array(_) => {
            let mut all = strings(entry.get("command")?)?;
            (!all.is_empty()).then(|| (all.remove(0), all))
        }
        _ => None,
    }
}

fn judge(existing: Option<&Value>, exe: &str) -> Verdict {
    let Some(existing) = existing else {
        return Verdict::Add;
    };
    let Some((cmd, got)) = command_and_args(existing) else {
        return Verdict::Custom;
    };
    if got != full_args(&cmd) {
        Verdict::Custom
    } else if cmd == exe {
        Verdict::Same
    } else if is_pcbcraft_cli(&cmd) || cmd == FLATPAK {
        Verdict::Stale
    } else {
        Verdict::Custom
    }
}

/// `existing` with its command replaced by `exe`, every other field kept.
fn with_command(existing: &Value, exe: &str) -> Value {
    let mut v = existing.clone();
    match v.get_mut("command") {
        Some(Value::Array(a)) => {
            a.clear();
            a.push(json!(exe));
            a.extend(full_args(exe).into_iter().map(Value::from));
        }
        Some(c) => {
            *c = json!(exe);
            v["args"] = json!(full_args(exe));
        }
        None => {}
    }
    v
}

// Editing JSON (with comments and trailing commas, as VS Code, Zed and OpenCode accept) in place.

/// One member of an object in the text: its key and the byte range of its value.
struct Member {
    key: String,
    key_at: usize,
    val: (usize, usize),
}

/// An object in the text: the offsets of its braces and its members.
struct Obj {
    open: usize,
    close: usize,
    members: Vec<Member>,
}

fn skip_ws(b: &[u8], mut i: usize) -> Result<usize, String> {
    loop {
        match b.get(i) {
            Some(c) if c.is_ascii_whitespace() => i += 1,
            Some(b'/') if b.get(i + 1) == Some(&b'/') => {
                while b.get(i).is_some_and(|&c| c != b'\n') {
                    i += 1;
                }
            }
            Some(b'/') if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while !(b.get(i) == Some(&b'*') && b.get(i + 1) == Some(&b'/')) {
                    if i >= b.len() {
                        return Err("an unterminated comment".into());
                    }
                    i += 1;
                }
                i += 2;
            }
            _ => return Ok(i),
        }
    }
}

fn scan_string(b: &[u8], mut i: usize) -> Result<usize, String> {
    i += 1;
    while let Some(&c) = b.get(i) {
        match c {
            b'\\' => i += 2,
            b'"' => return Ok(i + 1),
            _ => i += 1,
        }
    }
    Err("an unterminated string".into())
}

/// The start of what follows the item that ends at `i`: past its comma, or at `close`.
fn after_item(b: &[u8], i: usize, close: u8) -> Result<usize, String> {
    let i = skip_ws(b, i)?;
    match b.get(i) {
        Some(b',') => skip_ws(b, i + 1),
        Some(c) if *c == close => Ok(i),
        _ => Err(format!("a comma was expected at byte {i}")),
    }
}

/// The end of the value starting at `i`.
fn scan_value(b: &[u8], i: usize, depth: usize) -> Result<usize, String> {
    if depth > 64 {
        return Err("nesting too deep".into());
    }
    match b.get(i) {
        Some(b'"') => scan_string(b, i),
        Some(b'{') => Ok(scan_object(b, i, depth)?.close + 1),
        Some(b'[') => {
            let mut j = skip_ws(b, i + 1)?;
            loop {
                match b.get(j) {
                    Some(b']') => return Ok(j + 1),
                    Some(_) => j = after_item(b, scan_value(b, j, depth + 1)?, b']')?,
                    None => return Err("an unterminated array".into()),
                }
            }
        }
        Some(c) if !matches!(c, b',' | b'}' | b']' | b':') => {
            let mut j = i;
            while b.get(j).is_some_and(|c| {
                !c.is_ascii_whitespace() && !matches!(c, b',' | b'}' | b']' | b'/')
            }) {
                j += 1;
            }
            let word = b.get(i..j).unwrap_or_default();
            serde_json::from_slice::<Value>(word)
                .map_err(|_| format!("a value was expected at byte {i}"))?;
            Ok(j)
        }
        _ => Err(format!("a value was expected at byte {i}")),
    }
}

fn scan_object(b: &[u8], open: usize, depth: usize) -> Result<Obj, String> {
    let mut members = Vec::new();
    let mut i = skip_ws(b, open + 1)?;
    loop {
        match b.get(i) {
            Some(b'}') => {
                return Ok(Obj {
                    open,
                    close: i,
                    members,
                });
            }
            Some(b'"') => {
                let end = scan_string(b, i)?;
                let key: String = serde_json::from_slice(b.get(i..end).unwrap_or_default())
                    .map_err(|e| e.to_string())?;
                let colon = skip_ws(b, end)?;
                if b.get(colon) != Some(&b':') {
                    return Err(format!("a `:` was expected at byte {colon}"));
                }
                let vs = skip_ws(b, colon + 1)?;
                let ve = scan_value(b, vs, depth + 1)?;
                members.push(Member {
                    key,
                    key_at: i,
                    val: (vs, ve),
                });
                i = after_item(b, ve, b'}')?;
            }
            _ => return Err(format!("a key or `}}` was expected at byte {i}")),
        }
    }
}

/// The top-level object of a JSON document, with the byte after it checked to hold nothing else.
fn root_object(text: &str) -> Result<Obj, String> {
    let b = text.as_bytes();
    let i = skip_ws(b, 0)?;
    if b.get(i) != Some(&b'{') {
        return Err("the top level is not a JSON object".into());
    }
    let obj = scan_object(b, i, 0)?;
    if skip_ws(b, obj.close + 1)? != b.len() {
        return Err("text after the top-level object".into());
    }
    Ok(obj)
}

/// The indentation of the line holding byte `at`.
fn line_indent(text: &str, at: usize) -> String {
    let start = text
        .get(..at)
        .and_then(|t| t.rfind('\n'))
        .map_or(0, |n| n + 1);
    text.get(start..)
        .unwrap_or_default()
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// `value` pretty-printed, its lines after the first indented by `indent`.
fn pretty_at(value: &Value, indent: &str) -> String {
    serde_json::to_string_pretty(value)
        .unwrap_or_default()
        .replace('\n', &format!("\n{indent}"))
}

/// Insert `"key": value` as the last member of `obj`.
fn insert_member(text: &mut String, obj: &Obj, key: &str, value: &Value) {
    let closing_indent = line_indent(text, obj.open);
    let member_indent = match obj.members.first() {
        Some(m) => line_indent(text, m.key_at),
        None => format!("{closing_indent}  "),
    };
    let k = serde_json::to_string(key).unwrap_or_default();
    let member = format!("{k}: {}", pretty_at(value, &member_indent));
    match obj.members.last() {
        Some(last) => text.insert_str(last.val.1, &format!(",\n{member_indent}{member}")),
        None => {
            let inner = format!("\n{member_indent}{member}\n{closing_indent}");
            text.replace_range(obj.open + 1..obj.close, &inner);
        }
    }
}

/// Delete member `i` of `obj` from the text, with its comma.
fn remove_member(text: &mut String, obj: &Obj, i: usize) {
    let Some(m) = obj.members.get(i) else { return };
    if let Some(next) = obj.members.get(i + 1) {
        text.replace_range(m.key_at..next.key_at, "");
    } else if i > 0
        && let Some(prev) = obj.members.get(i - 1)
    {
        text.replace_range(prev.val.1..m.val.1, "");
    } else {
        text.replace_range(obj.open + 1..obj.close, "");
    }
}

/// Set our entry in the JSON text, in the object under the client's list key.
fn edit_json(text: &mut String, shape: Shape, exe: &str, action: Action) -> Result<Change, String> {
    if text.trim().is_empty() {
        if action == Action::Disconnect {
            return Ok(Change::Absent);
        }
        // Muse Code refuses to start with a settings file that has no `schema_version`.
        *text = if shape == Shape::Muse {
            "{\n  \"schema_version\": 1\n}\n".into()
        } else {
            "{}\n".into()
        };
    }
    let root = root_object(text)?;
    let key = if shape == Shape::AtomCode && root.members.iter().any(|m| m.key == "servers") {
        "servers"
    } else {
        shape.list_key()
    };
    let list_open = match root.members.iter().find(|m| m.key == key) {
        Some(m) if text.as_bytes().get(m.val.0) == Some(&b'{') => m.val.0,
        Some(_) => return Err(format!("`{key}` is not a JSON object")),
        None if action == Action::Disconnect => return Ok(Change::Absent),
        None => {
            insert_member(text, &root, key, &json!({}));
            let root = root_object(text)?;
            let list = root.members.iter().find(|m| m.key == key);
            list.map(|m| m.val.0)
                .ok_or("the server list could not be added")?
        }
    };
    let list = scan_object(text.as_bytes(), list_open, 0)?;
    let Some(at) = list.members.iter().position(|m| m.key == NAME) else {
        if action == Action::Disconnect {
            return Ok(Change::Absent);
        }
        insert_member(text, &list, NAME, &shape.entry(exe));
        end_with_newline(text);
        return Ok(Change::Added);
    };
    let (start, end) = list.members.get(at).map(|m| m.val).unwrap_or_default();
    // An entry with a comment inside is not plain JSON: the user wrote it.
    let Ok(entry) = serde_json::from_str::<Value>(text.get(start..end).unwrap_or_default()) else {
        return Ok(Change::Custom);
    };
    let change = match (judge(Some(&entry), exe), action) {
        (Verdict::Same | Verdict::Stale, Action::Disconnect) => {
            remove_member(text, &list, at);
            Change::Removed
        }
        (Verdict::Stale, Action::Connect) => {
            let indent = line_indent(text, start);
            text.replace_range(start..end, &pretty_at(&with_command(&entry, exe), &indent));
            Change::Updated
        }
        (Verdict::Same, Action::Connect) => return Ok(Change::Unchanged),
        (Verdict::Add | Verdict::Custom, _) => return Ok(Change::Custom),
    };
    end_with_newline(text);
    Ok(change)
}

fn end_with_newline(text: &mut String) {
    if !text.ends_with('\n') {
        text.push('\n');
    }
}

/// Set our entry in Codex's TOML.
fn edit_toml(text: &mut String, exe: &str, action: Action) -> Result<Change, String> {
    use toml_edit::{Array, DocumentMut, Item, Table, value};
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    if doc.get("mcp_servers").is_some_and(|i| !i.is_table()) {
        return Err("`mcp_servers` is not a table".into());
    }
    let existing = match doc.get("mcp_servers").and_then(|t| t.get(NAME)) {
        None => None,
        Some(item) => match (item.as_table(), item.as_inline_table()) {
            (Some(t), _) => Some(toml_to_json(t)),
            (None, Some(t)) => Some(toml_to_json(&t.clone().into_table())),
            (None, None) => return Ok(Change::Custom),
        },
    };
    let change = match (judge(existing.as_ref(), exe), action) {
        (Verdict::Add, Action::Disconnect) => return Ok(Change::Absent),
        (Verdict::Same, Action::Connect) => return Ok(Change::Unchanged),
        (Verdict::Custom, _) => return Ok(Change::Custom),
        (Verdict::Same | Verdict::Stale, Action::Disconnect) => {
            if let Some(t) = doc.get_mut("mcp_servers").and_then(Item::as_table_mut) {
                t.remove(NAME);
            }
            Change::Removed
        }
        (Verdict::Add, Action::Connect) => {
            let mut entry = Table::new();
            entry.insert("command", value(exe));
            entry.insert("args", value(full_args(exe).into_iter().collect::<Array>()));
            let servers = doc.entry("mcp_servers").or_insert_with(|| {
                let mut t = Table::new();
                t.set_implicit(true);
                Item::Table(t)
            });
            if let Some(s) = servers.as_table_mut() {
                s.insert(NAME, Item::Table(entry));
            }
            Change::Added
        }
        (Verdict::Stale, Action::Connect) => {
            if let Some(entry) = doc.get_mut("mcp_servers").and_then(|t| t.get_mut(NAME)) {
                if let Some(command) = entry.get_mut("command") {
                    *command = value(exe);
                }
                if let Some(a) = entry.get_mut("args").and_then(Item::as_array_mut) {
                    set_lead(a, lead(exe), ARGS.len());
                }
            }
            Change::Updated
        }
    };
    *text = doc.to_string();
    end_with_newline(text);
    Ok(change)
}

/// Put `lead` before the last `own` values of `args`, in place of what is there. Those values keep
/// the comments and line breaks around them.
fn set_lead(args: &mut toml_edit::Array, lead: &[&str], own: usize) {
    while args.len() > own {
        args.remove(0);
    }
    for (i, a) in lead.iter().enumerate() {
        args.insert(i, *a);
    }
    // One line reads `["run", "mcp"]`: a space between two values, none before the first.
    for (i, v) in args.iter_mut().enumerate() {
        if v.decor()
            .prefix()
            .and_then(|p| p.as_str())
            .is_none_or(|p| p.trim_matches(' ').is_empty())
        {
            v.decor_mut().set_prefix(if i == 0 { "" } else { " " });
        }
    }
}

/// The `command` and `args` of a TOML table, as JSON for `judge`.
fn toml_to_json(t: &toml_edit::Table) -> Value {
    let command = t.get("command").and_then(|c| c.as_str()).map(|c| json!(c));
    let args = t.get("args").and_then(|a| a.as_array()).map(|a| {
        Value::Array(
            a.iter()
                .filter_map(|x| x.as_str().map(|s| json!(s)))
                .collect(),
        )
    });
    let mut m = serde_json::Map::new();
    if let Some(c) = command {
        m.insert("command".into(), c);
    }
    if let Some(a) = args {
        m.insert("args".into(), a);
    }
    Value::Object(m)
}

#[cfg(test)]
#[path = "agent_setup_tests.rs"]
mod tests;
