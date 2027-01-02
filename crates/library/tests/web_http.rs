//! The web page's distributor route, played with recorded replies.
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, get, response};
use pcbcraft_library::web_http::{
    HttpDispatch, REQUEST_TIMEOUT_MSG, WEB_HOSTS, WebHttp, web_can_reach,
};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Started(Arc<Mutex<Vec<String>>>);

impl HttpDispatch for Started {
    fn start(&self, request: &HttpRequest) {
        if let Ok(mut started) = self.0.lock() {
            started.push(request.url.clone());
        }
    }
}

fn route(offline: bool) -> (WebHttp, Arc<Mutex<Vec<String>>>) {
    let started = Arc::new(Mutex::new(Vec::new()));
    let route = WebHttp::new(
        Box::new(Started(started.clone())),
        WEB_HOSTS,
        Arc::new(AtomicBool::new(offline)),
    );
    (route, started)
}

fn sent(started: &Mutex<Vec<String>>) -> usize {
    started.lock().map(|s| s.len()).unwrap_or(usize::MAX)
}

struct Silent;

impl HttpDispatch for Silent {
    fn start(&self, _: &HttpRequest) {}
}

fn timeout_err(route: &WebHttp, request: &HttpRequest) -> Result<(), String> {
    match route.call(request) {
        Err(HttpError::Failed(msg)) if msg == REQUEST_TIMEOUT_MSG => Ok(()),
        other => Err(format!("expected timeout, got {other:?}")),
    }
}

fn calls(made: &Mutex<usize>) -> usize {
    made.lock().map(|n| *n).unwrap_or(usize::MAX)
}

#[test]
fn a_request_with_no_reply_fails_after_the_limit() -> Result<(), String> {
    let limit = Duration::from_millis(200);
    let route = WebHttp::with_limits(
        Box::new(Silent),
        WEB_HOSTS,
        Arc::new(AtomicBool::new(false)),
        limit,
        Duration::from_secs(10),
    );
    let request = get("https://api.digikey.com/x");
    assert!(route.call(&request).is_err());
    assert_eq!(route.waiting(), 1);
    std::thread::sleep(limit + Duration::from_millis(30));
    timeout_err(&route, &request)?;
    assert_eq!(route.waiting(), 0);
    Ok(())
}

#[test]
fn a_later_search_sends_a_new_request() -> Result<(), String> {
    let limit = Duration::from_millis(30);
    let keep = Duration::from_millis(30);
    let made = Arc::new(Mutex::new(0usize));
    struct Count(Arc<Mutex<usize>>);
    impl HttpDispatch for Count {
        fn start(&self, _: &HttpRequest) {
            if let Ok(mut count) = self.0.lock() {
                *count += 1;
            }
        }
    }
    let route = WebHttp::with_limits(
        Box::new(Count(made.clone())),
        WEB_HOSTS,
        Arc::new(AtomicBool::new(false)),
        limit,
        keep,
    );
    let request = get("https://api.mouser.com/x");
    assert!(route.call(&request).is_err());
    assert_eq!(calls(&made), 1);
    std::thread::sleep(limit + Duration::from_millis(30));
    timeout_err(&route, &request)?;
    std::thread::sleep(keep + Duration::from_millis(30));
    assert!(route.call(&request).is_err());
    assert_eq!(calls(&made), 2);
    Ok(())
}

#[test]
fn a_request_is_sent_once_and_its_reply_is_read_later() {
    let (route, started) = route(false);
    let request = get("https://api.digikey.com/x");
    assert!(route.call(&request).is_err());
    assert!(route.call(&request).is_err());
    assert_eq!(sent(&started), 1);
    assert_eq!((route.waiting(), route.pending_served()), (1, 2));
    route.answer(&request, Ok(response(200, "{}")));
    assert_eq!(route.call(&request), Ok(response(200, "{}")));
    assert_eq!((route.waiting(), sent(&started)), (0, 1));
}

#[test]
fn a_refused_reply_is_not_asked_again_at_once() {
    let (route, started) = route(false);
    let request = get("https://api.mouser.com/x");
    assert!(route.call(&request).is_err());
    route.answer(&request, Ok(response(401, "no")));
    for _ in 0..3 {
        assert_eq!(route.call(&request).map(|r| r.status), Ok(401));
    }
    assert_eq!(sent(&started), 1);
}

#[test]
fn other_hosts_and_offline_send_nothing() {
    let (online, started) = route(false);
    for url in [
        "https://api.element14.com/x",
        "http://api.digikey.com/x",
        "https://api.digikey.com:8443/x",
        "https://user@api.digikey.com/x",
    ] {
        assert!(online.call(&get(url)).is_err(), "{url}");
    }
    assert_eq!((sent(&started), online.pending_served()), (0, 0));
    let (offline, started) = route(true);
    assert!(offline.call(&get("https://api.digikey.com/x")).is_err());
    assert_eq!(sent(&started), 0);
}

#[test]
fn the_page_policy_opens_only_connections_and_only_over_https_or_loopback() {
    let policy = include_str!("../../../apps/pcbcraft-web/content-security-policy.txt");
    let parts: Vec<&str> = policy.trim().split(';').map(str::trim).collect();
    // The bare `https:` covers the distributors, the hosts of the open and Celestial
    // libraries, and any server the person adds.
    assert_eq!(
        parts,
        [
            "default-src 'self'",
            "script-src 'self' 'wasm-unsafe-eval' blob:",
            "style-src 'self' 'unsafe-inline'",
            "img-src 'self' data: blob:",
            "font-src 'self'",
            "connect-src 'self' https: http://localhost:* http://127.0.0.1:*",
            "worker-src 'self' blob:",
            "object-src 'none'",
            "base-uri 'self'",
            "form-action 'self'",
            "frame-ancestors 'none'",
        ]
    );
}

#[test]
fn a_permitted_server_is_reached_only_under_its_address() {
    let (route, started) = route(false);
    route.permit("https://parts.example/app");
    route.permit("http://192.168.0.10");
    route.permit("http://localhost:8000");
    for url in [
        "https://parts.example/other",
        "https://parts.example.evil.example/app/x",
        "https://parts.example/app/../x",
        "https://evil.example/app/x",
        "http://192.168.0.10/api",
        "http://localhost:9000/api",
    ] {
        assert!(route.call(&get(url)).is_err(), "{url}");
    }
    assert_eq!(sent(&started), 0);
    assert!(route.call(&get("https://parts.example/app/api")).is_err());
    assert!(route.call(&get("http://localhost:8000/api")).is_err());
    assert_eq!(sent(&started), 2);
}

#[test]
fn the_page_reaches_servers_by_https_or_on_this_computer() {
    for good in [
        "https://parts.example",
        "https://192.168.0.10/inventree",
        "http://localhost:8080",
        "http://127.0.0.1/db",
    ] {
        assert!(web_can_reach(good), "{good}");
    }
    for bad in [
        "http://parts.example",
        "http://192.168.0.10",
        "http://localhost.evil.example",
        "https://user@parts.example",
        "https://",
    ] {
        assert!(!web_can_reach(bad), "{bad}");
    }
}
