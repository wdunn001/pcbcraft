//! What the desktop app offers the assistant: a way to send HTTP requests and the system keychain.
//!
//! Context: `pcbcraft_ui_egui::Host` carries both into the window; the browser build passes
//! neither. Nothing here runs until the user presses Test or sends a message.
//! Rules: redirects are never followed (a redirect is an error, so a key cannot travel on);
//! replies are read up to [`MAX_REPLY`] bytes; error text never includes request headers;
//! setting a request's cancel flag closes its connection, see [`Stoppable`].
//! Do not: log a request, a header or a key.

use pcbcraft_assistant::{
    HttpFn, HttpRequest, HttpResponse, KeptIn, Key, ModelKeyStore, Pixels, USER_CANCELLED,
};
use pcbcraft_ui_egui::Copied;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ureq::http::{Method, Request};
use ureq::unversioned::resolver::DefaultResolver;
// Named apart from the assistant's own `Transport`, which is a different trait.
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, DefaultConnector, NextTimeout,
    Transport as UreqTransport,
};

/// Most bytes of a reply read.
const MAX_REPLY: u64 = 16 * 1024 * 1024;
/// Longest wait for the server before looking at the stop flag again: short enough that Stop
/// feels immediate, long enough to cost nothing.
const STOP_POLL: Duration = Duration::from_millis(50);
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

fn config() -> ureq::config::Config {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
}

fn http() -> HttpFn {
    let shared: ureq::Agent = config().into();
    Arc::new(move |request: &HttpRequest| {
        let Some(stop) = &request.cancel else {
            return send(&shared, request);
        };
        // An agent of its own, so the stopped connection is never kept for another request.
        let connector = DefaultConnector::default().chain(StopConnector(stop.clone()));
        let agent = ureq::Agent::with_parts(config(), connector, DefaultResolver::default());
        let result = send(&agent, request);
        if request.user_cancelled() {
            return Err(USER_CANCELLED.into());
        }
        result
    })
}

/// Wraps each new connection in a [`Stoppable`] that watches this flag.
#[derive(Debug)]
struct StopConnector(Arc<AtomicBool>);

impl<In: UreqTransport> Connector<In> for StopConnector {
    type Out = Stoppable<In>;

    fn connect(
        &self,
        _details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        Ok(chained.map(|inner| Stoppable {
            inner,
            stop: self.0.clone(),
        }))
    }
}

/// A connection that fails soon after its flag is set, even while the server is silent.
///
/// # Rules
/// - The failure makes the HTTP client drop the connection, which closes the socket.
/// - A wait is cut into turns of [`STOP_POLL`]; the caller's own time limit still holds.
#[derive(Debug)]
struct Stoppable<In> {
    inner: In,
    stop: Arc<AtomicBool>,
}

impl<In> Stoppable<In> {
    fn check(&self) -> Result<(), ureq::Error> {
        if self.stop.load(Ordering::Relaxed) {
            // Not `Interrupted`: readers try again after that one.
            let why = std::io::Error::new(std::io::ErrorKind::ConnectionAborted, USER_CANCELLED);
            return Err(ureq::Error::Io(why));
        }
        Ok(())
    }
}

impl<In: UreqTransport> UreqTransport for Stoppable<In> {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.check()?;
        self.inner.transmit_output(amount, timeout)
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        let mut left: Duration = *timeout.after;
        loop {
            self.check()?;
            let turn = left.min(STOP_POLL);
            let result = self.inner.await_input(NextTimeout {
                after: turn.into(),
                ..timeout
            });
            match result {
                Err(ureq::Error::Timeout(_)) if left > turn => left -= turn,
                other => return other,
            }
        }
    }

    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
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

