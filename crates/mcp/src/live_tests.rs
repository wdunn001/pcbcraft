//! Tests of the open window's channel: a stand-in window, the connection file and the client
//! side, each in a folder of its own.
use super::*;
use std::sync::mpsc::{Receiver, channel};

fn place(session: &SharedSession, reference: &str) -> Result<(), String> {
    let args = json!({"kind":"resistor","position":{"x":30,"y":20},"reference":reference});
    let reply = crate::call_tool(session, "component.add", &args);
    if reply["isError"] == true {
        return Err(reply.to_string());
    }
    Ok(())
}

/// A window with one part in its design.
fn window(folder: &Path) -> Result<(LiveServer, SharedSession, Receiver<WindowCall>), String> {
    let session = crate::shared(pcbcraft_engine::Session::default());
    place(&session, "R1")?;
    let (tx, rx) = channel();
    let server =
        LiveServer::start(folder, session.clone(), tx, || {}).map_err(|e| e.to_string())?;
    Ok((server, session, rx))
}

fn private_hub() -> Result<DocumentHub, String> {
    DocumentHub::new(pcbcraft_engine::Session::default(), None)
}

fn add_part(id: u32) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"component.add","arguments":{"kind":"resistor","position":{"x":50,"y":20}}}})
}

fn parts(session: &SharedSession) -> Result<usize, String> {
    let locked = session.lock().map_err(|e| e.to_string())?;
    Ok(locked.project.components.len())
}

fn folder() -> Result<tempfile::TempDir, String> {
    tempfile::tempdir().map_err(|e| e.to_string())
}

fn only_file(folder: &Path) -> Result<PathBuf, String> {
    connection_files(folder)
        .into_iter()
        .next()
        .ok_or_else(|| "no connection file was written".into())
}

#[test]
fn an_agent_with_no_address_edits_the_open_design() -> Result<(), String> {
    let dir = folder()?;
    let (_server, session, _calls) = window(dir.path())?;
    let (hub, link) = (private_hub()?, WindowLink::new(dir.path()));
    let reply = link.handle(&hub, add_part(1)).ok_or("no reply")?;
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    assert_eq!(parts(&session)?, 2, "the part is in the window's design");
    let private = hub.active_session()?;
    assert_eq!(parts(&private)?, 0, "nothing went to a private design");
    Ok(())
}

#[test]
fn a_wrong_or_missing_token_is_refused_and_changes_nothing() -> Result<(), String> {
    let dir = folder()?;
    let (server, session, _calls) = window(dir.path())?;
    let address = server.address.to_string();
    for token in [None, Some("0".repeat(64)), Some(String::new())] {
        let reply = forward(&address, &add_part(1), token.as_deref())?;
        assert_eq!(reply["error"]["code"], UNAUTHORIZED, "{reply}");
    }
    assert_eq!(parts(&session)?, 1);
    assert!(!format!("{server:?}").contains(&server.token));
    Ok(())
}

