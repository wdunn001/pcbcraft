//! API backend tests with a fake HTTP function: nothing here touches the network.

use crate::api::*;
use crate::backend::{
    ChatBackend, Event, HttpFn, HttpRequest, HttpResponse, HttpStreamPart, PromptPart,
    StartContext, ToolStatus,
};
use crate::tool_names::{ToolNames, to_wire};
use crate::turn::ToolRequest;
use crate::wait_tests::wait_until;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Log = Arc<Mutex<Vec<HttpRequest>>>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    }
}

/// A fake endpoint: `GET` answers an empty model list, the Nth `POST` is answered by `reply`.
fn fake(reply: impl Fn(usize) -> (u16, Value) + Send + Sync + 'static) -> (HttpFn, Log) {
    let log: Log = Arc::default();
    let seen = log.clone();
    let http: HttpFn = Arc::new(move |r: &HttpRequest| {
        let n = {
            let mut l = lock(&seen);
            l.push(r.clone());
            l.iter().filter(|x| x.method == "POST").count()
        };
        if r.method == "GET" {
            return Ok(HttpResponse::ok(b"{\"data\":[]}".to_vec()));
        }
        let (status, body) = reply(n);
        Ok(HttpResponse::with_status(
            status,
            body.to_string().into_bytes(),
        ))
    });
    (http, log)
}

fn posts(log: &Log) -> Vec<Value> {
    lock(log)
        .iter()
        .filter(|r| r.method == "POST")
        .map(|r| {
            serde_json::from_slice(r.body.as_deref().unwrap_or(b"null")).unwrap_or(Value::Null)
        })
        .collect()
}

fn cfg(protocol: Protocol) -> ApiConfig {
    ApiConfig {
        protocol,
        base_url: "http://127.0.0.1:1/v1".into(),
        model: "m".into(),
        key: None,
        system_note: String::new(),
        retrieval: None,
    }
}

/// A host that answers every tool call with `text`; the names it was asked are kept.
fn host(text: &'static str) -> (StartContext, Arc<Mutex<Vec<String>>>) {
    let (tx, rx) = channel::<ToolRequest>();
    let names = Arc::new(Mutex::new(Vec::new()));
    let kept = names.clone();
    std::thread::spawn(move || {
        for r in rx {
            lock(&kept).push(r.name.clone());
            let _ = r
                .reply
                .send(json!({"content": [{"type": "text", "text": text}], "isError": false}));
        }
    });
    (
        StartContext {
            work_dir: std::path::PathBuf::new(),
            tools: Some(tx),
        },
        names,
    )
}

/// Poll until `done` matches an event, giving up after ten seconds.
fn run_until(b: &mut ApiBackend, done: impl Fn(&Event) -> bool) -> Result<Vec<Event>, String> {
    let mut all = Vec::new();
    let found = wait_until("the event", || {
        for e in b.poll() {
            let stop = done(&e);
            all.push(e);
            if stop {
                return true;
            }
        }
        false
    });
    match found {
        Ok(()) => Ok(all),
        Err(why) => Err(format!("{why}; saw {all:?}")),
    }
}

/// Holds a fake on its own thread until the test drops or uses the sender.
fn gate() -> (Sender<()>, Arc<Mutex<Receiver<()>>>) {
    let (tx, rx) = channel();
    (tx, Arc::new(Mutex::new(rx)))
}

/// Block at a gate. The limit only matters if the test never opens or drops it.
fn wait_at(held: &Mutex<Receiver<()>>) {
    let _ = lock(held).recv_timeout(Duration::from_secs(30));
}

fn ended(e: &Event) -> bool {
    matches!(e, Event::TurnEnded { .. })
}

fn say(b: &mut ApiBackend, t: &str) {
    b.prompt(&[PromptPart::Text(t.into())]);
}

fn openai_text(t: &str) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": t}}]})
}

fn first_mcp_name() -> Result<String, String> {
    let list = pcbcraft_mcp::tool_list();
    list["tools"][0]["name"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "no tools".to_string())
}

/// The first tool's name as a model sees and uses it.
fn first_tool_name() -> Result<String, String> {
    first_mcp_name().map(|n| to_wire(&n))
}

fn openai_call_of(name: &str, n: usize) -> Value {
    let calls: Vec<Value> =
        (0..n).map(|i| json!({"id": format!("c{i}"), "type": "function", "function": {"name": name, "arguments": "{}"}})).collect();
    json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": calls}}]})
}

