//! Stories for the Celestial library: off until switched on, then searched with the open
//! library, and placed with the footprint of the same name. The repository is written here;
//! its files are the licensed test files of the library crate, not files of that library.
use super::super::*;
use super::support::*;
use pcbcraft_library::cad::{CadFile, CadKind, CadRef, CadSource, LicenseInfo, Provenance};
use pcbcraft_library::cad_cache::CadCache;
use pcbcraft_library::celestial::CelestialSource;
use pcbcraft_library::open_library::{FetchError, Fetcher};
use pcbcraft_library::sources::{Attribution, SourceError};
use std::sync::{Arc, Mutex};

const API: &str = "https://api.github.com/repos/issus/altium-library/git";
const COMMIT: &str = "1111111111111111111111111111111111111111";
const SYMBOL: &[u8] =
    include_bytes!("../../../library/tests/fixtures/binary_library/IC_16PIN.SchLib");
const FOOTPRINT: &[u8] =
    include_bytes!("../../../library/tests/fixtures/binary_library/MULTIPIN_SOIC.PcbLib");

struct Repo(Arc<Mutex<Vec<String>>>);

/// Contract: crates/library/src/open_library.rs
impl Fetcher for Repo {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if let Ok(mut asked) = self.0.lock() {
            asked.push(url.to_owned());
        }
        let text = |t: &str| Ok(t.as_bytes().to_vec());
        match url.strip_prefix(API) {
            Some("/ref/heads/master") => text(&format!(r#"{{"object":{{"sha":"{COMMIT}"}}}}"#)),
            Some("/trees/1111111111111111111111111111111111111111") => text(
                r#"{"tree":[{"path":"symbols","type":"tree","sha":"2222222222222222222222222222222222222222"},
                {"path":"footprints","type":"tree","sha":"3333333333333333333333333333333333333333"}]}"#,
            ),
            Some("/trees/2222222222222222222222222222222222222222?recursive=1") => text(
                r#"{"tree":[{"path":"Logic/SCH - LOGIC - MAKER IC-16.SchLib","type":"blob",
                "sha":"a79ec49155766f9e2fb0ac5bca5224c016150773"}]}"#,
            ),
            Some("/trees/3333333333333333333333333333333333333333?recursive=1") => text(
                r#"{"tree":[{"path":"Leaded/PCB - LEADED - MAKER IC-16.PcbLib","type":"blob",
                "sha":"7163dfc432a782bbdeea66d84528c57229f21389"}]}"#,
            ),
            _ if url.ends_with("MAKER%20IC-16.SchLib") => Ok(SYMBOL.to_vec()),
            _ if url.ends_with("MAKER%20IC-16.PcbLib") => Ok(FOOTPRINT.to_vec()),
            _ => Err(FetchError::Failed(format!("not recorded: {url}"))),
        }
    }
}

#[test]
fn a_newcomer_switches_the_celestial_library_on_and_places_a_part() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    let asked = Arc::new(Mutex::new(Vec::new()));
    app.use_open_source(Box::new(Repo(asked.clone())), None);
    let asked_celestial = || {
        asked
            .lock()
            .map(|a| a.iter().any(|u: &String| u.starts_with(API)))
            .unwrap_or(true)
    };
    app.part_search = "ic16".into();
    waits_until(&ctx, &mut app, |app| app.online_settled());
    assert!(!asked_celestial(), "off means nothing is asked");

    tap_id(&ctx, &mut app, "button:Also search the Celestial library")?;
    assert!(app.celestial_on());
    assert!(
        waits_for_text(&ctx, &mut app, "MAKER IC-16")?,
        "{} / {}",
        app.message,
        app.part_sources_state()
    );
    assert!(asked_celestial());

    let source = app.part_sources.source_for_test("Celestial library");
    let part = source.ok_or("the library is not on")?;
    app.place_online_for_test(&ctx, &part, "board", Point::new(30.0, 30.0));
    let placed = waits_until(&ctx, &mut app, |app| {
        !app.project.board.footprints.is_empty()
    });
    assert!(placed, "{}", app.message);
    let footprint = &app.project.board.footprints[0];
    assert_eq!(footprint.pads.len(), 16);
    let notices = app.project.library.notices.join(" ");
    assert!(notices.contains("Celestial library"), "{notices}");
    Ok(())
}

