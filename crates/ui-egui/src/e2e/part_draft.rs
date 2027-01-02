//! Stories for making a part from its datasheet. The distributor answer is written here, the
//! datasheet is a drawn PDF that lists the facts of the INA180, and no story reaches a host.
use super::super::*;
use super::support::*;
use crate::distributor_place::{FootPick, SymbolPick};
use pcbcraft_assistant::{MemProvider, Protocol};
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore, keys};
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use pcbcraft_library::part_draft::{PackageField, PartDraft, Section, Span};
use std::collections::BTreeMap;
use std::sync::Arc;

const MPN: &str = "INA180A1IDBVR";
const INA180: &str = include_str!("../../../library/fixtures/part_draft/ina180a1.json");

const PINS_REPLY: &str =
    include_str!("../../../library/fixtures/part_draft/replies/ina180a1-pins.txt");
const PACKAGE_REPLY: &str =
    include_str!("../../../library/fixtures/part_draft/replies/ina180a1-package.txt");

const CIRCUIT_REPLY: &str =
    include_str!("../../../library/fixtures/part_draft/ina180a1-circuit.json");

const CIRCUIT_FIXTURE_NAME: &str = "CIRCUIT_REPLY";

/// Parses the circuit JSON baked into datasheet part stories; fails with the fixture name.
fn circuit_fixture_value(json_text: &str) -> Result<Value, String> {
    let circuit: Value = serde_json::from_str(json_text)
        .map_err(|e| format!("{CIRCUIT_FIXTURE_NAME}: JSON parse failed: {e}"))?;
    if !circuit.get("parts").is_some_and(|p| p.is_array()) {
        return Err(format!(
            "{CIRCUIT_FIXTURE_NAME}: top-level parts array is required"
        ));
    }
    Ok(circuit)
}

/// Answers the Mouser search with one part no library here has.
struct Recorded;

/// Contract: crates/platform/src/http.rs
impl HttpClient for Recorded {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if !request.url.starts_with("https://api.mouser.com/") {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        }
        let body = json!({"SearchResults": {"Parts": [{
            "MouserPartNumber": "595-INA180A1IDBVR",
            "ManufacturerPartNumber": MPN,
            "Manufacturer": "Texas Instruments",
            "Category": "Current Sense Amplifiers",
            "Description": "Current Sense Amplifiers 26-V, 350-kHz",
            "Availability": "1200 In Stock",
            "DataSheetUrl": "https://example.invalid/ina180.pdf",
            "PriceBreaks": [{"Quantity": 1, "Price": "$0.60", "Currency": "USD"}]
        }]}});
        Ok(HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: body.to_string().into_bytes(),
        })
    }
}

pub(crate) fn ina180() -> Result<PartDraft, String> {
    serde_json::from_str(INA180).map_err(|e| e.to_string())
}

/// A datasheet that prints every value of `draft` on the page it names, using `circuit_json` for circuit lines.
pub(crate) fn sheet_with(draft: &PartDraft, circuit_json: &str) -> Result<Vec<u8>, String> {
    let mut pages = vec![String::new(); draft.sheet.pages as usize];
    let mut put = |page: Option<u32>, line: String| {
        if let Some(text) = page.and_then(|p| pages.get_mut(p as usize - 1)) {
            text.push_str(&line);
            text.push('\n');
        }
    };
    let package = &draft.package;
    put(package.family.page, package.family.quote.clone());
    let leads = package.pin_count.value.unwrap_or(0);
    put(package.pin_count.page, format!("{leads} pins"));
    for pin in &draft.pins {
        put(pin.page, format!("{}  {}", pin.number, pin.name));
    }
    for field in PackageField::PACKAGE.into_iter().chain(PackageField::LAND) {
        let fact = draft.field(field);
        let size = fact.value.map(|s| s.text()).unwrap_or_default();
        if !size.is_empty() {
            put(fact.page, format!("{}: {size}", field.label()));
        }
    }
    let circuit = circuit_fixture_value(circuit_json)?;
    for row in circuit["parts"].as_array().into_iter().flatten() {
        let page = row["page"].as_u64().and_then(|p| u32::try_from(p).ok());
        put(page, row["quote"].as_str().unwrap_or_default().to_owned());
    }
    for (page, line) in [(4, "Gain 20 V/V"), (8, "Swing to the supply 0.03 V")] {
        put(Some(page), line.to_owned());
    }
    // The headings a reader looks for, and what the package drawing repeats.
    for (page, heading) in [
        (4, "Pin Functions"),
        (40, "PACKAGE OUTLINE SOT-23 5 leads"),
        (41, "LAND PATTERN EXAMPLE"),
        (8, "Electrical Characteristics"),
        (21, "Typical Application"),
        (22, "Detailed Design Procedure"),
        (23, "Application Information"),
        (27, "Layout Guidelines"),
    ] {
        if let Some(text) = pages.get_mut(page - 1) {
            text.insert_str(0, &format!("{heading}\n"));
        }
    }
    Ok(pcbcraft_datasheet::fixtures::text_pages(&pages))
}