#[test]
fn an_openai_reply_with_two_tool_calls_runs_both_through_the_tools_channel_and_sends_their_results_back()
-> Result<(), String> {
    let name = first_tool_name()?;
    let mcp = first_mcp_name()?;
    let n2 = name.clone();
    let (http, log) = fake(move |n| {
        (
            200,
            if n == 1 {
                openai_call_of(&n2, 2)
            } else {
                openai_text("done")
            },
        )
    });
    let (ctx, names) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "look");
    run_until(&mut b, ended)?;
    assert_eq!(*lock(&names), vec![mcp.clone(), mcp]);
    let sent = posts(&log);
    assert_eq!(sent.len(), 2);
    let tool_msgs = sent[1]["messages"]
        .as_array()
        .ok_or("no messages")?
        .iter()
        .filter(|m| m["role"] == "tool")
        .count();
    assert_eq!(tool_msgs, 2);
    assert_eq!(sent[0]["messages"][0]["role"], "system");
    Ok(())
}

#[test]
fn an_anthropic_reply_sends_all_tool_results_in_one_user_message() -> Result<(), String> {
    let name = first_tool_name()?;
    let n2 = name.clone();
    let (http, log) = fake(move |n| {
        if n == 1 {
            (
                200,
                json!({"content": [
                {"type": "tool_use", "id": "a", "name": n2, "input": {}},
                {"type": "tool_use", "id": "b", "name": n2, "input": {}}]}),
            )
        } else {
            (200, json!({"content": [{"type": "text", "text": "done"}]}))
        }
    });
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::Anthropic), ctx, http)?;
    say(&mut b, "look");
    run_until(&mut b, ended)?;
    let sent = posts(&log);
    let results = sent[1]["messages"]
        .as_array()
        .ok_or("no messages")?
        .iter()
        .filter(|m| m["role"] == "user" && m["content"].is_array())
        .count();
    assert_eq!(results, 1);
    assert_eq!(
        sent[1]["messages"][2]["content"].as_array().map(Vec::len),
        Some(2)
    );
    assert_eq!(
        sent[0]["system"].as_str().map(|s| s.contains("PCBCraft")),
        Some(true)
    );
    let versioned = lock(&log).iter().filter(|r| r.method == "POST").all(|r| {
        r.headers
            .iter()
            .any(|(k, v)| k == "anthropic-version" && v == "2023-06-01")
    });
    assert!(versioned);
    Ok(())
}

#[test]
fn the_turn_stops_after_twenty_four_requests_and_tells_the_model() -> Result<(), String> {
    let name = first_tool_name()?;
    let (http, log) = fake(move |_| (200, openai_call_of(&name, 1)));
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "loop");
    let events = run_until(&mut b, ended)?;
    assert_eq!(posts(&log).len(), 24);
    assert!(
        matches!(events.last(), Some(Event::TurnEnded { reason }) if reason == "max_turn_requests")
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Note(n) if n == "request 24 of 24"))
    );
    // The next message carries the stop note, so the model reports instead of carrying on.
    say(&mut b, "again");
    wait_until("request 25", || posts(&log).len() >= 25)?;
    let sent = posts(&log);
    let last = sent.last().ok_or("no request")?.to_string();
    assert!(last.contains("Stop calling tools now"));
    Ok(())
}

#[test]
fn a_tool_result_longer_than_the_cap_is_clipped_with_a_note() {
    let long = "x".repeat(MAX_TOOL_TEXT + 500);
    let (text, failed) =
        tool_text(&json!({"content": [{"type": "text", "text": long}], "isError": false}));
    assert!(!failed);
    assert!(text.len() < MAX_TOOL_TEXT + 20);
    assert!(text.ends_with("(cut)"));
}

#[test]
fn cancel_between_requests_ends_the_turn_with_reason_cancelled() -> Result<(), String> {
    let name = first_tool_name()?;
    let (http, log) = fake(move |_| (200, openai_call_of(&name, 1)));
    let (tx, rx) = channel::<ToolRequest>();
    let (seen_tx, seen_rx) = channel::<()>();
    let (release, held) = gate();
    std::thread::spawn(move || {
        for r in rx {
            let _ = seen_tx.send(());
            // The answer comes only after the test has cancelled.
            wait_at(&held);
            let _ = r
                .reply
                .send(json!({"content": [{"type": "text", "text": "late"}], "isError": false}));
        }
    });
    let ctx = StartContext {
        work_dir: std::path::PathBuf::new(),
        tools: Some(tx),
    };
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "go");
    seen_rx
        .recv_timeout(Duration::from_secs(10))
        .map_err(|e| e.to_string())?;
    b.cancel();
    drop(release);
    let events = run_until(&mut b, ended)?;
    assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason == "cancelled"));
    assert_eq!(posts(&log).len(), 1);
    Ok(())
}

