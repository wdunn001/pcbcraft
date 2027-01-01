//! What the desktop app offers the assistant: a way to send HTTP requests and the system keychain.
//!
//! Context: `pcbcraft_ui_egui::Host` carries both into the window; the browser build passes
//! neither. Nothing here runs until the user presses Test or sends a message.
//! Rules: redirects are never followed (a redirect is an error, so a key cannot travel on);
//! replies are read up to [`MAX_REPLY`] bytes; error text never includes request headers.
//! Do not: log a request, a header or a key.

use pcbcraft_assistant::{HttpFn, HttpRequest, HttpResponse, KeptIn, Key, ModelKeyStore, Pixels};
use pcbcraft_ui_egui::Copied;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;
use ureq::http::{Method, Request};

/// Most bytes of a reply read.
const MAX_REPLY: u64 = 16 * 1024 * 1024;
/// The keychain service name.
const SERVICE: &str = "PCBCraft assistant";

/// The host the window gets.
pub fn host() -> pcbcraft_ui_egui::Host {
    pcbcraft_ui_egui::Host {
        http: Some(http()),
        transport: None,
        keys: Some(Arc::new(Keychain)),
        clipboard: Some(Arc::new(copied)),
    }
}

/// The files or the picture on the system's clipboard.
fn copied() -> Copied {
    let Ok(mut clipboard) = arboard::Clipboard::new() else {
        return Copied::default();
    };
    let files = clipboard.get().file_list().unwrap_or_default();
    let picture = if files.is_empty() {
        clipboard.get_image().ok().and_then(|picture| {
            Some(Pixels {
                width: picture.width.try_into().ok()?,
                height: picture.height.try_into().ok()?,
                rgba: picture.bytes.into_owned(),
            })
        })
    } else {
        None
    };
    Copied { files, picture }
}

fn http() -> HttpFn {
    let agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    Arc::new(move |request: &HttpRequest| send(&agent, request))
}

fn send(agent: &ureq::Agent, request: &HttpRequest) -> Result<HttpResponse, String> {
    let method = Method::from_bytes(request.method.as_bytes())
        .map_err(|_| "That HTTP method is not supported.".to_string())?;
    let mut builder = Request::builder().method(method).uri(&request.url);
    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }
    let empty: &[u8] = &[];
    let payload: &[u8] = request.body.as_deref().unwrap_or(empty);
    let http_request = builder.body(payload).map_err(|e| e.to_string())?;
    let timeout = Duration::from_secs(request.timeout_s.max(1));
    let response = agent
        .run(
            agent
                .configure_request(http_request)
                .timeout_global(Some(timeout))
                .build(),
        )
        .map_err(|e| transport_error(&e))?;
    let status = response.status().as_u16();
    if let Some(out) = &request.stream_out {
        let (_, mut body) = response.into_parts();
        let mut reader = body.with_config().limit(MAX_REPLY).reader().take(MAX_REPLY);
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    out.send(Ok(pcbcraft_assistant::HttpStreamPart::Chunk(
                        buf[..n].to_vec(),
                    )))
                    .map_err(|_| "The stream ended early.".to_string())?;
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        out.send(Ok(pcbcraft_assistant::HttpStreamPart::End { status }))
            .map_err(|_| "The stream ended early.".to_string())?;
        return Ok(HttpResponse::with_status(status, Vec::new()));
    }
    let mut headers = Vec::new();
    for name in ["content-type", "content-length", "mcp-session-id"] {
        if let Some(value) = response.headers().get(name).and_then(|v| v.to_str().ok()) {
            headers.push((name.to_string(), value.to_string()));
        }
    }
    let mut body = Vec::new();
    let (_, mut reply_body) = response.into_parts();
    reply_body
        .with_config()
        .limit(MAX_REPLY)
        .reader()
        .take(MAX_REPLY)
        .read_to_end(&mut body)
        .map_err(|e| e.to_string())?;
    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

/// A short sentence for a failure to reach the server.
fn transport_error(e: &ureq::Error) -> String {
    match e {
        ureq::Error::HostNotFound => "The address could not be found.".into(),
        ureq::Error::ConnectionFailed => "The server did not answer.".into(),
        ureq::Error::Io(_) | ureq::Error::Timeout(_) => "The connection broke or timed out.".into(),
        ureq::Error::StatusCode(code) => format!("The server answered {code}."),
        _ => "The request failed.".into(),
    }
}

/// The system keychain, one entry per connection.
struct Keychain;

impl Keychain {
    fn entry(id: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, id).map_err(|e| e.to_string())
    }
}

/// Contract: crates/assistant/src/provider.rs
impl ModelKeyStore for Keychain {
    fn get(&self, name: &str) -> Result<Option<Key>, String> {
        match Self::entry(name)?.get_password() {
            Ok(secret) => Ok(Some(Key::new(&secret))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, name: &str, key: &str) -> Result<(), String> {
        Self::entry(name)?
            .set_password(key)
            .map_err(|e| e.to_string())
    }

    fn clear(&self, name: &str) -> Result<(), String> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn kept_in(&self) -> KeptIn {
        KeptIn::SystemKeychain
    }
}
