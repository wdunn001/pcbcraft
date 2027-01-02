//! Stories for the distributor key cards on Library > Sources and the distributor results in the
//! Library dock.
//! Every answer comes from the recordings next to the library crate's tests, and the
//! keys are fake placeholders held in memory; no story reaches a host.
use super::super::*;
use super::support::*;
use crate::library_dock::Card;
use crate::library_workspace::{Active, Page};
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore, keys};
use pcbcraft_library::digikey::SOURCE_ID as DIGIKEY_SOURCE_ID;
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use pcbcraft_library::open_library::CardScope;
use pcbcraft_library::sources::DEFAULT_CACHE_SECS;
use pcbcraft_library::sources::{DISTRIBUTOR_KEY_HINT, PartResult};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const FIXTURES: &str = "../library/tests/fixtures/sources";
const FAKE_ID: &str = "fake-client-id-0001";
const FAKE_SECRET: &str = "fake-client-secret-0001";

fn recorded(name: &str) -> Result<Vec<u8>, String> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join(name);
    std::fs::read(path).map_err(|e| e.to_string())
}

/// A distributor that answers from the recordings. The token call is refused with
/// `token_status` when that is not 200, and a search answers `search_status`.
struct Recorded {
    token: Vec<u8>,
    search: Vec<u8>,
    details: Vec<u8>,
    token_status: u16,
    search_status: u16,
    retry_after: Option<String>,
    calls: AtomicUsize,
    searches: Mutex<Vec<String>>,
    /// The addresses of the single part lookups; only `JOIN_PART` is carried.
    lookups: Mutex<Vec<String>>,
}

impl Recorded {
    fn good() -> Result<Self, String> {
        Self::with_search(recorded("digikey_search.json")?)
    }

    fn with_variations() -> Result<Self, String> {
        Self::with_search(recorded("digikey_search_variations.json")?)
    }

    fn with_search(search: Vec<u8>) -> Result<Self, String> {
        Ok(Self {
            token: recorded("digikey_token.json")?,
            search,
            details: recorded("digikey_details_rc0603.json")?,
            token_status: 200,
            search_status: 200,
            retry_after: None,
            calls: AtomicUsize::new(0),
            searches: Mutex::new(Vec::new()),
            lookups: Mutex::new(Vec::new()),
        })
    }
}

/// Contract: crates/platform/src/http.rs
impl HttpClient for Recorded {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let (status, body) = if request.url.ends_with("/oauth2/token") {
            (self.token_status, self.token.clone())
        } else if request.url.ends_with("/search/keyword") {
            if let Ok(mut v) = self.searches.lock() {
                v.push(String::from_utf8_lossy(&request.body).into_owned());
            }
            (self.search_status, self.search.clone())
        } else if request.url.contains("/products/v4/product/") {
            if let Ok(mut v) = self.lookups.lock() {
                v.push(request.url.clone());
            }
            if request.url.ends_with(JOIN_PART) {
                (200, self.details.clone())
            } else {
                (404, Vec::new())
            }
        } else {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        };
        let mut headers = BTreeMap::new();
        if let Some(wait) = &self.retry_after {
            headers.insert("Retry-After".to_owned(), wait.clone());
        }
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

fn dock(http: Arc<Recorded>, store: Arc<MemoryKeyStore>) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app =
        App::create(shared, Preferences::default(), None, None).with_distributors(http, store);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    (ctx, app)
}

/// What the dock draws while no key is stored.
const SETUP_LINK: &str = "Add distributor key";

/// Follow the dock's one line to the Sources page.
fn open_sources(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    press(ctx, app, &format!("Button {SETUP_LINK}"))?;
    for _ in 0..8 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

/// No key field, card title or card button is on screen.
fn assert_no_key_entry(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    for gone in [
        "Digi-Key key",
        "Mouser key",
        "No key is stored yet.",
        "Steps to get a key",
    ] {
        assert!(
            !paints_text_tall(ctx, app, gone)?,
            "the side panel does not show {gone:?}"
        );
    }
    let _tall = TallScope::enter();
    let names: Vec<String> = interactive_rects(ctx, app)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    for field in [
        "TextInput Client id",
        "TextInput API key",
        "Button Save key",
        "Button Test key",
    ] {
        assert!(
            names.iter().all(|n| n != field),
            "the side panel has no {field}: {names:?}"
        );
    }
    Ok(())
}

fn press(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    let _tall = TallScope::enter();
    let all = interactive_rects(ctx, app);
    let pos = all
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, r)| r.center())
        .ok_or_else(|| {
            format!(
                "{name} is not on screen: {:?}",
                all.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>()
            )
        })?;
    tap_at(ctx, app, pos)
}