#[test]
fn a_401_reply_becomes_a_plain_sentence_without_the_key_in_it() -> Result<(), String> {
    let (http, _) = fake(|_| {
        (
            401,
            json!({"error": {"message": "Incorrect API key provided"}}),
        )
    });
    let (ctx, _) = host("ok");
    let mut c = cfg(Protocol::OpenAi);
    c.key = Some("sk-secret-123".into());
    let mut b = ApiBackend::start(c, ctx, http)?;
    say(&mut b, "hi");
    let events = run_until(&mut b, ended)?;
    let err = events
        .iter()
        .find_map(|e| {
            if let Event::Error(t) = e {
                Some(t.clone())
            } else {
                None
            }
        })
        .ok_or("no error")?;
    assert!(err.starts_with("HTTP 401"));
    assert!(err.contains("Incorrect API key provided"));
    assert!(!err.contains("sk-secret-123"));
    let body = http_error(401, &json!({"error": {"message": "bad"}}));
    assert!(!body.contains("sk-"));
    Ok(())
}

#[test]
fn http_error_429_and_500_use_plain_reasons() {
    let busy = http_error(429, &json!({"error": {"message": "x"}}));
    assert!(busy.contains("the endpoint is busy"));
    let down = http_error(500, &json!({"error": {"message": "x"}}));
    assert!(down.contains("the endpoint had an error"));
}

#[test]
fn a_key_never_goes_to_a_plain_http_address_off_this_computer() {
    assert!(key_safe_for("https://api.example.com/v1"));
    assert!(key_safe_for("http://localhost:11434/v1"));
    assert!(key_safe_for("http://127.0.0.1:8080"));
    assert!(!key_safe_for("http://192.168.1.5/v1"));
    assert!(!key_safe_for("http://localhost.evil.example/v1"));
    assert!(!key_safe_for("http://localhost@evil.example/v1"));
}

#[test]
fn the_tool_list_maps_every_registry_command_to_a_function_tool_with_its_schema()
-> Result<(), String> {
    let list = pcbcraft_mcp::tool_list();
    let source = list["tools"].as_array().ok_or("no tools")?;
    let open = openai_tools(&list);
    let anth = anthropic_tools(&list);
    assert_eq!(open.len(), source.len().min(128));
    assert_eq!(anth.len(), open.len());
    for (i, t) in open.iter().enumerate() {
        assert_eq!(t["type"], "function");
        assert_eq!(
            t["function"]["name"].as_str(),
            source[i]["name"].as_str().map(to_wire).as_deref()
        );
        assert_eq!(t["function"]["parameters"], source[i]["inputSchema"]);
        assert_eq!(anth[i]["input_schema"], source[i]["inputSchema"]);
    }
    Ok(())
}

#[test]
fn model_list_reads_the_data_ids() -> Result<(), String> {
    let (http, _) = fake(|_| (200, Value::Null));
    let http2: HttpFn = Arc::new(move |r: &HttpRequest| {
        assert_eq!(r.url, "http://h/v1/models");
        http(r)?;
        Ok(HttpResponse::ok(
            br#"{"data":[{"id":"a"},{"id":"b"},{"nope":1}]}"#.to_vec(),
        ))
    });
    let models = model_list(&http2, "http://h/v1", None)?;
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        vec!["a", "b"]
    );
    Ok(())
}

#[test]
fn test_anthropic_endpoint_returns_the_model_text_on_200_and_the_error_sentence_otherwise()
-> Result<(), String> {
    let ok: HttpFn = Arc::new(|r: &HttpRequest| {
        assert_eq!(r.url, "https://h/v1/messages");
        Ok(HttpResponse::ok(
            br#"{"content":[{"type":"text","text":"Hi there"}]}"#.to_vec(),
        ))
    });
    assert_eq!(
        test_anthropic_endpoint(&ok, "https://h", None, "m")?,
        "Hi there"
    );
    let bad: HttpFn = Arc::new(|_| {
        Ok(HttpResponse::with_status(
            404,
            br#"{"error":{"message":"no such model"}}"#.to_vec(),
        ))
    });
    let err = test_anthropic_endpoint(&bad, "https://h", None, "m")
        .err()
        .ok_or("expected an error")?;
    assert!(err.starts_with("HTTP 404"));
    assert!(err.contains("no such model"));
    Ok(())
}

