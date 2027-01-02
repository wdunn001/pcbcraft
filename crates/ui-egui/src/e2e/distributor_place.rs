//! Stories for placing parts with the mouse from the parts list, and for placing a
//! distributor search result. Mouser and Digi-Key answers are recordings kept with the
//! library crate's tests and keys are fake values held in memory; no story reaches a host.
use super::super::*;
use super::board::right_click;
use super::support::*;
use crate::distributor_place::{FootPick, SymbolPick};
use crate::library_workspace::Active;
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore, keys};
use pcbcraft_library::distributor_place::PartShape;
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Answers the Mouser search with the recorded parts.
struct MouserRecorded;

/// Answers Digi-Key token and search calls from the library fixtures.
struct DigiKeyRecorded;

/// Contract: crates/platform/src/http.rs
impl HttpClient for DigiKeyRecorded {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        let (status, body) = if request.url.ends_with("/oauth2/token") {
            (
                200,
                include_bytes!("../../../library/tests/fixtures/sources/digikey_token.json")
                    .to_vec(),
            )
        } else if request.url.contains("/search/keyword") {
            let asks_for = |words: &str| {
                request
                    .body
                    .windows(words.len())
                    .any(|w| w == words.as_bytes())
            };
            let body: &[u8] = if asks_for("NE555P") {
                include_bytes!(
                    "../../../library/tests/fixtures/sources/digikey_search_variations.json"
                )
            } else if asks_for("RC0603FR-0710KL") {
                include_bytes!("../../../library/tests/fixtures/sources/digikey_search.json")
            } else {
                include_bytes!("../../../library/tests/fixtures/sources/digikey_search_place.json")
            };
            (200, body.to_vec())
        } else {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        };
        Ok(HttpResponse {
            status,
            headers: BTreeMap::new(),
            body,
        })
    }
}

/// Contract: crates/platform/src/http.rs
impl HttpClient for MouserRecorded {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if !request.url.starts_with("https://api.mouser.com/") {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        }
        Ok(HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: include_bytes!(
                "../../../library/tests/fixtures/sources/mouser_search_place.json"
            )
            .to_vec(),
        })
    }
}

const FAKE_DIGIKEY_ID: &str = "fake-client-id-0001";
const FAKE_DIGIKEY_SECRET: &str = "fake-client-secret-0001";

fn app_with_distributors(
    http: Arc<dyn HttpClient>,
    store: Arc<MemoryKeyStore>,
) -> Result<App, String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app =
        App::create(shared, Preferences::default(), None, None).with_distributors(http, store);
    app.refresh();
    Ok(app)
}

/// The sample design with the parts list beside the Schematic.
fn parts_list() -> Result<(egui::Context, App), String> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(keys::MOUSER_API_KEY, "fake-mouser-key")
        .map_err(|e| e.to_string())?;
    let mut app = app_with_distributors(Arc::new(MouserRecorded), store)?;
    app.tool_call("sample_design", json!({}));
    app.dock.roots = Some(Vec::new());
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((ctx, app))
}

/// The sample design with a Digi-Key key and no Mouser key.
fn parts_list_digikey() -> Result<(egui::Context, App), String> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(keys::DIGIKEY_CLIENT_ID, FAKE_DIGIKEY_ID)
        .map_err(|e| e.to_string())?;
    store
        .set(keys::DIGIKEY_CLIENT_SECRET, FAKE_DIGIKEY_SECRET)
        .map_err(|e| e.to_string())?;
    let mut app = app_with_distributors(Arc::new(DigiKeyRecorded), store)?;
    app.tool_call("sample_design", json!({}));
    app.dock.roots = Some(Vec::new());
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((ctx, app))
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    pointer_button(pos, egui::PointerButton::Primary, pressed)
}

fn pointer_button(pos: egui::Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Where the words of a row are painted.
fn row(ctx: &egui::Context, app: &mut App, label: &str) -> Result<egui::Pos2, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
        .ok_or_else(|| format!("no row called {label} is on screen"))
}