fn type_in(ctx: &egui::Context, app: &mut App, name: &str, text: &str) -> Result<(), String> {
    press(ctx, app, name)?;
    frame(
        ctx,
        app,
        vec![egui::Event::Text(text.to_owned())],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

fn stored(store: &MemoryKeyStore) -> bool {
    store.get(keys::DIGIKEY_CLIENT_ID).ok().flatten().is_some()
        && store
            .get(keys::DIGIKEY_CLIENT_SECRET)
            .ok()
            .flatten()
            .is_some()
}

#[test]
fn a_newcomer_follows_the_card_and_adds_a_digikey_key() -> Result<(), String> {
    let store = Arc::new(MemoryKeyStore::default());
    let (ctx, mut app) = dock(Arc::new(Recorded::good()?), store.clone());
    open_sources(&ctx, &mut app)?;
    assert_eq!(app.tab, Tab::Library, "the line opens the Library tab");
    assert_eq!(app.libws.page, Page::Sources, "on its Sources page");
    assert!(
        app.library_source_rows()
            .iter()
            .all(|r| r.name != "Digi-Key"),
        "with no key there is no Digi-Key row"
    );
    for text in [
        "Distributor keys",
        "Digi-Key key",
        "Create a free developer account",
        "Register an app and copy the client id",
        "No key is stored yet.",
        "system keychain",
    ] {
        assert!(
            paints_text_tall(&ctx, &mut app, text)?,
            "the card shows: {text}"
        );
    }
    assert!(!stored(&store), "nothing is stored before Save");
    type_in(&ctx, &mut app, "TextInput Client id", FAKE_ID)?;
    type_in(&ctx, &mut app, "TextInput Client secret", FAKE_SECRET)?;
    assert!(
        !paints_text_tall(&ctx, &mut app, FAKE_SECRET)?,
        "the secret is masked on screen"
    );
    press(&ctx, &mut app, "Button Test key")?;
    assert!(
        waits_for_tall(&ctx, &mut app, "Connected. Digi-Key accepted the key.")?,
        "a good key reads Connected: {}",
        app.distributors_state()
    );
    assert!(!stored(&store), "Test key saves nothing");
    press(&ctx, &mut app, "Button Save key")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Key saved.")?,
        "Save says it kept the key"
    );
    assert_eq!(
        store
            .get(keys::DIGIKEY_CLIENT_ID)
            .map_err(|e| e.to_string())?,
        Some(FAKE_ID.to_owned())
    );
    assert_eq!(
        store
            .get(keys::DIGIKEY_CLIENT_SECRET)
            .map_err(|e| e.to_string())?,
        Some(FAKE_SECRET.to_owned())
    );
    tap_id(&ctx, &mut app, "checkbox:Digi-Key on")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let row = |app: &App| {
        app.library_source_rows()
            .into_iter()
            .find(|r| r.name == "Digi-Key")
    };
    assert_eq!(
        row(&app).map(|r| (r.on, r.state)),
        Some((false, "Off".to_owned())),
        "the saved key has a row with a switch"
    );
    tap_id(&ctx, &mut app, "checkbox:Digi-Key on")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        row(&app).map(|r| (r.on, r.state)),
        Some((true, "Ready".to_owned()))
    );
    press(&ctx, &mut app, "Button Remove key")?;
    assert!(!stored(&store), "Remove deletes both values");
    assert!(
        paints_text_tall(&ctx, &mut app, "Key removed.")?,
        "Remove says so"
    );
    assert!(row(&app).is_none(), "the row leaves with the key");
    assert!(
        paints_text_tall(&ctx, &mut app, "Create a free developer account")?,
        "after Remove the card shows its steps again"
    );
    assert!(
        interactive_rects(&ctx, &mut app)
            .iter()
            .all(|(n, _)| n != "Button Remove key"),
        "with no key there is nothing to remove"
    );
    Ok(())
}

#[test]
fn a_newcomer_enters_a_wrong_key_and_reads_why_it_failed() -> Result<(), String> {
    let store = Arc::new(MemoryKeyStore::default());
    let mut http = Recorded::good()?;
    http.token_status = 401;
    let (ctx, mut app) = dock(Arc::new(http), store.clone());
    open_sources(&ctx, &mut app)?;
    press(&ctx, &mut app, "Button Test key")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Fill in every field of this card first.")?,
        "an empty card asks for both values"
    );
    type_in(&ctx, &mut app, "TextInput Client id", FAKE_ID)?;
    type_in(
        &ctx,
        &mut app,
        "TextInput Client secret",
        "fake-wrong-secret",
    )?;
    press(&ctx, &mut app, "Button Test key")?;
    assert!(
        waits_for_tall(
            &ctx,
            &mut app,
            "Digi-Key did not accept the key: This service has not approved the key yet"
        )?,
        "the rejected key is explained: {}",
        app.distributors_state()
    );
    assert!(!stored(&store), "a rejected test stores nothing");
    Ok(())
}