#[test]
fn a_302_reply_is_an_error_and_no_second_request_follows() -> Result<(), String> {
    let (http, log) = fake(|_| (302, json!({})));
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "hi");
    let events = run_until(&mut b, ended)?;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Error(t) if t.starts_with("HTTP 302")))
    );
    assert_eq!(posts(&log).len(), 1);
    Ok(())
}

fn every_name_in(body: &Value, protocol: Protocol) -> Vec<String> {
    let tools = body["tools"].as_array().cloned().unwrap_or_default();
    tools
        .iter()
        .filter_map(|t| match protocol {
            Protocol::OpenAi => t["function"]["name"].as_str(),
            Protocol::Anthropic => t["name"].as_str(),
        })
        .map(str::to_string)
        .collect()
}

fn is_hosted_legal(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[test]
fn every_outgoing_tool_name_matches_the_hosted_name_pattern() -> Result<(), String> {
    for protocol in [Protocol::OpenAi, Protocol::Anthropic] {
        let (http, log) = fake(move |_| match protocol {
            Protocol::OpenAi => (200, openai_text("hi")),
            Protocol::Anthropic => (200, json!({"content": [{"type": "text", "text": "hi"}]})),
        });
        let (ctx, _) = host("ok");
        let mut b = ApiBackend::start(cfg(protocol), ctx, http)?;
        say(&mut b, "hello");
        run_until(&mut b, ended)?;
        let sent = posts(&log);
        let names = every_name_in(sent.first().ok_or("no request")?, protocol);
        assert!(!names.is_empty());
        assert!(
            names.iter().any(|n| n.contains("__")),
            "no dotted tool seen"
        );
        if let Some(bad) = names.iter().find(|n| !is_hosted_legal(n)) {
            return Err(format!("{protocol:?} sent the illegal name {bad}"));
        }
    }
    Ok(())
}

#[test]
fn two_different_mcp_tool_names_never_share_a_wire_name() -> Result<(), String> {
    ToolNames::from_list(&pcbcraft_mcp::tool_list())?;
    let clash = json!({"tools": [{"name": "a.b"}, {"name": "a__b"}]});
    let err = ToolNames::from_list(&clash)
        .err()
        .ok_or("no collision found")?;
    assert!(err.contains("a.b") && err.contains("a__b"));
    Ok(())
}

#[test]
fn a_reply_that_calls_the_wire_name_runs_the_dotted_tool() -> Result<(), String> {
    for protocol in [Protocol::OpenAi, Protocol::Anthropic] {
        let wire = to_wire("library.search");
        assert_ne!(wire, "library.search");
        let (http, _) = fake(move |n| match (n, protocol) {
            (1, Protocol::OpenAi) => (200, openai_call_of(&wire, 1)),
            (1, Protocol::Anthropic) => (
                200,
                json!({"content": [{"type": "tool_use", "id": "a", "name": wire, "input": {}}]}),
            ),
            (_, Protocol::OpenAi) => (200, openai_text("done")),
            (_, Protocol::Anthropic) => {
                (200, json!({"content": [{"type": "text", "text": "done"}]}))
            }
        });
        let (ctx, names) = host("ok");
        let mut b = ApiBackend::start(cfg(protocol), ctx, http)?;
        say(&mut b, "find");
        let events = run_until(&mut b, ended)?;
        assert_eq!(*lock(&names), vec!["library.search".to_string()]);
        let titled = events
            .iter()
            .any(|e| matches!(e, Event::Tool { title: Some(t), .. } if t == "library.search"));
        assert!(titled, "the UI should show the MCP name");
    }
    Ok(())
}

#[test]
fn the_assistant_message_in_history_keeps_the_wire_name() -> Result<(), String> {
    let wire = to_wire("library.search");
    let used = wire.clone();
    let (http, log) = fake(move |n| {
        if n == 1 {
            (200, openai_call_of(&used, 1))
        } else {
            (200, openai_text("done"))
        }
    });
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "find");
    run_until(&mut b, ended)?;
    let sent = posts(&log);
    let second = sent.get(1).ok_or("no second request")?;
    let carried = second["messages"]
        .as_array()
        .ok_or("no messages")?
        .iter()
        .find(|m| m["role"] == "assistant")
        .and_then(|m| m["tool_calls"][0]["function"]["name"].as_str());
    assert_eq!(carried, Some(wire.as_str()));
    Ok(())
}

