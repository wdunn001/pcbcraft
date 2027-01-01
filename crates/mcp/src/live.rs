//! The open window's channel for outside agents: a loopback listener, the owner-only file that
//! tells `pcbcraft-cli mcp` where it is, and the client side that finds it.
//!
//! Context: adapted from SolidCraft (MIT OR Apache-2.0), commit ca999a7d,
//! `crates/control/src/auth.rs` and `apps/solidcraft/src/control_server.rs`. PCBCraft keeps the
//! port and the token in one file per window and checks a window by asking it, not by process id.
//!
//! # Rules
//! - Loopback only. Every request carries the token made for this launch.
//! - The file is written after the listener runs and removed when [`LiveServer`] is dropped.
//! - Tools in [`WINDOW_TOOLS`] change what the window shows, so the window answers them, as it
//!   does `screenshot` with view `window`.
//!
//! # Dependencies
//! - crates/mcp/src/gated_bridge.rs (`same_secret`, `strip_token`)
//! - crates/mcp/src/document_hub.rs (`DocumentHub`)
//! - crates/mcp/src/lib.rs (`handle_rpc`, `forward`)
//!
//! # Do not
//! - Log or print the token, or put it in an error.
use crate::gated_bridge::{UNAUTHORIZED, same_secret, strip_token};
use crate::{
    DocumentHub, SharedSession, ToolSet, error_result, forward, forward_within, handle_rpc,
};
use crate::{read_message, repeated_key_reply, rpc_error, serve_with};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Tools the window itself answers, because they replace or name the design it shows.
pub const WINDOW_TOOLS: [&str; 4] = ["open", "save", "new_design", "sample_design"];

/// How long a call waits for the window to take it up. After that it is withdrawn.
const WINDOW_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the window may work on a call it took up.
const WORK_TIMEOUT: Duration = Duration::from_secs(120);
/// How long a window may take to say it is there; it answers without waiting for a frame.
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a new connection may take to send its request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
/// Connections served at once; one more is closed without an answer.
const MAX_CONNECTIONS: usize = 16;
/// Larger than any connection file this app writes.
const MAX_FILE_BYTES: u64 = 4096;

/// Said when a window was in use and is gone, so an agent never edits a hidden copy instead.
const WINDOW_GONE: &str = "The PCBCraft window this session was editing is closed, or its Let AI agents connect setting is off. Nothing was run. Open PCBCraft and turn the setting on, then call the tool again.";