/// A datasheet that prints every value of `draft` on the page it names.
pub(crate) fn sheet_for(draft: &PartDraft) -> Result<Vec<u8>, String> {
    sheet_with(draft, CIRCUIT_REPLY)
}

/// The sample design with the distributor's row on screen.
pub(crate) fn found() -> Result<(egui::Context, App), String> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(keys::MOUSER_API_KEY, "fake-mouser-key")
        .map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_distributors(Arc::new(Recorded), store);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.dock.roots = Some(Vec::new());
    app.region().left_tab = "library".to_owned();
    let bytes = sheet_for(&ina180()?)?;
    app.part_draft.test_loader = Some(Arc::new(move |_| Ok(bytes.clone())));
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.part_search = "ina180".into();
    waits_until(&ctx, &mut app, |app| app.distributors_settled());
    assert!(
        waits_for_text(&ctx, &mut app, MPN)?,
        "{}",
        app.distributors_state()
    );
    Ok((ctx, app))
}

/// Click the distributor's row, which opens the place dialog.
///
/// Once placed, the project's own symbol and part record have rows with the same part number,
/// so the row is found by its part number and its source.
pub(crate) fn pick(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    let label = format!("{MPN}, Mouser");
    let id = format!("button:{}", super::audit::fold_label(&label));
    waits_for_control(ctx, app, &id)?;
    tap_id_in_left_dock(ctx, app, &id, &label)?;
    if app.distributor_place.draft.is_some() {
        Ok(())
    } else {
        Err(format!("the row opens no dialog: {}", app.message))
    }
}

