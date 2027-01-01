//! Stories for the Library dock in the web app (issue #894): one list with the connector
//! series and generators in it, Digi-Key and Mouser searched with the person's own key over
//! the page's route, and the other distributors named only on the Sources page. The page's
//! replies are the recordings next to the library crate's tests; no story reaches a host.
use super::super::*;
use super::support::*;
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore, keys};
use pcbcraft_library::http_client::{HttpRequest, response};
use pcbcraft_library::server_sources::ServerKind;
use pcbcraft_library::web_http::{HttpDispatch, WEB_HOSTS, WebHttp};
use pcbcraft_library::web_transport::{Dispatch, WebTransport};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex};

type Asked = Arc<Mutex<Vec<HttpRequest>>>;
type KeywordQueries = Arc<Mutex<Vec<String>>>;

/// Holds a Digi-Key keyword `start` on the worker until the story releases it.
struct KeywordHold {
    released: Mutex<bool>,
    cvar: Condvar,
}

impl KeywordHold {
    fn new(released: bool) -> Arc<Self> {
        Arc::new(Self {
            released: Mutex::new(released),
            cvar: Condvar::new(),
        })
    }

    fn release(&self) -> Result<(), String> {
        let mut guard = self.released.lock().map_err(|e| e.to_string())?;
        *guard = true;
        self.cvar.notify_all();
        Ok(())
    }

