//! The browser's half of the distributor route: starts a `fetch` for each request
//! `WebHttp` hands over and reports the reply back to it.
//!
//! # Rules
//! - No cookies (credentials omitted) and no redirects, so a key cannot travel to another host.
//! - A reply over 4 MiB is refused.
//! - A POST with no content type is sent as a form, as the desktop client does.
//! - Each fetch aborts after [`REQUEST_LIMIT`] with the same message as the route.
//!
//! # Dependencies
//! - crates/library/src/web_http.rs
//! - apps/pcbcraft-web/content-security-policy.txt
//!
//! # Do not
//! - Log a request, a header or a body: they carry the key.
use pcbcraft_library::http_client::{HttpError, HttpRequest, HttpResponse};
use pcbcraft_library::web_http::{
    HttpDispatch, REQUEST_LIMIT, REQUEST_TIMEOUT_MSG, WEB_HOSTS, WebHttp,
};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock, Weak};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

const MAX_REPLY: usize = 4 * 1024 * 1024;

/// Starts browser fetches for one route.
///
/// Contract: crates/library/src/web_http.rs
struct Fetch {
    route: Arc<OnceLock<Weak<WebHttp>>>,
}

/// Contract: crates/library/src/web_http.rs
impl HttpDispatch for Fetch {
    fn start(&self, request: &HttpRequest) {
        let slot = self.route.clone();
        let request = request.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let reply = fetch(&request).await;
            if let Some(route) = slot.get().and_then(Weak::upgrade) {
                route.answer(&request, reply);
            }
        });
    }
}

/// The route the web app hands to the Library tab.
pub fn route(offline: Arc<AtomicBool>) -> Arc<WebHttp> {
    let slot = Arc::new(OnceLock::new());
    let route = Arc::new(WebHttp::new(
        Box::new(Fetch {
            route: slot.clone(),
        }),
        WEB_HOSTS,
        offline,
    ));
    let _ = slot.set(Arc::downgrade(&route));
    route
}

async fn fetch(request: &HttpRequest) -> Result<HttpResponse, HttpError> {
    let failed =
        |_: JsValue| HttpError::Failed("The request could not be sent from this page.".into());
    let window = web_sys::window()
        .ok_or_else(|| HttpError::Failed("The browser window is not available.".into()))?;
    let headers = web_sys::Headers::new().map_err(failed)?;
    for (name, value) in &request.headers {
        headers.set(name, value).map_err(failed)?;
    }
    if request.method == "POST" && !request.headers.contains_key("Content-Type") {
        headers
            .set("Content-Type", "application/x-www-form-urlencoded")
            .map_err(failed)?;
    }
    let init = web_sys::RequestInit::new();
    init.set_method(&request.method);
    init.set_mode(web_sys::RequestMode::Cors);
    init.set_credentials(web_sys::RequestCredentials::Omit);
    init.set_redirect(web_sys::RequestRedirect::Error);
    init.set_headers(&headers);
    if !request.body.is_empty() {
        init.set_body(&js_sys::Uint8Array::from(request.body.as_slice()));
    }
    let controller = web_sys::AbortController::new().map_err(failed)?;
    let signal = controller.signal();
    init.set_signal(Some(&signal));
    let abort_ms = REQUEST_LIMIT
        .as_millis()
        .try_into()
        .map_err(|_| HttpError::Failed("The wait limit is too large for this page.".into()))?;
    let on_abort = Closure::<dyn FnMut()>::new(move || controller.abort());
    let timer = window
        .set_timeout_with_callback_and_timeout_and_arguments_0(
            on_abort.as_ref().unchecked_ref(),
            abort_ms,
        )
        .map_err(failed)?;
    struct AbortTimer {
        window: web_sys::Window,
        timer: i32,
        _on_abort: Closure<dyn FnMut()>,
    }
    impl Drop for AbortTimer {
        fn drop(&mut self) {
            self.window.clear_timeout_with_handle(self.timer);
        }
    }
    let _timer = AbortTimer {
        window: window.clone(),
        timer,
        _on_abort: on_abort,
    };
    let reply = JsFuture::from(window.fetch_with_str_and_init(&request.url, &init))
        .await
        .map_err(|_| {
            if signal.aborted() {
                HttpError::Failed(REQUEST_TIMEOUT_MSG.into())
            } else if window.navigator().on_line() {
                HttpError::Failed("The browser could not read the answer.".into())
            } else {
                HttpError::Failed("The browser has no connection.".into())
            }
        })?;
    let response: web_sys::Response = reply.dyn_into().map_err(failed)?;
    let mut headers = std::collections::BTreeMap::new();
    if let Ok(Some(wait)) = response.headers().get("retry-after") {
        headers.insert("Retry-After".to_owned(), wait);
    }
    let body_err = |_: JsValue| {
        if signal.aborted() {
            HttpError::Failed(REQUEST_TIMEOUT_MSG.into())
        } else {
            HttpError::Failed("The request could not be sent from this page.".into())
        }
    };
    let buffer = response.array_buffer().map_err(body_err)?;
    let buffer = JsFuture::from(buffer).await.map_err(body_err)?;
    let body = js_sys::Uint8Array::new(&buffer).to_vec();
    if body.len() > MAX_REPLY {
        return Err(HttpError::Failed(
            "The reply is larger than the limit.".into(),
        ));
    }
    Ok(HttpResponse {
        status: response.status(),
        headers,
        body,
    })
}