/// Click the row and open the datasheet window, with the page text read.
pub(crate) fn opened() -> Result<(egui::Context, App), String> {
    let (ctx, mut app) = found()?;
    pick(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Make from datasheet")?;
    let ready = waits_until(&ctx, &mut app, |app| {
        app.part_draft.open.as_ref().is_some_and(|o| o.text_ready())
    });
    assert!(ready, "the datasheet is read");
    Ok((ctx, app))
}

pub(crate) fn window(app: &mut App) -> Result<&mut crate::part_draft::Open, String> {
    app.part_draft
        .open
        .as_deref_mut()
        .ok_or_else(|| "the datasheet window is closed".to_owned())
}

/// Fill in the recorded values, as a person copying them from the pages would.
fn fill(app: &mut App) -> Result<(), String> {
    let mut draft = ina180()?;
    let open = window(app)?;
    draft.sheet = open.draft.sheet.clone();
    open.draft = draft;
    Ok(())
}

/// Tick each page of the review through its own checkbox.
pub(crate) fn compare_all(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    for (tab, tick) in [
        ("Pins", "I compared the pins with the datasheet"),
        ("Package", "I compared the package sizes with the datasheet"),
        ("Pads", "I compared the pads with the datasheet"),
    ] {
        tap_id(ctx, app, &format!("tab:{tab}"))?;
        tap_id(ctx, app, &format!("checkbox:{tick}"))?;
    }
    Ok(())
}

const BODY_SIZE_NEAR_MM: f64 = 0.06;

/// Both numbers of a placed component `body.size_mm` match the reviewed datasheet body width and length.
fn assert_placed_body_size_mm_matches_datasheet(
    body: &Value,
    draft: &PartDraft,
) -> Result<(), String> {
    let width = draft
        .size(PackageField::BodyX)
        .ok_or("the draft has no body width")?;
    let length = draft
        .size(PackageField::BodyY)
        .ok_or("the draft has no body length")?;
    let size = body
        .get("size_mm")
        .ok_or_else(|| "the placed body has no size_mm".to_owned())?;
    let list = size
        .as_array()
        .ok_or_else(|| "size_mm is not an array of two numbers".to_owned())?;
    if list.len() != 2 {
        return Err(format!(
            "size_mm has {} values, want 2 from the datasheet",
            list.len()
        ));
    }
    let near = |have: f64, want: f64| (have - want).abs() < BODY_SIZE_NEAR_MM;
    let first = list[0]
        .as_f64()
        .ok_or_else(|| "size_mm[0] is not a number".to_owned())?;
    let second = list[1]
        .as_f64()
        .ok_or_else(|| "size_mm[1] is not a number".to_owned())?;
    if !near(first, width) || !near(second, length) {
        return Err(format!(
            "size_mm is [{first}, {second}], want [{width}, {length}] from the datasheet"
        ));
    }
    Ok(())
}

#[test]
fn invalid_circuit_fixture_json_fails_at_parse_with_fixture_name() -> Result<(), String> {
    let err = sheet_with(&ina180()?, "{ not json")
        .err()
        .ok_or("invalid JSON should fail at parse")?;
    assert!(
        err.contains(CIRCUIT_FIXTURE_NAME),
        "the refusal names the fixture: {err}"
    );
    assert!(
        err.contains("JSON parse failed"),
        "the refusal is a parse error: {err}"
    );
    Ok(())
}

#[test]
fn circuit_fixture_without_parts_array_fails_with_fixture_name() -> Result<(), String> {
    let err = sheet_with(&ina180()?, r#"{"name": "only inputs"}"#)
        .err()
        .ok_or("a fixture with no parts array should fail")?;
    assert!(
        err.contains(CIRCUIT_FIXTURE_NAME),
        "the refusal names the fixture: {err}"
    );
    assert!(
        err.contains("parts array"),
        "the refusal names the missing parts array: {err}"
    );
    Ok(())
}

#[test]
fn part_from_datasheet_placed_body_size_mm_matches_datasheet_length_and_width() -> Result<(), String>
{
    let (ctx, mut app) = opened()?;
    fill(&mut app)?;
    compare_all(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert_eq!(app.part_draft.saved.len(), 1, "{}", app.message);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Place")?;
    let placed = app.project.components.last().ok_or("no part")?;
    let body: Value =
        serde_json::from_str(placed.field("body").ok_or("no body")?).map_err(|e| e.to_string())?;
    assert_placed_body_size_mm_matches_datasheet(&body, &ina180()?)?;
    Ok(())
}

#[test]
fn part_from_datasheet_placed_body_fails_when_size_mm_missing() -> Result<(), String> {
    let draft = ina180()?;
    let body = json!({"family": "sot", "height_mm": 1.45});
    let err = assert_placed_body_size_mm_matches_datasheet(&body, &draft)
        .err()
        .ok_or("a body with no size_mm should fail the check")?;
    assert!(
        err.contains("size_mm"),
        "the refusal names the missing field: {err}"
    );
    Ok(())
}

#[test]
fn part_from_datasheet_placed_body_fails_when_size_mm_length_and_width_are_swapped()
-> Result<(), String> {
    let draft = ina180()?;
    let width = draft.size(PackageField::BodyX).ok_or("no body width")?;
    let length = draft.size(PackageField::BodyY).ok_or("no body length")?;
    let body = json!({"family": "sot", "height_mm": 1.45, "size_mm": [length, width]});
    assert!(
        assert_placed_body_size_mm_matches_datasheet(&body, &draft).is_err(),
        "swapped length and width should fail the check"
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_part_from_its_datasheet_and_finds_it_again() -> Result<(), String> {
    let (ctx, mut app) = opened()?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert!(
        app.part_draft.saved.is_empty(),
        "an empty part is not saved"
    );
    fill(&mut app)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert!(
        app.part_draft.saved.is_empty() && app.part_draft.open.is_some(),
        "nothing is saved before the pages are compared"
    );
    compare_all(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert_eq!(app.part_draft.saved.len(), 1, "{}", app.message);
    let before = app.project.components.len();
    let place = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(place.symbol, SymbolPick::Drafted);
    assert_eq!(place.footprint, FootPick::Drafted);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("no part")?;
    assert_eq!(placed.pins.len(), 5);
    assert!(placed.library_footprint.is_some());
    let body: Value =
        serde_json::from_str(placed.field("body").ok_or("no body")?).map_err(|e| e.to_string())?;
    assert_eq!(body["family"], "sot");
    assert_eq!(
        body["height_mm"], 1.45,
        "the 3D body has the datasheet's height"
    );
    let draft = ina180()?;
    assert_placed_body_size_mm_matches_datasheet(&body, &draft)?;
    let record = app
        .project
        .library
        .parts
        .iter()
        .find(|p| Some(p.id) == placed.part)
        .ok_or("the part record is linked")?;
    assert_eq!(record.mpn, MPN);
    assert_eq!(record.pins.len(), 5);
    // The next time the same row is picked, the part is there already.
    pick(&ctx, &mut app)?;
    let place = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(place.symbol, SymbolPick::Drafted);
    Ok(())
}

#[test]
fn a_newcomer_must_find_a_value_the_page_text_does_not_hold() -> Result<(), String> {
    let (ctx, mut app) = opened()?;
    fill(&mut app)?;
    window(&mut app)?.draft.package.height.value = Some(Span::exact(1.2));
    compare_all(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert!(
        app.part_draft.saved.is_empty(),
        "a value not on its page blocks"
    );
    tap_id(&ctx, &mut app, "tab:Package")?;
    assert!(paints_text_tall(
        &ctx,
        &mut app,
        "The height is not in the text of page 40."
    )?);
    tap_id(&ctx, &mut app, "checkbox:I see Height on that page")?;
    let open = window(&mut app)?;
    assert!(
        !open.review.is_ticked(&open.draft, Section::Package),
        "the change reopens the page"
    );
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the package sizes with the datasheet",
    )?;
    tap_id(&ctx, &mut app, "tab:Pads")?;
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pads with the datasheet",
    )?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert_eq!(app.part_draft.saved.len(), 1, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_types_a_pin_and_a_size_and_turns_to_their_pages() -> Result<(), String> {
    let (ctx, mut app) = opened()?;
    tap_id(&ctx, &mut app, "button:Add pin")?;
    type_into(&ctx, &mut app, "textinput:Name in row #", "OUT")?;
    let open = window(&mut app)?;
    assert_eq!(open.draft.pins[0].name, "OUT");
    fill(&mut app)?;
    tap_id(&ctx, &mut app, "tab:Package")?;
    type_into(&ctx, &mut app, "textinput:Height", "0.9 to 1.45")?;
    let open = window(&mut app)?;
    assert_eq!(
        open.draft.package.height.value,
        Some(Span::between(0.9, 1.45))
    );
    tap_id(&ctx, &mut app, "button:Show Height in the datasheet")?;
    assert!(paints_text_tall(&ctx, &mut app, "of 53")?);
    assert_eq!(window(&mut app)?.shown_page(), Some(40));
    Ok(())
}

#[test]
fn a_newcomer_attaches_the_datasheet_in_the_browser() -> Result<(), String> {
    let (ctx, app) = found()?;
    let mut app = app.with_project_host(Box::new(pcbcraft_mcp::MemHost::new()));
    app.part_draft.test_loader = Some(Arc::new(|_| Err("refused".into())));
    pick(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Make from datasheet")?;
    tap_id(&ctx, &mut app, "button:Attach PDF")?;
    // The person picks the file while the window waits.
    let mut host = pcbcraft_mcp::MemHost::new();
    host.open_queue
        .push(("ina180.pdf".into(), sheet_for(&ina180()?)?));
    app.host = Box::new(host);
    let read = waits_until(&ctx, &mut app, |app| {
        app.part_draft.open.as_ref().is_some_and(|o| o.text_ready())
    });
    assert!(read, "the picked file is read");
    assert_eq!(window(&mut app)?.draft.sheet.name, "ina180.pdf");
    Ok(())
}

#[test]
fn saved_parts_survive_a_restart_and_unknown_entries_are_kept() -> Result<(), String> {
    let mut state = crate::part_draft::State::default();
    state.load(r#"[{"from": "a newer version"}]"#);
    assert!(state.saved.is_empty());
    let kept: Value = serde_json::from_str(&state.store()).map_err(|e| e.to_string())?;
    assert_eq!(kept, json!([{"from": "a newer version"}]));
    state.load("not json");
    assert_eq!(kept.to_string(), state.store());
    Ok(())
}

/// A model that gives the written answers, oldest first.
fn model(replies: &[&str]) -> Arc<MemProvider> {
    let replies = replies
        .iter()
        .map(|r| Ok(MemProvider::text_reply(r)))
        .collect();
    Arc::new(MemProvider::new(Protocol::OpenAi, replies))
}

#[test]
fn a_newcomer_has_a_model_fill_in_the_part_and_still_compares_it() -> Result<(), String> {
    let (ctx, mut app) = opened()?;
    let asked = model(&[PINS_REPLY, PACKAGE_REPLY, CIRCUIT_REPLY]);
    app.part_draft.test_model = Some(asked.clone());
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        tap_id(&ctx, &mut app, "button:Read with the assistant").is_err(),
        "nothing is sent before the person agrees"
    );
    tap_id(
        &ctx,
        &mut app,
        "checkbox:Send datasheet pages to test model",
    )?;
    tap_id(&ctx, &mut app, "button:Read with the assistant")?;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(asked.requests(), 3);
    let open = window(&mut app)?;
    assert_eq!(open.draft.pins.len(), 5, "{}", open.note);
    assert_eq!(open.draft.reader, "test model");
    assert_eq!(open.shown_page(), Some(4), "the pin table is on screen");
    assert_eq!(
        open.draft.package.pitch.value,
        Some(Span::exact(0.95)),
        "{}",
        open.note
    );
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert!(
        app.part_draft.saved.is_empty(),
        "an answer is never saved without the person"
    );
    compare_all(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert!(
        app.part_draft.saved.is_empty(),
        "the circuit is compared too"
    );
    tap_id(&ctx, &mut app, "tab:Circuit")?;
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the circuit with the datasheet",
    )?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    let open = app.part_draft.open.as_ref();
    let issues = open.map(|o| o.issues()).unwrap_or_default();
    assert_eq!(app.part_draft.saved.len(), 1, "{issues:?}");
    // Placing it offers the shunt and the bypass capacitor, and not the suggested filter.
    let parts = app.project.components.len();
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    let offer = draft.circuit.as_ref().ok_or("no circuit is offered")?;
    assert_eq!(offer.picked.len(), 2);
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), parts + 3, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_leaves_the_circuit_out() -> Result<(), String> {
    let (ctx, mut app) = opened()?;
    tap_id(&ctx, &mut app, "tab:Circuit")?;
    tap_id(&ctx, &mut app, "button:Add support part")?;
    let circuit = window(&mut app)?.draft.circuit.clone();
    assert_eq!(circuit.map(|c| c.parts.len()), Some(1));
    tap_id(&ctx, &mut app, "button:Leave the circuit out")?;
    assert_eq!(window(&mut app)?.draft.circuit, None);
    Ok(())
}

#[test]
fn scripted_assistant_drafts_part_review_blocks_place_then_places_after_accept()
-> Result<(), String> {
    let (ctx, mut app) = opened()?;
    let asked = model(&[
        PINS_REPLY,
        PACKAGE_REPLY,
        CIRCUIT_REPLY,
        PINS_REPLY,
        PACKAGE_REPLY,
        CIRCUIT_REPLY,
    ]);
    app.part_draft.test_model = Some(asked.clone());
    tap_id(
        &ctx,
        &mut app,
        "checkbox:Send datasheet pages to test model",
    )?;
    tap_id(&ctx, &mut app, "button:Read with the assistant")?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text_tall(&ctx, &mut app, "IN+")?,
        "the review table shows a pin name from the assistant"
    );
    let open = window(&mut app)?;
    assert_eq!(open.draft.pins.len(), 5);
    assert_eq!(open.draft.reader, "test model");
    let parts_before = app.project.components.len();
    assert!(
        tap_id(&ctx, &mut app, "button:Place").is_err(),
        "the place dialog is not on screen while the datasheet window is open"
    );
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert!(
        app.part_draft.saved.is_empty(),
        "save is refused before the person compares each page"
    );
    let before_review = app
        .distributor_place
        .draft
        .as_ref()
        .ok_or("the place dialog is open behind the datasheet window")?;
    assert!(
        before_review.drafted.is_none(),
        "the place dialog has no reviewed part yet"
    );
    assert_ne!(
        before_review.symbol,
        SymbolPick::Drafted,
        "the symbol pick is not the drafted part before review"
    );
    assert_ne!(
        before_review.footprint,
        FootPick::Drafted,
        "the footprint pick is not the drafted part before review"
    );
    tap_id(&ctx, &mut app, "button:Cancel")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.part_draft.open.is_none(),
        "closing the datasheet window returns to the place dialog"
    );
    let place_before_review = app
        .distributor_place
        .draft
        .as_ref()
        .ok_or("the place dialog is on screen again")?;
    assert!(
        place_before_review.drafted.is_none(),
        "the place dialog still has no reviewed part before review"
    );
    assert_ne!(place_before_review.symbol, SymbolPick::Drafted);
    assert_ne!(place_before_review.footprint, FootPick::Drafted);
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.components.len(),
        parts_before,
        "placement is refused before review"
    );
    tap_id(&ctx, &mut app, "button:Make from datasheet")?;
    let ready = waits_until(&ctx, &mut app, |app| {
        app.part_draft.open.as_ref().is_some_and(|o| o.text_ready())
    });
    assert!(ready, "the datasheet window opens again for review");
    tap_id(
        &ctx,
        &mut app,
        "checkbox:Send datasheet pages to test model",
    )?;
    tap_id(&ctx, &mut app, "button:Read with the assistant")?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, "tab:Circuit")?;
    tap_id(&ctx, &mut app, "button:Leave the circuit out")?;
    compare_all(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert_eq!(app.part_draft.saved.len(), 1, "{}", app.message);
    assert!(
        app.distributor_place
            .draft
            .as_ref()
            .and_then(|d| d.drafted.as_ref())
            .is_some(),
        "the reviewed part is offered in the place dialog"
    );
    let place = app
        .distributor_place
        .draft
        .as_ref()
        .ok_or("no place dialog")?;
    assert_eq!(place.symbol, SymbolPick::Drafted);
    assert_eq!(place.footprint, FootPick::Drafted);
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.components.len(),
        parts_before + 1,
        "placement works after review: {}",
        app.message
    );
    let record = app
        .project
        .library
        .parts
        .iter()
        .find(|p| p.mpn == MPN)
        .ok_or("the accepted part is in the library")?;
    assert!(record.datasheet.is_some(), "the source datasheet is kept");
    assert!(
        record
            .attribution
            .iter()
            .any(|line| line.contains("reviewed by a person")),
        "the part records that it was drafted and reviewed"
    );
    Ok(())
}

#[test]
fn draft_pins_and_pads_disagree_refused_with_reason() -> Result<(), String> {
    let (ctx, mut app) = opened()?;
    fill(&mut app)?;
    window(&mut app)?.draft.pins.pop();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    compare_all(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Save part")?;
    assert!(
        app.part_draft.saved.is_empty(),
        "accept is refused when pins and package disagree"
    );
    tap_id(&ctx, &mut app, "tab:Pins")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "The package has 5 leads")?,
        "the refusal names the mismatch between pins and the package"
    );
    Ok(())
}

#[test]
fn an_answer_that_cannot_be_used_leaves_the_values_alone() -> Result<(), String> {
    let (ctx, mut app) = opened()?;
    fill(&mut app)?;
    let before = window(&mut app)?.draft.pins.clone();
    app.part_draft.test_model = Some(model(&["I cannot help with that."]));
    tap_id(
        &ctx,
        &mut app,
        "checkbox:Send datasheet pages to test model",
    )?;
    tap_id(&ctx, &mut app, "button:Read with the assistant")?;
    assert!(paints_text_tall(
        &ctx,
        &mut app,
        "The model's answer was not used"
    )?);
    assert_eq!(window(&mut app)?.draft.pins, before);
    Ok(())
}