#[test]
fn a_newcomer_imports_a_celestial_part_without_placing_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    app.use_open_source(Box::new(Repo(Arc::new(Mutex::new(Vec::new())))), None);
    app.part_search = "ic16".into();
    waits_until(&ctx, &mut app, |app| app.online_settled());
    tap_id(&ctx, &mut app, "button:Also search the Celestial library")?;
    assert!(
        waits_until(&ctx, &mut app, |app| app
            .part_sources
            .source_for_test("Celestial library")
            .is_some()),
        "the search finds the part: {}",
        app.part_sources_state()
    );
    let part = app
        .part_sources
        .source_for_test("Celestial library")
        .ok_or("the library is not on")?;
    let card = library_dock::Card::Online(Box::new(part), String::new());
    app.dock_import_card(&ctx, &card);
    let imported = waits_until(&ctx, &mut app, |app| {
        let library = &app.project.library;
        library.symbols.iter().any(|s| s.name == "MAKER IC-16")
            && library.footprints.iter().any(|f| f.name == "MAKER IC-16")
    });
    assert!(
        imported,
        "the symbol and its footprint are in the project library: {}",
        app.message
    );
    let notices = app.project.library.notices.join(" ");
    assert!(
        notices.contains("Celestial library"),
        "the project names where the part came from: {notices}"
    );
    assert!(
        app.project.components.is_empty(),
        "importing a part places nothing"
    );
    Ok(())
}

#[test]
fn a_newcomer_clears_the_online_cache_and_the_celestial_library_is_read_again() -> Result<(), String>
{
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Schematic);
    let asked = Arc::new(Mutex::new(Vec::new()));
    app.use_open_source(Box::new(Repo(asked.clone())), None);
    let symbol_lists_read = || {
        asked
            .lock()
            .map(|a| {
                a.iter()
                    .filter(|u: &&String| {
                        u.contains("/trees/2222222222222222222222222222222222222222")
                    })
                    .count()
            })
            .unwrap_or_default()
    };
    app.part_search = "ic16".into();
    waits_until(&ctx, &mut app, |app| app.online_settled());
    tap_id(&ctx, &mut app, "button:Also search the Celestial library")?;
    assert!(
        waits_until(&ctx, &mut app, |app| app
            .part_sources
            .source_for_test("Celestial library")
            .is_some()),
        "the search finds the part: {}",
        app.part_sources_state()
    );
    assert_eq!(
        symbol_lists_read(),
        1,
        "one search reads the list of symbols once"
    );

    tap_id(&ctx, &mut app, "button:More filters")?;
    tap_id(&ctx, &mut app, "button:Clear online cache")?;
    assert!(
        waits_until(&ctx, &mut app, |_| symbol_lists_read() == 2),
        "after clearing, the search reads the list of symbols again: {}",
        app.message
    );
    Ok(())
}

/// A symbol that draws one pin, joined to the test footprint with its sixteen pads.
const ONE_PIN: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "ONE_PIN"
    (property "Footprint" "Leaded:MAKER IC-16" (at 0 0 0))
    (symbol "ONE_PIN_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

struct OnePin;

/// Contract: crates/library/src/cad.rs
impl CadSource for OnePin {
    fn id(&self) -> &str {
        "one-pin"
    }
    fn name(&self) -> &str {
        "One pin"
    }
    fn license(&self) -> LicenseInfo {
        LicenseInfo {
            name: "Test terms".into(),
            url: "https://example.com/terms".into(),
            terms_note: String::new(),
        }
    }
    fn attribution(&self) -> Attribution {
        Attribution {
            text: "Test data".into(),
            url: String::new(),
        }
    }
    fn list_libraries(&self, _kind: CadKind) -> Result<Vec<String>, SourceError> {
        Ok(Vec::new())
    }
    fn list_entries(&self, _kind: CadKind, _library: &str) -> Result<Vec<CadRef>, SourceError> {
        Ok(Vec::new())
    }
    fn search(&self, _kind: CadKind, _query: &str) -> Result<Vec<CadRef>, SourceError> {
        Ok(Vec::new())
    }
    fn fetch(&self, cad_ref: &CadRef) -> Result<CadFile, SourceError> {
        let bytes = match cad_ref.kind {
            CadKind::Symbol => ONE_PIN.as_bytes().to_vec(),
            CadKind::Footprint => FOOTPRINT.to_vec(),
            CadKind::Model => return Err(SourceError::NotFound(cad_ref.name.clone())),
        };
        let terms = self.license();
        Ok(CadFile {
            provenance: Provenance {
                source_id: self.id().into(),
                source_name: self.name().into(),
                kind: cad_ref.kind,
                upstream_path: format!("{}/{}", cad_ref.library, cad_ref.name),
                blob_id: String::new(),
                commit_id: String::new(),
                license_name: terms.name,
                license_url: terms.url,
                attribution: self.attribution().text,
            },
            cad_ref: cad_ref.clone(),
            bytes,
        })
    }
}

#[test]
fn a_newcomer_sees_that_a_placed_part_with_added_pins_is_in_the_project() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let sku = "Leaded/ONE_PIN";
    let card = library_online::peek_open(&OnePin, sku)?;
    let symbol: pcbcraft_library::SymbolDefinition =
        serde_json::from_value(card["symbol"].clone()).map_err(|e| e.to_string())?;
    let footprint: pcbcraft_library::FootprintDefinition =
        serde_json::from_value(card["footprint"].clone()).map_err(|e| e.to_string())?;
    assert_eq!(
        symbol.pins.len(),
        16,
        "the card shows a pin for every pad, as the placed part has"
    );
    let shown = (symbol, Some(footprint));
    assert!(
        !app.online_part_imported(sku, "ONE_PIN", Some(&shown)),
        "a part that was never placed is not shown as in the project"
    );

    let mut params = library_online::import_open(&OnePin, sku, false)?;
    params["target"] = json!("schematic");
    params["position"] = json!(Point::new(30.0, 30.0));
    app.run("library.place_online", params);
    app.refresh();
    assert_eq!(
        app.project.components.len(),
        1,
        "the part is on the schematic: {}",
        app.message
    );
    assert!(
        app.online_part_imported(sku, "ONE_PIN", Some(&shown)),
        "the card of a placed part says that the project has it"
    );
    Ok(())
}