fn search_for(ctx: &egui::Context, app: &mut App, words: &str) -> Result<(), String> {
    app.part_search = words.into();
    waits_until(ctx, app, |app| app.distributors_settled());
    Ok(())
}

#[test]
fn a_newcomer_finds_no_key_fields_in_the_side_panel() -> Result<(), String> {
    for store in [Arc::new(MemoryKeyStore::default()), keyed_store()?] {
        let keyed = stored(&store);
        let (ctx, mut app) = dock(Arc::new(Recorded::good()?), store);
        assert_no_key_entry(&ctx, &mut app)?;
        assert_eq!(
            paints_text_tall(&ctx, &mut app, SETUP_LINK)?,
            !keyed,
            "the line to the Sources page shows only with no key stored"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_with_a_key_saved_earlier_sees_results_without_entering_it_again() -> Result<(), String>
{
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http.clone(), keyed_store()?);
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    assert!(
        waits_for_text(&ctx, &mut app, "450000 in stock")?,
        "the stored key still returns results: {}",
        app.distributors_state()
    );
    assert_no_key_entry(&ctx, &mut app)?;
    Ok(())
}

#[test]
fn a_newcomer_switches_digikey_off_and_it_is_not_asked() -> Result<(), String> {
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http.clone(), keyed_store()?);
    app.library_source_set("distributor:Digi-Key", false);
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(http.calls.load(Ordering::SeqCst), 0, "off sends nothing");
    assert!(
        !paints_text_tall(&ctx, &mut app, SETUP_LINK)?,
        "a key is stored, so the dock does not ask for one"
    );
    assert!(
        app.library_source_is_off("distributor:Digi-Key"),
        "the switch stays off after frames are drawn"
    );
    app.library_source_set("distributor:Digi-Key", true);
    assert!(
        waits_for_text(&ctx, &mut app, "450000 in stock")?,
        "switched on again it answers: {}",
        app.distributors_state()
    );
    Ok(())
}

#[test]
fn a_newcomer_hides_the_open_library_and_keeps_distributor_results() -> Result<(), String> {
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http, keyed_store()?);
    app.library_source_set("online", false);
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    assert!(
        waits_for_text(&ctx, &mut app, "450000 in stock")?,
        "the distributor has its own switch: {}",
        app.distributors_state()
    );
    Ok(())
}

#[test]
fn with_no_key_the_dock_builds_no_digikey_source_and_shows_no_error() -> Result<(), String> {
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http.clone(), Arc::new(MemoryKeyStore::default()));
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        http.calls.load(Ordering::SeqCst),
        0,
        "no request without a key"
    );
    assert!(!paints_text(&ctx, &mut app, "Digi-Key:")?, "no error line");
    assert!(!paints_text(&ctx, &mut app, "Searching Digi-Key")?);
    Ok(())
}

fn library_tab_dock(
    http: Arc<Recorded>,
    store: Arc<MemoryKeyStore>,
) -> Result<(egui::Context, App), String> {
    let (ctx, mut app) = dock(http, store);
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    Ok((ctx, app))
}

fn dock_row_center(ctx: &egui::Context, app: &mut App, needle: &str) -> Result<egui::Pos2, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    output
        .shapes
        .iter()
        .find_map(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                text.galley
                    .text()
                    .contains(needle)
                    .then(|| shape.clip_rect.center())
            } else {
                None
            }
        })
        .ok_or_else(|| format!("no library row shows {needle}"))
}

fn showing_online_sku(app: &App) -> Result<&str, String> {
    let i = match app.libws.active {
        Active::Part(i) => i,
        Active::Compare => return Err("the library compare view is open, not one part".into()),
    };
    match &app.libws.parts[i].card {
        Card::Online(p, _) => Ok(p.sku.as_str()),
        _ => Err("the open library tab is not a distributor card".into()),
    }
}

fn keyed_store() -> Result<Arc<MemoryKeyStore>, String> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(keys::DIGIKEY_CLIENT_ID, FAKE_ID)
        .and_then(|()| store.set(keys::DIGIKEY_CLIENT_SECRET, FAKE_SECRET))
        .map_err(|e| e.to_string())?;
    Ok(store)
}