/// Why the window's channel did not start.
#[derive(Debug, thiserror::Error)]
pub enum LiveError {
    /// The system gave no random bytes for a token.
    #[error("no random token is available: {0}")]
    Token(String),
    /// The listener or the connection file could not be made.
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// A call the window answers itself.
///
/// # Rules
/// - The window runs it only when [`WindowCall::begin`] says so. A call the agent was told failed
///   is withdrawn, so it cannot run later on top of newer edits.
#[derive(Debug)]
pub struct WindowCall {
    /// The tool's name.
    pub name: String,
    /// Its arguments, already checked against its schema.
    pub args: Value,
    /// Where the result goes.
    pub reply: Sender<Value>,
    settled: Arc<AtomicBool>,
}

impl WindowCall {
    /// Take the call up. False when it was withdrawn; then it must not run.
    pub fn begin(&self) -> bool {
        !self.settled.swap(true, Ordering::SeqCst)
    }
}

/// A running channel into the open window. Dropping it closes the channel and removes its file.
pub struct LiveServer {
    address: SocketAddr,
    token: String,
    file: PathBuf,
    hub: DocumentHub,
    stop: Arc<AtomicBool>,
}

impl std::fmt::Debug for LiveServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveServer")
            .field("address", &self.address)
            .field("token", &"redacted")
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

/// What the listener's threads share.
struct Channel {
    hub: DocumentHub,
    token: String,
    window: Sender<WindowCall>,
    wake: Box<dyn Fn() + Send + Sync>,
    stop: Arc<AtomicBool>,
    open: AtomicUsize,
    patience: Duration,
}

impl LiveServer {
    /// Open the channel for the design in `session` and write its connection file in `folder`.
    ///
    /// # Rules
    /// - `window` receives the calls the window answers itself; `wake` runs after a call reaches
    ///   the window or edits the design, so the window can draw it.
    /// - Files left by a window that crashed are removed, off the calling thread.
    ///
    /// # Do not
    /// - Call it before the person turned on "Let AI agents connect".
    pub fn start(
        folder: &Path,
        session: SharedSession,
        window: Sender<WindowCall>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, LiveError> {
        let token = crate::http::new_token().map_err(LiveError::Token)?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let hub = DocumentHub::around(session);
        let stop = Arc::new(AtomicBool::new(false));
        let channel = Arc::new(Channel {
            hub: hub.clone(),
            token: token.clone(),
            window,
            wake: Box::new(wake),
            stop: stop.clone(),
            open: AtomicUsize::new(0),
            patience: WINDOW_TIMEOUT,
        });
        std::thread::Builder::new()
            .name("pcbcraft-agents".into())
            .spawn(move || accept(&listener, &channel))?;
        let server = Self {
            address,
            file: folder.join(format!("{}.json", address.port())),
            token,
            hub,
            stop,
        };
        // The file goes last: a client finds the window by it, so the listener must be running.
        write_private(&server.file, &server.connection().to_string())?;
        let folder = folder.to_owned();
        std::thread::Builder::new()
            .name("pcbcraft-agent-files".into())
            .spawn(move || remove_dead_files(&folder))?;
        Ok(server)
    }

    /// The port the channel listens on.
    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// Tell agents which file the window's design is saved in (empty for none), and the revision
    /// that file holds.
    pub fn set_saved(&self, path: &str, revision: Option<u64>) {
        self.hub.name_active(path, revision);
    }

    fn connection(&self) -> Value {
        json!({
            "address": self.address.to_string(),
            "token": self.token,
            "pid": std::process::id(),
            "version": env!("CARGO_PKG_VERSION"),
        })
    }
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Another window may have taken the same port number since; its file stays.
        if read_endpoint(&self.file).is_some_and(|e| same_secret(&e.token, &self.token)) {
            let _ = std::fs::remove_file(&self.file);
        }
        // Wakes the thread waiting for a connection, so it sees `stop` and ends.
        let _ = TcpStream::connect_timeout(&self.address, REQUEST_TIMEOUT);
    }
}

fn accept(listener: &TcpListener, channel: &Arc<Channel>) {
    for stream in listener.incoming() {
        if channel.stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else { continue };
        if channel.open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            channel.open.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let serving = channel.clone();
        let started = std::thread::Builder::new()
            .name("pcbcraft-agent-call".into())
            .spawn(move || {
                let _ = answer_one(&stream, &serving);
                serving.open.fetch_sub(1, Ordering::SeqCst);
            });
        if started.is_err() {
            channel.open.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Read one request from a connection, answer it and close.
fn answer_one(mut stream: &TcpStream, channel: &Channel) -> Result<(), String> {
    stream
        .set_read_timeout(Some(REQUEST_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let Some(line) = read_message(&mut BufReader::new(stream))? else {
        return Ok(());
    };
    let reply = match serde_json::from_str::<Value>(&line) {
        Ok(request) => channel.handle(&line, request),
        Err(_) => Some(rpc_error(Value::Null, -32700, "parse error")),
    };
    if let Some(reply) = reply {
        let mut text = reply.to_string();
        text.push('\n');
        stream
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Channel {
    /// Answer `request`, which was parsed from `line`.
    fn handle(&self, line: &str, request: Value) -> Option<Value> {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let (token, request) = strip_token(request);
        if !token.is_some_and(|t| same_secret(&t, &self.token)) {
            return Some(rpc_error(id, UNAUTHORIZED, "unauthorized"));
        }
        // Turned off between the connection and the request: nothing may run any more.
        if self.stop.load(Ordering::SeqCst) {
            return Some(rpc_error(id, -32603, "the window stopped accepting agents"));
        }
        if let Some(refused) = repeated_key_reply(line, &request) {
            return Some(refused);
        }
        let call = request.get("method").and_then(Value::as_str) == Some("tools/call");
        let name = request.pointer("/params/name").and_then(Value::as_str);
        let args = request.pointer("/params/arguments");
        let reply = match name {
            Some(name) if call && for_window(name, args) => {
                let args = args.cloned().unwrap_or_else(|| json!({}));
                let result = self.ask_window(name, args);
                Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
            }
            _ => handle_rpc(&self.hub, request, None, None),
        };
        if call {
            (self.wake)();
        }
        reply
    }

    fn ask_window(&self, name: &str, args: Value) -> Value {
        if let Err(e) = crate::check_args(name, &args) {
            return error_result(e);
        }
        let (reply, answer) = std::sync::mpsc::channel();
        let settled = Arc::new(AtomicBool::new(false));
        let sent = self.window.send(WindowCall {
            name: name.into(),
            args,
            reply,
            settled: settled.clone(),
        });
        if sent.is_err() {
            return error_result("the PCBCraft window is closing".into());
        }
        (self.wake)();
        if let Ok(result) = answer.recv_timeout(self.patience) {
            return result;
        }
        if !settled.swap(true, Ordering::SeqCst) {
            return error_result(
                "the PCBCraft window is busy and did not take the call up; nothing was run".into(),
            );
        }
        answer.recv_timeout(WORK_TIMEOUT).unwrap_or_else(|_| {
            error_result("the PCBCraft window took the call up but did not finish in time, so inspect the design before sending it again".into())
        })
    }
}

/// Whether the window answers this call itself: [`WINDOW_TOOLS`], and a picture of the window.
fn for_window(name: &str, args: Option<&Value>) -> bool {
    let view = args.and_then(|a| a.get("view")).and_then(Value::as_str);
    WINDOW_TOOLS.contains(&name) || (name == "screenshot" && view == Some("window"))
}

/// Where a window listens and the token it wants.
struct Endpoint {
    address: String,
    token: String,
}

impl Endpoint {
    /// Whether the window at this address runs and knows this token.
    fn answers(&self) -> bool {
        let ping = json!({"jsonrpc":"2.0","id":0,"method":"ping"});
        forward_within(&self.address, &ping, Some(&self.token), PROBE_TIMEOUT)
            .is_ok_and(|r| r.get("result").is_some())
    }

    /// Whether nothing at all listens at this address any more.
    fn is_dead(&self) -> bool {
        let address = self.address.parse::<SocketAddr>().ok();
        address
            .filter(|a| a.ip().is_loopback())
            .is_none_or(|a| TcpStream::connect_timeout(&a, PROBE_TIMEOUT).is_err())
    }
}

fn read_endpoint(path: &Path) -> Option<Endpoint> {
    use std::io::Read as _;
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let word = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    Some(Endpoint {
        address: word("address")?,
        token: word("token").filter(|t| !t.is_empty())?,
    })
}

/// The connection files in `folder`, the window started last first.
fn connection_files(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "json"))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    found.sort();
    found.into_iter().rev().map(|(_, path)| path).collect()
}

fn find_window(folder: &Path) -> Option<Endpoint> {
    connection_files(folder)
        .iter()
        .filter_map(|path| read_endpoint(path))
        .find(Endpoint::answers)
}

/// Remove the files of windows that ended without removing their own.
fn remove_dead_files(folder: &Path) {
    for path in connection_files(folder) {
        if read_endpoint(&path).is_some_and(|e| e.is_dead()) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Write `text` to a new file only this user can read, in a folder only this user can open.
///
/// # Rules
/// - The permissions are set as the file is made, before the token goes in.
/// - On Windows the folder is in the user's own application data, which other users cannot read.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    // A new file, never written through a link left in its place.
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)?.write_all(text.as_bytes())
}

/// The way from `pcbcraft-cli mcp` to the open window, found again when the window restarts.
///
/// # Rules
/// - With a window open, every call goes to it.
/// - With none, calls run on a private design. Once that design has work in it, or a window has
///   been used, the session never changes sides by itself.
#[derive(Debug)]
pub struct WindowLink {
    folder: PathBuf,
    state: Mutex<LinkState>,
}

#[derive(Default)]
struct LinkState {
    window: Option<Endpoint>,
    used_window: bool,
}

impl std::fmt::Debug for LinkState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkState")
            .field("window", &self.window.as_ref().map(|w| &w.address))
            .field("used_window", &self.used_window)
            .finish()
    }
}

/// Where one call goes.
enum Side {
    Window(String, String),
    Private,
    Gone,
}

impl WindowLink {
    /// A link that looks for connection files in `folder`.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            state: Mutex::default(),
        }
    }

    fn side(&self, hub: &DocumentHub) -> Side {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.used_window && hub.has_work() {
            return Side::Private;
        }
        if !state.window.as_ref().is_some_and(Endpoint::answers) {
            state.window = find_window(&self.folder);
        }
        match &state.window {
            Some(w) => {
                let side = Side::Window(w.address.clone(), w.token.clone());
                state.used_window = true;
                side
            }
            None if state.used_window => Side::Gone,
            None => Side::Private,
        }
    }

    /// Answer one request, in the open window when there is one.
    fn handle(&self, hub: &DocumentHub, request: Value) -> Option<Value> {
        let method = request.get("method").and_then(Value::as_str);
        let id = request.get("id").cloned();
        match (method, id) {
            (Some(method @ ("tools/call" | "resources/read")), Some(id)) => match self.side(hub) {
                Side::Private => handle_rpc(hub, request, None, None),
                Side::Window(address, token) => {
                    Some(forward(&address, &request, Some(&token)).unwrap_or_else(|e| {
                        failed(method, id, format!("The PCBCraft window did not finish the call ({e}). It may have run, so inspect the design before sending it again."))
                    }))
                }
                Side::Gone => Some(failed(method, id, WINDOW_GONE.into())),
            },
            (Some("initialize"), _) => {
                let mut reply = handle_rpc(hub, request, None, None)?;
                let note = match self.side(hub) {
                    Side::Window(..) => " Connected to the open PCBCraft window: the person sees every change and can undo it.",
                    Side::Gone => " The PCBCraft window this session was editing is closed or no longer accepts agents, so calls are refused until it is back.",
                    Side::Private => " No PCBCraft window accepts agents now, so edits go to a private design nobody sees. If the person wants to watch, ask them to open PCBCraft and turn on Let AI agents connect in Preferences, Assistant, before you edit.",
                };
                if let Some(Value::String(text)) = reply.pointer_mut("/result/instructions") {
                    text.push_str(note);
                }
                Some(reply)
            }
            _ => handle_rpc(hub, request, None, None),
        }
    }
}

/// A finished tool call as the reply a client reads: the value, or the refusal.
pub fn tool_reply(result: Result<Value, String>) -> Value {
    result.map_or_else(error_result, crate::text_result)
}

fn failed(method: &str, id: Value, message: String) -> Value {
    if method == "tools/call" {
        json!({"jsonrpc":"2.0","id":id,"result":error_result(message)})
    } else {
        rpc_error(id, -32603, &message)
    }
}

/// Run the stdio server, editing the open window when it accepts agents.
///
/// # Dependencies
/// - crates/mcp/src/lib.rs (`serve_with`)
pub fn serve_window(
    reader: &mut impl BufRead,
    writer: &mut impl Write,
    hub: &DocumentHub,
    link: &WindowLink,
    tools: ToolSet,
) -> Result<(), String> {
    serve_with(reader, writer, |request| {
        tools.answer(request, |request| link.handle(hub, request))
    })
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