#[test]
fn a_model_that_invents_a_name_gets_unknown_tool() -> Result<(), String> {
    let (http, _) = fake(|n| {
        if n == 1 {
            (200, openai_call_of("library__does_not_exist", 1))
        } else {
            (200, openai_text("done"))
        }
    });
    let (ctx, names) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "go");
    let events = run_until(&mut b, ended)?;
    assert!(lock(&names).is_empty());
    let failed = events.iter().any(|e| {
        matches!(e, Event::Tool { status: Some(ToolStatus::Failed), output: Some(o), .. }
            if o.starts_with("unknown tool"))
    });
    assert!(failed);
    Ok(())
}

#[test]
fn to_wire_keeps_legal_names_and_clips_long_ones_the_same_way_each_time() {
    assert_eq!(to_wire("batch"), "batch");
    assert_eq!(to_wire("a-b_c9"), "a-b_c9");
    assert_eq!(to_wire("library.save"), "library__save");
    assert_eq!(to_wire("a b"), "a_b");
    let long = format!("{}.tail", "x".repeat(80));
    let once = to_wire(&long);
    assert_eq!(once.len(), 64);
    assert_eq!(once, to_wire(&long));
    assert!(is_hosted_legal(&once));
    let other = format!("{}.tail2", "x".repeat(80));
    assert_ne!(once, to_wire(&other));
}

fn openai_stopped(text: &str, reason: &str) -> Value {
    json!({"choices": [{"finish_reason": reason,
        "message": {"role": "assistant", "content": text}}]})
}

fn notes_of(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Note(n) if !n.starts_with("request ") => Some(n.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_openai_reply_cut_by_length_shows_a_note_and_ends_the_turn_with_that_reason()
-> Result<(), String> {
    let (http, _) = fake(|_| (200, openai_stopped("The board has", "length")));
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "describe");
    let events = run_until(&mut b, ended)?;
    let notes = notes_of(&events);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("length limit"));
    assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason == "length"));
    Ok(())
}

#[test]
fn an_anthropic_reply_with_max_tokens_shows_a_note() -> Result<(), String> {
    let (http, _) = fake(|_| {
        (
            200,
            json!({"stop_reason": "max_tokens", "content": [{"type": "text", "text": "The"}]}),
        )
    });
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::Anthropic), ctx, http)?;
    say(&mut b, "describe");
    let events = run_until(&mut b, ended)?;
    assert_eq!(notes_of(&events).len(), 1);
    assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason == "max_tokens"));
    Ok(())
}

#[test]
fn a_content_filter_or_refusal_stop_shows_a_note() -> Result<(), String> {
    for (protocol, reason) in [
        (Protocol::OpenAi, "content_filter"),
        (Protocol::Anthropic, "refusal"),
    ] {
        let (http, _) = fake(move |_| match protocol {
            Protocol::OpenAi => (200, openai_stopped("", reason)),
            Protocol::Anthropic => (200, json!({"stop_reason": reason, "content": []})),
        });
        let (ctx, _) = host("ok");
        let mut b = ApiBackend::start(cfg(protocol), ctx, http)?;
        say(&mut b, "go");
        let events = run_until(&mut b, ended)?;
        assert_eq!(notes_of(&events).len(), 1, "{reason}");
        let ended_with =
            matches!(events.last(), Some(Event::TurnEnded { reason: r }) if r == reason);
        assert!(ended_with, "{reason}");
    }
    Ok(())
}

#[test]
fn a_normal_stop_ends_with_an_empty_reason_and_no_note() -> Result<(), String> {
    for reply in [
        openai_stopped("done", "stop"),
        json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": "done"}]}),
        openai_text("done"),
    ] {
        let protocol = if reply.get("choices").is_some() {
            Protocol::OpenAi
        } else {
            Protocol::Anthropic
        };
        let (http, _) = fake(move |_| (200, reply.clone()));
        let (ctx, _) = host("ok");
        let mut b = ApiBackend::start(cfg(protocol), ctx, http)?;
        say(&mut b, "go");
        let events = run_until(&mut b, ended)?;
        assert!(notes_of(&events).is_empty());
        assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason.is_empty()));
    }
    Ok(())
}