#[test]
fn a_newcomer_is_told_to_choose_a_footprint_when_the_named_one_was_not_joined() -> Result<(), String>
{
    let mut symbol = pcbcraft_library::schlib::read_schlib(SYMBOL)
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .ok_or("the test file holds no symbol")?
        .definition;
    symbol.footprint = "NOT IN THE LIBRARY".into();
    let words = library_dock::footprint_words(&symbol, None, true);
    assert_eq!(
        words, "16 pins \u{b7} Choose a footprint",
        "a footprint that was not found is not shown as if the part had it"
    );
    let found = pcbcraft_library::FootprintDefinition {
        name: "MAKER IC-16".into(),
        ..Default::default()
    };
    assert_eq!(
        library_dock::footprint_words(&symbol, Some(&found), true),
        "MAKER IC-16",
        "the card names the footprint the part is placed with"
    );
    assert_eq!(
        library_dock::footprint_words(&symbol, None, false),
        "NOT IN THE LIBRARY",
        "an open library card keeps the name its symbol gives"
    );
    Ok(())
}

/// The same repository with its list of footprints out of reach.
struct NoFootprintList(Repo);

/// Contract: crates/library/src/open_library.rs
impl Fetcher for NoFootprintList {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if url.contains("/trees/3333333333333333333333333333333333333333") {
            return Err(FetchError::Offline("test is offline".into()));
        }
        self.0.get(url)
    }
}

#[test]
fn a_newcomer_is_not_told_to_choose_a_footprint_when_the_library_did_not_answer()
-> Result<(), String> {
    let sku = "Logic/MAKER IC-16";
    let repo = || Repo(Arc::new(Mutex::new(Vec::new())));
    let cut_off = CelestialSource::new(Box::new(NoFootprintList(repo())), CadCache::in_memory());
    let why = library_online::peek_open(&cut_off, sku)
        .err()
        .ok_or("the card was read as a part without a footprint")?;
    assert!(
        why.contains("no connection"),
        "the reason is the lost connection: {why}"
    );
    let reached = CelestialSource::new(Box::new(repo()), CadCache::in_memory());
    let card = library_online::peek_open(&reached, sku)?;
    assert_eq!(
        card["footprint"]["name"], "MAKER IC-16",
        "the card has its footprint once the library answers"
    );
    Ok(())
}

#[test]
fn a_newcomer_finds_the_celestial_switch_on_the_sources_page() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.open_library_sources();
    let select = "button:Celestial library";
    tap_id(&ctx, &mut app, select)?;
    assert_eq!(
        app.libws.sources_selected.as_deref(),
        Some("celestial"),
        "picking the row shows it in Properties"
    );
    let rows = app.library_source_rows();
    let row = rows
        .iter()
        .find(|r| r.key == "celestial")
        .ok_or("the Sources page has no Celestial library row")?;
    assert_eq!(
        row.location, "Fetched when you search",
        "the row says when its parts are fetched, like the Open library row"
    );
    let switch = "checkbox:Celestial library on";
    tap_id(&ctx, &mut app, switch)?;
    assert!(app.celestial_on());
    // The choice outlives the frame that copies the other switches to the preferences.
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.store_library_source_prefs();
    assert!(app.celestial_on());
    tap_id(&ctx, &mut app, switch)?;
    assert!(!app.celestial_on());

    // Properties on its own, so words elsewhere on the page do not count.
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 600.0),
            )),
            ..Default::default()
        },
        |ui| app.library_sources_properties(ui),
    );
    output.textures_delta.clear();
    let words: Vec<&str> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(text) => Some(text.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        words.contains(&"Celestial library") && words.contains(&"Location"),
        "Properties shows the picked library: {words:?}"
    );
    assert!(
        !words.contains(&"Symbols") && !words.contains(&"Footprints"),
        "Properties does not claim a library that is only searched holds 0 parts: {words:?}"
    );
    Ok(())
}