#[test]
fn a_newcomer_types_a_part_number_and_one_search_is_sent() -> Result<(), String> {
    const PART: &str = "RC0603FR-0710KL";
    /// Stay under the dock's 0.4 s debounce in UI time (`frame` advances about one sixtieth of a
    /// second per pass).
    const FRAMES_INSIDE_DEBOUNCE: usize = 20;
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http.clone(), keyed_store()?);
    for (i, ch) in PART.chars().enumerate() {
        app.part_search.push(ch);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        if i + 1 >= 2 {
            let route = http.clone();
            for _ in 0..FRAMES_INSIDE_DEBOUNCE {
                frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
                let mid = route.searches.lock().map_err(|e| e.to_string())?.len();
                if mid != 0 {
                    return Err(
                        "a search went out while the part number was still being typed".into(),
                    );
                }
            }
        }
    }
    assert!(
        waits_until(&ctx, &mut app, |app| app.distributors_settled()),
        "one search finishes after typing stops: {}",
        app.distributors_state()
    );
    let route = http.clone();
    assert!(
        waits_until(&ctx, &mut app, |_| {
            route.searches.lock().ok().is_some_and(|v| v.len() == 1)
        }),
        "one search is sent for the finished part number"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_searching_while_the_search_is_held_back() -> Result<(), String> {
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http, keyed_store()?);
    app.part_search.push_str("RC");
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Searching Digi-Key")?,
        "the dock names the source while the pause runs: {}",
        app.distributors_state()
    );
    Ok(())
}

#[test]
fn a_newcomer_searches_a_part_number_and_sees_a_digikey_result() -> Result<(), String> {
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http.clone(), keyed_store()?);
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    assert!(
        waits_for_text(&ctx, &mut app, "RC0603FR-0710KL")?,
        "the Digi-Key card is listed: {}",
        app.distributors_state()
    );
    assert!(
        paints_text(&ctx, &mut app, "Digi-Key")?,
        "the card names its source"
    );
    assert!(
        paints_text(&ctx, &mut app, "450000 in stock")?,
        "the card shows stock from the answer"
    );
    let asked = http.searches.lock().map_err(|e| e.to_string())?.len();
    assert_eq!(asked, 1, "one search was sent");
    // The same words again come from the kept answer, not a second request.
    app.part_search = "RC0603FR-0710KL ".into();
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let again = http.searches.lock().map_err(|e| e.to_string())?.len();
    assert_eq!(
        again, 1,
        "a repeated search does not ask the distributor again"
    );
    Ok(())
}

#[test]
fn a_newcomer_whose_search_is_paced_reads_the_wait() -> Result<(), String> {
    let mut http = Recorded::good()?;
    http.search_status = 429;
    http.retry_after = Some("30".into());
    let (ctx, mut app) = dock(Arc::new(http), keyed_store()?);
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    assert!(
        waits_for_text(&ctx, &mut app, "pause of 30 seconds")?,
        "the pause the distributor asked for is shown: {}",
        app.distributors_state()
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_offline_on_and_digikey_stops_answering() -> Result<(), String> {
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http.clone(), keyed_store()?);
    let flag = Arc::new(AtomicBool::new(true));
    app.part_sources_offline_for_test(flag.clone());
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        http.calls.load(Ordering::SeqCst),
        0,
        "offline sends nothing"
    );
    assert!(
        paints_text(&ctx, &mut app, "Offline: Digi-Key is not asked.")?,
        "the dock says why there are no Digi-Key cards"
    );
    flag.store(false, Ordering::SeqCst);
    assert!(
        waits_for_text(&ctx, &mut app, "450000 in stock")?,
        "back online the card returns: {}",
        app.distributors_state()
    );
    Ok(())
}

/// The dated line the dock paints for an answer, for today or a second after midnight.
fn dated_lines(prefix: &str) -> [String; 2] {
    let today = crate::library_workspace::facts::date_text(pcbcraft_clock::unix_secs());
    let just_before =
        crate::library_workspace::facts::date_text(pcbcraft_clock::unix_secs().saturating_sub(5));
    [
        format!("{prefix} {today}."),
        format!("{prefix} {just_before}."),
    ]
}