/// Where the name of the row that also shows `number` is painted.
///
/// A row clips its words to itself, so a search field that holds the same name never counts.
fn row_with_number(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
    number: &str,
) -> Result<egui::Pos2, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let texts = || {
        output.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some((shape.clip_rect, text)),
            _ => None,
        })
    };
    texts()
        .filter(|(_, text)| text.galley.text() == label)
        .find(|(clip, _)| {
            texts().any(|(other, text)| other == *clip && text.galley.text().contains(number))
        })
        .map(|(_, text)| text.pos + text.galley.size() / 2.0)
        .ok_or_else(|| format!("no row called {label} with the number {number} is on screen"))
}

/// Press on a row, move to `to` and let go.
fn drag_row(ctx: &egui::Context, app: &mut App, label: &str, to: egui::Pos2) -> Result<(), String> {
    let from = row(ctx, app, label)?;
    let none = egui::Modifiers::NONE;
    frame(ctx, app, vec![egui::Event::PointerMoved(from)], none);
    frame(ctx, app, vec![button(from, true)], none);
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 6.0);
        frame(ctx, app, vec![egui::Event::PointerMoved(at)], none);
    }
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(to), button(to, false)],
        none,
    );
    frame(ctx, app, vec![], none);
    Ok(())
}

/// A point on the drawing.
fn on_drawing(app: &App) -> egui::Pos2 {
    app.canvas_rect.center() + egui::vec2(60.0, 80.0)
}

/// Type the search and wait for the distributor's rows.
fn search(ctx: &egui::Context, app: &mut App, words: &str, row_name: &str) -> Result<(), String> {
    app.part_search = words.into();
    waits_until(ctx, app, |app| app.distributors_settled());
    assert!(
        waits_for_text(ctx, app, row_name)?,
        "the distributor lists {row_name}: {}",
        app.distributors_state()
    );
    Ok(())
}

fn drop_point(app: &App, screen: egui::Pos2) -> Point {
    canvas::snap(app.schematic.world(screen, app.canvas_rect))
}

/// Where a card place from its menu or double click lands on the schematic.
fn at_view_center(app: &App) -> Point {
    canvas::snap(app.schematic.center)
}

fn placed_at(app: &App, at: Point) -> Result<(), String> {
    let part = app.project.components.last().ok_or("nothing was placed")?;
    assert!(
        (part.position.x - at.x).abs() < 1e-6 && (part.position.y - at.y).abs() < 1e-6,
        "the part lands under the pointer: {:?} and {at:?}",
        part.position
    );
    Ok(())
}

/// Finish placing a matched resistor from the distributor dialog.
fn confirm_distributor_resistor(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    tap_id(ctx, app, "button:Place")?;
    Ok(())
}

#[test]
fn a_newcomer_clicks_a_row_and_then_clicks_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    let before = app.project.components.len();
    let card = row(&ctx, &mut app, "Resistor")?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        matches!(app.tool, Tool::Place(_)),
        "a click on the row arms placing: {:?}",
        app.tool
    );
    let at = on_drawing(&app);
    let expected = drop_point(&app, at);
    tap_at(&ctx, &mut app, at)?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "the click on the drawing places it: {}",
        app.message
    );
    placed_at(&app, expected)
}

/// Right click a search row and choose Place on schematic.
fn place_from_card_menu(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    let card = row(ctx, app, label)?;
    let secondary = egui::PointerButton::Secondary;
    let none = egui::Modifiers::NONE;
    frame(ctx, app, vec![egui::Event::PointerMoved(card)], none);
    frame(
        ctx,
        app,
        vec![
            egui::Event::PointerButton {
                pos: card,
                button: secondary,
                pressed: true,
                modifiers: none,
            },
            egui::Event::PointerButton {
                pos: card,
                button: secondary,
                pressed: false,
                modifiers: none,
            },
        ],
        none,
    );
    assert!(
        paints_text(ctx, app, "Place on schematic")?,
        "a right click on the row opens its menu: {}",
        app.message
    );
    authoring::tests::tap(ctx, app, "Place on schematic")?;
    frame(ctx, app, vec![], none);
    Ok(())
}

