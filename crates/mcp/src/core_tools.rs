//! The short tool list an assistant gets, with every other tool behind `find_commands` and
//! `call_command`.
//!
//! Why: the full list is over 600 tools and 400 KB, which fills a model's memory before it starts.
//!
//! Context: adapted from SolidCraft (MIT OR Apache-2.0), commit ca999a7d,
//! `crates/mcp/src/find.rs` and `CORE_TOOLS` in `crates/mcp/src/tools.rs`.
//!
//! # Rules
//! - `call_command` becomes a plain call of the tool it names before anything else sees it, so
//!   argument checks, the window and the assistant's approval all work on the real name.
//! - A tool outside the short list can still be called by its own name.
//!
//! # Dependencies
//! - crates/mcp/src/lib.rs (`tool_list`)
//!
//! # Do not
//! - Add these two tools to `tool_list`; it is the list of what can be done to a design.
use crate::{error_result, rpc_error, text_result, tool_list};
use serde_json::{Value, json};

/// The tools listed besides `find_commands` and `call_command`.
const CORE: [&str; 13] = [
    "design.summary",
    "inspect_design",
    "checks",
    "screenshot",
    "batch",
    "dry_run",
    "undo",
    "redo",
    "new_design",
    "open",
    "save",
    "export",
    "help.term",
];
const FIND: &str = "find_commands";
const CALL: &str = "call_command";
/// Matches given when the call names no `limit`.
const DEFAULT_LIMIT: usize = 5;
/// Most matches one call gives.
const MAX_LIMIT: usize = 25;
/// Words that say nothing about what is wanted.
const FILLER: [&str; 20] = [
    "a", "an", "and", "at", "can", "do", "for", "from", "how", "i", "in", "it", "my", "of", "on",
    "the", "this", "to", "want", "with",
];
/// Longest query read; the rest is ignored.
const MAX_QUERY_CHARS: usize = 200;

/// Which tools a session lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolSet {
    /// The short list, with the rest behind `find_commands` and `call_command`.
    Core,
    /// Every tool by name.
    All,
}

impl ToolSet {
    /// Answer `request` through `inner`, listing this set.
    ///
    /// # Dependencies
    /// - apps/pcbcraft-cli/src/main.rs (`mcp`)
    pub fn answer(
        self,
        request: Value,
        inner: impl FnOnce(Value) -> Option<Value>,
    ) -> Option<Value> {
        if self == Self::All {
            return inner(request);
        }
        let method = request.get("method").and_then(Value::as_str);
        // A notification, or a message the usual checks refuse, is not for this layer.
        let id = request
            .get("id")
            .filter(|id| id.is_string() || id.is_number() || id.is_null());
        let version = request.get("jsonrpc").and_then(Value::as_str);
        let (Some(id), Some("2.0")) = (id.cloned(), version) else {
            return inner(request);
        };
        let tool = request.pointer("/params/name").and_then(Value::as_str);
        let args = request.pointer("/params/arguments");
        match (method, tool) {
            (Some("tools/list"), _) => Some(json!({"jsonrpc":"2.0","id":id,"result":core_list()})),
            (Some("tools/call"), Some(FIND)) => {
                let found = find(&tools(), args.unwrap_or(&Value::Null));
                let result = found.map_or_else(error_result, text_result);
                Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
            }
            (Some("tools/call"), Some(CALL)) => match named_call(args) {
                Ok((name, params)) => {
                    let mut call = request;
                    call["params"]["name"] = json!(name);
                    call["params"]["arguments"] = params;
                    let reply = inner(call)?;
                    if reply.pointer("/error/message") == Some(&json!("unknown tool")) {
                        let why = format!("there is no command {name}; look for it with {FIND}");
                        return Some(json!({"jsonrpc":"2.0","id":id,"result":error_result(why)}));
                    }
                    Some(reply)
                }
                Err(why) => Some(rpc_error(id, -32602, &why)),
            },
            (Some("initialize"), _) => {
                let mut reply = inner(request)?;
                if let Some(Value::String(text)) = reply.pointer_mut("/result/instructions") {
                    text.push_str(" Only the most used tools are listed. Find any other command with find_commands and run it with call_command.");
                }
                Some(reply)
            }
            _ => inner(request),
        }
    }
}

/// The command and parameters a `call_command` names.
fn named_call(args: Option<&Value>) -> Result<(String, Value), String> {
    let name = args
        .and_then(|a| a.get("name"))
        .and_then(Value::as_str)
        .ok_or("call_command needs the name of a command")?;
    if name == CALL || name == FIND {
        return Err(format!("call_command cannot call {name}"));
    }
    let params = match args.and_then(|a| a.get("params")) {
        None | Some(Value::Null) => json!({}),
        Some(params @ Value::Object(_)) => params.clone(),
        Some(_) => return Err("params must be an object".into()),
    };
    Ok((name.to_owned(), params))
}

