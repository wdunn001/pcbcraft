//! The gate between the model and the design: a verdict for every tool call.
//!
//! Context: adapted from SolidCraft (MIT OR Apache-2.0), commit 32558d0a,
//! `crates/ui-egui/src/agent_chat/gate.rs`, mapped to PCBCraft's tool names from
//! `pcbcraft_mcp::tool_list()` (`../../mcp/src/lib.rs`).
//! Rules: reads run in every mode; design edits ask in mode Ask; file and session actions ask
//! outside mode All; a name not in the tool list, or arguments the engine's schema rejects, are
//! refused with the engine's reason. Every tool in the list gets a verdict in every mode.
//! Do not: let a tool that writes a file or replaces the design into the read list.

use crate::rules_edit::tool_touches_rules_edit;
use pcbcraft_engine::Session;
use serde_json::Value;

/// Why the gate waits before a rules, net class or severity edit runs.
pub const RULES_EDIT_REASON: &str = "changes a design rule, net class or check severity";

/// How much the assistant may do without asking.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Ord,
    PartialOrd,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum Mode {
    /// Ask before every edit.
    #[default]
    Ask,
    /// Edits to the design run; files and sessions still ask.
    Edits,
    /// Everything runs.
    All,
}

impl Mode {
    /// Every mode, in the order Settings lists them.
    pub const ALL: [Mode; 3] = [Mode::Ask, Mode::Edits, Mode::All];

    /// The short id kept in files.
    pub fn id(self) -> &'static str {
        match self {
            Mode::Ask => "ask",
            Mode::Edits => "edits",
            Mode::All => "all",
        }
    }

    /// The mode for an id from [`Mode::id`].
    pub fn parse(id: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.id() == id)
    }

    /// The words Settings shows.
    pub fn label(self) -> &'static str {
        match self {
            Mode::Ask => "Ask every time",
            Mode::Edits => "Auto-allow design edits",
            Mode::All => "Allow everything",
        }
    }
}

/// What to do with one tool call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Run it now; `change` is true when it edits the design (counts toward the turn limit).
    Run {
        /// True when the call edits the design.
        change: bool,
    },
    /// Wait for the user; the text says why.
    Ask(String),
    /// Do not run it; the text is the reason given to the model.
    Refuse(String),
}

/// Tools that only read.
const READS: &[&str] = &[
    "list_commands",
    "inspect_design",
    "checks",
    "screenshot",
    "board_mesh",
    "design.summary",
    "library.catalog",
    "library.starter_models.list",
    "library.connector.generate",
    "library.builtin.generate",
    "library.search",
    "library.list",
    "parts.search",
    "library.inspect_symbol",
    "library.inspect_footprint",
    "library.sources",
    "library.read_part_sidecar",
    "library.compare",
    "library.samtec.manufacturer_page",
    "design.recents",
    "search_knowledge",
];
/// Engine commands that only read, sent through `execute` or `batch`.
const READ_COMMANDS: &[&str] = &[
    "design.summary",
    "component.find",
    "footprint.find",
    "board.bounds",
    "board.statistics",
    "net.members",
    "net.lengths",
    "net.chain",
    "schematic.net_pages",
    "padstack.report",
];
/// Tools that touch files or replace the whole design.
const SESSION_ACTIONS: &[&str] = &[
    "open",
    "save",
    "export",
    "new_design",
    "sample_design",
    "library.add_folder",
    "library.remove_folder",
    "library.set_source_role",
    "library.save",
];
/// Parameter names that always hold a file or folder.
pub const FILE_KEYS: &[&str] = &[
    "path",
    "directory",
    "dir",
    "file",
    "filename",
    "folder",
    "output_path",
    "root",
    "symbol_path",
    "footprint_path",
];
/// Parameter names that sometimes hold a file name.
pub const AMBIGUOUS_KEYS: &[&str] = &["name", "source", "target"];
/// Endings that make an ambiguous value read like a file name.
pub const FILE_EXTENSIONS: &[&str] = &[
    ".pcbcraft",
    ".zip",
    ".csv",
    ".txt",
    ".svg",
    ".png",
    ".pdf",
    ".dxf",
    ".json",
    ".kicad_pcb",
    ".kicad_mod",
    ".kicad_sym",
    ".pcbcraft-lib",
];

