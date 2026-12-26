//! Stories for the Library dock in the web app (issue #894): one list with the connector
//! series and generators in it, Digi-Key and Mouser searched with the person's own key over
//! the page's route, and the other distributors named only on the Sources page. The page's
//! replies are the recordings next to the library crate's tests; no story reaches a host.
use super::super::*;
use super::support::*;
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore, keys};
use pcbcraft_library::http_client::{HttpRequest, response};
use pcbcraft_library::web_http::{HttpDispatch, WEB_HOSTS, WebHttp};
use pcbcraft_library::web_transport::{Dispatch, WebTransport};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

type Asked = Arc<Mutex<Vec<HttpRequest>>>;

struct Page(Asked);

/// Contract: crates/library/src/web_http.rs
impl HttpDispatch for Page {
    fn start(&self, request: &HttpRequest) {
        if let Ok(mut asked) = self.0.lock() {
            asked.push(request.clone());
        }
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
    sent: Vec<String>,
}

fn web(store: Arc<MemoryKeyStore>) -> Web {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let offline = Arc::new(AtomicBool::new(false));
    let asked = Asked::default();
    let route = Arc::new(WebHttp::new(
        Box::new(Page(asked.clone())),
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
        sent: Vec::new(),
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
        for _ in 0..100 {
            let asked: Vec<HttpRequest> = self
                .asked
                .lock()
                .map(|mut a| std::mem::take(&mut *a))
                .unwrap_or_default();
            for request in asked {
                let body = if request.url.ends_with("/oauth2/token") {
                    include_str!("../../../library/tests/fixtures/sources/digikey_token.json")
                } else if request.url.ends_with("/search/keyword") {
                    include_str!("../../../library/tests/fixtures/sources/digikey_search.json")
                } else if request.url.starts_with("https://api.mouser.com/") {
                    include_str!("../../../library/tests/fixtures/sources/mouser_search.json")
                } else {
                    return Err(format!("not recorded: {}", request.url));
                };
                self.sent.push(request.url.clone());
                self.route.answer(&request, Ok(response(200, body)));
            }
            if paints_text_tall(&self.ctx, &mut self.app, needle)? {
                return Ok(true);
            }
            // The pacing of a source is counted in whole seconds.
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        Ok(false)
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
    for card in [
        "Digi-Key key",
        "Mouser key",
        "TSW series",
        "Resistor generator",
    ] {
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
    web.frames(4);
    let steps = "Create a free developer account";
    assert!(
        !paints_text_tall(&web.ctx, &mut web.app, steps)?,
        "with no key the card still starts closed, so the list stays in view"
    );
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
fn a_newcomer_on_the_web_tests_a_digikey_key_and_reads_connected() -> Result<(), String> {
    let mut web = web(stored(&[
        (keys::DIGIKEY_CLIENT_ID, "fake-id"),
        (keys::DIGIKEY_CLIENT_SECRET, "fake-secret"),
    ])?);
    web.frames(2);
    // With a key stored the card waits for a click.
    let at = painted_text_at(&web.ctx, &mut web.app, "Digi-Key key")?.ok_or("no Digi-Key card")?;
    tap_at(&web.ctx, &mut web.app, at + egui::vec2(2.0, 2.0))?;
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
fn every_distributor_host_is_a_documented_host() {
    for host in WEB_HOSTS {
        assert!(
            pcbcraft_library::source_hosts::DOCUMENTED_HOSTS.contains(host),
            "{host}"
        );
    }
}
