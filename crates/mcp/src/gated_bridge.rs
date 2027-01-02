//! Loopback MCP bridge for the assistant gate: `tools/call` waits on the host.
use crate::{read_message, repeated_key_reply, rpc_error, tool_list};
use serde_json::{Value, json};
use std::io::{BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

/// One tool call the desktop assistant gate must answer.
#[derive(Debug)]
pub struct ToolRequest {
    /// Name of the tool the client asked for.
    pub name: String,
    /// Arguments as the client sent them.
    pub args: Value,
    /// Where the gate sends the tool result.
    pub reply: Sender<Value>,
}

pub(crate) const UNAUTHORIZED: i64 = -32001;
/// How long a tool call waits for the gate, and so for the user's answer.
pub(crate) const TOOL_TIMEOUT: Duration = Duration::from_secs(300);

/// Compare two secrets without stopping at the first differing byte.
pub(crate) fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for index in 0..a.len().max(b.len()) {
        diff |=
            usize::from(a.get(index).copied().unwrap_or(0) ^ b.get(index).copied().unwrap_or(0));
    }
    diff == 0
}

/// Take the token out of a request, so it goes no further.
pub(crate) fn strip_token(mut request: Value) -> (Option<String>, Value) {
    let token = request
        .get("token")
        .and_then(Value::as_str)
        .map(str::to_string);
    if let Some(obj) = request.as_object_mut() {
        obj.remove("token");
    }
    (token, request)
}

/// Answer `request`, which was parsed from `line`, once its token is checked.
fn handle_gated(
    line: &str,
    request: Value,
    expected: &str,
    tx: &Sender<ToolRequest>,
) -> Option<Value> {
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let (token, request) = strip_token(request);
    let authorized = token.is_some_and(|t| same_secret(&t, expected));
    if !authorized {
        return Some(rpc_error(id, UNAUTHORIZED, "unauthorized"));
    }
    if let Some(refused) = repeated_key_reply(line, &request) {
        return Some(refused);
    }
    let method = request.get("method").and_then(Value::as_str);
    let id = request.get("id").cloned()?;
    match method {
        Some("tools/list") => Some(json!({"jsonrpc":"2.0","id":id,"result": tool_list()})),
        Some("tools/call") => {
            let params = request.get("params").cloned().unwrap_or(json!({}));
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(rpc_error(id, -32602, "missing tool name"));
            };
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let (reply_tx, reply_rx) = std::sync::mpsc::channel();
            if tx
                .send(ToolRequest {
                    name: name.to_string(),
                    args,
                    reply: reply_tx,
                })
                .is_err()
            {
                return Some(rpc_error(id, -32603, "bridge closed"));
            }
            match reply_rx.recv_timeout(TOOL_TIMEOUT) {
                Ok(result) => Some(json!({"jsonrpc":"2.0","id":id,"result": result})),
                Err(_) => Some(rpc_error(id, -32603, "tool call timed out")),
            }
        }
        Some(_) => Some(rpc_error(id, -32601, "method not found")),
        None => Some(rpc_error(id, -32600, "invalid JSON-RPC request")),
    }
}

/// A running bridge. Dropping it closes the port.
#[derive(Debug)]
pub struct GatedBridge {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl GatedBridge {
    /// The port on this computer it listens on.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for GatedBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // The thread waits for a connection; this one lets it see the flag and end.
        let _ =
            TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_secs(1));
    }
}