#[test]
fn a_repeated_part_parameter_is_refused_and_changes_nothing() -> Result<(), String> {
    let dir = folder()?;
    let (server, session, _calls) = window(dir.path())?;
    let address = server.address.to_string();
    let line = crate::protocol_tests::REPEATED_CALL;
    let reply = crate::bridge_tests::send_line(&address, line)?;
    assert_eq!(reply["error"]["code"], UNAUTHORIZED, "{reply}");
    let token = format!(r#"{{"token":"{}","#, server.token);
    let reply = crate::bridge_tests::send_line(&address, &line.replacen('{', &token, 1))?;
    crate::protocol_tests::check_refused(&reply)?;
    assert_eq!(parts(&session)?, 1);
    Ok(())
}

#[test]
fn closing_the_channel_removes_the_file_and_refuses_agents() -> Result<(), String> {
    let dir = folder()?;
    let (server, session, _calls) = window(dir.path())?;
    let (hub, link) = (private_hub()?, WindowLink::new(dir.path()));
    link.handle(&hub, add_part(1)).ok_or("no reply")?;
    let address = server.address.to_string();
    let token = server.token.clone();
    drop(server);
    assert!(connection_files(dir.path()).is_empty(), "the file is gone");
    let direct = forward(&address, &add_part(2), Some(&token));
    assert!(
        !direct.is_ok_and(|r| r.get("result").is_some()),
        "the old address and token run nothing"
    );
    let reply = link.handle(&hub, add_part(3)).ok_or("no reply")?;
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    assert!(reply.to_string().contains("Let AI agents connect"));
    assert_eq!(parts(&session)?, 2, "only the first call ran");
    let private = hub.active_session()?;
    assert_eq!(parts(&private)?, 0, "and none went to a hidden design");
    Ok(())
}

#[test]
fn a_window_that_restarts_is_found_again() -> Result<(), String> {
    let dir = folder()?;
    let (first, _session, _calls) = window(dir.path())?;
    let (hub, link) = (private_hub()?, WindowLink::new(dir.path()));
    link.handle(&hub, add_part(1)).ok_or("no reply")?;
    drop(first);
    let (_second, session, _calls) = window(dir.path())?;
    let reply = link.handle(&hub, add_part(2)).ok_or("no reply")?;
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    assert_eq!(parts(&session)?, 2);
    Ok(())
}

#[test]
fn private_work_stays_private_when_a_window_opens_later() -> Result<(), String> {
    let dir = folder()?;
    let (hub, link) = (private_hub()?, WindowLink::new(dir.path()));
    link.handle(&hub, add_part(1)).ok_or("no reply")?;
    let (_server, session, _calls) = window(dir.path())?;
    link.handle(&hub, add_part(2)).ok_or("no reply")?;
    let private = hub.active_session()?;
    assert_eq!((parts(&private)?, parts(&session)?), (2, 1));
    Ok(())
}

#[test]
fn reading_first_does_not_keep_an_agent_out_of_a_window_opened_later() -> Result<(), String> {
    let dir = folder()?;
    let (hub, link) = (private_hub()?, WindowLink::new(dir.path()));
    let read = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"design.summary","arguments":{}}});
    link.handle(&hub, read).ok_or("no reply")?;
    let (_server, session, _calls) = window(dir.path())?;
    link.handle(&hub, add_part(2)).ok_or("no reply")?;
    assert_eq!(parts(&session)?, 2);
    Ok(())
}

#[test]
fn tools_that_change_the_shown_design_are_answered_by_the_window() -> Result<(), String> {
    let dir = folder()?;
    let (server, _session, calls) = window(dir.path())?;
    let window = std::thread::spawn(move || -> Result<(String, Value), String> {
        let call = calls
            .recv_timeout(Duration::from_secs(20))
            .map_err(|e| e.to_string())?;
        if !call.begin() {
            return Err("withdrawn too early".into());
        }
        let reply = tool_reply(Ok(json!({"path":"from the window"})));
        call.reply.send(reply).map_err(|e| e.to_string())?;
        Ok((call.name, call.args))
    });
    let open = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"open","arguments":{"path":"a.pcbcraft"}}});
    let reply = forward(
        &server.address.to_string(),
        &open,
        Some(&server.token.clone()),
    )?;
    let (name, args) = window.join().map_err(|_| "the window thread failed")??;
    assert_eq!(
        (name.as_str(), &args["path"]),
        ("open", &json!("a.pcbcraft"))
    );
    assert!(reply.to_string().contains("from the window"), "{reply}");
    Ok(())
}

#[test]
fn a_picture_of_the_window_needs_a_window() -> Result<(), String> {
    let dir = folder()?;
    let (hub, link) = (private_hub()?, WindowLink::new(dir.path()));
    let ask = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"screenshot","arguments":{"view":"window"}}});
    let reply = link.handle(&hub, ask.clone()).ok_or("no reply")?;
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    assert!(
        reply
            .to_string()
            .contains("not connected to an open PCBCraft window")
    );
    let (_server, _session, calls) = window(dir.path())?;
    let window = std::thread::spawn(move || {
        let call = calls.recv_timeout(Duration::from_secs(20)).ok()?;
        if !call.begin() {
            return None;
        }
        let reply = crate::picture_result(b"png", "the window");
        call.reply.send(reply).ok()?;
        Some(call.name)
    });
    let reply = link.handle(&hub, ask).ok_or("no reply")?;
    assert_eq!(window.join().ok().flatten().as_deref(), Some("screenshot"));
    assert_eq!(reply["result"]["content"][0]["type"], "image", "{reply}");
    Ok(())
}