fn paints_any(ctx: &egui::Context, app: &mut App, lines: &[String]) -> Result<bool, String> {
    for line in lines {
        if waits_for_text(ctx, app, line)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[test]
fn a_newcomer_searches_twice_and_the_second_answer_comes_from_the_cache_with_its_date()
-> Result<(), String> {
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http.clone(), keyed_store()?);
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    assert!(
        paints_any(&ctx, &mut app, &dated_lines("Digi-Key answer from"))?,
        "the first answer is dated: {}",
        app.distributors_state()
    );
    search_for(&ctx, &mut app, "GRM155R71C104KA88D")?;
    let asked = http.searches.lock().map_err(|e| e.to_string())?.len();
    assert_eq!(asked, 2, "a different search is sent");
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    let again = http.searches.lock().map_err(|e| e.to_string())?.len();
    assert_eq!(again, 2, "the first search is answered from the cache");
    assert!(
        paints_any(&ctx, &mut app, &dated_lines("Digi-Key answer from"))?,
        "the cached answer shows its date: {}",
        app.distributors_state()
    );
    assert!(paints_text(&ctx, &mut app, "450000 in stock")?);
    Ok(())
}

#[test]
fn a_newcomer_searches_a_distributor_offline_and_sees_the_dated_answer() -> Result<(), String> {
    let folder = tempfile::TempDir::new().map_err(|e| e.to_string())?;
    let http = Arc::new(Recorded::good()?);
    let (ctx, app) = dock(http.clone(), keyed_store()?);
    let mut app = app.with_distributor_cache_dir(Some(folder.path().to_path_buf()));
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    assert!(
        waits_for_text(&ctx, &mut app, "450000 in stock")?,
        "the first search answers: {}",
        app.distributors_state()
    );
    assert_eq!(http.searches.lock().map_err(|e| e.to_string())?.len(), 1);

    // Offline, the same search shows the saved answer and its date, and sends nothing.
    let flag = Arc::new(AtomicBool::new(true));
    app.part_sources_offline_for_test(flag.clone());
    search_for(&ctx, &mut app, "RC0603FR-0710KL")?;
    assert!(
        paints_any(&ctx, &mut app, &dated_lines("Saved Digi-Key answer from"))?,
        "offline shows the saved answer with its date: {}",
        app.distributors_state()
    );
    assert!(paints_text(&ctx, &mut app, "450000 in stock")?);
    assert_eq!(
        http.searches.lock().map_err(|e| e.to_string())?.len(),
        1,
        "offline sends no search"
    );

    // A search never made says there is nothing saved.
    search_for(&ctx, &mut app, "NEVER-SEARCHED-PART")?;
    assert!(
        paints_text(&ctx, &mut app, "No saved Digi-Key answer for")?,
        "an unsearched query says so: {}",
        app.distributors_state()
    );
    assert_eq!(http.searches.lock().map_err(|e| e.to_string())?.len(), 1);

    // A new run of the app reads the same answer from the cache folder, still offline.
    let later = Arc::new(Recorded::good()?);
    let (ctx2, app2) = dock(later.clone(), keyed_store()?);
    let mut app2 = app2.with_distributor_cache_dir(Some(folder.path().to_path_buf()));
    app2.part_sources_offline_for_test(flag);
    search_for(&ctx2, &mut app2, "RC0603FR-0710KL")?;
    assert!(
        paints_any(&ctx2, &mut app2, &dated_lines("Saved Digi-Key answer from"))?,
        "a new run shows the saved answer: {}",
        app2.distributors_state()
    );
    assert_eq!(
        later.calls.load(Ordering::SeqCst),
        0,
        "no connection opened"
    );
    Ok(())
}

fn distributor_response_files(
    cache_root: &std::path::Path,
    source: &str,
) -> Result<Vec<String>, String> {
    let dir = cache_root.join("responses").join(source);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| {
            e.file_name()
                .into_string()
                .map_err(|_| "bad file name".to_owned())
        })
        .collect()
}

#[test]
fn expired_answers_of_a_switched_off_distributor_are_removed_when_the_app_starts()
-> Result<(), String> {
    let folder = tempfile::TempDir::new().map_err(|e| e.to_string())?;
    let now = pcbcraft_clock::unix_secs();
    let expired_at = now.saturating_sub(DEFAULT_CACHE_SECS + 120);
    let fresh_at = now.saturating_sub(60);
    let digikey_dir = folder.path().join("responses").join(DIGIKEY_SOURCE_ID);
    std::fs::create_dir_all(&digikey_dir).map_err(|e| e.to_string())?;
    std::fs::write(
        digikey_dir.join("expired.json"),
        format!("{expired_at}\n[]"),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(digikey_dir.join("fresh.json"), format!("{fresh_at}\n[]"))
        .map_err(|e| e.to_string())?;

    let mut prefs = Preferences::default();
    prefs
        .library_sources_off
        .push("distributor:Digi-Key".to_owned());
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let http = Arc::new(Recorded::good()?);
    let store = keyed_store()?;
    let app = App::create(shared, prefs, None, None)
        .with_distributors(http, store)
        .with_distributor_cache_dir(Some(folder.path().to_path_buf()));

    assert!(
        app.library_source_is_off("distributor:Digi-Key"),
        "the test keeps Digi-Key switched off"
    );
    assert_eq!(
        distributor_response_files(folder.path(), DIGIKEY_SOURCE_ID)?,
        vec!["fresh.json".to_owned()],
        "only the fresh answer stays on disk after start"
    );
    Ok(())
}

/// Answers the Mouser part number search with one recorded part, or refuses the key.
struct RecordedMouser {
    good: bool,
}

/// Contract: crates/platform/src/http.rs
impl HttpClient for RecordedMouser {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if !request.url.starts_with("https://api.mouser.com/") {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        }
        let body = if self.good {
            include_str!("../../../library/tests/fixtures/sources/mouser_search.json")
        } else {
            r#"{"Errors":[{"ResourceKey":"InvalidIdentifier"}],"SearchResults":null}"#
        };
        Ok(HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: body.as_bytes().to_vec(),
        })
    }
}