#[test]
fn a_cut_reply_with_tool_calls_runs_none_of_them() -> Result<(), String> {
    let name = first_tool_name()?;
    let (http, log) = fake(move |n| {
        if n == 1 {
            let mut r = openai_call_of(&name, 2);
            r["choices"][0]["finish_reason"] = json!("length");
            (200, r)
        } else {
            (200, openai_text("ok then"))
        }
    });
    let (ctx, names) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "go");
    let events = run_until(&mut b, ended)?;
    assert!(lock(&names).is_empty());
    assert_eq!(notes_of(&events).len(), 1);
    assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason == "length"));
    // The next message still works: the history holds no call without an answer.
    say(&mut b, "smaller");
    run_until(&mut b, ended)?;
    let sent = posts(&log);
    let second = sent.get(1).ok_or("no second request")?;
    let dangling = second["messages"]
        .as_array()
        .ok_or("no messages")?
        .iter()
        .any(|m| m.get("tool_calls").is_some());
    assert!(!dangling);
    Ok(())
}

/// Streams `text`, then holds the end of the stream until the gate opens.
fn streaming_openai_text(text: &str) -> (HttpFn, Sender<()>) {
    let text = text.to_string();
    let (release, held) = gate();
    let http: HttpFn = Arc::new(move |r: &HttpRequest| {
        if r.method == "GET" {
            return Ok(HttpResponse::ok(b"{\"data\":[]}".to_vec()));
        }
        let Some(out) = &r.stream_out else {
            return Ok(HttpResponse::ok(
                openai_text(&text).to_string().into_bytes(),
            ));
        };
        let first = format!(
            "data: {{\"choices\":[{{\"delta\":{{\"content\":{}}}}}]}}\n\n",
            serde_json::to_string(&text).map_err(|e| e.to_string())?
        );
        out.send(Ok(HttpStreamPart::Chunk(first.into_bytes())))
            .map_err(|_| "The stream ended early.".to_string())?;
        wait_at(&held);
        let tail = "data: {\"choices\":[{\"finish_reason\":\"stop\",\"delta\":{}}]}\n\n\
                    data: [DONE]\n\n";
        out.send(Ok(HttpStreamPart::Chunk(tail.as_bytes().to_vec())))
            .map_err(|_| "The stream ended early.".to_string())?;
        out.send(Ok(HttpStreamPart::End { status: 200 }))
            .map_err(|_| "The stream ended early.".to_string())?;
        Ok(HttpResponse::ok(Vec::new()))
    });
    (http, release)
}

#[test]
fn an_openai_stream_shows_text_before_the_turn_ends() -> Result<(), String> {
    let (http, release) = streaming_openai_text("early");
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "hi");
    let early = run_until(
        &mut b,
        |e| matches!(e, Event::Text { text, .. } if text == "early"),
    )?;
    assert!(
        !early.iter().any(ended),
        "the turn ended before streamed text arrived"
    );
    drop(release);
    run_until(&mut b, ended)?;
    Ok(())
}

/// The same for an Anthropic stream.
fn streaming_anthropic_text(text: &str) -> (HttpFn, Sender<()>) {
    let text = text.to_string();
    let (release, held) = gate();
    let http: HttpFn = Arc::new(move |r: &HttpRequest| {
        if r.method == "GET" {
            return Ok(HttpResponse::ok(b"{\"data\":[]}".to_vec()));
        }
        let Some(out) = &r.stream_out else {
            return Ok(HttpResponse::ok(
                json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": text}]})
                    .to_string()
                    .into_bytes(),
            ));
        };
        let first = format!(
            "event: content_block_start\ndata: {{\"type\":\"content_block_start\",\"index\":0,\"content_block\":{{\"type\":\"text\",\"text\":\"\"}}}}\n\nevent: content_block_delta\ndata: {{\"type\":\"content_block_delta\",\"index\":0,\"delta\":{{\"type\":\"text_delta\",\"text\":{}}}}}\n\n",
            serde_json::to_string(&text).map_err(|e| e.to_string())?
        );
        out.send(Ok(HttpStreamPart::Chunk(first.into_bytes())))
            .map_err(|_| "The stream ended early.".to_string())?;
        wait_at(&held);
        let tail = "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n";
        out.send(Ok(HttpStreamPart::Chunk(tail.as_bytes().to_vec())))
            .map_err(|_| "The stream ended early.".to_string())?;
        out.send(Ok(HttpStreamPart::End { status: 200 }))
            .map_err(|_| "The stream ended early.".to_string())?;
        Ok(HttpResponse::ok(Vec::new()))
    });
    (http, release)
}

