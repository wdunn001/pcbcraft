//! The web page's distributor route, played with recorded replies.
use pcbcraft_library::http_client::{HttpClient, HttpRequest, get, response};
use pcbcraft_library::web_http::{HttpDispatch, WEB_HOSTS, WebHttp};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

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
fn the_page_policy_lets_every_web_host_be_called() {
    let policy = include_str!("../../../apps/pcbcraft-web/content-security-policy.txt");
    let connect = policy
        .split(';')
        .map(str::trim)
        .find(|part| part.starts_with("connect-src "))
        .unwrap_or_default();
    let allowed: Vec<&str> = connect.split_whitespace().collect();
    for host in WEB_HOSTS.iter().chain(["gitlab.com"].iter()) {
        let origin = format!("https://{host}");
        assert!(allowed.contains(&origin.as_str()), "{origin} in {connect}");
    }
}