#[test]
fn a_newcomer_adds_a_mouser_key_and_sees_stock() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let store = Arc::new(MemoryKeyStore::default());
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_distributors(Arc::new(RecordedMouser { good: true }), store.clone());
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    open_sources(&ctx, &mut app)?;
    assert!(
        !paints_text_tall(&ctx, &mut app, "API key")?,
        "the Mouser card waits for a click"
    );
    press_header(&ctx, &mut app, "Mouser key")?;
    // Close the first card so that only Mouser's fields and buttons are on screen.
    press_header(&ctx, &mut app, "Digi-Key key")?;
    type_in(&ctx, &mut app, "TextInput API key", "fake-mouser-key")?;
    press(&ctx, &mut app, "Button Test key")?;
    assert!(
        waits_for_tall(&ctx, &mut app, "Connected. Mouser accepted the key.")?,
        "a good key reads Connected: {}",
        app.distributors_state()
    );
    press(&ctx, &mut app, "Button Save key")?;
    assert_eq!(
        store.get(keys::MOUSER_API_KEY).map_err(|e| e.to_string())?,
        Some("fake-mouser-key".to_owned())
    );
    app.change_tab(Tab::Schematic);
    search_for(&ctx, &mut app, "CRCW060310K0FKEA")?;
    assert!(
        waits_for_text(&ctx, &mut app, "CRCW060310K0FKEA")?,
        "the Mouser part is listed: {}",
        app.distributors_state()
    );
    assert!(
        paints_text(&ctx, &mut app, "in stock")?,
        "the card shows stock from the answer"
    );
    assert!(
        paints_text(&ctx, &mut app, "Mouser answer from")?,
        "the answer is dated and names its source"
    );
    Ok(())
}

/// `waits_for_text` for a card that may sit below the fold of the Sources page.
fn waits_for_tall(ctx: &egui::Context, app: &mut App, needle: &str) -> Result<bool, String> {
    let _tall = TallScope::enter();
    waits_for_text(ctx, app, needle)
}

/// Open or close a setup card by its title.
fn press_header(ctx: &egui::Context, app: &mut App, title: &str) -> Result<(), String> {
    let _tall = TallScope::enter();
    let at = painted_text_at(ctx, app, title)?.ok_or_else(|| format!("no card titled {title}"))?;
    tap_at(ctx, app, at + egui::vec2(2.0, 2.0))?;
    for _ in 0..8 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

#[test]
fn a_newcomer_turns_on_an_optional_part_source_from_its_setup_card() -> Result<(), String> {
    let store = Arc::new(MemoryKeyStore::default());
    let (ctx, mut app) = dock(Arc::new(Recorded::good()?), store.clone());
    open_sources(&ctx, &mut app)?;
    for title in ["Mouser key", "element14 key", "LCSC key", "JLCPCB key"] {
        assert!(
            paints_text_tall(&ctx, &mut app, title)?,
            "there is a card: {title}"
        );
    }
    assert!(
        !paints_text_tall(&ctx, &mut app, "Store id")?,
        "the other sources are off until their card is opened"
    );
    press_header(&ctx, &mut app, "Digi-Key key")?;
    press_header(&ctx, &mut app, "element14 key")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Apply for a partner API key")?,
        "the card says how to apply"
    );
    type_in(&ctx, &mut app, "TextInput API key", "fake-partner-key")?;
    type_in(&ctx, &mut app, "TextInput Store id", "www.newark.com")?;
    press(&ctx, &mut app, "Button Save key")?;
    assert_eq!(
        store
            .get(keys::ELEMENT14_STORE_ID)
            .map_err(|e| e.to_string())?,
        Some("www.newark.com".to_owned())
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "The dock now searches element14.")?,
        "the source is on: {}",
        app.distributors_state()
    );
    Ok(())
}