#[test]
fn an_anthropic_stream_shows_text_before_the_turn_ends() -> Result<(), String> {
    let (http, release) = streaming_anthropic_text("early");
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::Anthropic), ctx, http)?;
    say(&mut b, "hi");
    let early = run_until(
        &mut b,
        |e| matches!(e, Event::Text { text, .. } if text == "early"),
    )?;
    assert!(
        !early.iter().any(ended),
        "the turn ended before streamed text arrived"
    );
    drop(release);
    run_until(&mut b, ended)?;
    Ok(())
}

/// Sends one piece of text, then nothing until the returned sender is dropped.
fn slow_openai_stream() -> (HttpFn, Sender<()>) {
    let (release, held) = gate();
    let http: HttpFn = Arc::new(move |r: &HttpRequest| {
        if r.method == "GET" {
            return Ok(HttpResponse::ok(b"{\"data\":[]}".to_vec()));
        }
        let Some(out) = &r.stream_out else {
            return Ok(HttpResponse::ok(
                openai_text("late").to_string().into_bytes(),
            ));
        };
        let chunk = b"data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\n";
        out.send(Ok(HttpStreamPart::Chunk(chunk.to_vec())))
            .map_err(|_| "The stream ended early.".to_string())?;
        wait_at(&held);
        let _ = out.send(Ok(HttpStreamPart::End { status: 200 }));
        Ok(HttpResponse::ok(Vec::new()))
    });
    (http, release)
}
/// Sends one piece of text, then nothing until the returned sender is dropped.
fn slow_anthropic_stream() -> (HttpFn, Sender<()>) {
    let (release, held) = gate();
    let http: HttpFn = Arc::new(move |r: &HttpRequest| {
        if r.method == "GET" {
            return Ok(HttpResponse::ok(b"{\"data\":[]}".to_vec()));
        }
        let Some(out) = &r.stream_out else {
            return Ok(HttpResponse::ok(
                json!({"content":[{"type":"text","text":"late"}], "stop_reason":"end_turn"})
                    .to_string()
                    .into_bytes(),
            ));
        };
        let start = json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}});
        let delta = json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"x"}});
        let chunk = format!(
            "event: content_block_start\ndata: {start}\n\nevent: content_block_delta\ndata: {delta}\n\n"
        );
        out.send(Ok(HttpStreamPart::Chunk(chunk.into_bytes())))
            .map_err(|_| "The stream ended early.".to_string())?;
        wait_at(&held);
        let _ = out.send(Ok(HttpStreamPart::End { status: 200 }));
        Ok(HttpResponse::ok(Vec::new()))
    });
    (http, release)
}

#[test]
fn stop_cancels_an_openai_stream_within_a_second() -> Result<(), String> {
    let (http, _release) = slow_openai_stream();
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "wait");
    run_until(&mut b, |e| matches!(e, Event::Text { .. }))?;
    let t = pcbcraft_clock::instant_now();
    b.cancel();
    let events = run_until(&mut b, ended)?;
    pcbcraft_clock::time_limit("stopping the stream", t.elapsed(), Duration::from_secs(1));
    assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason == "cancelled"));
    Ok(())
}
#[test]
fn stop_cancels_an_anthropic_stream_within_a_second() -> Result<(), String> {
    let (http, _release) = slow_anthropic_stream();
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::Anthropic), ctx, http)?;
    say(&mut b, "wait");
    run_until(&mut b, |e| matches!(e, Event::Text { .. }))?;
    let t = pcbcraft_clock::instant_now();
    b.cancel();
    let events = run_until(&mut b, ended)?;
    pcbcraft_clock::time_limit("stopping the stream", t.elapsed(), Duration::from_secs(1));
    assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason == "cancelled"));
    Ok(())
}

