//! Stories for coding agents in the Assistant pane: connecting one and answering it.
use super::super::*;
#[cfg(not(target_arch = "wasm32"))]
use super::assistant::{acp_bin_fixture, copied_by};
use super::assistant::{settle, with_calls};
use super::support::*;
use pcbcraft_assistant::{ChatBackend, Event, PromptPart};

/// The app with the Assistant pane open and exactly these agents found on the computer.
#[cfg(not(target_arch = "wasm32"))]
fn with_agents(
    ctx: &egui::Context,
    detection: pcbcraft_assistant::AcpDetection,
) -> Result<App, String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.preferences.aside_lower_tab = 1;
    for _ in 0..2000 {
        settle(ctx, &mut app);
        if app.assistant.agent_detection.is_some() {
            // What this computer has installed differs: the story brings its own.
            app.assistant.agent_detection = Some(detection);
            settle(ctx, &mut app);
            return Ok(app);
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    Err("the search for agents did not finish".into())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_newcomer_connects_a_found_agent_with_one_press() -> Result<(), String> {
    let (agent, app_exe) = acp_bin_fixture("one-press")?;
    let ctx = egui::Context::default();
    let mut app = with_agents(
        &ctx,
        pcbcraft_assistant::AcpDetection {
            found: vec![pcbcraft_assistant::AcpFound {
                id: "example",
                name: "Example agent",
                argv: vec![agent.display().to_string()],
                version: None,
                login: pcbcraft_assistant::Login::Unknown,
            }],
            ..Default::default()
        },
    )?;
    app.assistant_set_app_exe_for_tests(app_exe.clone());
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::Off);
    authoring::tests::tap(&ctx, &mut app, "Connect Example agent")?;
    for _ in 0..400 {
        settle(&ctx, &mut app);
        if app.assistant.phase() == crate::assistant::Phase::Ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::Ready);
    assert_eq!(
        app.assistant.agent_prefs.backend,
        pcbcraft_assistant::AssistantBackend::Agent {
            id: "example".into()
        },
        "the next start connects the same agent"
    );
    if let Some(folder) = app_exe.parent() {
        let _ = std::fs::remove_dir_all(folder);
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_newcomer_without_an_agent_copies_an_install_command_in_the_pane() -> Result<(), String> {
    const INSTALL: &str = "npm install -g example-agent";
    let ctx = egui::Context::default();
    let mut app = with_agents(
        &ctx,
        pcbcraft_assistant::AcpDetection {
            missing: vec![pcbcraft_assistant::AcpMissing {
                id: "example",
                name: "Example agent",
                install: INSTALL,
            }],
            ..Default::default()
        },
    )?;
    assert!(paints_text(&ctx, &mut app, INSTALL)?);
    assert!(copied_by(&ctx, &mut app, "Button Copy")?.contains(&INSTALL.to_string()));
    Ok(())
}

/// An agent that asks before running a command of its own, and keeps what it was answered.
struct AskingAgent {
    events: Vec<Event>,
    title: &'static str,
    heard: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl AskingAgent {
    fn hear(&self, what: &str) {
        if let Ok(mut heard) = self.heard.lock() {
            heard.push(what.to_string());
        }
    }
}

impl ChatBackend for AskingAgent {
    fn poll(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
    fn prompt(&mut self, _: &[PromptPart]) {
        let option = |id: &str, name: &str| pcbcraft_assistant::PermissionOption {
            id: id.into(),
            name: name.into(),
            kind: id.into(),
        };
        self.events.push(Event::Permission {
            key: 7,
            title: self.title.into(),
            options: vec![
                option("reject_once", "Reject"),
                option("allow_always", "Allow every time"),
                option("allow_once", "Allow this once"),
            ],
        });
    }
    fn cancel(&mut self) {
        self.hear("cancelled");
    }
    fn new_session(&mut self) {}
    fn answer_permission(&mut self, key: u64, option: Option<&str>) {
        self.hear(&format!("{key} {}", option.unwrap_or("none")));
    }
    fn authenticate(&mut self, _: &str) {}
    fn set_model(&mut self, _: &str) {}
    fn set_mode(&mut self, _: &str) {}
    fn shutdown(&mut self, _: bool) {}
}

/// Send a message to an agent that asks about `title`, press `answer` and return what it heard.
fn asked(title: &'static str, answer: Option<&str>) -> Result<(App, Vec<String>), String> {
    let heard = std::sync::Arc::default();
    let mut app = with_calls(vec![]);
    app.assistant_use(Box::new(AskingAgent {
        events: vec![Event::Ready {
            agent: "asking".into(),
            images: false,
        }],
        title,
        heard: std::sync::Arc::clone(&heard),
    }));
    let ctx = egui::Context::default();
    settle(&ctx, &mut app);
    app.assistant.input = "look around".into();
    authoring::tests::tap(&ctx, &mut app, "Send")?;
    settle(&ctx, &mut app);
    if let Some(answer) = answer {
        assert!(paints_text(&ctx, &mut app, title)?, "the card says what");
        assert_eq!(app.assistant.phase(), crate::assistant::Phase::Waiting);
        authoring::tests::tap(&ctx, &mut app, answer)?;
        settle(&ctx, &mut app);
    }
    assert_eq!(app.assistant.waiting(), 0);
    let heard = heard.lock().map_err(|e| e.to_string())?.clone();
    Ok((app, heard))
}

#[test]
fn a_newcomer_answers_what_the_agent_asks() -> Result<(), String> {
    const TITLE: &str = "ls notes";
    assert_eq!(asked(TITLE, Some("Allow this once"))?.1, ["7 allow_once"]);
    assert_eq!(asked(TITLE, Some("Reject"))?.1, ["7 reject_once"]);
    assert_eq!(asked(TITLE, Some("Stop"))?.1, ["cancelled"]);
    let (app, heard) = asked(TITLE, Some("Allow every time"))?;
    assert_eq!(heard, ["7 allow_always"]);
    assert!(
        app.preferences
            .assistant_always_allow
            .values()
            .flatten()
            .any(|key| key.contains(TITLE)),
        "the agent's action is not asked about again"
    );
    Ok(())
}

#[test]
fn a_newcomer_is_not_asked_twice_about_a_design_tool() -> Result<(), String> {
    let (_, heard) = asked("pcbcraft-app_batch", None)?;
    assert_eq!(heard, ["7 allow_once"], "the review card asks instead");
    Ok(())
}

/// An agent that plays scripted events per message and new session, and records `set_model` and
/// `set_mode` on the shared `heard` list as `model <id>` and `mode <id>`.
struct PlayedAgent {
    events: Vec<Event>,
    prompts: std::collections::VecDeque<Vec<Event>>,
    sessions: std::collections::VecDeque<Vec<Event>>,
    heard: Heard,
}

/// What an agent was sent, as short lines.
type Heard = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

impl PlayedAgent {
    fn new(prompts: Vec<Vec<Event>>, sessions: Vec<Vec<Event>>) -> (Self, Heard) {
        let heard = Heard::default();
        let agent = Self {
            events: vec![agent_ready()],
            prompts: prompts.into(),
            sessions: sessions.into(),
            heard: std::sync::Arc::clone(&heard),
        };
        (agent, heard)
    }
}

fn agent_ready() -> Event {
    Event::Ready {
        agent: "played".into(),
        images: true,
    }
}

impl ChatBackend for PlayedAgent {
    fn poll(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
    fn prompt(&mut self, parts: &[PromptPart]) {
        let line: Vec<&str> = parts
            .iter()
            .map(|part| match part {
                PromptPart::Text(text) => text.lines().last().unwrap_or(""),
                PromptPart::Picture { .. } => "[picture]",
                PromptPart::Document { .. } => "[document]",
            })
            .collect();
        if let Ok(mut heard) = self.heard.lock() {
            heard.push(line.join(" "));
        }
        self.events
            .extend(self.prompts.pop_front().unwrap_or_default());
    }
    fn cancel(&mut self) {
        if let Ok(mut heard) = self.heard.lock() {
            heard.push("stop".into());
        }
        self.events.push(Event::TurnEnded {
            reason: "cancelled".into(),
        });
    }
    fn new_session(&mut self) {
        self.events
            .extend(self.sessions.pop_front().unwrap_or_default());
    }
    fn answer_permission(&mut self, _: u64, _: Option<&str>) {}
    fn authenticate(&mut self, _: &str) {}
    fn set_model(&mut self, model: &str) {
        if let Ok(mut heard) = self.heard.lock() {
            heard.push(format!("model {model}"));
        }
    }
    fn set_mode(&mut self, mode: &str) {
        if let Ok(mut heard) = self.heard.lock() {
            heard.push(format!("mode {mode}"));
        }
    }
    fn shutdown(&mut self, _: bool) {}
}

/// The app talking to `agent`.
fn with_agent(ctx: &egui::Context, agent: PlayedAgent) -> App {
    let mut app = with_calls(vec![]);
    app.assistant_use(Box::new(agent));
    settle(ctx, &mut app);
    app
}

fn say(ctx: &egui::Context, app: &mut App, words: &str) -> Result<(), String> {
    app.assistant.input = words.into();
    authoring::tests::tap(ctx, app, "Send")?;
    settle(ctx, app);
    Ok(())
}

fn heard(lines: &Heard) -> Result<Vec<String>, String> {
    Ok(lines.lock().map_err(|e| e.to_string())?.clone())
}

#[test]
fn a_newcomer_signs_in_to_her_agent_and_her_message_goes_out() -> Result<(), String> {
    let needs_sign_in = vec![
        Event::TurnEnded {
            reason: "auth".into(),
        },
        Event::AuthRequired {
            methods: vec![pcbcraft_assistant::AuthMethod {
                id: "login".into(),
                name: "Example login".into(),
                description: String::new(),
                kind: pcbcraft_assistant::AuthKind::Terminal {
                    args: vec![],
                    command: Some(("example".into(), vec!["auth login".into()])),
                },
            }],
        },
    ];
    let (agent, lines) = PlayedAgent::new(vec![needs_sign_in], vec![vec![agent_ready()]]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    say(&ctx, &mut app, "add a fuse")?;
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::SignIn);
    assert!(paints_text(&ctx, &mut app, "example \"auth login\"")?);
    authoring::tests::tap(&ctx, &mut app, "Try again")?;
    settle(&ctx, &mut app);
    assert_eq!(heard(&lines)?, ["add a fuse", "add a fuse"]);
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::Working);
    Ok(())
}

#[test]
fn a_newcomer_reads_why_her_agent_stopped() -> Result<(), String> {
    let gone = vec![Event::Exited {
        tail: (1..=8).map(|n| format!("error line {n}")).collect(),
    }];
    let (agent, _) = PlayedAgent::new(vec![gone], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    say(&ctx, &mut app, "hello")?;
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::Off);
    let said = app.assistant.transcript.items.iter().any(|item| {
        matches!(item, pcbcraft_assistant::Item::Note { text, error: true }
            if text.contains("error line 8") && !text.contains("error line 2"))
    });
    assert!(said, "the last lines are shown");
    Ok(())
}

#[test]
fn a_newcomer_sends_a_picture_of_the_board_to_an_agent_that_reads_pictures() -> Result<(), String> {
    let (agent, lines) = PlayedAgent::new(vec![], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    app.assistant.attach = true;
    say(&ctx, &mut app, "what is this")?;
    assert_eq!(heard(&lines)?, ["what is this [picture]"]);
    Ok(())
}

#[test]
fn a_change_nobody_answers_is_declined_before_the_agent_gives_up() -> Result<(), String> {
    let mut app = with_calls(vec![(
        "execute".into(),
        json!({"command":"component.add","params":{
            "kind":"resistor","reference":"R1","value":"10k","position":{"x":20.0,"y":20.0}}}),
    )]);
    let ctx = egui::Context::default();
    settle(&ctx, &mut app);
    app.assistant.agent_prefs.backend = pcbcraft_assistant::AssistantBackend::Agent {
        id: "example".into(),
    };
    say(&ctx, &mut app, "add a resistor")?;
    assert_eq!(app.assistant.waiting(), 1);
    app.assistant.answer_within = std::time::Duration::ZERO;
    settle(&ctx, &mut app);
    assert_eq!(app.assistant.waiting(), 0);
    assert!(app.project.components.is_empty(), "nothing was added");
    assert!(paints_text(
        &ctx,
        &mut app,
        "not answered within four minutes"
    )?);
    Ok(())
}

/// Press one key in the message box.
fn key(ctx: &egui::Context, app: &mut App, key: egui::Key, modifiers: egui::Modifiers) {
    for pressed in [true, false] {
        let press = egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        frame(ctx, app, vec![press], modifiers);
    }
    settle(ctx, app);
}

fn queued(app: &App) -> Vec<&str> {
    let items = app.assistant.transcript.items.iter();
    items
        .filter_map(|item| match item {
            pcbcraft_assistant::Item::Queued { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_newcomer_edits_removes_and_sends_waiting_messages() -> Result<(), String> {
    // The first message never ends by itself.
    let (agent, lines) = PlayedAgent::new(vec![], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    for words in ["first", "second", "third"] {
        say(&ctx, &mut app, words)?;
    }
    assert_eq!(queued(&app), ["second", "third"]);
    authoring::tests::tap(&ctx, &mut app, "Edit")?;
    assert_eq!(app.assistant.input, "third");
    assert_eq!(queued(&app), ["second"]);
    authoring::tests::tap(&ctx, &mut app, "Remove")?;
    assert!(queued(&app).is_empty());
    say(&ctx, &mut app, "third again")?;
    authoring::tests::tap(&ctx, &mut app, "Send now")?;
    settle(&ctx, &mut app);
    assert_eq!(heard(&lines)?, ["first", "stop", "third again"]);
    Ok(())
}

#[test]
fn a_newcomer_uses_the_keys_of_the_message_box() -> Result<(), String> {
    let (agent, lines) = PlayedAgent::new(vec![], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    authoring::tests::tap(
        &ctx,
        &mut app,
        "Ask for a change, for example: add a 10k resistor",
    )?;
    app.assistant.input = "one".into();
    key(&ctx, &mut app, egui::Key::Enter, egui::Modifiers::SHIFT);
    assert!(app.assistant.input.contains('\n'), "Shift+Enter: new line");
    key(&ctx, &mut app, egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(heard(&lines)?, ["one"], "Enter sends");
    app.assistant.input = "two".into();
    let ctrl = egui::Modifiers::CTRL.plus(egui::Modifiers::COMMAND);
    key(&ctx, &mut app, egui::Key::Enter, ctrl);
    assert_eq!(heard(&lines)?, ["one", "stop", "two"], "Ctrl+Enter cuts in");
    assert!(app.assistant.typing, "the box keeps the keyboard");
    key(&ctx, &mut app, egui::Key::Escape, egui::Modifiers::NONE);
    assert_eq!(heard(&lines)?.last().map(String::as_str), Some("stop"));
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::Stopped);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_newcomer_sends_files_with_her_message() -> Result<(), String> {
    let folder = std::env::temp_dir().join(format!("pcbcraft-attach-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let write = |name: &str, bytes: &[u8]| {
        let path = folder.join(name);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok::<_, String>(path)
    };
    let sheet = write("sheet.pdf", b"%PDF-1.7 example")?;
    let notes = write("notes.txt", b"use 0402 parts")?;
    let empty = write("empty.txt", b"")?;
    let (mut agent, lines) = PlayedAgent::new(vec![], vec![]);
    agent.events.push(Event::Documents(true));
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    for path in [&sheet, &notes, &empty] {
        app.assistant_attach_path(path);
    }
    assert!(app.message.contains("empty"), "{}", app.message);
    settle(&ctx, &mut app);
    let names: Vec<&str> = app
        .assistant
        .files
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(names, ["sheet.pdf", "notes.txt"]);
    say(&ctx, &mut app, "read these")?;
    assert!(app.assistant.files.is_empty(), "they went with the message");
    assert_eq!(
        heard(&lines)?,
        ["``` [document]"],
        "the text file ends the words"
    );
    app.assistant_attach_path(&notes);
    settle(&ctx, &mut app);
    authoring::tests::tap(&ctx, &mut app, "notes.txt  \u{d7}")?;
    assert!(
        app.assistant.files.is_empty(),
        "pressing a file takes it off"
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_newcomer_removes_the_agent_in_use_and_it_stops() -> Result<(), String> {
    let (agent, _) = PlayedAgent::new(vec![], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    let prefs = &mut app.assistant.agent_prefs;
    prefs.custom.push(pcbcraft_assistant::CustomAgent {
        id: "custom-1".into(),
        name: "Mine".into(),
        command: "example".into(),
    });
    prefs.backend = pcbcraft_assistant::AssistantBackend::Agent {
        id: "custom-1".into(),
    };
    app.assistant_remove_agent("custom-1");
    settle(&ctx, &mut app);
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::Off);
    assert!(app.assistant.agent_prefs.custom.is_empty());
    assert!(!app.assistant_uses_agent(), "none is chosen");
    Ok(())
}

#[test]
fn a_newcomer_moves_the_assistant_to_its_own_window_and_back() -> Result<(), String> {
    let (agent, lines) = PlayedAgent::new(vec![], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    authoring::tests::tap(&ctx, &mut app, "Own window")?;
    settle(&ctx, &mut app);
    assert!(paints_text(
        &ctx,
        &mut app,
        "The assistant is open in its own window."
    )?);
    say(&ctx, &mut app, "hello")?;
    assert_eq!(heard(&lines)?, ["hello"], "the window talks to the agent");
    authoring::tests::tap(&ctx, &mut app, "Back to side panel")?;
    settle(&ctx, &mut app);
    assert!(!app.preferences.assistant_window);
    assert!(
        paints_text(&ctx, &mut app, "hello")?,
        "the conversation came along"
    );
    Ok(())
}

#[test]
fn a_newcomer_disconnects_her_agent_and_a_new_chat_asks_first() -> Result<(), String> {
    let (agent, _) = PlayedAgent::new(vec![], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    app.assistant.agent_prefs.backend = pcbcraft_assistant::AssistantBackend::Agent {
        id: "example".into(),
    };
    say(&ctx, &mut app, "hello")?;
    authoring::tests::tap(&ctx, &mut app, "New chat")?;
    settle(&ctx, &mut app);
    assert!(paints_text(&ctx, &mut app, "Start a new conversation?")?);
    authoring::tests::tap(&ctx, &mut app, "Keep")?;
    assert!(!app.assistant.transcript.items.is_empty(), "Keep keeps it");
    authoring::tests::tap(&ctx, &mut app, "Disconnect")?;
    for _ in 0..4 {
        settle(&ctx, &mut app);
    }
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::Off);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_newcomer_pastes_a_copied_picture_into_her_message() -> Result<(), String> {
    let (agent, lines) = PlayedAgent::new(vec![], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    app.assistant.host.clipboard = Some(std::sync::Arc::new(|| crate::Copied {
        files: Vec::new(),
        picture: Some(pcbcraft_assistant::Pixels {
            width: 2,
            height: 2,
            rgba: vec![255; 16],
        }),
    }));
    authoring::tests::tap(
        &ctx,
        &mut app,
        "Ask for a change, for example: add a 10k resistor",
    )?;
    let ctrl = egui::Modifiers::CTRL.plus(egui::Modifiers::COMMAND);
    key(&ctx, &mut app, egui::Key::V, ctrl);
    assert_eq!(app.assistant.files.len(), 1);
    say(&ctx, &mut app, "what is this")?;
    assert!(
        heard(&lines)?.iter().any(|line| line.contains("[picture]")),
        "the picture goes with the message"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_a_model_and_a_mode_and_a_new_chat_keeps_the_model() -> Result<(), String> {
    let model = |id: &str, name: &str| pcbcraft_assistant::ModelInfo {
        id: id.into(),
        name: name.into(),
        description: String::new(),
    };
    let session = || {
        vec![
            Event::Models {
                current: "one".into(),
                available: vec![model("one", "Example One"), model("two", "Example Two")],
            },
            Event::Modes {
                current: "build".into(),
                available: vec![
                    ("build".into(), "Build it".into()),
                    ("plan".into(), "Plan only".into()),
                ],
            },
            agent_ready(),
        ]
    };
    let (mut agent, lines) = PlayedAgent::new(vec![], vec![session()]);
    agent.events = session();
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    app.assistant.active = Some("example".into());
    authoring::tests::tap(&ctx, &mut app, "Example One")?;
    authoring::tests::tap(&ctx, &mut app, "Example Two")?;
    authoring::tests::tap(&ctx, &mut app, "Build it")?;
    authoring::tests::tap(&ctx, &mut app, "Plan only")?;
    assert_eq!(heard(&lines)?, ["model two", "mode plan"]);
    authoring::tests::tap(&ctx, &mut app, "New chat")?;
    settle(&ctx, &mut app);
    assert_eq!(
        heard(&lines)?,
        ["model two", "mode plan", "stop", "model two"]
    );
    assert_eq!(app.assistant.model, "two");
    Ok(())
}

#[test]
fn a_newcomer_does_not_send_a_saved_model_the_agent_no_longer_offers() -> Result<(), String> {
    let model = |id: &str, name: &str| pcbcraft_assistant::ModelInfo {
        id: id.into(),
        name: name.into(),
        description: String::new(),
    };
    let first = || {
        vec![
            Event::Models {
                current: "one".into(),
                available: vec![model("one", "Example One"), model("two", "Example Two")],
            },
            Event::Modes {
                current: "build".into(),
                available: vec![("build".into(), "Build it".into())],
            },
            agent_ready(),
        ]
    };
    let later = || {
        vec![
            Event::Models {
                current: "one".into(),
                available: vec![model("one", "Example One")],
            },
            Event::Modes {
                current: "build".into(),
                available: vec![("build".into(), "Build it".into())],
            },
            agent_ready(),
        ]
    };
    let (mut agent, lines) = PlayedAgent::new(vec![], vec![later()]);
    agent.events = first();
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    app.assistant.active = Some("example".into());
    authoring::tests::tap(&ctx, &mut app, "Example One")?;
    authoring::tests::tap(&ctx, &mut app, "Example Two")?;
    assert_eq!(heard(&lines)?, ["model two"]);
    authoring::tests::tap(&ctx, &mut app, "New chat")?;
    settle(&ctx, &mut app);
    assert_eq!(
        heard(&lines)?,
        ["model two", "stop"],
        "a saved model absent from the new list is not sent again"
    );
    assert_eq!(app.assistant.model, "one");
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_sign_in_command_without_a_program_starts_with_the_agents_own() -> Result<(), String> {
    let needs_sign_in = vec![Event::AuthRequired {
        methods: vec![pcbcraft_assistant::AuthMethod {
            id: "login".into(),
            name: "Example login".into(),
            description: String::new(),
            kind: pcbcraft_assistant::AuthKind::Terminal {
                args: vec!["login".into()],
                command: None,
            },
        }],
    }];
    let (agent, _) = PlayedAgent::new(vec![needs_sign_in], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agents(&ctx, Default::default())?;
    app.assistant_use(Box::new(agent));
    settle(&ctx, &mut app);
    app.assistant.agent_detection = Some(pcbcraft_assistant::AcpDetection {
        found: vec![pcbcraft_assistant::AcpFound {
            id: "example",
            name: "Example agent",
            argv: vec!["example-agent".into(), "acp".into()],
            version: None,
            login: pcbcraft_assistant::Login::Unknown,
        }],
        ..Default::default()
    });
    app.assistant.agent_prefs.backend = pcbcraft_assistant::AssistantBackend::Agent {
        id: "example".into(),
    };
    say(&ctx, &mut app, "add a fuse")?;
    assert_eq!(app.assistant.phase(), crate::assistant::Phase::SignIn);
    assert!(paints_text(&ctx, &mut app, "example-agent login")?);
    Ok(())
}

#[test]
fn a_newcomer_lets_one_agent_edit_and_the_next_still_asks() -> Result<(), String> {
    use pcbcraft_assistant::Mode;
    let (agent, _) = PlayedAgent::new(vec![], vec![]);
    let ctx = egui::Context::default();
    let mut app = with_agent(&ctx, agent);
    app.assistant.active = Some("example".into());
    app.assistant_choose_mode(Mode::Edits);
    assert_eq!(app.assistant_shown_mode(), Some(Mode::Edits));
    let (second, _) = PlayedAgent::new(vec![], vec![]);
    app.assistant_use(Box::new(second));
    app.assistant.active = Some("second".into());
    settle(&ctx, &mut app);
    assert_eq!(app.assistant_shown_mode(), Some(Mode::Ask));
    let (again, _) = PlayedAgent::new(vec![], vec![]);
    app.assistant_use(Box::new(again));
    app.assistant.active = Some("example".into());
    settle(&ctx, &mut app);
    assert_eq!(app.assistant_shown_mode(), Some(Mode::Edits));
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_newcomer_reaches_send_in_a_long_chat_beside_the_drawing() -> Result<(), String> {
    let ctx = egui::Context::default();
    let mut app = with_agents(&ctx, Default::default())?;
    let pane = app.assistant.pane.ok_or("the pane is not drawn")?;
    let (mut agent, _) = PlayedAgent::new(vec![], vec![]);
    agent.events.extend([
        Event::Models {
            current: "one".into(),
            available: vec![pcbcraft_assistant::ModelInfo {
                id: "one".into(),
                name: "Example maker / A model with a long name".into(),
                description: String::new(),
            }],
        },
        Event::Modes {
            current: "build".into(),
            available: vec![("build".into(), "Build it".into())],
        },
    ]);
    app.assistant_use(Box::new(agent));
    app.assistant.active = Some("example".into());
    app.assistant_choose_mode(pcbcraft_assistant::Mode::Edits);
    for n in 0..60 {
        let text = format!("line {n}");
        let error = false;
        let note = pcbcraft_assistant::Item::Note { text, error };
        app.assistant.transcript.push(note);
    }
    for _ in 0..3 {
        settle(&ctx, &mut app);
    }
    let now = app.assistant.pane.ok_or("the pane is not drawn")?;
    assert_eq!(pane.width(), now.width(), "the panel keeps its width");
    let send = painted_text_at(&ctx, &mut app, "Send")?.ok_or("Send is not on screen")?;
    assert!(send.y + 16.0 < now.bottom(), "{send:?} in {now:?}");
    Ok(())
}