/// The most commands one batch may carry.
const BATCH_LIMIT: usize = 128;

fn is_file_tool(tool: &str) -> bool {
    SESSION_ACTIONS.contains(&tool)
        || tool.ends_with(".write")
        || tool.ends_with(".export")
        || tool.ends_with("_svg")
        || tool.starts_with("library.export_")
}

fn reads_like_a_file(value: &str) -> bool {
    value.contains('/')
        || value.contains('\\')
        || FILE_EXTENSIONS
            .iter()
            .any(|e| value.to_ascii_lowercase().ends_with(e))
}

fn entry_names_a_path(key: &str, value: &Value) -> bool {
    (FILE_KEYS.contains(&key) && value.is_string())
        || (AMBIGUOUS_KEYS.contains(&key) && value.as_str().is_some_and(reads_like_a_file))
}

/// True when a command's parameters name a file or folder, including nested objects.
fn params_touch_files(params: &Value) -> bool {
    match params {
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| entry_names_a_path(k, v) || params_touch_files(v)),
        Value::Array(items) => items.iter().any(params_touch_files),
        _ => false,
    }
}

/// True when an engine command writes symbol, footprint and sidecar files on disk.
fn command_writes_folder_library(command: &str, params: &Value) -> bool {
    command == "part.save"
        && params
            .get("target")
            .and_then(Value::as_str)
            .is_some_and(|t| t == "personal" || t == "shared")
}

fn command_needs_plugin_approval(command: &str) -> bool {
    command == "plugins.approve"
}

fn calls_plugin_approve(tool: &str, args: &Value) -> bool {
    engine_commands(tool, args).iter().any(|c| {
        c.get("command")
            .and_then(Value::as_str)
            .is_some_and(command_needs_plugin_approval)
    })
}

/// Whether the engine has a command of this name. The names are kept, as building the command
/// list takes long for a check on every call.
fn is_engine_command(name: &str) -> bool {
    static NAMES: std::sync::LazyLock<std::collections::HashSet<&'static str>> =
        std::sync::LazyLock::new(|| pcbcraft_engine::commands().iter().map(|c| c.id).collect());
    NAMES.contains(name)
}

/// The engine commands in a call, each with its `command` and `params`: from `execute`, `batch`
/// and `dry_run`, and from a command called as a tool of its own name.
pub fn engine_commands(tool: &str, args: &Value) -> Vec<Value> {
    match tool {
        // Only the command itself: the call may also carry the revision it expects.
        "execute" => vec![serde_json::json!({
            "command": args.get("command"),
            "params": args.get("params"),
        })],
        "batch" | "dry_run" => args
            .get("commands")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        name if is_engine_command(name) => {
            vec![serde_json::json!({"command": name, "params": args})]
        }
        _ => vec![],
    }
}

/// True when a call holds nothing but commands that read.
fn only_reads(tool: &str, args: &Value) -> bool {
    let commands = engine_commands(tool, args);
    !commands.is_empty()
        && commands.iter().all(|c| {
            c.get("command")
                .and_then(Value::as_str)
                .is_some_and(|name| READ_COMMANDS.contains(&name))
        })
}

/// True when the call edits the design (the turn's change count and undo step).
pub fn edits_design(tool: &str, args: &Value) -> bool {
    match tool {
        "open" | "new_design" | "sample_design" | "undo" | "redo" => true,
        t if READS.contains(&t) || is_file_tool(t) || t == "dry_run" => false,
        t if only_reads(t, args) => false,
        _ => true,
    }
}