#[test]
fn chat_requests_ask_for_streaming_on_both_protocols() -> Result<(), String> {
    for protocol in [Protocol::OpenAi, Protocol::Anthropic] {
        let (http, log) = fake(move |_| {
            (
                200,
                match protocol {
                    Protocol::OpenAi => openai_text("ok"),
                    Protocol::Anthropic => {
                        json!({"content":[{"type":"text","text":"ok"}], "stop_reason":"end_turn"})
                    }
                },
            )
        });
        let (ctx, _) = host("ok");
        let mut b = ApiBackend::start(cfg(protocol), ctx, http)?;
        say(&mut b, "hi");
        run_until(&mut b, ended)?;
        let body = posts(&log).pop().ok_or("no post")?;
        assert_eq!(body.get("stream").and_then(Value::as_bool), Some(true));
        if protocol == Protocol::OpenAi {
            assert_eq!(
                body.pointer("/stream_options/include_usage")
                    .and_then(Value::as_bool),
                Some(true)
            );
        }
    }
    Ok(())
}

fn last_post(log: &Log) -> Option<HttpRequest> {
    lock(log).iter().rev().find(|r| r.method == "POST").cloned()
}

/// The first chat POST holds until `release` is dropped or used.
fn holding_openai_post() -> (HttpFn, Log, Sender<()>) {
    let log: Log = Arc::default();
    let seen = log.clone();
    let (release, held) = gate();
    let http: HttpFn = Arc::new(move |r: &HttpRequest| {
        lock(&seen).push(r.clone());
        if r.method == "GET" {
            return Ok(HttpResponse::ok(b"{\"data\":[]}".to_vec()));
        }
        wait_at(&held);
        Ok(HttpResponse::with_status(
            200,
            openai_text("late").to_string().into_bytes(),
        ))
    });
    (http, log, release)
}

#[test]
fn api_path_passes_cancel_with_model_request() -> Result<(), String> {
    let (http, log, release) = holding_openai_post();
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "hi");
    wait_until("the model request", || last_post(&log).is_some())?;
    let req = last_post(&log).ok_or("no post")?;
    assert!(req.cancel.is_some());
    drop(release);
    run_until(&mut b, ended)?;
    Ok(())
}

#[test]
fn api_path_stop_sets_cancel_flag_after_stop() -> Result<(), String> {
    let (http, log, _release) = holding_openai_post();
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "hi");
    wait_until("the model request", || last_post(&log).is_some())?;
    let req = last_post(&log).ok_or("no post")?;
    assert!(!req.user_cancelled());
    b.cancel();
    assert!(req.user_cancelled());
    Ok(())
}

#[test]
fn stop_sets_cancel_flag_for_in_flight_request() -> Result<(), String> {
    api_path_stop_sets_cancel_flag_after_stop()
}

#[test]
fn new_message_does_not_clear_earlier_stopped_request_cancel_flag() -> Result<(), String> {
    let (release, held) = gate();
    let log: Log = Arc::default();
    let seen = log.clone();
    let http: HttpFn = Arc::new(move |r: &HttpRequest| {
        lock(&seen).push(r.clone());
        if r.method == "GET" {
            return Ok(HttpResponse::ok(b"{\"data\":[]}".to_vec()));
        }
        let n = lock(&seen).iter().filter(|r| r.method == "POST").count();
        if n == 1 {
            wait_at(&held);
        }
        Ok(HttpResponse::with_status(
            200,
            openai_text("ok").to_string().into_bytes(),
        ))
    });
    let (ctx, _) = host("ok");
    let mut b = ApiBackend::start(cfg(Protocol::OpenAi), ctx, http)?;
    say(&mut b, "first");
    wait_until("the first model request", || last_post(&log).is_some())?;
    let stopped = last_post(&log)
        .and_then(|r| r.cancel)
        .ok_or("no cancel flag on the first request")?;
    b.cancel();
    assert!(stopped.load(Ordering::Relaxed));
    drop(release);
    run_until(&mut b, ended)?;
    say(&mut b, "second");
    run_until(&mut b, ended)?;
    let posts: Vec<HttpRequest> = lock(&log)
        .iter()
        .filter(|r| r.method == "POST")
        .cloned()
        .collect();
    let second = posts.get(1).ok_or("no second post")?;
    let current = second
        .cancel
        .as_ref()
        .ok_or("no cancel flag on the second request")?;
    assert!(!current.load(Ordering::Relaxed));
    assert!(stopped.load(Ordering::Relaxed));
    Ok(())
}