#[cfg(test)]
mod cancel_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::Duration;

    /// A server that accepts one connection, reads the request, and sends nothing back.
    fn silent_url() -> Result<(String, std::sync::mpsc::Receiver<TcpStream>), String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let url = format!(
            "http://{}/",
            listener.local_addr().map_err(|e| e.to_string())?
        );
        let (tx, rx) = channel();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 256];
                // Hand the stream to the test only after the client has sent its request,
                // so Stop is not pressed before ureq is blocked waiting for a reply.
                if stream.read(&mut buf).is_ok() {
                    let _ = tx.send(stream);
                }
            }
        });
        Ok((url, rx))
    }

    /// A request the server has received and not answered.
    struct Waiting {
        server: TcpStream,
        stop: Arc<AtomicBool>,
        reply: std::sync::mpsc::Receiver<Result<HttpResponse, String>>,
    }

    fn waiting() -> Result<Waiting, String> {
        let (url, server_conn) = silent_url()?;
        let stop = Arc::new(AtomicBool::new(false));
        let request = HttpRequest {
            method: "GET",
            url,
            headers: Vec::new(),
            body: None,
            timeout_s: 120,
            stream_out: None,
            cancel: Some(stop.clone()),
        };
        let http = http();
        let (tx, reply) = channel();
        thread::spawn(move || {
            let _ = tx.send(http(&request));
        });
        let server = server_conn
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "the client never sent a request".to_string())?;
        Ok(Waiting {
            server,
            stop,
            reply,
        })
    }

    /// Reads until the client closes the connection; an error when it stays open.
    fn expect_closed(mut server: TcpStream) -> Result<(), String> {
        use std::io::ErrorKind;
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(|e| e.to_string())?;
        let mut buf = [0u8; 256];
        loop {
            match server.read(&mut buf) {
                Ok(0) => return Ok(()),
                // The rest of the request.
                Ok(_) => {}
                Err(e) => {
                    return match e.kind() {
                        ErrorKind::ConnectionReset | ErrorKind::UnexpectedEof => Ok(()),
                        ErrorKind::TimedOut | ErrorKind::WouldBlock => {
                            Err("the connection stayed open after Stop".into())
                        }
                        _ => Err(e.to_string()),
                    };
                }
            }
        }
    }

    #[test]
    fn cancel_ends_a_request_whose_answer_is_half_sent() -> Result<(), String> {
        let mut waiting = waiting()?;
        waiting
            .server
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nhalf")
            .map_err(|e| e.to_string())?;
        waiting.stop.store(true, Ordering::Relaxed);
        let got = waiting
            .reply
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "the host did not return".to_string())?;
        assert_eq!(got, Err(USER_CANCELLED.to_string()));
        expect_closed(waiting.server)
    }

    #[test]
    fn an_answer_later_than_one_look_at_the_stop_flag_still_arrives() -> Result<(), String> {
        let mut waiting = waiting()?;
        // Nothing more comes from the client, so this read waits out several turns.
        waiting
            .server
            .set_read_timeout(Some(STOP_POLL * 4))
            .map_err(|e| e.to_string())?;
        let mut buf = [0u8; 256];
        while waiting.server.read(&mut buf).is_ok_and(|n| n > 0) {}
        waiting
            .server
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nlate")
            .map_err(|e| e.to_string())?;
        let got = waiting
            .reply
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "the host did not return".to_string())??;
        assert_eq!((got.status, got.body), (200, b"late".to_vec()));
        Ok(())
    }

    #[test]
    fn cancel_ends_a_silent_request_before_the_server_answers() -> Result<(), String> {
        let Waiting {
            server,
            stop,
            reply: rx,
        } = waiting()?;
        match rx.try_recv() {
            Ok(early) => {
                return Err(format!("the host returned before Stop: {early:?}"));
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err("the host dropped the result channel".into());
            }
        }
        stop.store(true, Ordering::Relaxed);
        let started = pcbcraft_clock::instant_now();
        let got = rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "the host did not return".to_string())?;
        assert_eq!(
            got.as_ref().err().map(|s| s.as_str()),
            Some(USER_CANCELLED),
            "got {got:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "took {:?}",
            started.elapsed()
        );
        expect_closed(server)
    }

    /// Fresh self-signed PEM for `127.0.0.1` (the private key never leaves a temp dir).
    fn localhost_tls_pem() -> Result<(Vec<u8>, Vec<u8>), String> {
        use std::process::Command;
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let cert = dir.path().join("cert.pem");
        let key = dir.path().join("key.pem");
        let ok = Command::new("openssl")
            .args([
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-keyout",
                key.to_str().ok_or("key path")?,
                "-out",
                cert.to_str().ok_or("cert path")?,
                "-days",
                "1",
                "-nodes",
                "-subj",
                "/CN=localhost",
                "-addext",
                "subjectAltName=DNS:localhost,IP:127.0.0.1",
            ])
            .status()
            .map_err(|e| format!("openssl is required for the TLS Stop test: {e}"))?;
        if !ok.success() {
            return Err("openssl could not create the TLS Stop test certificate.".into());
        }
        let cert_pem = std::fs::read(&cert).map_err(|e| e.to_string())?;
        let key_pem = std::fs::read(&key).map_err(|e| e.to_string())?;
        Ok((cert_pem, key_pem))
    }

    /// HTTPS server that accepts one TLS connection, reads the request, and sends nothing.
    fn silent_tls_url() -> Result<
        (
            String,
            std::sync::mpsc::Receiver<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>,
        ),
        String,
    > {
        use rustls::pki_types::{CertificateDer, PrivateKeyDer};
        use rustls::server::ServerConnection;
        use std::sync::Once;
        use ureq::tls::{Certificate, KeyKind, PrivateKey};

        static CRYPTO: Once = Once::new();
        CRYPTO.call_once(|| {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        });

        let (cert_pem, key_pem) = localhost_tls_pem()?;
        let cert = Certificate::from_pem(&cert_pem).map_err(|e| e.to_string())?;
        let key = PrivateKey::from_pem(&key_pem).map_err(|e| e.to_string())?;
        let chain = vec![CertificateDer::from(cert.der().to_vec())];
        let key_der = match key.kind() {
            KeyKind::Pkcs8 => PrivateKeyDer::Pkcs8(key.der().to_vec().into()),
            KeyKind::Sec1 => PrivateKeyDer::Sec1(key.der().to_vec().into()),
            KeyKind::Pkcs1 => PrivateKeyDer::Pkcs1(key.der().to_vec().into()),
        };
        let config = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(chain, key_der)
            .map_err(|e| e.to_string())?;
        let config = Arc::new(config);

        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let url = format!(
            "https://{}/",
            listener.local_addr().map_err(|e| e.to_string())?
        );
        let (tx, rx) = channel();
        thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                let Ok(mut conn) = ServerConnection::new(config.clone()) else {
                    return;
                };
                let mut tls = rustls::StreamOwned::new(conn, stream);
                let mut buf = [0u8; 256];
                if tls.read(&mut buf).is_ok() {
                    let _ = tx.send(tls);
                }
            }
        });
        Ok((url, rx))
    }

    fn tls_test_config() -> ureq::config::Config {
        let tls = ureq::tls::TlsConfig::builder()
            .disable_verification(true)
            .build();
        ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .tls_config(tls)
            .build()
    }

    /// Like [`http`] but skips certificate checks for the local test server only.
    fn http_tls_test() -> HttpFn {
        Arc::new(move |request: &HttpRequest| {
            let cfg = tls_test_config();
            let Some(stop) = &request.cancel else {
                let agent: ureq::Agent = cfg.into();
                return send(&agent, request);
            };
            let connector = DefaultConnector::default().chain(StopConnector(stop.clone()));
            let agent = ureq::Agent::with_parts(cfg, connector, DefaultResolver::default());
            let result = send(&agent, request);
            if request.user_cancelled() {
                return Err(USER_CANCELLED.into());
            }
            result
        })
    }

    struct WaitingTls {
        server: rustls::StreamOwned<rustls::ServerConnection, TcpStream>,
        stop: Arc<AtomicBool>,
        reply: std::sync::mpsc::Receiver<Result<HttpResponse, String>>,
    }

    fn waiting_tls() -> Result<WaitingTls, String> {
        let (url, server_conn) = silent_tls_url()?;
        let stop = Arc::new(AtomicBool::new(false));
        let request = HttpRequest {
            method: "GET",
            url,
            headers: Vec::new(),
            body: None,
            timeout_s: 120,
            stream_out: None,
            cancel: Some(stop.clone()),
        };
        let http = http_tls_test();
        let (tx, reply) = channel();
        thread::spawn(move || {
            let _ = tx.send(http(&request));
        });
        let server = server_conn
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "the TLS client never sent a request".to_string())?;
        Ok(WaitingTls {
            server,
            stop,
            reply,
        })
    }

    fn expect_tls_closed(
        mut server: rustls::StreamOwned<rustls::ServerConnection, TcpStream>,
    ) -> Result<(), String> {
        use std::io::ErrorKind;
        server
            .sock
            .set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(|e| e.to_string())?;
        let mut buf = [0u8; 256];
        loop {
            match server.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(_) => {}
                Err(e) => {
                    return match e.kind() {
                        ErrorKind::ConnectionReset | ErrorKind::UnexpectedEof => Ok(()),
                        ErrorKind::TimedOut | ErrorKind::WouldBlock => {
                            Err("the TLS connection stayed open after Stop".into())
                        }
                        _ => Err(e.to_string()),
                    };
                }
            }
        }
    }

    #[test]
    fn stop_on_tls_request_sets_cancel_and_returns_user_cancelled() -> Result<(), String> {
        let WaitingTls {
            server,
            stop,
            reply: rx,
        } = waiting_tls()?;
        match rx.try_recv() {
            Ok(early) => {
                return Err(format!("the host returned before Stop: {early:?}"));
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err("the host dropped the result channel".into());
            }
        }
        stop.store(true, Ordering::Relaxed);
        let got = rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "the host did not return".to_string())?;
        assert_eq!(
            got.as_ref().err().map(|s| s.as_str()),
            Some(USER_CANCELLED),
            "got {got:?}"
        );
        expect_tls_closed(server)
    }
}