/// True when a call names a file or folder, or writes into a library outside the design.
fn files_or_library(tool: &str, args: &Value) -> bool {
    is_file_tool(tool)
        || engine_commands(tool, args).iter().any(|c| {
            let name = c.get("command").and_then(Value::as_str).unwrap_or("");
            is_file_tool(name)
                || c.get("params").is_some_and(|p| {
                    params_touch_files(p) || command_writes_folder_library(name, p)
                })
        })
        || (!matches!(tool, "execute" | "batch") && params_touch_files(args))
}

/// Decide what happens to `tool` called with `args`.
///
/// `undo_left` is how many of this message's own changes `undo` could still take back; asking
/// for more undoes work from before the message. `always` holds keys the user chose to always
/// allow (see [`tool_key`]).
pub fn request(
    tool: &str,
    args: &Value,
    mode: Mode,
    undo_left: usize,
    always: &[String],
) -> Verdict {
    if tool == "search_knowledge" {
        return Verdict::Run { change: false };
    }
    if let Err(reason) = pcbcraft_mcp::check_args(tool, args) {
        return Verdict::Refuse(reason);
    }
    if tool == "batch" && engine_commands(tool, args).len() > BATCH_LIMIT {
        return Verdict::Refuse(format!("a batch holds at most {BATCH_LIMIT} commands"));
    }
    if READS.contains(&tool) {
        return Verdict::Run { change: false };
    }
    if tool == "dry_run" || only_reads(tool, args) {
        return Verdict::Run { change: false };
    }
    if tool == "undo" || tool == "redo" {
        return if undo_left == 0 && mode != Mode::All {
            Verdict::Ask("undoes work done before this message".into())
        } else {
            Verdict::Run { change: true }
        };
    }
    if files_or_library(tool, args) {
        return if mode == Mode::All {
            Verdict::Run {
                change: edits_design(tool, args),
            }
        } else {
            Verdict::Ask("works with files or replaces the design".into())
        };
    }
    if calls_plugin_approve(tool, args) && mode != Mode::All {
        return Verdict::Ask("plugin approval is your decision".into());
    }
    if tool_touches_rules_edit(tool, args) {
        return if mode == Mode::All {
            Verdict::Run {
                change: edits_design(tool, args),
            }
        } else {
            Verdict::Ask(RULES_EDIT_REASON.into())
        };
    }
    if mode != Mode::Ask || always.contains(&tool_key(tool, args)) {
        Verdict::Run { change: true }
    } else {
        Verdict::Ask("changes the design".into())
    }
}

/// The name "Always allow" remembers: the command for `execute`, `batch` for a batch.
pub fn tool_key(tool: &str, args: &Value) -> String {
    if tool == "execute"
        && let Some(command) = args.get("command").and_then(Value::as_str)
    {
        return command.to_string();
    }
    tool.to_string()
}

/// A plain title for the approval card: what the call does, naming parts and nets as `design`
/// knows them. A command without a title of its own, or one that points to something that is not
/// in the design, keeps its plain name.
pub fn describe(tool: &str, args: &Value, design: Option<&Session>) -> String {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let one = |v: &Value| {
        describe_command(
            &text(v, "command").unwrap_or_default(),
            v.get("params").unwrap_or(&Value::Null),
            design,
        )
    };
    match tool {
        "batch" => match args.get("commands").and_then(Value::as_array) {
            Some(list) if list.len() == 1 => list.iter().map(one).collect(),
            _ => format!("Batch of {} commands", engine_commands(tool, args).len()),
        },
        "execute" => one(args),
        "undo" => "Undo the last change".into(),
        "redo" => "Redo the last change".into(),
        "new_design" => "Start a new empty design".into(),
        "sample_design" => "Load the example design".into(),
        "open" | "save" => {
            let path = text(args, "path").unwrap_or_default();
            let name = path.rsplit(['/', '\\']).next().unwrap_or("");
            let verb = if tool == "open" {
                "Open"
            } else {
                "Save the design to"
            };
            format!("{verb} {name}")
        }
        other => describe_command(other, args, design),
    }
}