#[test]
fn a_file_left_by_a_window_that_crashed_is_skipped_and_cleaned_up() -> Result<(), String> {
    let dir = folder()?;
    // Port 1 is outside the range the system hands out. A port that was only just closed can be
    // given to another program, or to the next window, and then the file is rightly kept.
    let dead = dir.path().join("dead.json");
    let text = json!({"address": "127.0.0.1:1", "token": "t".repeat(64)}).to_string();
    std::fs::write(&dead, text).map_err(|e| e.to_string())?;
    assert!(find_window(dir.path()).is_none());
    let (server, _session, _calls) = window(dir.path())?;
    let started = pcbcraft_clock::instant_now();
    while dead.exists() && started.elapsed() < Duration::from_secs(30) {
        std::thread::yield_now();
    }
    assert!(!dead.exists(), "the next window clears it");
    let found = find_window(dir.path()).ok_or("the live window is found")?;
    assert_eq!(found.address, server.address.to_string());
    Ok(())
}

#[test]
fn a_call_the_agent_gave_up_on_never_runs_later() -> Result<(), String> {
    let (window, calls) = channel();
    let channel = Channel {
        hub: private_hub()?,
        token: String::new(),
        window,
        wake: Box::new(|| {}),
        stop: Arc::default(),
        open: AtomicUsize::new(0),
        patience: Duration::ZERO,
    };
    let reply = channel.ask_window("new_design", json!({}));
    assert!(reply.to_string().contains("nothing was run"), "{reply}");
    let late = calls.try_recv().map_err(|e| e.to_string())?;
    assert!(!late.begin(), "the busy window must skip it");
    Ok(())
}

#[test]
fn a_program_that_never_answers_does_not_hold_anything_up() -> Result<(), String> {
    let dir = folder()?;
    // Takes connections and says nothing, on a port a crashed window's file still names.
    let silent = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let address = silent.local_addr().map_err(|e| e.to_string())?;
    let text = json!({"address": address.to_string(), "token": "t".repeat(64)}).to_string();
    std::fs::write(dir.path().join("old.json"), text).map_err(|e| e.to_string())?;
    let started = pcbcraft_clock::instant_now();
    assert!(find_window(dir.path()).is_none());
    pcbcraft_clock::time_limit(
        "passing over a silent program",
        started.elapsed(),
        Duration::from_secs(60),
    );
    Ok(())
}

#[test]
fn a_connection_file_cannot_send_a_client_to_another_computer() -> Result<(), String> {
    let dir = folder()?;
    let text = json!({"address": "192.0.2.1:80", "token": "t".repeat(64)}).to_string();
    std::fs::write(dir.path().join("x.json"), text).map_err(|e| e.to_string())?;
    assert!(find_window(dir.path()).is_none());
    Ok(())
}

#[test]
fn the_session_says_whether_a_person_is_watching() -> Result<(), String> {
    let dir = folder()?;
    let (hub, link) = (private_hub()?, WindowLink::new(dir.path()));
    let hello = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"1"}}});
    let text = |reply: Option<Value>| -> Result<String, String> {
        let reply = reply.ok_or("no reply")?;
        reply["result"]["instructions"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| reply.to_string())
    };
    assert!(text(link.handle(&hub, hello.clone()))?.contains("Let AI agents connect"));
    let (server, _session, _calls) = window(dir.path())?;
    let watched = text(link.handle(&hub, hello.clone()))?;
    assert!(watched.contains("Connected to the open PCBCraft window"));
    drop(server);
    assert!(text(link.handle(&hub, hello))?.contains("calls are refused until it is back"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn only_this_user_can_read_the_connection_file() -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder()?;
    let control = dir.path().join("control");
    let (_server, _session, _calls) = window(&control)?;
    let mode = |path: &Path| -> Result<u32, String> {
        let data = std::fs::metadata(path).map_err(|e| e.to_string())?;
        Ok(data.permissions().mode() & 0o777)
    };
    assert_eq!(mode(&only_file(&control)?)?, 0o600);
    assert_eq!(mode(&control)?, 0o700);
    Ok(())
}