/// Confirm a matched resistor in the place dialog.
fn confirm_resistor_dialog(ctx: &egui::Context, app: &mut App, mpn: &str) -> Result<(), String> {
    assert!(
        waits_for_text(ctx, app, &format!("Place {mpn}"))?,
        "placing opens the dialog: {}",
        app.message
    );
    tap_id(ctx, app, "button:Place")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

#[test]
fn a_newcomer_places_a_distributor_part_from_its_menu_at_the_view_center() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-R10K")?;
    let before = app.project.components.len();
    let expected = at_view_center(&app);
    place_from_card_menu(&ctx, &mut app, "SAMPLE-R10K")?;
    confirm_resistor_dialog(&ctx, &mut app, "SAMPLE-R10K")?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "the menu entry places the part: {}",
        app.message
    );
    placed_at(&app, expected)
}

#[test]
fn a_newcomer_double_clicks_a_row_to_place_it() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    let before = app.project.components.len();
    let card = row(&ctx, &mut app, "Resistor")?;
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![egui::Event::PointerMoved(card)], none);
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![button(card, true)], none);
        frame(&ctx, &mut app, vec![button(card, false)], none);
    }
    frame(&ctx, &mut app, vec![], none);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "a double click places one part: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_double_clicks_a_distributor_row_to_place_it() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-R10K")?;
    let before = app.project.components.len();
    let card = row(&ctx, &mut app, "SAMPLE-R10K")?;
    let expected = at_view_center(&app);
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![egui::Event::PointerMoved(card)], none);
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![button(card, true)], none);
        frame(&ctx, &mut app, vec![button(card, false)], none);
    }
    frame(&ctx, &mut app, vec![], none);
    confirm_resistor_dialog(&ctx, &mut app, "SAMPLE-R10K")?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "a double click places one part: {}",
        app.message
    );
    placed_at(&app, expected)
}

#[test]
fn a_newcomer_places_a_distributor_part_with_its_numbers() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-LDO-33")?;
    let before = app.project.components.len();
    let card = row(&ctx, &mut app, "SAMPLE-LDO-33")?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place SAMPLE-LDO-33")?,
        "clicking the row opens the dialog: {}",
        app.message
    );
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Shape(PartShape::Numbered));
    assert_eq!(draft.footprint, FootPick::Matched);
    assert_eq!(draft.pins, 8);
    assert!(
        paints_text_tall(&ctx, &mut app, "The pinout of this part is not known here.")?,
        "the dialog says the pinout is unknown"
    );
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.components.len(),
        before,
        "nothing is placed before the pins are compared"
    );
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pins with the datasheet",
    )?;
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let part = app.project.components.last().ok_or("no part")?;
    assert_eq!(part.pins.len(), 8);
    assert_eq!(part.sourcing.mpn, "SAMPLE-LDO-33");
    assert_eq!(part.sourcing.manufacturer, "Sample Maker");
    assert_eq!(
        part.sourcing.supplier_number("Mouser"),
        Some("595-SAMPLE-LDO")
    );
    assert_eq!(part.value, "SAMPLE-LDO-33");
    assert!(
        part.fields
            .iter()
            .any(|f| f.key == "Price" && f.value == "0.45 USD at 1"),
        "the price goes onto the part: {:?}",
        part.fields
    );
    assert!(part.library_footprint.is_some(), "with its footprint");
    assert!(app.distributor_place.draft.is_none(), "the dialog closes");
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        before,
        "one undo takes it back"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_distributor_part_at_the_view_center() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-R10K")?;
    let before = app.project.components.len();
    let center = at_view_center(&app);
    let card = row(&ctx, &mut app, "SAMPLE-R10K")?;
    right_click(&ctx, &mut app, card);
    assert!(
        paints_text(&ctx, &mut app, "Place on schematic")?,
        "the row menu can place at the view center: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Place on schematic")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.distributor_place.draft.is_some(),
        "the menu opens the place dialog: {}",
        app.message
    );
    confirm_distributor_resistor(&ctx, &mut app)?;
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    placed_at(&app, center)
}