/// Bind `127.0.0.1:0` and serve gated MCP tool calls on a background thread until the
/// returned bridge is dropped.
pub fn start_gated_bridge(tx: Sender<ToolRequest>, token: String) -> Result<GatedBridge, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let expected = Arc::new(token);
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    std::thread::Builder::new()
        .name("pcbcraft-gated-bridge".into())
        .spawn(move || {
            for mut stream in listener.incoming().flatten() {
                if stopped.load(Ordering::Acquire) {
                    return;
                }
                if stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .is_err()
                {
                    continue;
                }
                if let Ok(reader) = stream.try_clone() {
                    let mut reader = BufReader::new(reader);
                    if let Ok(Some(line)) = read_message(&mut reader) {
                        let response = match serde_json::from_str::<Value>(&line) {
                            Ok(request) => handle_gated(&line, request, &expected, &tx),
                            Err(_) => Some(rpc_error(Value::Null, -32700, "parse error")),
                        };
                        if let Some(response) = response {
                            let _ = serde_json::to_writer(&mut stream, &response);
                            let _ = stream.write_all(b"\n");
                        }
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(GatedBridge { port, stop })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_prompt_round_trips_through_the_bridge_with_the_token_and_without_it_is_refused()
    -> Result<(), String> {
        let (tx, rx) = channel::<ToolRequest>();
        let token = "abc123";
        let bridge =
            start_gated_bridge(tx, token.into()).map_err(|e| format!("{}: {e:?}", "bind"))?;
        let address = format!("127.0.0.1:{}", bridge.port());
        let call = json!({
            "jsonrpc":"2.0",
            "id":1,
            "method":"tools/call",
            "params":{"name":"design.summary","arguments":{}},
            "token":"wrong"
        });
        let bad =
            crate::forward(&address, &call, None).map_err(|e| format!("{}: {e:?}", "connect"))?;
        assert_eq!(bad["error"]["code"], UNAUTHORIZED);

        let call = json!({
            "jsonrpc":"2.0",
            "id":2,
            "method":"tools/call",
            "params":{"name":"design.summary","arguments":{}},
            "token":token
        });
        std::thread::spawn(move || {
            let Ok(req) = rx.recv_timeout(Duration::from_secs(5)) else {
                return;
            };
            assert_eq!(req.name, "design.summary");
            let _ = req
                .reply
                .send(json!({"content":[{"type":"text","text":"ok"}],"isError":false}));
        });
        let good = crate::forward(&address, &call, Some(token))
            .map_err(|e| format!("{}: {e:?}", "connect"))?;
        assert_eq!(good["result"]["content"][0]["text"], "ok");
        Ok(())
    }

    #[test]
    fn a_repeated_part_parameter_is_refused_before_the_gate_sees_the_call() -> Result<(), String> {
        let (tx, rx) = channel::<ToolRequest>();
        let bridge = start_gated_bridge(tx, "t".into())?;
        let address = format!("127.0.0.1:{}", bridge.port());
        let line = crate::protocol_tests::REPEATED_CALL;
        let reply = crate::bridge_tests::send_line(&address, line)?;
        assert_eq!(reply["error"]["code"], UNAUTHORIZED, "{reply}");
        let line = line.replacen('{', r#"{"token":"t","#, 1);
        let reply = crate::bridge_tests::send_line(&address, &line)?;
        crate::protocol_tests::check_refused(&reply)?;
        assert!(rx.try_recv().is_err(), "the gate was not asked");
        Ok(())
    }

    /// Reading a change before allowing it takes longer than a few seconds.
    #[test]
    fn a_call_answered_after_twenty_seconds_succeeds() -> Result<(), String> {
        let (tx, rx) = channel::<ToolRequest>();
        let token = "patient";
        let bridge = start_gated_bridge(tx, token.into())?;
        std::thread::spawn(move || {
            if let Ok(request) = rx.recv_timeout(Duration::from_secs(5)) {
                std::thread::sleep(Duration::from_secs(20));
                let _ = request.reply.send(json!({"content": [], "isError": false}));
            }
        });
        let call = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": "execute", "arguments": {}}
        });
        let reply = crate::forward(&format!("127.0.0.1:{}", bridge.port()), &call, Some(token))?;
        assert_eq!(reply["result"]["isError"], false);
        Ok(())
    }

    #[test]
    fn a_dropped_bridge_closes_its_port() -> Result<(), String> {
        let (tx, _rx) = channel::<ToolRequest>();
        let bridge = start_gated_bridge(tx, "t".into())?;
        let address = format!("127.0.0.1:{}", bridge.port());
        assert!(TcpStream::connect(&address).is_ok());
        drop(bridge);
        for _ in 0..200 {
            if TcpStream::connect(&address).is_err() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err("the port is still open".into())
    }

    #[test]
    fn tools_list_works_with_the_token() -> Result<(), String> {
        let (tx, _rx) = channel::<ToolRequest>();
        let token = "list-token";
        let bridge =
            start_gated_bridge(tx, token.into()).map_err(|e| format!("{}: {e:?}", "bind"))?;
        let address = format!("127.0.0.1:{}", bridge.port());
        let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list","token":token});
        let reply = crate::forward(&address, &list, Some(token))
            .map_err(|e| format!("{}: {e:?}", "connect"))?;
        assert!(reply["result"]["tools"].is_array());
        Ok(())
    }

    #[test]
    fn bridge_refuses_a_call_when_nobody_is_listening() -> Result<(), String> {
        let (tx, rx) = channel::<ToolRequest>();
        let token = "lonely";
        let bridge =
            start_gated_bridge(tx, token.into()).map_err(|e| format!("{}: {e:?}", "bind"))?;
        drop(rx);
        let address = format!("127.0.0.1:{}", bridge.port());
        let call = json!({
            "jsonrpc":"2.0",
            "id":1,
            "method":"tools/call",
            "params":{"name":"design.summary","arguments":{}},
            "token":token
        });
        let reply = crate::forward(&address, &call, Some(token))
            .map_err(|e| format!("{}: {e:?}", "connect"))?;
        assert_eq!(reply["error"]["code"], -32603);
        Ok(())
    }

    #[test]
    fn same_secret_rejects_different_lengths() {
        assert!(!same_secret("a", "ab"));
        assert!(same_secret("xy", "xy"));
    }

    #[test]
    fn gated_bridge_starts_on_loopback() -> Result<(), String> {
        let (tx, _rx) = channel::<ToolRequest>();
        let start = pcbcraft_clock::instant_now();
        let bridge =
            start_gated_bridge(tx, "t".repeat(64)).map_err(|e| format!("{}: {e:?}", "bind"))?;
        assert!(bridge.port() > 0);
        pcbcraft_clock::time_limit(
            "starting the bridge",
            start.elapsed(),
            Duration::from_secs(2),
        );
        Ok(())
    }
}