fn describe_command(command: &str, params: &Value, design: Option<&Session>) -> String {
    let get = |k: &str| params.get(k).and_then(Value::as_str).map(short);
    if command == "component.add" {
        let kind = get("kind").unwrap_or_else(|| "part".into());
        return match (get("reference"), get("value")) {
            (Some(r), Some(v)) => format!("Add {kind} {r} ({v})"),
            (Some(r), None) => format!("Add {kind} {r}"),
            _ => format!("Add a {kind}"),
        };
    }
    design
        .and_then(|design| named_title(command, params, design))
        .unwrap_or_else(|| command.replace(['.', '_'], " "))
}

/// The title of a common command, or `None` when it has none or names something unknown.
fn named_title(command: &str, params: &Value, design: &Session) -> Option<String> {
    let word = |k: &str| params.get(k).and_then(Value::as_str).map(short);
    let number = |k: &str| params.get(k).and_then(Value::as_f64);
    let id = |k: &str| params.get(k).and_then(Value::as_u64);
    let project = &design.project;
    let part = |id: u64| project.component(id).map(|c| short(&c.reference));
    let placed = |id: u64| project.footprint(id).and_then(|f| part(f.component));
    let net = |id: u64| {
        let found = project.nets.iter().find(|n| n.id == id)?;
        Some(short(&found.name))
    };
    let pins = || {
        let list = params.get("pins")?.as_array()?;
        if list.len() > 3 {
            return Some(format!("{} pins", list.len()));
        }
        let names: Option<Vec<String>> = list
            .iter()
            .map(|pin| {
                let part = part(pin.get("component")?.as_u64()?)?;
                let pin = short(pin.get("pin")?.as_str()?);
                Some(format!("{part} pin {pin}"))
            })
            .collect();
        names.filter(|n| !n.is_empty()).map(|n| n.join(", "))
    };
    Some(match command {
        "component.value" => format!("Set {} to {}", part(id("id")?)?, word("value")?),
        "component.reference" => format!("Rename {} to {}", part(id("id")?)?, word("reference")?),
        "component.move" => format!("Move {} on the schematic", part(id("id")?)?),
        "component.rotate" => format!(
            "Turn {} to {}° on the schematic",
            part(id("id")?)?,
            number("degrees")?
        ),
        "footprint.move" => format!("Move {} on the board", placed(id("id")?)?),
        "footprint.rotate" => format!(
            "Turn {} to {}° on the board",
            placed(id("id")?)?,
            number("degrees")?
        ),
        "net.create" => format!("Add net {}", word("name")?),
        "net.rename" => format!("Rename net {} to {}", net(id("id")?)?, word("name")?),
        "net.connect" => format!("Connect {} to {}", pins()?, net(id("net")?)?),
        "net.disconnect" => format!("Disconnect {} from {}", pins()?, net(id("net")?)?),
        "track.add" => format!("Add a track on {}", net(id("net")?)?),
        "board.resize" => format!(
            "Make the board a {} x {} mm rectangle",
            number("width")?,
            number("height")?
        ),
        _ => return None,
    })
}

