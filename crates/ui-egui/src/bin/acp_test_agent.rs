//! Scripted ACP agent for trying the assistant without a real coding agent.
//!
//! Build with `cargo build -p pcbcraft-ui-egui --bin acp_test_agent`, then add the binary
//! as a custom coding agent command in Settings, Assistant.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

fn send(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn update(session: &str, u: Value) {
    send(
        &json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": session, "update": u}}),
    );
}

fn say(session: &str, text: &str) {
    update(
        session,
        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}),
    );
}

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Mcp {
    fn start(server: &Value) -> Option<Mcp> {
        let program = server.get("command")?.as_str()?;
        let args: Vec<String> = server
            .get("args")?
            .as_array()?
            .iter()
            .filter_map(|a| a.as_str().map(str::to_string))
            .collect();
        let mut child = Command::new(program)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdin = child.stdin.take()?;
        let stdout = BufReader::new(child.stdout.take()?);
        let mut m = Mcp {
            child,
            stdin,
            stdout,
            next: 0,
        };
        m.call(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "acp-test-agent", "version": "1"}}),
        )?;
        let _ = writeln!(
            m.stdin,
            "{}",
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        );
        Some(m)
    }

    fn call(&mut self, method: &str, params: Value) -> Option<Value> {
        self.next += 1;
        let id = self.next;
        writeln!(
            self.stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
        )
        .ok()?;
        self.stdin.flush().ok()?;
        loop {
            let mut line = String::new();
            if self.stdout.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let v: Value = serde_json::from_str(line.trim()).ok()?;
            if v.get("id").and_then(Value::as_u64) == Some(id) {
                return Some(v);
            }
        }
    }

    fn tool(&mut self, name: &str, args: Value) -> (String, bool) {
        match self.call("tools/call", json!({"name": name, "arguments": args})) {
            Some(r) => {
                let text = r
                    .pointer("/result/content/0/text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let failed = r
                    .pointer("/result/isError")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    || r.get("error").is_some();
                let text = if text.is_empty() {
                    r.get("error").map(Value::to_string).unwrap_or_default()
                } else {
                    text
                };
                (text.chars().take(600).collect(), failed)
            }
            None => ("the MCP server did not answer".into(), true),
        }
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn main() {
    let session = "test-session";
    let mut mcp: Option<Mcp> = None;
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    while let Some(Ok(line)) = lines.next() {
        let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        let reply = |result: Value| send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
        match msg.get("method").and_then(Value::as_str) {
            Some("initialize") => reply(json!({
                "protocolVersion": 1,
                "agentInfo": {"name": "acp-test-agent", "title": "PCBCraft test agent", "version": env!("CARGO_PKG_VERSION")},
                "agentCapabilities": {"promptCapabilities": {"image": false}},
                "authMethods": [],
            })),
            Some("session/new") => {
                mcp = msg.pointer("/params/mcpServers/0").and_then(Mcp::start);
                reply(json!({"sessionId": session}));
            }
            Some("session/prompt") => {
                let text: String = msg
                    .pointer("/params/prompt")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|b| b.get("text").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default()
                    .to_lowercase();
                let Some(m) = mcp.as_mut() else {
                    say(session, "No MCP tools in this session.");
                    reply(json!({"stopReason": "end_turn"}));
                    continue;
                };
                say(session, "I will add a 10k resistor.");
                let (out, failed) = m.tool(
                    "execute",
                    json!({"command": "component.add", "params": {
                        "kind": "resistor", "reference": "R1", "value": "10k",
                        "position": {"x": 20.0, "y": 20.0}
                    }}),
                );
                let tail = if failed {
                    format!("\nThat did not work: {out}")
                } else {
                    "\nDone.".to_string()
                };
                say(session, &tail);
                let _ = text;
                reply(json!({"stopReason": "end_turn"}));
            }
            Some("session/cancel") => {}
            Some(_) if !id.is_null() => {
                send(
                    &json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "method not found"}}),
                );
            }
            _ => {}
        }
    }
}