const JOIN_PART: &str = "RC0603FR-0710KL";
const OPEN_LIBRARY_CREDIT: &str = "Open library \u{b7} CC-BY-SA 4.0";

fn open_library_cad_card(name: &str) -> PartResult {
    PartResult {
        source: pcbcraft_library::open_library::SOURCE_NAME.into(),
        mpn: name.into(),
        manufacturer: String::new(),
        description: String::new(),
        kind: String::new(),
        distributor: String::new(),
        sku: format!("Device/{name}"),
        stock: 0,
        price_breaks: vec![],
        lifecycle: String::new(),
        datasheet_url: String::new(),
        product_url: "https://example.invalid/cad".into(),
        retrieved_at: 1,
        package: String::new(),
    }
}

#[test]
fn a_newcomer_sees_stock_next_to_an_open_library_part() -> Result<(), String> {
    let (ctx, mut app) = dock(Arc::new(Recorded::good()?), keyed_store()?);
    use_recorded_library(&mut app, "distributor-join")?;
    app.set_open_library_cards_for_test(
        JOIN_PART,
        CardScope::Symbols,
        vec![open_library_cad_card(JOIN_PART)],
    );
    search_for(&ctx, &mut app, JOIN_PART)?;
    assert!(
        waits_until(&ctx, &mut app, |app| {
            one_card_paints(&ctx, app, OPEN_LIBRARY_CREDIT, "450000 in stock")
        }),
        "one open-library card shows licence and stock: {}",
        app.part_sources_state()
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_stock_after_an_unknown_part_and_each_part_is_asked_once() -> Result<(), String> {
    const UNKNOWN: &str = "GENERIC-SYMBOL";
    let http = Arc::new(Recorded::good()?);
    let (ctx, mut app) = dock(http.clone(), keyed_store()?);
    use_recorded_library(&mut app, "distributor-join-unknown")?;
    app.set_open_library_cards_for_test(
        JOIN_PART,
        CardScope::Symbols,
        vec![
            open_library_cad_card(UNKNOWN),
            open_library_cad_card(JOIN_PART),
        ],
    );
    search_for(&ctx, &mut app, JOIN_PART)?;
    assert!(
        waits_until(&ctx, &mut app, |app| {
            one_card_paints(&ctx, app, OPEN_LIBRARY_CREDIT, "450000 in stock")
        }),
        "a part the distributor does not carry leaves the next card its stock: {}",
        app.part_sources_state()
    );
    assert!(
        app.stock_lookup_ended(UNKNOWN),
        "the unknown part was looked up first"
    );
    // Two seconds of frames: enough for a card that forgets its answer to ask again.
    for _ in 0..120 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let asked = http.lookups.lock().map_err(|e| e.to_string())?.clone();
    assert_eq!(
        asked.len(),
        2,
        "each part is asked for once, not on every frame: {asked:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_offline_on_before_open_library_join_and_nothing_is_asked() -> Result<(), String>
{
    let http = Arc::new(Recorded::good()?);
    let flag = Arc::new(AtomicBool::new(true));
    let (ctx, mut app) = dock(http.clone(), keyed_store()?);
    app.part_sources_offline_for_test(flag.clone());
    use_recorded_library(&mut app, "distributor-join-offline")?;
    app.set_open_library_cards_for_test(
        JOIN_PART,
        CardScope::Symbols,
        vec![open_library_cad_card(JOIN_PART)],
    );
    search_for(&ctx, &mut app, JOIN_PART)?;
    assert!(
        waits_until(&ctx, &mut app, |app| app.stock_lookup_ended(JOIN_PART)),
        "the card's lookup ends offline too: {}",
        app.part_sources_state()
    );
    assert_eq!(
        http.calls.load(Ordering::SeqCst),
        0,
        "offline sends no distributor requests for the join"
    );
    assert!(
        one_card_paints(&ctx, &mut app, JOIN_PART, OPEN_LIBRARY_CREDIT),
        "the open-library card still names the licence"
    );
    assert!(
        !one_card_paints(&ctx, &mut app, OPEN_LIBRARY_CREDIT, "in stock"),
        "offline leaves the open-library card without distributor stock"
    );
    flag.store(false, Ordering::SeqCst);
    assert!(
        waits_until(&ctx, &mut app, |app| {
            one_card_paints(&ctx, app, OPEN_LIBRARY_CREDIT, "450000 in stock")
        }),
        "online again the open-library card gains stock: {}",
        app.part_sources_state()
    );
    Ok(())
}

#[test]
fn with_no_key_the_open_library_card_shows_a_stock_hint() -> Result<(), String> {
    let (ctx, mut app) = dock(
        Arc::new(Recorded::good()?),
        Arc::new(MemoryKeyStore::default()),
    );
    use_recorded_library(&mut app, "distributor-join-no-key")?;
    app.set_open_library_cards_for_test(
        JOIN_PART,
        CardScope::Symbols,
        vec![open_library_cad_card(JOIN_PART)],
    );
    app.part_search = JOIN_PART.into();
    assert!(
        waits_until(&ctx, &mut app, |app| {
            one_card_paints(&ctx, app, OPEN_LIBRARY_CREDIT, DISTRIBUTOR_KEY_HINT)
        }),
        "the card names its licence and the missing key: {}",
        app.part_sources_state()
    );
    assert!(
        !paints_text(&ctx, &mut app, "450000 in stock")?,
        "no distributor stock without a key"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_each_digi_key_packaging_row_and_places_the_one_they_picked()
-> Result<(), String> {
    const FIRST: &str = "296-NE555P-ND";
    const SECOND: &str = "296-NE555PE3-ND";
    let http = Arc::new(Recorded::with_variations()?);
    let (ctx, mut app) = library_tab_dock(http, keyed_store()?)?;
    search_for(&ctx, &mut app, "NE555P")?;
    assert!(
        paints_text(&ctx, &mut app, FIRST)? && paints_text(&ctx, &mut app, SECOND)?,
        "each packaging number is visible on its row: {}",
        app.distributors_state()
    );
    let first_center = dock_row_center(&ctx, &mut app, FIRST)?;
    double_click_at(&ctx, &mut app, first_center)?;
    assert_eq!(
        showing_online_sku(&app)?,
        FIRST,
        "the first row opens its own packaging number"
    );
    let second_center = dock_row_center(&ctx, &mut app, SECOND)?;
    double_click_at(&ctx, &mut app, second_center)?;
    assert_eq!(
        showing_online_sku(&app)?,
        SECOND,
        "the second row opens its own packaging number, not the first tab"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place in schematic")?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place NE555P")?,
        "Place opens the dialog for the open card: {}",
        app.message
    );
    if paints_text_tall(&ctx, &mut app, "I compared the pins with the datasheet")? {
        tap_id(
            &ctx,
            &mut app,
            "checkbox:I compared the pins with the datasheet",
        )?;
    }
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "Place puts the part on the schematic: {}",
        app.message
    );
    let part = app.project.components.last().ok_or("no part placed")?;
    assert_eq!(
        part.sourcing.supplier_number("Digi-Key"),
        Some(SECOND),
        "the placed part keeps the Digi-Key number from the row that was open"
    );
    Ok(())
}

fn library_card_star_rect(app: &App, card_key: &str) -> Result<egui::Rect, String> {
    let id = format!("library-card-star-{card_key}");
    app.icon_rects()
        .get(&id)
        .copied()
        .ok_or_else(|| format!("{id} is not on screen"))
}

fn hover_pointer(ctx: &egui::Context, app: &mut App, pos: egui::Pos2) {
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(pos)],
        egui::Modifiers::NONE,
    );
}

#[test]
fn a_newcomer_keeps_a_star_saved_with_the_old_online_key_and_can_unstar_it() -> Result<(), String> {
    const FIRST_SKU: &str = "296-NE555P-ND";
    const MPN: &str = "NE555P";
    const LEGACY: &str = "online/Digi-Key/NE555P";
    let card_key = format!("online/Digi-Key/{FIRST_SKU}");
    let http = Arc::new(Recorded::with_variations()?);
    let (ctx, mut app) = library_tab_dock(http, keyed_store()?)?;
    app.preferences.library_favourites.push(LEGACY.to_owned());
    search_for(&ctx, &mut app, MPN)?;
    assert!(
        waits_for_text(&ctx, &mut app, FIRST_SKU)?,
        "the search row is on screen: {}",
        app.distributors_state()
    );
    let row = dock_row_center(&ctx, &mut app, FIRST_SKU)?;
    hover_pointer(&ctx, &mut app, row);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let star_center = library_card_star_rect(&app, &card_key)?.center();
    tap_at(&ctx, &mut app, star_center)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.preferences
            .library_favourites
            .iter()
            .any(|k| k == LEGACY || k == &card_key),
        "unstarring drops the legacy key and does not leave the SKU key: {:?}",
        app.preferences.library_favourites
    );
    Ok(())
}
