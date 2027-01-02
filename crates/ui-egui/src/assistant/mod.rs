//! The assistant pane's state and its loop with a chat backend.
//!
//! Context: the right aside's Assistant tab talks to a [`pcbcraft_assistant::ChatBackend`].
//! The backend asks for design tools over a channel; this module answers them on the displayed
//! session through `pcbcraft_mcp::call_tool`, the same typed command surface the MCP server uses.
//! Rules: nothing here opens a network connection (the host passes an `HttpFn`); keys never enter
//! the design, the transcript or any log; reads run at once, everything else waits for an answer.
//! Keep the pane body in `pane.rs` a self-contained function so the dock work can move it.

mod agents;
pub(crate) mod agents_settings;
mod capture;
mod cards;
mod markdown_view;
pub(crate) mod pane;
pub(crate) mod settings;
mod steps;
mod text;
pub(crate) mod window;

use super::{App, Tab};
use pcbcraft_assistant::{
    AcpBackend, AcpDetection, AgentPrefs, ApiBackend, AssistantBackend, AuthMethod, ChatBackend,
    CloudProvider, Event, HttpFn, Item, Mode, ModelInfo, ModelKeyStore, ModelProvider,
    PermissionOption, PromptPart, ProviderBackend, StartContext, StepState, ThreadTransport,
    ToolRequest, Transcript, Transport, Turn, Verdict, load_agent_prefs, save_agent_prefs,
};
use pcbcraft_assistant::{Attachment, MAX_FILES, Takes};
#[cfg(not(target_arch = "wasm32"))]
use pcbcraft_mcp::{self, start_gated_bridge};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// The tab label with the count of waiting questions.
pub(crate) fn tab_label(waiting: usize) -> String {
    text::tab_label(waiting)
}

/// Tooltip of the Assistant tab.
pub(crate) fn tab_tip() -> String {
    text::tab_tip()
}

/// What the desktop or web shell offers the assistant. `None` means the shell has no such thing.
#[derive(Clone, Default)]
pub struct Host {
    /// Sends one blocking HTTP request from a thread, with streaming. Absent where the shell has no threads.
    pub http: Option<HttpFn>,
    /// Sends one HTTP request and reports through a callback. The way the browser shell sends.
    pub transport: Option<Arc<dyn Transport>>,
    /// Where model keys are kept. Absent where the shell has no place for them.
    pub keys: Option<Arc<dyn ModelKeyStore>>,
    /// Reads the copied files or picture. Text comes through the window itself.
    pub clipboard: Option<Arc<dyn Fn() -> Copied + Send + Sync>>,
}

/// What was copied besides text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    /// Files copied in a file manager.
    pub files: Vec<std::path::PathBuf>,
    /// A picture, such as a screenshot.
    pub picture: Option<pcbcraft_assistant::Pixels>,
}

/// A tool call held back until the user answers.
struct Waiting {
    id: u64,
    key: String,
    request: ToolRequest,
    /// Set while a batch is applied one command at a time.
    each: Option<steps::Stepwise>,
    /// When the call arrived. An agent gives up on it after a while.
    since: pcbcraft_clock::Instant,
}

/// A coding agent's change waits this long for the user, a minute less than its call may take, so
/// the agent hears "declined" and no card stays that could still change the design.
const ANSWER_WITHIN: std::time::Duration = std::time::Duration::from_secs(240);

/// Most messages that wait for their turn.
const MAX_QUEUED: usize = 20;

/// Put before a message that cut the model's step short, so it does not take that step as done.
const CUT_NOTE: &str = "[The user interrupted your previous step.]";

/// Error lines of an agent shown when it ends.
const EXIT_LINES: usize = 6;

/// Everything the pane keeps between frames.
pub(crate) struct State {
    pub(crate) transcript: Transcript,
    pub(crate) input: String,
    /// The message box had the focus at the last frame.
    pub(crate) typing: bool,
    /// The paste key now held down put text into the message box.
    pub(crate) pasted_words: bool,
    /// Send a picture of the view with the next message.
    pub(crate) attach: bool,
    /// Files that go with the next message.
    pub(crate) files: Vec<Attachment>,
    /// Where its own window was asked to open.
    window_from: Option<window::Place>,
    /// Where the pane was drawn last, for files dropped on it.
    pub(crate) pane: Option<egui::Rect>,
    /// How tall the message box and its buttons were drawn last.
    pub(crate) composer_height: f32,
    /// The running agent reads PDFs.
    takes_documents: bool,
    /// What the last message told the model, to send only changes next time.
    sent: Option<pcbcraft_assistant::Sent>,
    /// The text of the last context note (shown under "Show what was sent").
    pub(crate) last_note: String,
    /// Items in the saved file, to report only a change.
    saved_items: usize,
    /// Rows and height at the last frame, to scroll to the newest row when they change.
    pub(crate) seen: (usize, i32),
    /// Waiting for the answer to "Forget this conversation?".
    pub(crate) confirm_forget: bool,
    /// Waiting for the answer to "Start a new conversation?".
    pub(crate) confirm_new: bool,
    pub(crate) host: Host,
    backend: Option<Box<dyn ChatBackend>>,
    ready: bool,
    busy: bool,
    /// The last message was stopped by the user.
    stopped: bool,
    /// The last message ended because the endpoint failed.
    pub(crate) failed: bool,
    /// The last message sent, for Retry.
    last_prompt: String,
    last_files: Vec<Attachment>,
    turn: Option<Turn>,
    tools: (Sender<ToolRequest>, Receiver<ToolRequest>),
    waiting: Vec<Waiting>,
    next_id: u64,
    /// Id of the connection the running backend was started from.
    pub(crate) active: Option<String>,
    /// Set once a start was tried for the current settings, so a failure is not retried each frame.
    tried: bool,
    pub(crate) dialog: Option<settings::Dialog>,
    pub(crate) row_test: Option<(String, settings::SharedTest)>,
    pub(crate) knowledge_test: settings::SharedTest,
    /// Normalized URL of the in-flight or finished knowledge Test, until its result is applied once.
    pub(crate) knowledge_test_url: Option<String>,
    /// API key sent with the in-flight knowledge Test, saved only if that Test succeeds.
    pub(crate) knowledge_test_key: Option<String>,
    /// Typed key for the knowledge endpoint until it is saved in the keychain.
    pub(crate) knowledge_key: String,
    /// History length right after the last message's changes were merged into one undo step.
    undo_len: Option<usize>,
    /// First step ids of the runs the user opened (a finished run is one line until opened).
    pub(crate) open_runs: std::collections::HashSet<u64>,
    /// Show the name of every changed object on the review card.
    pub(crate) list_all: bool,
    /// Custom agents and which backend is active.
    pub(crate) agent_prefs: AgentPrefs,
    pub(crate) agent_prefs_loaded: bool,
    /// Latest installed-agent scan (desktop).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) agent_detection: Option<AcpDetection>,
    #[cfg(not(target_arch = "wasm32"))]
    detecting: Option<std::sync::mpsc::Receiver<AcpDetection>>,
    /// Pane switcher override for this session.
    pub(crate) agent_pick: Option<String>,
    /// The way of the running agent to the design; closed with the agent.
    #[cfg(not(target_arch = "wasm32"))]
    bridge: Option<pcbcraft_mcp::GatedBridge>,
    /// The running agent reads pictures.
    takes_pictures: bool,
    /// The agent needs a sign-in before it takes messages.
    sign_in: bool,
    /// The last message was not taken for want of a sign-in: send it once the agent is ready.
    resend: bool,
    /// The next waiting message was sent to cut the running step short.
    cut: bool,
    /// [`ANSWER_WITHIN`]; tests shorten it.
    pub(crate) answer_within: std::time::Duration,
    /// Sign-in methods from the running agent.
    pub(crate) auth_methods: Vec<AuthMethod>,
    /// The models and modes the running agent offers, and the ones in use.
    pub(crate) models: Vec<ModelInfo>,
    pub(crate) model: String,
    pub(crate) modes: Vec<(String, String)>,
    pub(crate) mode: String,
    /// What is typed to shorten the list of models.
    pub(crate) model_filter: String,
    /// Directory that holds `pcbcraft-cli` beside the app binary.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) app_exe: std::path::PathBuf,
    pub(crate) agent_dialog: Option<agents_settings::AgentDialog>,
    pub(crate) agent_test: Option<std::sync::Arc<std::sync::Mutex<agents_settings::AgentTest>>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            transcript: Transcript::default(),
            input: String::new(),
            typing: false,
            pasted_words: false,
            attach: false,
            files: Vec::new(),
            window_from: None,
            pane: None,
            composer_height: 0.0,
            takes_documents: false,
            sent: None,
            last_note: String::new(),
            saved_items: 0,
            seen: (0, 0),
            confirm_forget: false,
            confirm_new: false,
            host: Host::default(),
            backend: None,
            ready: false,
            busy: false,
            stopped: false,
            failed: false,
            last_prompt: String::new(),
            last_files: Vec::new(),
            turn: None,
            tools: channel(),
            waiting: Vec::new(),
            next_id: 1,
            active: None,
            tried: false,
            dialog: None,
            row_test: None,
            knowledge_test: settings::SharedTest::default(),
            knowledge_test_url: None,
            knowledge_test_key: None,
            knowledge_key: String::new(),
            undo_len: None,
            open_runs: std::collections::HashSet::new(),
            list_all: false,
            agent_prefs: AgentPrefs::default(),
            agent_prefs_loaded: false,
            #[cfg(not(target_arch = "wasm32"))]
            agent_detection: None,
            #[cfg(not(target_arch = "wasm32"))]
            detecting: None,
            agent_pick: None,
            #[cfg(not(target_arch = "wasm32"))]
            bridge: None,
            takes_pictures: false,
            sign_in: false,
            resend: false,
            cut: false,
            answer_within: ANSWER_WITHIN,
            auth_methods: Vec::new(),
            models: Vec::new(),
            model: String::new(),
            modes: Vec::new(),
            mode: String::new(),
            model_filter: String::new(),
            #[cfg(not(target_arch = "wasm32"))]
            app_exe: match std::env::current_exe() {
                Ok(path) => path,
                Err(_) => std::path::PathBuf::from("."),
            },
            agent_dialog: None,
            agent_test: None,
        }
    }
}