#[test]
fn a_newcomer_places_a_distributor_part_from_its_row_menu() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-LDO-33")?;
    let before = app.project.components.len();
    let card = row(&ctx, &mut app, "SAMPLE-LDO-33")?;
    right_click(&ctx, &mut app, card);
    assert!(
        paints_text(&ctx, &mut app, "Place on schematic")?,
        "the distributor row exposes place in its menu: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Place on schematic")?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place SAMPLE-LDO-33")?,
        "the menu opens the place dialog: {}",
        app.message
    );
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pins with the datasheet",
    )?;
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let part = app.project.components.last().ok_or("no part")?;
    assert_eq!(part.sourcing.mpn, "SAMPLE-LDO-33");
    Ok(())
}

#[test]
fn a_newcomer_double_clicks_a_distributor_row_on_the_library_tab_and_places_it_from_its_page()
-> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-R10K")?;
    app.change_tab(Tab::Library);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let before = app.project.components.len();
    let center = at_view_center(&app);
    let card = row(&ctx, &mut app, "SAMPLE-R10K")?;
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![egui::Event::PointerMoved(card)], none);
    frame(&ctx, &mut app, vec![button(card, true)], none);
    frame(&ctx, &mut app, vec![button(card, false)], none);
    frame(&ctx, &mut app, vec![], none);
    assert!(
        app.distributor_place.draft.is_none(),
        "one click on the Library tab opens the part, not the place dialog: {}",
        app.message
    );
    assert_eq!(
        app.project.components.len(),
        before,
        "one click on the Library tab does not place a part: {}",
        app.message
    );
    double_click_at(&ctx, &mut app, card)?;
    assert!(
        app.tab == Tab::Library && app.distributor_place.draft.is_none(),
        "a double click stays on the Library tab and opens no place dialog: {}",
        app.message
    );
    assert!(
        matches!(app.libws.active, Active::Part(i)
            if app.libws.parts.get(i).is_some_and(|p| p.card.name() == "SAMPLE-R10K")),
        "a double click shows the page of the part: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "button:Place in schematic")?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place SAMPLE-R10K")?,
        "the button on the page opens the place dialog: {}",
        app.message
    );
    confirm_distributor_resistor(&ctx, &mut app)?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "the page places one part: {}",
        app.message
    );
    placed_at(&app, center)
}

#[test]
fn a_newcomer_tells_digikey_variation_rows_apart_by_sku() -> Result<(), String> {
    let (ctx, mut app) = parts_list_digikey()?;
    search(&ctx, &mut app, "NE555P", "NE555P")?;
    assert!(
        paints_text(&ctx, &mut app, "296-NE555P-ND")?,
        "the first variation lists its SKU on the row: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "296-NE555PE3-ND")?,
        "the second variation lists its SKU on the row: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_parses_a_digikey_search_in_the_parts_list() -> Result<(), String> {
    let (ctx, mut app) = parts_list_digikey()?;
    search(&ctx, &mut app, "RC0603FR-0710KL", "RC0603FR-0710KL")?;
    let before = app.project.components.len();
    // The search field holds the same words, so the row is told apart by its order number.
    let card = row_with_number(&ctx, &mut app, "RC0603FR-0710KL", "311-10KLCT-ND")?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place RC0603FR-0710KL")?,
        "a Digi-Key row opens the place dialog: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let part = app.project.components.last().ok_or("no part")?;
    assert_eq!(part.sourcing.mpn, "RC0603FR-0710KL");
    assert_eq!(
        part.sourcing.supplier_number("Digi-Key"),
        Some("311-10KLCT-ND")
    );
    Ok(())
}

#[test]
fn a_newcomer_drags_a_distributor_diode_onto_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-D40")?;
    let before = app.project.components.len();
    let at = on_drawing(&app);
    let expected = drop_point(&app, at);
    drag_row(&ctx, &mut app, "SAMPLE-D40", at)?;
    let draft = app
        .distributor_place
        .draft
        .as_mut()
        .ok_or_else(|| format!("the drop opens no dialog: {}", app.message))?;
    assert_eq!(draft.symbol, SymbolPick::Shape(PartShape::Diode));
    assert_eq!(draft.order, 0, "no pin order is chosen for the person");
    draft.checked = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text_tall(&ctx, &mut app, "Choose the pin order from the datasheet.")?,
        "the dialog says what is missing"
    );
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), before);
    let draft = app.distributor_place.draft.as_mut().ok_or("no dialog")?;
    draft.order = 1;
    draft.checked = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let part = app.project.components.last().ok_or("no part")?;
    assert!(part.reference.starts_with('D'), "{}", part.reference);
    assert_eq!(part.pins[0].name, "K");
    placed_at(&app, expected)
}