fn tools() -> Vec<Value> {
    match tool_list().get_mut("tools").map(Value::take) {
        Some(Value::Array(tools)) => tools,
        _ => vec![],
    }
}

fn name_of(tool: &Value) -> &str {
    tool.get("name").and_then(Value::as_str).unwrap_or_default()
}

fn core_list() -> Value {
    let mut all = tools();
    let count = all.len();
    let mut listed = vec![
        json!({
            "name": FIND,
            "title": "Find commands",
            "description": format!("Find what else can be done to the design. There are {count} commands, for example to add and wire parts, place and route them, edit libraries, simulate and write fabrication files. Give a few words, such as \"add resistor\" or \"gerber\". Each match has its name and input schema for {CALL}"),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "words to look for, or a command's name"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT}
                },
                "required": ["query"],
                "additionalProperties": false
            },
            "annotations": {"title": "Find commands", "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        }),
        json!({
            "name": CALL,
            "title": "Call a command",
            "description": format!("Run a command {FIND} gave, with params as its input schema says"),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string"},
                    "params": {"type": "object"}
                },
                "required": ["name"],
                "additionalProperties": false
            },
            "annotations": {"title": "Call a command", "readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": false}
        }),
    ];
    for name in CORE {
        if let Some(at) = all.iter().position(|t| name_of(t) == name) {
            listed.push(all.swap_remove(at));
        }
    }
    json!({ "tools": listed })
}

/// The lower-case words of `text`: its runs of letters and digits.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The words of a query that say something; all of them when it has none such.
fn asked_words(query: &str) -> Vec<String> {
    let all = words(query);
    let told: Vec<String> = all
        .iter()
        .filter(|w| !FILLER.contains(&w.as_str()))
        .cloned()
        .collect();
    if told.is_empty() { all } else { told }
}

/// How well each word of `asked` fits `tool`; 0 is no match. A word in the name counts most, then
/// the description, then the inputs with their choices.
fn fit(tool: &Value, asked: &[String]) -> Vec<u32> {
    let about = tool.get("description").and_then(Value::as_str);
    let (name, about) = (words(name_of(tool)), words(about.unwrap_or_default()));
    let inputs = tool.get("inputSchema").map(Value::to_string);
    let inputs = words(&inputs.unwrap_or_default());
    let points = |word: &String| {
        let starts = |w: &String| w.starts_with(word.as_str());
        let mut points = match () {
            () if name.contains(word) => 8,
            () if name.iter().any(starts) => 6,
            () => 0,
        };
        points += match () {
            () if about.contains(word) => 3,
            () if about.iter().any(starts) => 2,
            () => 0,
        };
        points + u32::from(inputs.contains(word))
    };
    asked.iter().map(points).collect()
}