/// A name or value on one line and at most 40 characters, so that it cannot hide the rest of the
/// title.
fn short(text: &str) -> String {
    const MOST: usize = 40;
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if line.chars().count() <= MOST {
        return line;
    }
    let cut: String = line.chars().take(MOST - 1).collect();
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn add(reference: &str) -> Value {
        json!({"command":"component.add","params":{"kind":"resistor","reference":reference,"value":"10k","position":{"x":1.0,"y":2.0}}})
    }

    #[test]
    fn the_gate_refuses_and_limits() {
        assert!(matches!(
            request("no_such_tool", &json!({}), Mode::All, 0, &[]),
            Verdict::Refuse(_)
        ));
        let many = json!({"commands": vec![add("R1"); 129]});
        assert!(matches!(
            request("batch", &many, Mode::All, 0, &[]),
            Verdict::Refuse(_)
        ));
    }

    #[test]
    fn plugins_list_asks_before_reading_a_folder() {
        let root = json!({"root": "/tmp/plugins"});
        for mode in [Mode::Ask, Mode::Edits] {
            assert!(
                matches!(
                    request("plugins.list", &root, mode, 0, &[]),
                    Verdict::Ask(_)
                ),
                "plugins.list must ask in {mode:?}"
            );
            let via_execute = json!({
                "command": "plugins.list",
                "params": {"root": "/tmp/plugins"}
            });
            assert!(
                matches!(
                    request("execute", &via_execute, mode, 0, &[]),
                    Verdict::Ask(_)
                ),
                "execute plugins.list must ask in {mode:?}"
            );
            let via_batch = json!({
                "commands": [via_execute]
            });
            assert!(
                matches!(request("batch", &via_batch, mode, 0, &[]), Verdict::Ask(_)),
                "batch plugins.list must ask in {mode:?}"
            );
        }
        assert_eq!(
            request("plugins.list", &root, Mode::All, 0, &[]),
            Verdict::Run { change: true }
        );
    }

    #[test]
    fn part_import_asks_before_reading_library_files() {
        let params = json!({
            "symbol_path": "/tmp/parts/R.kicad_sym",
            "symbol_name": "R",
            "footprint_path": "/tmp/parts/R.kicad_mod",
            "mpn": "TEST-001"
        });
        for mode in [Mode::Ask, Mode::Edits] {
            let via_execute = json!({
                "command": "part.import",
                "params": params
            });
            assert!(
                matches!(
                    request("execute", &via_execute, mode, 0, &[]),
                    Verdict::Ask(_)
                ),
                "execute part.import must ask in {mode:?}"
            );
            let via_batch = json!({"commands": [via_execute]});
            assert!(
                matches!(request("batch", &via_batch, mode, 0, &[]), Verdict::Ask(_)),
                "batch part.import must ask in {mode:?}"
            );
        }
        let via_execute = json!({
            "command": "part.import",
            "params": params
        });
        assert_eq!(
            request("execute", &via_execute, Mode::All, 0, &[]),
            Verdict::Run { change: true }
        );
    }

    #[test]
    fn nested_object_parameters_with_library_paths_count_as_files() {
        let params = json!({
            "incumbent": {"mpn": "A"},
            "candidate_geometry": {
                "symbol_path": "/tmp/s.kicad_sym",
                "symbol": "R",
                "footprint_path": "/tmp/f.kicad_mod"
            }
        });
        assert!(params_touch_files(&params));
    }

    #[test]
    fn file_actions_wait_for_the_user() {
        for mode in [Mode::Ask, Mode::Edits] {
            assert!(matches!(
                request("save", &json!({"path":"/tmp/a.pcbcraft"}), mode, 0, &[]),
                Verdict::Ask(_)
            ));
            assert!(matches!(
                request("gerber.export", &json!({"path":"/tmp/out"}), mode, 0, &[]),
                Verdict::Ask(_)
            ));
        }
        assert_eq!(
            request(
                "save",
                &json!({"path":"/tmp/a.pcbcraft"}),
                Mode::All,
                0,
                &[]
            ),
            Verdict::Run { change: false }
        );
    }

    #[test]
    fn permission_modes_decide_what_asks() {
        let a = add("R1");
        assert!(matches!(
            request("execute", &a, Mode::Ask, 0, &[]),
            Verdict::Ask(_)
        ));
        assert_eq!(
            request("execute", &a, Mode::Edits, 0, &[]),
            Verdict::Run { change: true }
        );
        assert_eq!(
            request("execute", &a, Mode::Ask, 0, &["component.add".into()]),
            Verdict::Run { change: true }
        );
        assert_eq!(
            request("inspect_design", &json!({}), Mode::Ask, 0, &[]),
            Verdict::Run { change: false }
        );
        assert_eq!(
            request(
                "search_knowledge",
                &json!({"query": "clearance", "limit": 3}),
                Mode::Ask,
                0,
                &[]
            ),
            Verdict::Run { change: false }
        );
        assert!(matches!(
            request("undo", &json!({}), Mode::Edits, 0, &[]),
            Verdict::Ask(_)
        ));
        assert_eq!(
            request("undo", &json!({}), Mode::Edits, 2, &[]),
            Verdict::Run { change: true }
        );
    }

    #[test]
    fn every_tool_in_the_list_gets_a_verdict_in_every_mode() {
        let list = pcbcraft_mcp::tool_list();
        let names: Vec<String> = list["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["name"].as_str().map(str::to_string))
            .collect();
        assert!(names.len() > 100);
        for name in &names {
            for mode in [Mode::Ask, Mode::Edits, Mode::All] {
                // Empty arguments may be refused by the schema; the call must still not panic
                // and a file tool must never run silently outside mode All.
                let v = request(name, &json!({}), mode, 0, &[]);
                if is_file_tool(name) && mode != Mode::All {
                    assert!(
                        !matches!(v, Verdict::Run { .. }),
                        "{name} ran without asking"
                    );
                }
            }
        }
        for read in READS.iter().filter(|r| names.iter().any(|n| n == *r)) {
            assert!(!is_file_tool(read), "{read} is both a read and a file tool");
        }
    }

    #[test]
    fn a_malformed_execute_is_refused_with_the_engines_reason_and_runs_nothing() {
        let bad =
            json!({"command":"component.add","params":{"kind":"resistor","position":"nowhere"}});
        match request("execute", &bad, Mode::All, 0, &[]) {
            Verdict::Refuse(reason) => assert!(!reason.is_empty()),
            other => assert_eq!(other, Verdict::Refuse(String::new()), "must refuse"),
        }
        let unknown = json!({"command":"no.such","params":{}});
        assert!(
            matches!(request("execute", &unknown, Mode::All, 0, &[]), Verdict::Refuse(r) if r.contains("unknown"))
        );
    }

    #[test]
    fn the_card_title_names_the_part() {
        let a = add("R1");
        assert_eq!(describe("execute", &a, None), "Add resistor R1 (10k)");
        assert_eq!(tool_key("execute", &a), "component.add");
        assert_eq!(
            describe("batch", &json!({"commands":[{},{}]}), None),
            "Batch of 2 commands"
        );
    }

    #[test]
    fn the_commands_of_every_call_are_engine_commands() -> Result<(), String> {
        let value = json!({"id": 1, "value": "1k"});
        let one = json!({"command": "component.value", "params": value});
        let mut expecting = one.clone();
        expecting["expected_revision"] = json!(3);
        for (tool, args) in [
            ("execute", expecting),
            ("batch", json!({"commands": [one], "expected_revision": 3})),
            ("component.value", value.clone()),
        ] {
            let list = Value::Array(engine_commands(tool, &args));
            let list: Vec<pcbcraft_engine::Command> =
                serde_json::from_value(list).map_err(|e| format!("{tool}: {e}"))?;
            assert_eq!(list.len(), 1, "{tool}");
            assert_eq!(list[0].command, "component.value", "{tool}");
            assert_eq!(list[0].params, value, "{tool}");
        }
        Ok(())
    }

    fn verdict_kind(v: &Verdict) -> &'static str {
        match v {
            Verdict::Ask(_) => "Ask",
            Verdict::Run { .. } => "Run",
            Verdict::Refuse(_) => "Refuse",
        }
    }

    /// File-oriented engine commands may differ only in `Run::change` in mode All.
    fn allowed_change_flag_mismatch(command: &str) -> Option<&'static str> {
        if command.ends_with(".export")
            || command.ends_with(".write")
            || command.ends_with("_svg")
            || command.starts_with("library.export_")
        {
            Some(
                "a file export or write by its own name does not set the design-change flag in mode All",
            )
        } else {
            None
        }
    }

    fn assert_direct_and_execute_verdicts_match(
        name: &str,
        params: &Value,
        mode: Mode,
        direct: &Verdict,
        via_execute: &Verdict,
    ) -> Result<(), String> {
        if verdict_kind(direct) != verdict_kind(via_execute) {
            return Err(format!(
                "{name} {mode:?} {params}: direct is {} but execute is {}",
                verdict_kind(direct),
                verdict_kind(via_execute),
            ));
        }
        if direct == via_execute {
            return Ok(());
        }
        if matches!(direct, Verdict::Refuse(_)) && matches!(via_execute, Verdict::Refuse(_)) {
            return Ok(());
        }
        if mode == Mode::All
            && allowed_change_flag_mismatch(name).is_some()
            && matches!(
                (direct, via_execute),
                (Verdict::Run { change: _ }, Verdict::Run { change: _ })
            )
        {
            return Ok(());
        }
        let documented = allowed_change_flag_mismatch(name).unwrap_or("no exception");
        Err(format!(
            "{name} {mode:?} {params}: direct {direct:?}, execute {via_execute:?}; allowed only when documented ({documented})"
        ))
    }

    #[test]
    fn intended_request_differences_are_listed_with_a_short_reason() {
        let mut any = false;
        for command in pcbcraft_engine::commands() {
            let name = command.id;
            if let Some(reason) = allowed_change_flag_mismatch(name) {
                any = true;
                assert!(!reason.is_empty(), "{name}");
            }
        }
        assert!(any, "at least one documented exception");
    }

    #[test]
    fn mismatched_ask_run_or_refuse_between_call_forms_fails() -> Result<(), String> {
        let params = json!({});
        let run = Verdict::Run { change: false };
        let ask = Verdict::Ask("test".into());
        assert_direct_and_execute_verdicts_match("probe", &params, Mode::Ask, &run, &run)?;
        let mismatch =
            assert_direct_and_execute_verdicts_match("probe", &params, Mode::Ask, &run, &ask);
        if mismatch.is_ok() {
            return Err("Ask vs Run must fail".into());
        }
        Ok(())
    }

    #[test]
    fn a_command_called_by_its_own_name_gets_the_verdict_it_gets_through_execute()
    -> Result<(), String> {
        let kinds = [
            json!({}),
            json!({"target": "shared"}),
            json!({"path": "/tmp/a.txt"}),
        ];
        for command in pcbcraft_engine::commands() {
            let name = command.id;
            if READS.contains(&name) {
                continue;
            }
            for params in &kinds {
                let through = json!({"command": name, "params": params});
                if !is_file_tool(name) {
                    let direct_edit = edits_design(name, params);
                    let via_edit = edits_design("execute", &through);
                    if direct_edit != via_edit {
                        return Err(format!(
                            "{name} {params}: edits_design direct {direct_edit}, execute {via_edit}"
                        ));
                    }
                }
                for mode in Mode::ALL {
                    let direct = request(name, params, mode, 0, &[]);
                    let via_execute = request("execute", &through, mode, 0, &[]);
                    assert_direct_and_execute_verdicts_match(
                        name,
                        params,
                        mode,
                        &direct,
                        &via_execute,
                    )?;
                }
            }
        }
        Ok(())
    }

    #[test]
    fn the_card_title_says_what_a_common_command_does() -> Result<(), String> {
        let design = Session::sample().map_err(|e| e.to_string())?;
        let r1 = design
            .project
            .components
            .iter()
            .find(|c| c.reference == "R1")
            .ok_or("the example has no R1")?
            .id;
        let net = design.project.nets.first().ok_or("no net")?;
        let title = |command: &str, params: Value| {
            let args = json!({"command": command, "params": params});
            describe("execute", &args, Some(&design))
        };
        let value = json!({"id": r1, "value": "470 ohm"});
        assert_eq!(title("component.value", value.clone()), "Set R1 to 470 ohm");
        assert_eq!(
            title("net.rename", json!({"id": net.id, "name": "SUPPLY"})),
            format!("Rename net {} to SUPPLY", net.name)
        );
        assert_eq!(
            title(
                "net.connect",
                json!({"net": net.id, "pins": [{"component": r1, "pin": "1"}]})
            ),
            format!("Connect R1 pin 1 to {}", net.name)
        );
        let single = json!({"commands": [{"command": "component.value", "params": value}]});
        assert_eq!(
            describe("batch", &single, Some(&design)),
            "Set R1 to 470 ohm"
        );
        let long = title(
            "component.value",
            json!({"id": r1, "value": "1\n".repeat(90)}),
        );
        assert!(!long.contains('\n') && long.chars().count() < 60, "{long}");
        // No title of its own, and a part that is not in the design.
        assert_eq!(title("zone.pour", json!({})), "zone pour");
        assert_eq!(
            title("component.value", json!({"id": 999_999, "value": "1k"})),
            "component value"
        );
        Ok(())
    }

    #[test]
    fn rules_edits_ask_even_in_edits_mode() {
        let call = json!({
            "command": "board.clearance.set",
            "params": {"clearance": 0.3},
        });
        assert_eq!(
            request("execute", &call, Mode::Edits, 0, &[]),
            Verdict::Ask(RULES_EDIT_REASON.into())
        );
        assert_eq!(
            request("execute", &call, Mode::All, 0, &[]),
            Verdict::Run { change: true }
        );
    }

    #[test]
    fn plugin_approval_waits_for_the_user() {
        let approve = json!({
            "command": "plugins.approve",
            "params": {"root": "/tmp/plugins", "plugin_id": "demo"},
        });
        for mode in [Mode::Ask, Mode::Edits] {
            assert!(matches!(
                request("execute", &approve, mode, 0, &[]),
                Verdict::Ask(_)
            ));
        }
        assert_eq!(
            request("execute", &approve, Mode::All, 0, &[]),
            Verdict::Run { change: true }
        );
    }

    #[test]
    fn commands_that_only_read_run_without_asking_and_change_nothing() -> Result<(), String> {
        let mut session = pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?;
        let part = session.project.components.first().ok_or("no part")?;
        let (component, pin) = (part.id, part.pins.first().ok_or("no pin")?.number.clone());
        let net = session.project.nets.first().ok_or("no net")?.id;
        let mut reads = Vec::new();
        for name in READ_COMMANDS {
            let params = match *name {
                "component.find" | "footprint.find" => json!({"reference": "R*"}),
                "net.members" | "schematic.net_pages" => json!({"net": net}),
                "net.chain" => json!({"component": component, "pin": pin}),
                _ => json!({}),
            };
            let call = json!({"command": name, "params": params});
            let run = Verdict::Run { change: false };
            assert_eq!(request("execute", &call, Mode::Ask, 0, &[]), run, "{name}");
            let before = (session.revision, json!(session.project));
            session
                .execute(name, params, None)
                .map_err(|e| format!("{name}: {e}"))?;
            assert_eq!(before, (session.revision, json!(session.project)), "{name}");
            reads.push(call);
        }
        assert_eq!(
            request("batch", &json!({"commands": reads}), Mode::Ask, 0, &[]),
            Verdict::Run { change: false }
        );
        reads.push(add("R9"));
        assert!(matches!(
            request("batch", &json!({"commands": reads}), Mode::Ask, 0, &[]),
            Verdict::Ask(_)
        ));
        Ok(())
    }
}