#[test]
fn a_newcomer_picks_a_symbol_when_nothing_matches() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-WIDGET")?;
    let before = app.project.components.len();
    let card = row(&ctx, &mut app, "SAMPLE-WIDGET")?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place SAMPLE-WIDGET")?,
        "a part with no match still opens the dialog: {}",
        app.message
    );
    assert!(paints_text_tall(
        &ctx,
        &mut app,
        "Nothing was matched from the description."
    )?);
    assert!(paints_text_tall(&ctx, &mut app, "Import a file")?);
    let draft = app.distributor_place.draft.as_mut().ok_or("no dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Choose);
    assert_eq!(draft.footprint, FootPick::Without);
    draft.symbol = SymbolPick::Shape(PartShape::Numbered);
    draft.pins = 4;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pins with the datasheet",
    )?;
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let part = app.project.components.last().ok_or("no part")?;
    assert_eq!(part.pins.len(), 4);
    assert_eq!(part.sourcing.mpn, "SAMPLE-WIDGET");
    Ok(())
}

#[test]
fn a_newcomer_places_a_distributor_resistor_on_the_board() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    search(&ctx, &mut app, "sample", "SAMPLE-R10K")?;
    let before = app.project.board.footprints.len();
    let card = row(&ctx, &mut app, "SAMPLE-R10K")?;
    tap_at(&ctx, &mut app, card)?;
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Shape(PartShape::Resistor));
    assert_eq!(draft.value, "10k");
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.board.footprints.len(),
        before + 1,
        "{}",
        app.message
    );
    let part = app.project.components.last().ok_or("no part")?;
    assert_eq!(part.value, "10k");
    assert_eq!(
        part.sourcing.supplier_number("Mouser"),
        Some("000-SAMPLE-R10K")
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_digikey_distributor_resistor_on_the_board() -> Result<(), String> {
    let (ctx, mut app) = parts_list_digikey()?;
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    search(&ctx, &mut app, "sample", "SAMPLE-R10K")?;
    let before = app.project.board.footprints.len();
    let card = row(&ctx, &mut app, "SAMPLE-R10K")?;
    tap_at(&ctx, &mut app, card)?;
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Shape(PartShape::Resistor));
    assert_eq!(draft.value, "10k");
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.board.footprints.len(),
        before + 1,
        "{}",
        app.message
    );
    let part = app.project.components.last().ok_or("no part")?;
    assert_eq!(part.value, "10k");
    assert_eq!(
        part.sourcing.supplier_number("Digi-Key"),
        Some("000-SAMPLE-R10K-ND")
    );
    Ok(())
}