/// The word shown beside the state dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Off,
    Starting,
    SignIn,
    Ready,
    Working,
    Waiting,
    Stopped,
}

impl State {
    /// A start context for a backend that runs its own tool loop; tool calls come back to `poll`.
    pub(crate) fn start_context(&self, work_dir: std::path::PathBuf) -> StartContext {
        StartContext {
            work_dir,
            tools: Some(self.tools.0.clone()),
        }
    }

    pub(crate) fn phase(&self) -> Phase {
        if self.backend.is_none() {
            Phase::Off
        } else if self.sign_in {
            Phase::SignIn
        } else if self.waiting() > 0 {
            Phase::Waiting
        } else if self.ready && self.stopped {
            Phase::Stopped
        } else if self.busy {
            Phase::Working
        } else if self.ready {
            Phase::Ready
        } else {
            Phase::Starting
        }
    }

    /// Index of the Undo step that may still be pressed: the newest one, while nothing newer happened.
    pub(crate) fn live_undo(&self, history_len: usize) -> Option<usize> {
        let at = self
            .transcript
            .items
            .iter()
            .rposition(|i| matches!(i, Item::UndoStep { .. }))?;
        let fresh = matches!(
            self.transcript.items.get(at),
            Some(Item::UndoStep { undone: false, .. })
        ) && self.undo_len == Some(history_len);
        fresh.then_some(at)
    }

    /// Questions waiting for an answer (the count on the collapsed tab).
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.len() + self.transcript.waiting()
    }
}

/// A tool result that tells the model why nothing ran.
fn error_result(reason: &str) -> Value {
    json!({"isError": true, "content": [{"type": "text", "text": reason}]})
}

/// How "always allow" for one of the agent's own actions is remembered, apart from the app's tools.
fn permission_key(title: &str) -> String {
    format!("agent: {title}")
}

/// True when the assistant is switched on in Settings.
pub(crate) fn shown(app: &App) -> bool {
    app.preferences.assistant_enabled
}

impl App {
    /// Once per frame: connect when a default connection is ready, apply what the backend
    /// reported.
    pub(crate) fn assistant_frame(&mut self) {
        if shown(self) {
            self.assistant_load_agent_prefs();
            #[cfg(not(target_arch = "wasm32"))]
            self.assistant_poll_detection();
            self.assistant_autoconnect();
            self.assistant_poll();
        }
    }