    fn wait_release(&self) -> Result<(), String> {
        let mut guard = self.released.lock().map_err(|e| e.to_string())?;
        while !*guard {
            guard = self.cvar.wait(guard).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

struct Page {
    asked: Asked,
    keywords: KeywordQueries,
    keyword_hold: Arc<KeywordHold>,
}

/// Contract: crates/library/src/web_http.rs
impl HttpDispatch for Page {
    fn start(&self, request: &HttpRequest) {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(request.clone());
        }
        if request.url.ends_with("/search/keyword") {
            record_keyword_query(&self.keywords, &request.body);
            let _ = self.keyword_hold.wait_release();
        }
    }
}

fn record_keyword_query(keywords: &KeywordQueries, body: &[u8]) {
    let Ok(text) = std::str::from_utf8(body) else {
        return;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let Some(query) = value.get("Keywords").and_then(serde_json::Value::as_str) else {
        return;
    };
    if let Ok(mut seen) = keywords.lock() {
        seen.push(query.to_owned());
    }
}

struct Silent;

/// Contract: crates/library/src/web_transport.rs
impl Dispatch for Silent {
    fn start(&self, _url: &str) {}
}

struct Web {
    ctx: egui::Context,
    app: App,
    route: Arc<WebHttp>,
    asked: Asked,
    keywords: KeywordQueries,
    sent: Vec<String>,
    /// What the recorded Mouser search answers.
    mouser: &'static str,
}

fn web(store: Arc<MemoryKeyStore>) -> Web {
    web_with_keyword_hold(store, KeywordHold::new(true))
}

fn web_with_keyword_hold(store: Arc<MemoryKeyStore>, keyword_hold: Arc<KeywordHold>) -> Web {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let offline = Arc::new(AtomicBool::new(false));
    let asked = Asked::default();
    let keywords = KeywordQueries::default();
    let route = Arc::new(WebHttp::new(
        Box::new(Page {
            asked: asked.clone(),
            keywords: keywords.clone(),
            keyword_hold: keyword_hold.clone(),
        }),
        WEB_HOSTS,
        offline.clone(),
    ));
    let library = Arc::new(WebTransport::new(
        Box::new(Silent),
        &["gitlab.com"],
        offline.clone(),
    ));
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_web_transport(library, offline)
        .with_distributors(route.clone(), store);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    Web {
        ctx,
        app,
        route,
        asked,
        keywords,
        sent: Vec::new(),
        mouser: include_str!("../../../library/tests/fixtures/sources/mouser_search.json"),
    }
}

impl Web {
    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            frame(&self.ctx, &mut self.app, vec![], egui::Modifiers::NONE);
        }
    }

    /// Play the browser until the dock shows `needle`: answer what the page was asked for.
    fn shows(&mut self, needle: &str) -> Result<bool, String> {
        let started = pcbcraft_clock::instant_now();
        loop {
            self.answer_pending()?;
            if paints_text_tall(&self.ctx, &mut self.app, needle)? {
                return Ok(true);
            }
            // The pacing of a source is counted in whole seconds, so this waits on the
            // clock and draws frames rather than counting them.
            if started.elapsed() > WORKER_ANSWER_LIMIT {
                return Ok(false);
            }
        }
    }

    fn type_search(&mut self, text: &str) -> Result<(), String> {
        type_into(
            &self.ctx,
            &mut self.app,
            "textinput:Keyword or part number",
            text,
        )?;
        self.frames(4);
        Ok(())
    }

    fn keyword_queries(&self) -> Result<Vec<String>, String> {
        self.keywords
            .lock()
            .map(|q| q.clone())
            .map_err(|e| e.to_string())
    }

    fn waits_for_keywords(&mut self, want: impl Fn(&[String]) -> bool) -> bool {
        let started = pcbcraft_clock::instant_now();
        loop {
            frame(&self.ctx, &mut self.app, vec![], egui::Modifiers::NONE);
            if self
                .keyword_queries()
                .ok()
                .is_some_and(|q| want(q.as_slice()))
            {
                return true;
            }
            if started.elapsed() > WORKER_ANSWER_LIMIT {
                return false;
            }
        }
    }

    fn reply(&mut self, request: &HttpRequest) -> Result<(), String> {
        let body = if request.url.ends_with("/oauth2/token") {
            include_str!("../../../library/tests/fixtures/sources/digikey_token.json")
        } else if request.url.ends_with("/search/keyword") {
            include_str!("../../../library/tests/fixtures/sources/digikey_search.json")
        } else if request.url.ends_with("/v1/categories.json") {
            include_str!("../../../library/tests/fixtures/parts_library/categories.json")
        } else if request.url.contains("/v1/parts/category/") {
            include_str!("../../../library/tests/fixtures/parts_library/category_1.json")
        } else if request.url.contains("/api/part/?") {
            include_str!("../../../library/tests/fixtures/sources/inventree_search.json")
        } else if request.url.starts_with("https://parts.example/") {
            r#"[{"id":7,"name":"Module","manufacturer_product_number":"ESP32-WROOM-32E"}]"#
        } else if request.url.starts_with("https://api.mouser.com/") {
            self.mouser
        } else {
            return Err(format!("not recorded: {}", request.url));
        };
        self.sent.push(request.url.clone());
        self.route.answer(request, Ok(response(200, body)));
        Ok(())
    }

    /// Answer the pending browser requests that match `pick`.
    fn answer_matching(&mut self, pick: impl Fn(&HttpRequest) -> bool) -> Result<(), String> {
        let asked: Vec<HttpRequest> = self
            .asked
            .lock()
            .map(|mut a| std::mem::take(&mut *a))
            .map_err(|e| e.to_string())?;
        let mut keep = Vec::new();
        for request in asked {
            if pick(&request) {
                self.reply(&request)?;
            } else {
                keep.push(request);
            }
        }
        let mut slot = self.asked.lock().map_err(|e| e.to_string())?;
        slot.extend(keep);
        Ok(())
    }

    /// Play back every request the page was asked for so far, like the browser would.
    fn answer_pending(&mut self) -> Result<(), String> {
        self.answer_matching(|_| true)
    }

    fn push_search_char(&mut self, ch: char) -> Result<(), String> {
        self.app.part_search.push(ch);
        frame(&self.ctx, &mut self.app, vec![], egui::Modifiers::NONE);
        Ok(())
    }
}

fn stored(pairs: &[(&str, &str)]) -> Result<Arc<MemoryKeyStore>, String> {
    let store = Arc::new(MemoryKeyStore::default());
    for (key, value) in pairs {
        store.set(key, value).map_err(|e| e.to_string())?;
    }
    Ok(store)
}

#[test]
fn a_newcomer_on_the_web_reads_no_wall_of_lines_and_finds_a_series_among_parts()
-> Result<(), String> {
    let mut web = web(Arc::default());
    web.frames(4);
    for gone in [
        "is not available",
        "desktop app",
        "allow list",
        "Samtec connector series",
        "Digi-Key key",
        "Mouser key",
        "Make a resistor or capacitor",
        "Series from the built-in catalog",
        "element14",
        "LCSC",
        "JLCPCB",
    ] {
        assert!(
            !paints_text_tall(&web.ctx, &mut web.app, gone)?,
            "the dock does not say {gone:?}"
        );
    }
    for card in ["Add distributor key", "TSW series", "Resistor generator"] {
        assert!(
            paints_text_tall(&web.ctx, &mut web.app, card)?,
            "the dock lists {card}"
        );
    }
    web.type_search("tsw")?;
    assert!(web.shows("TSW series")?, "found by the search");
    for other in ["SSW series", "Resistor generator"] {
        assert!(
            !paints_text_tall(&web.ctx, &mut web.app, other)?,
            "the search filters {other} like any part"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_opens_the_digikey_key_card_when_wanted() -> Result<(), String> {
    let mut web = web(Arc::default());
    web.app.open_library_sources();
    web.frames(8);
    let steps = "Create a free developer account";
    assert!(
        !paints_text_tall(&web.ctx, &mut web.app, steps)?,
        "in the web app the card starts closed"
    );
    let _tall = TallScope::enter();
    let at = painted_text_at(&web.ctx, &mut web.app, "Digi-Key key")?.ok_or("no Digi-Key card")?;
    tap_at(&web.ctx, &mut web.app, at + egui::vec2(2.0, 2.0))?;
    web.frames(8);
    assert!(
        paints_text_tall(&web.ctx, &mut web.app, steps)?,
        "a click on the title opens the card"
    );
    Ok(())
}

#[test]
fn a_newcomer_never_sees_a_wait_note_from_a_stale_answer() -> Result<(), String> {
    const PREFIX: &str = "RC";
    const FINISHED: &str = "RC0603FR";
    let keyword_hold = KeywordHold::new(false);
    let mut web = web_with_keyword_hold(
        stored(&[
            (keys::DIGIKEY_CLIENT_ID, "fake-id"),
            (keys::DIGIKEY_CLIENT_SECRET, "fake-secret"),
        ])?,
        keyword_hold.clone(),
    );
    web.frames(4);
    for ch in PREFIX.chars() {
        web.push_search_char(ch)?;
    }
    let asked = web.asked.clone();
    assert!(
        waits_until(&web.ctx, &mut web.app, |_| {
            asked
                .lock()
                .ok()
                .is_some_and(|pending| pending.iter().any(|r| r.url.ends_with("/oauth2/token")))
        }),
        "Digi-Key signs in before it searches"
    );
    web.answer_matching(|r| r.url.ends_with("/oauth2/token"))?;
    assert!(
        web.waits_for_keywords(|q| q.iter().any(|s| s == PREFIX)),
        "the prefix keyword search is held on the worker until the story lets it go"
    );
    const SUFFIX: &str = "0603FR";
    let suffix_len = SUFFIX.chars().count();
    for (i, ch) in SUFFIX.chars().enumerate() {
        web.push_search_char(ch)?;
        if i == 0 {
            web.answer_matching(|r| r.url.ends_with("/search/keyword"))?;
            keyword_hold.release()?;
            web.frames(4);
            assert!(
                !paints_text_tall(&web.ctx, &mut web.app, "Waiting for the reply.")?,
                "a stale partial answer does not leave the dock on a wait note"
            );
        }
        if i + 1 < suffix_len {
            assert!(
                web.waits_for_keywords(|q| q == [PREFIX]),
                "no keyword search goes out for a half-typed part number"
            );
        }
    }
    assert!(
        web.waits_for_keywords(|q| q == [PREFIX, FINISHED]),
        "only the prefix and the finished part number were searched"
    );
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_searches_digikey_and_mouser_with_their_own_keys() -> Result<(), String> {
    let mut web = web(stored(&[
        (keys::DIGIKEY_CLIENT_ID, "fake-id"),
        (keys::DIGIKEY_CLIENT_SECRET, "fake-secret"),
        (keys::MOUSER_API_KEY, "fake-key"),
    ])?);
    web.type_search("CRCW060310K0FKEA")?;
    assert!(
        web.shows("Digi-Key answer from")?,
        "Digi-Key answers: {} {:?}",
        web.app.distributors_state(),
        web.sent
    );
    assert!(web.shows("Mouser answer from")?, "Mouser answers");
    for host in WEB_HOSTS {
        assert!(web.sent.iter().any(|url| url.contains(host)), "{host}");
    }
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_sees_every_mouser_answer_and_no_card_left_loading() -> Result<(), String> {
    let mut web = web(stored(&[(keys::MOUSER_API_KEY, "fake-key")])?);
    web.mouser = include_str!("../../../library/tests/fixtures/sources/mouser_search_several.json");
    web.type_search("CRCW0603")?;
    assert!(web.shows("Mouser answer from")?, "Mouser answers");
    web.frames(4);
    for mpn in ["CRCW060310K0FKEA", "CRCW060310K0FKEB", "CRCW060310K0JNEA"] {
        assert!(
            painted_text_at(&web.ctx, &mut web.app, mpn)?.is_some(),
            "the list has a card for {mpn}"
        );
    }
    let causes = format!("{:?}", web.ctx.repaint_causes());
    assert!(
        !causes.contains("spinner"),
        "no card still shows a loading spinner: {causes}"
    );
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_tests_a_digikey_key_and_reads_connected() -> Result<(), String> {
    let mut web = web(stored(&[
        (keys::DIGIKEY_CLIENT_ID, "fake-id"),
        (keys::DIGIKEY_CLIENT_SECRET, "fake-secret"),
    ])?);
    web.app.open_library_sources();
    web.frames(8);
    // With a key stored the card waits for a click.
    {
        let _tall = TallScope::enter();
        let at =
            painted_text_at(&web.ctx, &mut web.app, "Digi-Key key")?.ok_or("no Digi-Key card")?;
        tap_at(&web.ctx, &mut web.app, at + egui::vec2(2.0, 2.0))?;
    }
    web.frames(8);
    tap_named_holding(
        &web.ctx,
        &mut web.app,
        "Button Test key",
        egui::Modifiers::NONE,
    )?;
    assert!(
        web.shows("Connected. Digi-Key accepted the key.")?,
        "{:?}",
        web.sent
    );
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_reads_on_the_sources_page_which_suppliers_are_not_usable_yet()
-> Result<(), String> {
    let mut web = web(Arc::default());
    web.app.change_tab(Tab::Library);
    web.app.open_library_sources();
    web.frames(4);
    for name in ["element14", "LCSC", "JLCPCB"] {
        assert!(
            paints_text_tall(
                &web.ctx,
                &mut web.app,
                &format!("{name} cannot be used in the web app yet.")
            )?,
            "{name} has its own card"
        );
    }
    for name in ["Digi-Key", "Mouser"] {
        assert!(
            !paints_text_tall(
                &web.ctx,
                &mut web.app,
                &format!("{name} cannot be used in the web app yet.")
            )?,
            "{name} works here"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_searches_their_own_partdb_server() -> Result<(), String> {
    let mut web = web(stored(&[
        ("partdb.url", "https://parts.example"),
        ("partdb.token", "fake-token"),
    ])?);
    web.type_search("ESP32-WROOM")?;
    assert!(
        web.shows("Part-DB answer from")?,
        "Part-DB answers: {} {:?}",
        web.app.distributors_state(),
        web.sent
    );
    assert!(
        web.sent
            .iter()
            .all(|url| url.starts_with("https://parts.example/")),
        "{:?}",
        web.sent
    );
    web.app.change_tab(Tab::Library);
    web.app.open_library_sources();
    web.frames(8);
    {
        let _tall = TallScope::enter();
        let at =
            painted_text_at(&web.ctx, &mut web.app, "Part-DB key")?.ok_or("no Part-DB card")?;
        tap_at(&web.ctx, &mut web.app, at + egui::vec2(2.0, 2.0))?;
    }
    web.frames(8);
    assert!(
        paints_text_tall(&web.ctx, &mut web.app, "cross-origin requests")?,
        "the card says what the server must allow"
    );
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_searches_their_parts_database_server() -> Result<(), String> {
    let mut web = web(stored(&[
        (
            ServerKind::PartsLibrary.address_key(),
            "https://parts.example/v1",
        ),
        (ServerKind::PartsLibrary.token_key(), "fake-token"),
    ])?);
    web.type_search("esp32")?;
    assert!(
        web.shows("Parts database answer from")?,
        "the dock names the source: {} {:?}",
        web.app.distributors_state(),
        web.sent
    );
    assert!(
        web.shows("ESP32-C3-MINI-1")?,
        "the search lists the fixture part"
    );
    assert!(
        web.sent
            .iter()
            .all(|url| url.starts_with("https://parts.example/v1/")),
        "{:?}",
        web.sent
    );
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_searches_their_own_inventree_server() -> Result<(), String> {
    let mut web = web(stored(&[
        ("inventree.url", "https://parts.example"),
        ("inventree.token", "fake-token"),
    ])?);
    web.type_search("10k")?;
    assert!(
        web.shows("InvenTree answer from")?,
        "InvenTree answers: {} {:?}",
        web.app.distributors_state(),
        web.sent
    );
    assert!(
        web.sent
            .iter()
            .all(|url| url.starts_with("https://parts.example/")),
        "{:?}",
        web.sent
    );
    assert!(
        web.shows("R 10k")?,
        "the list shows the part from the fixture"
    );
    Ok(())
}

#[test]
fn every_distributor_host_is_a_documented_host() {
    for host in WEB_HOSTS {
        assert!(
            pcbcraft_library::source_hosts::DOCUMENTED_HOSTS.contains(host),
            "{host}"
        );
    }
}