/// The best matches for `args.query` among `tools`, and how many matched at all.
fn find(tools: &[Value], args: &Value) -> Result<Value, String> {
    let query: String = args
        .get("query")
        .and_then(Value::as_str)
        .ok_or("find_commands needs a query, such as \"add resistor\"")?
        .chars()
        .take(MAX_QUERY_CHARS)
        .collect();
    let asked = asked_words(&query);
    if asked.is_empty() {
        return Err("the query needs at least one word, such as \"route\"".into());
    }
    let limit = match args.get("limit") {
        None | Some(Value::Null) => DEFAULT_LIMIT,
        Some(n) => {
            let n = n.as_u64().and_then(|n| usize::try_from(n).ok());
            n.filter(|n| (1..=MAX_LIMIT).contains(n))
                .ok_or_else(|| format!("limit must be a whole number from 1 to {MAX_LIMIT}"))?
        }
    };
    let fits: Vec<Vec<u32>> = tools.iter().map(|t| fit(t, &asked)).collect();
    // A word few commands have tells more than one that many have.
    let worth: Vec<u32> = (0..asked.len())
        .map(|w| {
            let having = fits.iter().filter(|f| f.get(w).is_some_and(|p| *p > 0));
            1 + (tools.len() / having.count().max(1)).max(1).ilog2()
        })
        .collect();
    let mut ranked: Vec<(u32, &Value)> = tools
        .iter()
        .zip(&fits)
        .map(|(tool, fit)| {
            let points: u32 = fit.iter().zip(&worth).map(|(p, w)| p * w).sum();
            // Knowing every word beats knowing one of them well.
            let points = if fit.contains(&0) { points } else { points * 2 };
            // The exact name wins outright.
            let exact = name_of(tool).eq_ignore_ascii_case(query.trim());
            (points + if exact { 100_000 } else { 0 }, tool)
        })
        .filter(|(points, _)| *points > 0)
        .collect();
    // Among equals the shorter, plainer name comes first, then the alphabet, so the same query
    // always gives the same list.
    ranked.sort_by_key(|(points, t)| (std::cmp::Reverse(*points), name_of(t).len(), name_of(t)));
    let matches: Vec<Value> = ranked
        .iter()
        .take(limit)
        .map(|(_, t)| json!({"name": t["name"], "description": t["description"], "input": t["inputSchema"]}))
        .collect();
    let mut reply = json!({"total": ranked.len(), "matches": matches});
    if ranked.is_empty() {
        reply["hint"] =
            json!("Nothing matched. Try other words, such as part of a command's name.");
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DocumentHub, handle_rpc};

    fn hub() -> Result<DocumentHub, String> {
        DocumentHub::new(pcbcraft_engine::Session::default(), None)
    }

    fn ask(hub: &DocumentHub, method: &str, params: &Value) -> Result<Value, String> {
        let request = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
        ToolSet::Core
            .answer(request, |r| handle_rpc(hub, r, None, None))
            .ok_or_else(|| "no reply".into())
    }

    #[test]
    fn the_default_list_is_short() -> Result<(), String> {
        let reply = ask(&hub()?, "tools/list", &json!({}))?;
        let listed = reply["result"]["tools"].as_array().ok_or("no tools")?;
        assert_eq!(listed.len(), CORE.len() + 2, "every core tool exists");
        assert!(listed.len() <= 15);
        let size = reply.to_string().len();
        assert!(size <= 40 * 1024, "{size} bytes");
        Ok(())
    }

    #[test]
    fn all_tools_lists_what_it_always_did() -> Result<(), String> {
        let hub = hub()?;
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
        let reply = ToolSet::All.answer(request, |r| handle_rpc(&hub, r, None, None));
        assert_eq!(reply.ok_or("no reply")?["result"], tool_list());
        Ok(())
    }

    #[test]
    fn every_tool_is_found_by_name_and_called_as_itself() -> Result<(), String> {
        let all = tools();
        assert!(!all.is_empty());
        for tool in &all {
            let name = name_of(tool);
            let found = find(&all, &json!({"query": name, "limit": 1}))?;
            assert_eq!(found["matches"][0]["name"], name);
            assert_eq!(found["matches"][0]["input"], tool["inputSchema"]);
            let call = json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":CALL,"arguments":{"name":name,"params":{"a":1}}}});
            let mut seen = Value::Null;
            ToolSet::Core.answer(call, |r| {
                seen = r;
                Some(json!({}))
            });
            assert_eq!(seen["params"], json!({"name": name, "arguments": {"a": 1}}));
        }
        Ok(())
    }

    #[test]
    fn a_command_found_by_plain_words_edits_the_design() -> Result<(), String> {
        let hub = hub()?;
        let query = json!({"name":FIND,"arguments":{"query":"place a resistor symbol"}});
        let found = ask(&hub, "tools/call", &query)?;
        let found = &found["result"]["structuredContent"]["matches"];
        let names: Vec<&str> = found
            .as_array()
            .into_iter()
            .flatten()
            .map(name_of)
            .collect();
        assert!(names.contains(&"component.add"), "{names:?}");
        let call = |params: Value| json!({"name":CALL,"arguments":{"name":"component.add","params":params}});
        let good = json!({"kind":"resistor","position":{"x":30,"y":20}});
        let reply = ask(&hub, "tools/call", &call(good))?;
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        let reply = ask(&hub, "tools/call", &call(json!({"kind":"resistor"})))?;
        assert_eq!(reply["result"]["isError"], true, "its own checks still run");
        let session = hub.active_session()?;
        let session = session.lock().map_err(|e| e.to_string())?;
        assert_eq!(session.project.components.len(), 1);
        Ok(())
    }

    #[test]
    fn a_wrong_call_says_what_to_do() -> Result<(), String> {
        let hub = hub()?;
        let null = json!({"jsonrpc":"2.0","id":null,"method":"tools/list"});
        let reply = ToolSet::Core.answer(null, |r| handle_rpc(&hub, r, None, None));
        assert_eq!(reply.ok_or("no reply")?["result"], core_list());
        let old = json!({"jsonrpc":"1.0","id":1,"method":"tools/list"});
        let reply = ToolSet::Core.answer(old, |r| handle_rpc(&hub, r, None, None));
        assert_eq!(reply.ok_or("no reply")?["error"]["code"], -32600);
        for args in [
            json!({}),
            json!({"name": 3}),
            json!({"name": CALL}),
            json!({"name": FIND, "params": {"query": "x"}}),
            json!({"name": "undo", "params": [1]}),
        ] {
            let reply = ask(&hub, "tools/call", &json!({"name":CALL,"arguments":args}))?;
            assert_eq!(reply["error"]["code"], -32602, "{reply}");
        }
        let unknown = json!({"name":CALL,"arguments":{"name":"nope"}});
        let reply = ask(&hub, "tools/call", &unknown)?;
        assert!(reply.to_string().contains(FIND), "{reply}");
        for args in [
            json!({}),
            json!({"query":" .. "}),
            json!({"query":"a","limit":0}),
        ] {
            let reply = ask(&hub, "tools/call", &json!({"name":FIND,"arguments":args}))?;
            assert_eq!(reply["result"]["isError"], true, "{reply}");
        }
        Ok(())
    }
}