/// An installed library folder with the recorded symbols, searched for `LED`.
fn with_installed_library(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    let folder = std::env::temp_dir().join(format!("pcbcraft-mouse-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::write(
        folder.join("Device.kicad_sym"),
        include_str!("../../../library/tests/fixtures/device.kicad_sym"),
    )
    .map_err(|e| e.to_string())?;
    app.dock.roots = Some(vec![folder]);
    app.part_search = "LED".into();
    let listed = waits_until(ctx, app, |app| {
        app.dock.items.iter().any(|i| i.name == "LED") && app.distributors_settled()
    });
    assert!(listed, "the installed library lists its LED");
    Ok(())
}

/// Where the installed card's source badge is painted, which only that row has.
fn installed_row(ctx: &egui::Context, app: &mut App) -> Result<egui::Pos2, String> {
    assert!(
        waits_for_text(ctx, app, "Device")?,
        "the row names its library"
    );
    row(ctx, app, "Device")
}

#[test]
fn a_newcomer_places_an_installed_part_with_the_mouse() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    with_installed_library(&ctx, &mut app)?;
    let before = app.project.components.len();
    let card = installed_row(&ctx, &mut app)?;
    tap_at(&ctx, &mut app, card)?;
    let armed = waits_until(&ctx, &mut app, |app| {
        matches!(app.tool, Tool::LibraryPlace(..))
    });
    assert!(armed, "a click on the row arms placing: {}", app.message);
    let at = on_drawing(&app);
    let expected = drop_point(&app, at);
    tap_at(&ctx, &mut app, at)?;
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    placed_at(&app, expected)?;
    key(&ctx, &mut app, egui::Key::Escape);

    let at = app.canvas_rect.center() - egui::vec2(100.0, 60.0);
    let card = installed_row(&ctx, &mut app)?;
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![egui::Event::PointerMoved(card)], none);
    frame(&ctx, &mut app, vec![button(card, true)], none);
    for step in 1..=6 {
        let to = card + (at - card) * (step as f32 / 6.0);
        frame(&ctx, &mut app, vec![egui::Event::PointerMoved(to)], none);
    }
    frame(&ctx, &mut app, vec![button(at, false)], none);
    let dropped = waits_until(&ctx, &mut app, |app| {
        app.project.components.len() == before + 2
    });
    assert!(dropped, "dragging the row places it: {}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_chooses_snapmagic_part_in_distributor_placing_dialog() -> Result<(), String> {
    let (ctx, mut app) = parts_list()?;
    search(&ctx, &mut app, "sample", "SAMPLE-LDO-33")?;
    let card = row(&ctx, &mut app, "SAMPLE-LDO-33")?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        leftmost_painted_text_center_in_dialog(&ctx, &mut app, "SnapMagic", "distributor-place")?
            .is_some(),
        "the placing dialog links to SnapMagic search"
    );
    let snapmagic =
        leftmost_painted_text_center_in_dialog(&ctx, &mut app, "SnapMagic", "distributor-place")?
            .ok_or("the SnapMagic link is in the placing dialog")?;
    tap_at(&ctx, &mut app, snapmagic)?;
    let zip = pcbcraft_io::zip_entries(&[
        (
            "ZIP_U.kicad_sym".into(),
            b"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol \"ZIP_U\"
    (symbol \"ZIP_U_1_1\"
      (pin passive line (at 0 0 0) (length 2.54) (name \"A\") (number \"1\")))))"
                .to_vec(),
        ),
        (
            "ZIP_FP.kicad_mod".into(),
            b"(footprint \"ZIP_FP\" (layer \"F.Cu\")
  (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\")))"
                .to_vec(),
        ),
    ])?;
    assert!(
        app.import_part_archive("snapmagic.zip", &zip, None),
        "{}",
        app.message
    );
    let draft = app
        .distributor_place
        .draft
        .as_ref()
        .ok_or("placing dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Project("ZIP_U".into()));
    assert_eq!(draft.footprint, FootPick::Project("ZIP_FP".into()));
    let notice = app
        .project
        .library
        .notices
        .first()
        .ok_or("import records a source notice")?;
    assert!(
        notice.contains("SnapMagic") && notice.contains("SAMPLE-LDO-33"),
        "the notice names the service and part: {notice}"
    );
    Ok(())
}
