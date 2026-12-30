//! `pcbcraft-cli mcp` with no flags against an open window, as an agent starts it: the real
//! program, a settings folder of its own, and a window's channel in this process.
use pcbcraft_engine::Session;
use serde_json::{Value, json};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Run the program with `flags`, send the requests after a handshake, and return the replies.
fn agent(settings: &Path, flags: &[&str], calls: &[Value]) -> Result<Vec<Value>, String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pcbcraft-cli"))
        .arg("mcp")
        .args(flags)
        .env("XDG_CONFIG_HOME", settings)
        .env("HOME", settings)
        .env("APPDATA", settings)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut lines = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}).to_string();
    for call in calls {
        lines.push('\n');
        lines.push_str(&call.to_string());
    }
    lines.push('\n');
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    stdin
        .write_all(lines.as_bytes())
        .map_err(|e| e.to_string())?;
    drop(stdin);
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1)
        .map(|line| serde_json::from_str(line).map_err(|e| e.to_string()))
        .collect()
}

fn add_resistor() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"component.add","arguments":{"kind":"resistor","position":{"x":30,"y":20}}}})
}

#[test]
fn with_no_flags_it_edits_the_open_design_and_headless_leaves_it_alone() -> Result<(), String> {
    let settings = tempfile::tempdir().map_err(|e| e.to_string())?;
    let session = pcbcraft_mcp::shared(Session::default());
    let (tx, _calls) = std::sync::mpsc::channel();
    let folder = settings.path().join("pcbcraft").join("control");
    let window = pcbcraft_mcp::LiveServer::start(&folder, session.clone(), tx, || {})
        .map_err(|e| e.to_string())?;
    let parts = || -> Result<usize, String> {
        let locked = session.lock().map_err(|e| e.to_string())?;
        Ok(locked.project.components.len())
    };
    let replies = agent(settings.path(), &[], &[add_resistor()])?;
    assert_eq!(replies[0]["result"]["isError"], false, "{replies:?}");
    assert_eq!(parts()?, 1, "the part is in the open design");

    let replies = agent(settings.path(), &["--headless"], &[add_resistor()])?;
    assert_eq!(replies[0]["result"]["isError"], false, "{replies:?}");
    assert_eq!(parts()?, 1, "--headless works on a design of its own");

    drop(window);
    let left = std::fs::read_dir(&folder).map_err(|e| e.to_string())?;
    assert_eq!(left.count(), 0, "closing the window removes its file");
    Ok(())
}