    /// Escape in the message box stops the working model, before the drawing takes the key.
    pub(crate) fn assistant_stop_key(&mut self, ctx: &egui::Context) {
        if self.assistant.typing
            && matches!(self.assistant.phase(), Phase::Working | Phase::Waiting)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.assistant_stop();
        }
    }

    fn assistant_load_agent_prefs(&mut self) {
        if self.assistant.agent_prefs_loaded {
            return;
        }
        self.assistant.agent_prefs_loaded = true;
        self.assistant.agent_prefs = load_agent_prefs(&self.user_config());
        #[cfg(not(target_arch = "wasm32"))]
        if self.assistant.agent_detection.is_none() && self.assistant.detecting.is_none() {
            self.assistant_refresh_agents();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn assistant_poll_detection(&mut self) {
        if let Some(rx) = self.assistant.detecting.as_ref()
            && let Ok(found) = rx.try_recv()
        {
            self.assistant.agent_detection = Some(found);
            self.assistant.detecting = None;
            if self.assistant_uses_agent() && self.assistant.backend.is_none() {
                self.assistant.tried = false;
            }
        }
    }

    /// Rescan installed agents on a background thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn assistant_refresh_agents(&mut self) {
        if self.assistant.detecting.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.assistant.detecting = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(pcbcraft_assistant::detect_acp_agents());
        });
    }

    pub(crate) fn assistant_save_agent_prefs(&mut self) {
        if let Err(reason) = save_agent_prefs(&self.user_config(), &self.assistant.agent_prefs) {
            self.message = reason;
        }
    }

    /// Use this coding agent for the assistant from now on, and start it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn assistant_connect_agent(&mut self, id: String) {
        self.assistant.agent_pick = None;
        self.assistant.agent_prefs.backend = AssistantBackend::Agent { id };
        self.assistant_save_agent_prefs();
        self.assistant_reconnect();
    }

    /// Take a custom agent off the list; the one in use is stopped, and none is chosen.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn assistant_remove_agent(&mut self, id: &str) {
        let prefs = &mut self.assistant.agent_prefs;
        prefs.custom.retain(|agent| agent.id != id);
        prefs.models.remove(id);
        let chosen = matches!(&prefs.backend, AssistantBackend::Agent { id: now } if now == id);
        if chosen {
            prefs.backend = AssistantBackend::default();
        }
        self.assistant_save_agent_prefs();
        let picked = self.assistant.agent_pick.as_deref() == Some(id);
        if picked {
            self.assistant.agent_pick = None;
        }
        if chosen || picked || self.assistant.active.as_deref() == Some(id) {
            self.assistant_reconnect();
        }
    }

    pub(crate) fn assistant_uses_agent(&self) -> bool {
        matches!(
            self.assistant.agent_prefs.backend,
            AssistantBackend::Agent { .. }
        )
    }

    pub(crate) fn assistant_has_target(&self) -> bool {
        if self.assistant_uses_agent() {
            #[cfg(not(target_arch = "wasm32"))]
            {
                agents::current(
                    self.assistant.agent_detection.as_ref(),
                    &self.assistant.agent_prefs,
                    self.assistant.agent_pick.as_deref(),
                )
                .is_some()
            }
            #[cfg(target_arch = "wasm32")]
            {
                false
            }
        } else {
            !self.preferences.assistant_connections.is_empty()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn assistant_work_dir(&self) -> std::path::PathBuf {
        self.user_config()
            .folder()
            .map(|d| d.join("assistant").join("work"))
            .unwrap_or_else(|| std::env::temp_dir().join("pcbcraft-agent-work"))
    }

    /// The default connection as a one-question model, and whether it takes pictures.
    ///
    /// Why: reading a datasheet needs an answer, not a chat; the desktop app and the browser
    /// reach the model in different ways.
    ///
    /// # Rules
    /// - The key is read by the provider for each request, never here.
    pub(crate) fn assistant_provider(&self) -> Result<(Arc<dyn ModelProvider>, bool), String> {
        #[cfg(test)]
        if let Some(provider) = &self.part_draft.test_model {
            return Ok((provider.clone(), true));
        }
        let connection = self
            .preferences
            .assistant_connections
            .iter()
            .find(|c| c.id == self.preferences.assistant_default)
            .filter(|_| shown(self))
            .ok_or_else(text::no_reading_model)?;
        let host = &self.assistant.host;
        let transport: Arc<dyn Transport> = match (&host.http, &host.transport) {
            (Some(http), _) => Arc::new(ThreadTransport(http.clone())),
            (None, Some(transport)) => transport.clone(),
            (None, None) => return Err(text::no_http_body()),
        };
        let keys = host.keys.clone().ok_or_else(text::no_http_body)?;
        let key = connection
            .has_key
            .then(|| pcbcraft_assistant::key_id(&connection.id));
        let provider = CloudProvider::new(
            connection.protocol,
            &connection.base_url,
            &connection.model,
            key,
            keys,
            transport,
        );
        Ok((Arc::new(provider), connection.images))
    }

    /// Start the default connection's backend, once per change of settings. Nothing starts
    /// without a saved connection and a way to send requests.
    fn assistant_autoconnect(&mut self) {
        if self.assistant.backend.is_some() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.assistant_uses_agent() {
            if self.assistant.detecting.is_some() {
                return;
            }
            if self.assistant.tried {
                return;
            }
            self.assistant.tried = true;
            self.assistant_try_acp();
            return;
        }
        if self.assistant.tried {
            return;
        }
        if self.assistant.host.http.is_none() && self.assistant.host.transport.is_none() {
            return;
        }
        let Some(connection) = self
            .preferences
            .assistant_connections
            .iter()
            .find(|c| c.id == self.preferences.assistant_default)
            .cloned()
        else {
            return;
        };
        self.assistant.tried = true;
        let key = if connection.has_key {
            self.assistant.host.keys.as_ref().and_then(|s| {
                s.get(&pcbcraft_assistant::key_id(&connection.id))
                    .ok()
                    .flatten()
                    .map(|k| k.expose().to_string())
            })
        } else {
            None
        };
        let context = self.assistant.start_context(std::path::PathBuf::new());
        let retrieval = self.assistant_retrieval_client();
        let started: Result<Box<dyn ChatBackend>, String> = if let Some(http) =
            self.assistant.host.http.clone()
        {
            let config = pcbcraft_assistant::config_for(&connection, key, String::new(), retrieval);
            ApiBackend::start(config, context, http).map(|b| Box::new(b) as Box<dyn ChatBackend>)
        } else if let (Some(transport), Some(keys)) = (
            self.assistant.host.transport.clone(),
            self.assistant.host.keys.clone(),
        ) {
            let provider = CloudProvider::new(
                connection.protocol,
                &connection.base_url,
                &connection.model,
                connection
                    .has_key
                    .then(|| pcbcraft_assistant::key_id(&connection.id)),
                keys,
                transport,
            );
            ProviderBackend::start(Arc::new(provider), context)
                .map(|b| Box::new(b) as Box<dyn ChatBackend>)
        } else {
            Err(text::no_http_body())
        };
        match started {
            Ok(backend) => {
                self.assistant_use(backend);
                self.assistant.active = Some(connection.id);
                self.assistant.ready = true;
            }
            Err(reason) => self.assistant.transcript.push(Item::Note {
                text: reason,
                error: true,
            }),
        }
    }

    /// Start the picked coding agent with a gated MCP bridge (desktop).
    #[cfg(not(target_arch = "wasm32"))]
    fn assistant_try_acp(&mut self) {
        let Some(entry) = agents::current(
            self.assistant.agent_detection.as_ref(),
            &self.assistant.agent_prefs,
            self.assistant.agent_pick.as_deref(),
        ) else {
            self.assistant.transcript.push(Item::Note {
                text: text::no_agent_body(),
                error: true,
            });
            return;
        };
        if entry.argv.is_empty() {
            self.assistant.transcript.push(Item::Note {
                text: text::no_agent_body(),
                error: true,
            });
            return;
        }
        let token = match pcbcraft_mcp::http::new_token() {
            Ok(t) => t,
            Err(reason) => {
                self.assistant.transcript.push(Item::Note {
                    text: reason,
                    error: true,
                });
                return;
            }
        };
        let bridge = match start_gated_bridge(self.assistant.tools.0.clone(), token.clone()) {
            Ok(b) => b,
            Err(reason) => {
                self.assistant.transcript.push(Item::Note {
                    text: reason,
                    error: true,
                });
                return;
            }
        };
        let work_dir = self.assistant_work_dir();
        let _ = std::fs::create_dir_all(&work_dir);
        let started = AcpBackend::start(
            &entry.argv,
            work_dir,
            bridge.port(),
            token,
            &self.assistant.app_exe,
        )
        .map(|b| Box::new(b) as Box<dyn ChatBackend>);
        match started {
            Ok(backend) => {
                self.assistant_use(backend);
                self.assistant.bridge = Some(bridge);
                self.assistant.active = Some(entry.id);
                self.assistant.auth_methods.clear();
            }
            Err(reason) => self.assistant.transcript.push(Item::Note {
                text: reason,
                error: true,
            }),
        }
    }

    /// Stop the running agent until the user connects one or sends a message.
    pub(crate) fn assistant_disconnect(&mut self) {
        self.assistant_reconnect();
        self.assistant.tried = true;
    }

    /// Drop the running backend so the next frame starts the default connection again.
    pub(crate) fn assistant_reconnect(&mut self) {
        self.assistant_stop();
        if let Some(mut b) = self.assistant.backend.take() {
            b.shutdown(false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        drop(self.assistant.bridge.take());
        self.assistant.active = None;
        self.assistant.ready = false;
        self.assistant.busy = false;
        self.assistant.tried = false;
        self.assistant.auth_methods.clear();
        self.assistant.sign_in = false;
        self.assistant.resend = false;
        self.assistant.stopped = false;
        self.assistant.cut = false;
        self.assistant.takes_pictures = false;
        self.assistant.takes_documents = false;
        self.assistant.models.clear();
        self.assistant.model.clear();
        self.assistant.modes.clear();
        self.assistant.mode.clear();
    }

    /// Use one of the models the agent offers, now and in its next sessions.
    pub(crate) fn assistant_set_model(&mut self, model: &str) {
        if !self.assistant.models.iter().any(|m| m.id == model) {
            return;
        }
        if let Some(b) = self.assistant.backend.as_mut() {
            b.set_model(model);
        }
        self.assistant.model = model.to_string();
        if let Some(agent) = self.assistant.active.clone() {
            let saved = &mut self.assistant.agent_prefs.models;
            if saved.get(&agent).map(String::as_str) != Some(model) {
                saved.insert(agent, model.to_string());
                self.assistant_save_agent_prefs();
            }
        }
    }

    /// Switch the agent to one of its own modes.
    pub(crate) fn assistant_set_agent_mode(&mut self, mode: &str) {
        if !self.assistant.modes.iter().any(|(id, _)| id == mode) {
            return;
        }
        if let Some(b) = self.assistant.backend.as_mut() {
            b.set_mode(mode);
        }
        self.assistant.mode = mode.to_string();
    }

    /// A session is ready: use the model last chosen for this agent, when it still offers it.
    fn assistant_apply_saved_model(&mut self) {
        let saved = self
            .assistant
            .active
            .as_ref()
            .and_then(|agent| self.assistant.agent_prefs.models.get(agent))
            .filter(|model| **model != self.assistant.model)
            .cloned();
        if let Some(model) = saved {
            self.assistant_set_model(&model);
        }
    }

    /// Give the assistant what the shell offers (an HTTP sender, a keychain).
    pub fn with_host(mut self, host: Host) -> Self {
        self.assistant.host = host;
        self
    }

    /// A retrieval client when settings hold a tested endpoint, else nothing.
    fn assistant_retrieval_client(&self) -> Option<pcbcraft_assistant::Retrieval> {
        let cfg = self.preferences.assistant_retrieval.as_ref()?;
        let key = if cfg.has_key {
            self.assistant.host.keys.as_ref().and_then(|s| {
                s.get(pcbcraft_assistant::RETRIEVAL_KEY_ID)
                    .ok()
                    .flatten()
                    .map(|k| k.expose().to_string())
            })
        } else {
            None
        };
        pcbcraft_assistant::Retrieval::from_config(cfg, key).ok()
    }

    /// Use `backend` for the conversation. It reports `Ready` when it can take a message.
    pub(crate) fn assistant_use(&mut self, backend: Box<dyn ChatBackend>) {
        self.assistant.backend = Some(backend);
        self.assistant.ready = false;
        self.assistant.busy = false;
    }

    /// Show or hide the Assistant tab (Ctrl+Shift+A).
    pub(crate) fn assistant_toggle(&mut self) {
        if !shown(self) {
            return;
        }
        if self.preferences.assistant_window {
            self.assistant_set_window(false);
            return;
        }
        self.preferences.aside_lower_tab = u8::from(self.preferences.aside_lower_tab != 1);
    }

    /// A message can be typed: the model runs, or sending starts the chosen agent.
    pub(crate) fn assistant_can_type(&self) -> bool {
        self.assistant.backend.is_some()
            || self.assistant_uses_agent() && self.assistant_has_target()
    }

    /// Where the waiting messages are in the conversation, oldest first.
    fn assistant_queue(&self) -> Vec<usize> {
        let items = self.assistant.transcript.items.iter().enumerate();
        items
            .filter(|(_, item)| matches!(item, Item::Queued { .. }))
            .map(|(at, _)| at)
            .collect()
    }

    /// Take the waiting message at `at` out of the conversation and return its text.
    pub(crate) fn assistant_unqueue(&mut self, at: usize) -> Option<(String, Vec<Attachment>)> {
        if !matches!(
            self.assistant.transcript.items.get(at),
            Some(Item::Queued { .. })
        ) {
            return None;
        }
        match self.assistant.transcript.items.remove(at) {
            Item::Queued { text, files } => Some((text, files)),
            _ => None,
        }
    }

    /// Put a waiting message back into the box, after what is typed there.
    pub(crate) fn assistant_edit_queued(&mut self, at: usize) {
        if let Some((text, mut files)) = self.assistant_unqueue(at) {
            files.append(&mut self.assistant.files);
            files.truncate(MAX_FILES);
            self.assistant.files = files;
            if !self.assistant.input.trim().is_empty() {
                self.assistant.input.push('\n');
            }
            self.assistant.input.push_str(&text);
        }
    }

    /// Send a waiting message before all others, stopping what the model does now.
    pub(crate) fn assistant_queued_now(&mut self, at: usize) {
        let Some((text, files)) = self.assistant_unqueue(at) else {
            return;
        };
        let first = self.assistant_queue().first().copied();
        let items = &mut self.assistant.transcript.items;
        items.insert(first.unwrap_or(items.len()), Item::Queued { text, files });
        let busy = self.assistant.busy;
        if busy {
            self.assistant_stop();
        }
        self.assistant.cut = busy;
        self.assistant.stopped = false;
    }

    /// Send the typed message at once, stopping what the model does now.
    pub(crate) fn assistant_send_now(&mut self) {
        let before = self.assistant_queue().len();
        self.assistant_send();
        let queue = self.assistant_queue();
        if let Some(at) = queue.last().copied().filter(|_| queue.len() > before) {
            self.assistant_queued_now(at);
        }
    }

    /// Send the typed message, or queue it while the model is busy. Empty text is ignored.
    /// With the chosen agent not running, the message starts it.
    pub(crate) fn assistant_send(&mut self) {
        let text = self.assistant.input.trim().to_string();
        if text.is_empty() && self.assistant.files.is_empty() || !self.assistant_can_type() {
            return;
        }
        if self.assistant_queue().len() >= MAX_QUEUED {
            self.message = text::queue_full(MAX_QUEUED);
            return;
        }
        if let Err(reason) = pcbcraft_assistant::check_prompt_length(text.chars().count()) {
            self.assistant.transcript.push(Item::Note {
                text: reason,
                error: true,
            });
            return;
        }
        self.assistant.input.clear();
        let files = std::mem::take(&mut self.assistant.files);
        if self.assistant.backend.is_none() {
            self.assistant_reconnect();
        }
        if self.assistant.busy || !self.assistant.ready {
            self.assistant.transcript.push(Item::Queued { text, files });
            return;
        }
        self.assistant_prompt(text, files);
    }

    fn assistant_prompt(&mut self, text: String, files: Vec<Attachment>) {
        self.assistant
            .transcript
            .push(Item::User { text: text.clone() });
        if !files.is_empty() {
            let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
            self.assistant.transcript.push(Item::Note {
                text: text::files_sent(&names.join(", ")),
                error: false,
            });
        }
        self.assistant_begin(&text, files);
    }

    /// Start a turn for a message that is already in the conversation.
    fn assistant_begin(&mut self, text: &str, files: Vec<Attachment>) {
        self.assistant.stopped = false;
        self.assistant.failed = false;
        self.assistant.last_prompt = text.to_string();
        let (revision, history) = self
            .session
            .lock()
            .map_or((0, 0), |s| (s.revision, s.history_len()));
        self.assistant.turn = Some(Turn::new(revision, history, text.to_string()));
        self.assistant.busy = true;
        let parts = if std::mem::take(&mut self.assistant.cut) {
            self.assistant_parts(&format!("{CUT_NOTE}\n\n{text}"), &files)
        } else {
            self.assistant_parts(text, &files)
        };
        self.assistant.last_files = files;
        if let Some(b) = self.assistant.backend.as_mut() {
            b.prompt(&parts);
        }
    }

    /// The parts of a message: the context note (whole the first time, then only changes) with
    /// the user's words, and a picture of the view when Attach view is on.
    fn assistant_parts(&mut self, text: &str, files: &[Attachment]) -> Vec<PromptPart> {
        let context = self.assistant_context();
        let note = pcbcraft_assistant::note(&context, self.assistant.sent.as_ref());
        self.assistant.sent = Some(context.sent());
        self.assistant.last_note = note.clone();
        let body = if note.is_empty() {
            text.to_string()
        } else {
            format!("{note}\n\n{text}")
        };
        self.assistant.transcript.push(Item::Note {
            text: format!("context: {} bytes", note.len()),
            error: false,
        });
        let takes = self.assistant_takes();
        let room = pcbcraft_assistant::MAX_PROMPT.saturating_sub(body.chars().count());
        let body = body + &pcbcraft_assistant::files_note(files, takes, room);
        let mut parts = vec![PromptPart::Text(body)];
        parts.extend(pcbcraft_assistant::file_parts(files, takes));
        if self.assistant.attach {
            let view = if matches!(self.tab, Tab::Pcb) {
                "pcb"
            } else {
                "schematic"
            };
            let reply =
                pcbcraft_mcp::call_tool(&self.session, "screenshot", &json!({"view": view}));
            let data = reply.pointer("/content/0/data").and_then(Value::as_str);
            match pcbcraft_assistant::picture(takes.pictures, data) {
                Ok(part) => parts.push(part),
                Err(reason) => self.assistant.transcript.push(Item::Note {
                    text: reason,
                    error: false,
                }),
            }
        }
        parts
    }

    /// What the running agent or connection reads besides words.
    fn assistant_takes(&self) -> Takes {
        let connection = self
            .preferences
            .assistant_connections
            .iter()
            .find(|c| Some(&c.id) == self.assistant.active.as_ref());
        Takes {
            pictures: connection.map_or(self.assistant.takes_pictures, |c| c.images),
            documents: connection.is_none() && self.assistant.takes_documents,
            paths: connection.is_none() && self.assistant_uses_agent(),
        }
    }

    /// Add a file to the next message, or say why it cannot go with it.
    pub(crate) fn assistant_attach(
        &mut self,
        name: &str,
        path: Option<&std::path::Path>,
        bytes: Vec<u8>,
    ) {
        self.assistant_take_file(name, pcbcraft_assistant::attach(name, path, bytes));
    }

    /// Add the copied files or picture to the next message. `asked`: say so when there is none.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn assistant_paste(&mut self, asked: bool) {
        let copied = self.assistant.host.clipboard.as_ref().map(|read| read());
        let copied = copied.unwrap_or_default();
        if !copied.files.is_empty() {
            for path in &copied.files {
                self.assistant_attach_path(path);
            }
        } else if let Some(pixels) = copied.picture {
            let name = text::copied_picture();
            self.assistant_take_file(&name, pcbcraft_assistant::attach_pixels(&name, pixels));
        } else if asked {
            self.message = text::nothing_copied();
        }
    }

    fn assistant_take_file(&mut self, name: &str, file: Result<Attachment, String>) {
        if self.assistant.files.len() >= MAX_FILES {
            self.message = text::files_full(MAX_FILES);
            return;
        }
        match file {
            // Before the agent has said what it reads, the file is kept.
            Ok(file) if self.assistant.ready && !file.reaches(self.assistant_takes()) => {
                self.message = text::file_not_taken(name);
            }
            Ok(file) => self.assistant.files.push(file),
            Err(reason) => self.message = reason,
        }
    }

    /// Add a file of this computer to the next message.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn assistant_attach_path(&mut self, path: &std::path::Path) {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let read = std::fs::metadata(path).and_then(|meta| {
            if !meta.is_file() || meta.len() > pcbcraft_assistant::MAX_READ_BYTES {
                return Ok(None);
            }
            std::fs::read(path).map(Some)
        });
        match read {
            Ok(Some(bytes)) => self.assistant_attach(&name, Some(path), bytes),
            Ok(None) => self.message = text::file_too_large(&name),
            Err(why) => self.message = text::file_unreadable(&name, &why.to_string()),
        }
    }

    /// Whether files dropped now land on the pane.
    pub(crate) fn assistant_drop_here(&self, ctx: &egui::Context) -> bool {
        shown(self)
            && self.assistant_can_type()
            && ctx
                .pointer_latest_pos()
                .zip(self.assistant.pane)
                .is_some_and(|(pointer, pane)| pane.contains(pointer))
    }

    /// What the model should know now: the design summary, the view and the selection.
    fn assistant_context(&self) -> pcbcraft_assistant::Context {
        let summary = self.session.lock().map_or(Value::Null, |s| s.summary());
        let layout = self
            .preferences
            .layouts
            .get(self.workspace().id())
            .cloned()
            .unwrap_or_else(|| self.workspace().default_layout());
        let tab = match self.tab {
            Tab::Schematic => "schematic",
            Tab::Pcb => "pcb",
            Tab::Board3d => "3d",
            Tab::PlotFiles => "output files",
            Tab::Files => "files",
            Tab::Library => "library",
            Tab::Analyze => "analyze",
            Tab::Settings => "settings",
        };
        let bottom_sheet = layout
            .bottom_open
            .then_some(match layout.bottom_tab.as_str() {
                "output" => "output",
                "console" => "console",
                "parts" => "parts",
                "simulation" => "simulation",
                _ => "findings",
            });
        let selection = self.selected.map(|id| {
            let part = self.project.component(id).or_else(|| {
                self.project
                    .footprint(id)
                    .and_then(|f| self.project.component(f.component))
            });
            let mut nets: Vec<String> = Vec::new();
            if let Some(c) = part {
                for pin in &c.pins {
                    if let Some(n) = pin
                        .net
                        .and_then(|n| self.project.nets.iter().find(|x| x.id == n))
                        && !nets.contains(&n.name)
                    {
                        nets.push(n.name.clone());
                    }
                }
            }
            pcbcraft_assistant::Selection {
                kind: part.map_or_else(|| "object".to_string(), |c| c.kind.clone()),
                id,
                reference: part.map(|c| c.reference.clone()).unwrap_or_default(),
                value: part.map(|c| c.value.clone()).unwrap_or_default(),
                net: nets.join(", "),
                position: part.map(|c| (c.position.x, c.position.y)),
                layer: String::new(),
            }
        });
        pcbcraft_assistant::Context {
            tab,
            bottom_sheet,
            selection,
            summary,
        }
    }

    /// Stop the model; every question waiting for the user is declined.
    pub(crate) fn assistant_stop(&mut self) {
        let waiting: Vec<u64> = self.assistant.waiting.iter().map(|w| w.id).collect();
        for id in waiting {
            self.assistant_answer(id, false, false);
        }
        if self.assistant.busy {
            self.assistant.stopped = true;
        }
        if let Some(b) = self.assistant.backend.as_mut() {
            b.cancel();
        }
        self.assistant.transcript.cancel_questions();
    }

    /// What the running agent or connection may do without asking.
    fn assistant_active_mode(&self) -> pcbcraft_assistant::Mode {
        let id = self.assistant.active.as_deref().unwrap_or_default();
        let own = self.preferences.assistant_modes.get(id).copied();
        own.unwrap_or(self.preferences.assistant_mode)
    }

    /// The mode shown beside the message box, while something runs that it applies to.
    pub(crate) fn assistant_shown_mode(&self) -> Option<Mode> {
        self.assistant.active.as_ref()?;
        Some(self.assistant_active_mode())
    }

    /// Choose what the running agent or connection may do without asking.
    pub(crate) fn assistant_choose_mode(&mut self, mode: Mode) {
        if let Some(id) = self.assistant.active.clone() {
            self.preferences.assistant_modes.insert(id, mode);
        }
    }

    /// The agent asks before running something. The app's own tools have their own review, so
    /// they are not asked about twice; the rest follows the mode, an earlier "always", or the user.
    fn assistant_permission(&mut self, key: u64, title: String, options: Vec<PermissionOption>) {
        let list = pcbcraft_mcp::tool_list();
        let names = list["tools"].as_array().into_iter().flatten();
        let own = pcbcraft_assistant::asks_about_own_tool(
            &title,
            names.filter_map(|tool| tool["name"].as_str()),
        );
        let id = self.assistant.active.as_deref().unwrap_or_default();
        let remembered = self
            .preferences
            .assistant_always_allow
            .get(id)
            .is_some_and(|keys| keys.contains(&permission_key(&title)));
        let once = options.iter().find(|o| o.kind == "allow_once");
        let allow = own || remembered || self.assistant_active_mode() == Mode::All;
        let pick = once
            .or_else(|| options.iter().find(|o| o.kind == "allow_always"))
            .filter(|_| allow)
            .map(|o| o.id.clone());
        if let (Some(option), Some(b)) = (pick, self.assistant.backend.as_mut()) {
            b.answer_permission(key, Some(&option));
            if !own {
                self.assistant.transcript.push(Item::Note {
                    text: text::permission_auto(&title),
                    error: false,
                });
            }
            return;
        }
        self.assistant.transcript.on_event(Event::Permission {
            key,
            title,
            options,
        });
    }

    /// Send the user's answer to the agent's question `key`.
    pub(crate) fn assistant_answer_permission(&mut self, key: u64, option: &str) {
        let Some(at) =
            self.assistant.transcript.items.iter().position(
                |i| matches!(i, Item::Permission { key: k, answer: None, .. } if *k == key),
            )
        else {
            return;
        };
        if let Item::Permission { title, options, .. } = &self.assistant.transcript.items[at]
            && options
                .iter()
                .any(|o| o.id == option && o.kind == "allow_always")
        {
            let remember = permission_key(title);
            let id = self.assistant.active.clone().unwrap_or_default();
            let keys = self
                .preferences
                .assistant_always_allow
                .entry(id)
                .or_default();
            if !keys.contains(&remember) {
                keys.push(remember);
            }
        }
        self.assistant.transcript.answer(at, Some(option));
        if let Some(b) = self.assistant.backend.as_mut() {
            b.answer_permission(key, Some(option));
        }
    }

    /// Send the last message again after the endpoint failed.
    pub(crate) fn assistant_retry(&mut self) {
        let text = self.assistant.last_prompt.clone();
        if self.assistant.failed && !self.assistant.busy {
            let files = std::mem::take(&mut self.assistant.last_files);
            self.assistant_prompt(text, files);
        }
    }

    /// Start a fresh conversation.
    pub(crate) fn assistant_new_chat(&mut self) {
        self.assistant_stop();
        self.assistant.transcript.items.clear();
        self.assistant.sent = None;
        self.assistant.busy = false;
        if let Some(b) = self.assistant.backend.as_mut() {
            b.new_session();
        }
        if self.assistant_uses_agent() {
            // Messages wait until the agent's new session is open.
            self.assistant.ready = false;
        }
    }

    /// The user signed in elsewhere: ask the agent for a session again.
    pub(crate) fn assistant_sign_in_again(&mut self) {
        self.assistant.sign_in = false;
        self.assistant.auth_methods.clear();
        if let Some(b) = self.assistant.backend.as_mut() {
            b.new_session();
        }
    }

    /// Answer the approval card `id`: run the held call, or tell the model it was declined.
    pub(crate) fn assistant_answer(&mut self, id: u64, allow: bool, always: bool) {
        let Some(at) = self.assistant.waiting.iter().position(|w| w.id == id) else {
            return;
        };
        let held = self.assistant.waiting.remove(at);
        if held.each.is_some() {
            for item in &mut self.assistant.transcript.items {
                if let Item::Approval { id: x, answer, .. } = item
                    && *x == id
                {
                    *answer = Some(allow);
                }
            }
            self.stepwise_answer(held, allow);
            return;
        }
        if allow
            && always
            && !pcbcraft_assistant::tool_touches_rules_edit(&held.request.name, &held.request.args)
        {
            let id = self.assistant.active.clone().unwrap_or_default();
            let keys = self
                .preferences
                .assistant_always_allow
                .entry(id)
                .or_default();
            if !keys.contains(&held.key) {
                keys.push(held.key.clone());
            }
        }
        for item in &mut self.assistant.transcript.items {
            if let Item::Approval { id: x, answer, .. } = item
                && *x == id
            {
                *answer = Some(allow);
            }
        }
        if allow {
            let change = pcbcraft_assistant::edits_design(&held.request.name, &held.request.args);
            self.assistant_admit_and_run(held.request, change, held.id);
        } else {
            self.step_failed(
                held.id,
                &held.request.name,
                &held.request.args,
                text::digest_declined(),
            );
            let _ = held.request.reply.send(error_result(&text::denied_note()));
        }
    }

    /// Count the call against the turn's limits, then run it, or tell the model to stop.
    fn assistant_admit_and_run(&mut self, request: ToolRequest, change: bool, call: u64) {
        let limit = self.preferences.assistant_turn_limit;
        let admitted = match self.assistant.turn.as_mut() {
            Some(turn) => turn.admit(change, limit),
            None => Ok(()),
        };
        if let Err(stop) = admitted {
            self.step_failed(call, &request.name, &request.args, stop.to_string());
            let _ = request.reply.send(error_result(stop));
            return;
        }
        let known = self
            .assistant
            .transcript
            .items
            .iter()
            .any(|i| matches!(i, Item::Step { id, .. } if *id == call));
        if known {
            self.step_set(call, StepState::Running, 0, String::new());
        } else {
            self.step_push(call, &request.name, &request.args, StepState::Running);
        }
        let summary = if change {
            self.assistant_summary(&request)
        } else {
            None
        };
        let started = pcbcraft_clock::instant_now();
        let result = pcbcraft_mcp::call_tool(&self.session, &request.name, &request.args);
        if matches!(
            request.name.as_str(),
            "open" | "new_design" | "sample_design"
        ) && result.get("isError").and_then(Value::as_bool) != Some(true)
        {
            self.cloud_document_replaced();
            crate::browser_recovery::clear_browser_recovery_banner_on_design_change(self);
        }
        let took = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.refresh();
        self.step_done(call, &request.name, &result, took, summary.as_ref());
        let _ = request.reply.send(result);
    }

    /// The gate's decision for one call from the model.
    fn assistant_receive(&mut self, request: ToolRequest) {
        let key = pcbcraft_assistant::tool_key(&request.name, &request.args);
        let undo_left = self
            .assistant
            .turn
            .as_ref()
            .map_or(0, |t| t.changes as usize);
        let id = self.assistant.active.clone().unwrap_or_default();
        let mode = self.assistant_active_mode();
        let always = self
            .preferences
            .assistant_always_allow
            .get(&id)
            .cloned()
            .unwrap_or_default();
        let verdict =
            pcbcraft_assistant::request(&request.name, &request.args, mode, undo_left, &always);
        let call = self.assistant.next_id;
        self.assistant.next_id += 1;
        match verdict {
            Verdict::Run { change } => self.assistant_admit_and_run(request, change, call),
            Verdict::Refuse(reason) => {
                self.assistant.transcript.push(Item::Note {
                    text: reason.clone(),
                    error: true,
                });
                self.step_failed(call, &request.name, &request.args, reason.clone());
                let _ = request.reply.send(error_result(&reason));
            }
            Verdict::Ask(_) => {
                let (detail, summary) = match self.assistant_preview(&request) {
                    Ok(preview) => preview,
                    Err(reason) => {
                        self.assistant.transcript.push(Item::Note {
                            text: reason.clone(),
                            error: true,
                        });
                        self.step_failed(call, &request.name, &request.args, reason.clone());
                        let _ = request.reply.send(error_result(&reason));
                        return;
                    }
                };
                let id = call;
                let title = self.assistant_title(&request.name, &request.args);
                self.assistant.transcript.push(Item::Approval {
                    id,
                    title,
                    detail,
                    summary,
                    offer_always_allow: !pcbcraft_assistant::tool_touches_rules_edit(
                        &request.name,
                        &request.args,
                    ),
                    answer: None,
                });
                self.step_push(id, &request.name, &request.args, StepState::Waiting);
                self.assistant.waiting.push(Waiting {
                    id,
                    key,
                    request,
                    each: None,
                    since: pcbcraft_clock::instant_now(),
                });
            }
        }
    }

    /// What the call does, for the title of its review card.
    fn assistant_title(&self, tool: &str, args: &Value) -> String {
        let session = self.session.lock().ok();
        pcbcraft_assistant::describe(tool, args, session.as_deref())
    }

    /// For a call with engine commands: run them on a copy and say what they would change.
    /// A call the engine refuses on the copy is refused with its reason.
    fn assistant_preview(
        &self,
        request: &ToolRequest,
    ) -> Result<(String, Option<pcbcraft_engine::ChangeSummary>), String> {
        let list = pcbcraft_assistant::engine_commands(&request.name, &request.args);
        if list.is_empty() {
            return Ok((String::new(), None));
        }
        let commands: Vec<pcbcraft_engine::Command> =
            serde_json::from_value(Value::Array(list)).map_err(|e| e.to_string())?;
        let expected = request
            .args
            .get("expected_revision")
            .and_then(Value::as_u64);
        let session = self
            .session
            .lock()
            .map_err(|_| "the design is busy".to_string())?;
        let dry = session
            .dry_run(&commands, expected)
            .map_err(|e| e.to_string())?;
        let mut line = pcbcraft_assistant::summary_text(&dry.summary, session.revision);
        if let Some(rules) =
            pcbcraft_assistant::tool_rules_edit_detail(&request.name, &request.args, &session)
        {
            if !line.is_empty() {
                line.push('\n');
            }
            line.push_str(&rules);
        }
        Ok((line, Some(dry.summary)))
    }

    /// End the message: merge what it changed into one undo step and show the Undo row.
    fn assistant_finish_turn(&mut self) {
        let Some(turn) = self.assistant.turn.take() else {
            return;
        };
        self.assistant.busy = false;
        let finished = self
            .session
            .lock()
            .ok()
            .and_then(|mut s| turn.finish(&mut s));
        if let Some((changes, len)) = finished {
            self.assistant.undo_len = Some(len);
            self.assistant.transcript.push(Item::UndoStep {
                changes,
                undone: false,
            });
        }
        self.assistant_suggestions();
        self.assistant_save();
    }

    /// The agent's program ended: say so with its last error lines, and offer Connect again.
    fn assistant_exited(&mut self, tail: &[String]) {
        let waiting: Vec<u64> = self.assistant.waiting.iter().map(|w| w.id).collect();
        for id in waiting {
            self.assistant_answer(id, false, false);
        }
        self.assistant.transcript.cancel_questions();
        self.assistant_finish_turn();
        self.assistant.backend = None;
        #[cfg(not(target_arch = "wasm32"))]
        drop(self.assistant.bridge.take());
        self.assistant.ready = false;
        self.assistant.sign_in = false;
        self.assistant.sent = None;
        let mut text = text::exited();
        for line in &tail[tail.len().saturating_sub(EXIT_LINES)..] {
            text.push('\n');
            text.push_str(line);
        }
        self.assistant
            .transcript
            .push(Item::Note { text, error: true });
    }

    /// Decline a coding agent's changes the user did not answer in time.
    fn assistant_decline_unanswered(&mut self) {
        if !self.assistant_uses_agent() {
            return;
        }
        let within = self.assistant.answer_within;
        let late: Vec<u64> = self
            .assistant
            .waiting
            .iter()
            .filter(|w| w.since.elapsed() >= within)
            .map(|w| w.id)
            .collect();
        for id in late {
            self.assistant_answer(id, false, false);
            self.assistant.transcript.push(Item::Note {
                text: text::unanswered(),
                error: false,
            });
        }
    }

    /// Called once per frame: apply what the backend reported and answer its tool calls.
    pub(crate) fn assistant_poll(&mut self) {
        let events = self
            .assistant
            .backend
            .as_mut()
            .map(|b| b.poll())
            .unwrap_or_default();
        for event in events {
            match event {
                Event::Ready { images, .. } => {
                    self.assistant.ready = true;
                    self.assistant.takes_pictures = images;
                    self.assistant.sign_in = false;
                    self.assistant.auth_methods.clear();
                    self.assistant_apply_saved_model();
                    if std::mem::take(&mut self.assistant.resend) {
                        let text = self.assistant.last_prompt.clone();
                        let files = std::mem::take(&mut self.assistant.last_files);
                        self.assistant_begin(&text, files);
                    }
                }
                Event::AuthRequired { methods } => {
                    self.assistant.auth_methods = methods;
                    self.assistant.sign_in = true;
                    self.assistant.ready = false;
                }
                Event::AuthStatus(line) => {
                    self.assistant.transcript.push(Item::Note {
                        text: line,
                        error: false,
                    });
                }
                Event::TurnEnded { reason } => {
                    if reason == "auth" {
                        self.assistant.resend = true;
                        // The agent's next session knows nothing yet: send the whole note again.
                        self.assistant.sent = None;
                    }
                    self.assistant.failed = reason == "error";
                    self.assistant_finish_turn();
                }
                Event::Documents(takes) => self.assistant.takes_documents = takes,
                Event::Models { current, available } => {
                    if !available.is_empty() {
                        self.assistant.models = available;
                    }
                    self.assistant.model = current;
                }
                Event::Modes { current, available } => {
                    if !available.is_empty() {
                        self.assistant.modes = available;
                    }
                    self.assistant.mode = current;
                }
                Event::Permission {
                    key,
                    title,
                    options,
                } => self.assistant_permission(key, title, options),
                Event::Exited { tail } => self.assistant_exited(&tail),
                other => self.assistant.transcript.on_event(other),
            }
        }
        while let Ok(request) = self.assistant.tools.1.try_recv() {
            self.assistant_receive(request);
        }
        self.assistant_decline_unanswered();
        // After Stop the waiting messages stay until the user sends one.
        if !self.assistant.busy
            && self.assistant.ready
            && !self.assistant.stopped
            && let Some(at) = self
                .assistant
                .transcript
                .items
                .iter()
                .position(|i| matches!(i, Item::Queued { .. }))
            && let Item::Queued { text, files } = self.assistant.transcript.items.remove(at)
        {
            self.assistant_prompt(text, files);
        }
    }

    /// A design was opened or replaced: questions about the old one are declined. Opening a
    /// file brings back that design's saved conversation; a new or example design starts empty.
    pub(crate) fn assistant_design_opened(&mut self, name: &str) {
        if matches!(name, "open" | "new_design" | "sample_design") {
            crate::browser_recovery::clear_browser_recovery_banner_on_design_change(self);
        }
        let waiting: Vec<u64> = self.assistant.waiting.iter().map(|w| w.id).collect();
        for id in waiting {
            self.assistant_answer(id, false, false);
        }
        if name == "open" {
            self.assistant_load();
        } else if !self.assistant.transcript.items.is_empty() {
            self.assistant.transcript.push(Item::Note {
                text: text::new_design_note(),
                error: false,
            });
        }
    }

    fn transcript_file(&self) -> Option<std::path::PathBuf> {
        pcbcraft_assistant::transcript_path(&self.user_config(), Some(self.path.as_str()))
    }

    /// Write this design's conversation outside the design file. Does nothing for a design
    /// without a path or an empty conversation.
    pub(crate) fn assistant_save(&mut self) {
        let Some(file) = self.transcript_file() else {
            return;
        };
        if self.assistant.transcript.items.is_empty() {
            return;
        }
        match pcbcraft_assistant::save_transcript(&self.assistant.transcript.items, &file) {
            Ok(n) if n != self.assistant.saved_items => {
                self.assistant.saved_items = n;
                self.message = text::transcript_saved(n);
            }
            Ok(_) => {}
            Err(e) => self.message = e,
        }
    }

    /// Replace the conversation with the one saved for the current design (empty when none).
    pub(crate) fn assistant_load(&mut self) {
        let items = self
            .transcript_file()
            .map(|f| pcbcraft_assistant::load_transcript(&f).0)
            .unwrap_or_default();
        self.assistant.saved_items = items.len();
        self.assistant.transcript.items = items;
    }

    /// Forget the conversation and its file; the design is untouched.
    pub(crate) fn assistant_forget(&mut self) {
        self.assistant.transcript.items.clear();
        self.assistant.saved_items = 0;
        if let Some(file) = self.transcript_file() {
            pcbcraft_assistant::clear_transcript(&file);
        }
    }

    /// Save the conversation as Markdown beside the design (or in the home folder when the
    /// design has no path yet) and say where it went.
    pub(crate) fn assistant_export(&mut self) {
        let name = self.project.name.clone();
        let now = pcbcraft_clock::unix_secs();
        let markdown =
            pcbcraft_assistant::export_markdown(&self.assistant.transcript.items, &name, now);
        let folder = std::path::Path::new(&self.path)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir);
        let target = folder.join(format!(
            "{}-assistant.md",
            name.replace(['/', '\\', ' '], "-")
        ));
        self.message = match std::fs::write(&target, markdown) {
            Ok(()) => text::exported(&target.display().to_string()),
            Err(e) => e.to_string(),
        };
    }

    /// Sign in to the running agent with one of the methods it offered.
    /// The program of the running agent, for the sign-in command it leaves out.
    pub(crate) fn assistant_agent_program(&self) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(entry) = agents::current(
            self.assistant.agent_detection.as_ref(),
            &self.assistant.agent_prefs,
            self.assistant.agent_pick.as_deref(),
        ) {
            return entry.argv.first().cloned().unwrap_or_default();
        }
        String::new()
    }

    pub(crate) fn assistant_authenticate(&mut self, method: &str) {
        if let Some(b) = self.assistant.backend.as_mut() {
            b.authenticate(method);
        }
    }

    #[cfg(test)]
    pub(crate) fn assistant_set_app_exe_for_tests(&mut self, path: std::path::PathBuf) {
        self.assistant.app_exe = path;
        self.assistant.tried = false;
        self.assistant.backend = None;
    }

    /// Runs one assistant tool synchronously through the same path as the live gate.
    #[cfg(test)]
    pub(crate) fn assistant_tool_call_for_tests(
        &mut self,
        name: &str,
        args: Value,
    ) -> Result<Value, String> {
        let (reply, answer) = channel();
        self.assistant_receive(ToolRequest {
            name: name.into(),
            args,
            reply,
        });
        answer.try_recv().map_err(|e| {
            if e == std::sync::mpsc::TryRecvError::Empty {
                format!(
                    "assistant tool {name} is waiting for approval; set assistant_mode to All or approve the card"
                )
            } else {
                format!("assistant tool {name} did not reply: {e}")
            }
        })
    }

    /// Undo the last message's changes with one `undo` (the Undo button of a finished message).
    pub(crate) fn assistant_undo(&mut self) {
        let _: Value = pcbcraft_mcp::call_tool(&self.session, "undo", &json!({}));
        for item in self.assistant.transcript.items.iter_mut().rev() {
            if let Item::UndoStep { undone, .. } = item {
                *undone = true;
                break;
            }
        }
        self.refresh();
    }
}
