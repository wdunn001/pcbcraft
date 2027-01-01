//! Stories for LCSC catalogue drawings: search link in the library list and
//! product page plus part-service links in the distributor placing dialog.
use super::super::*;
use super::support::*;
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore, keys};
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use pcbcraft_library::lcsc::KEYWORD_SEARCH_URL;
use std::collections::BTreeMap;
use std::sync::Arc;

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20211014) (generator test)
  (symbol "ZIP_U"
    (symbol "ZIP_U_1_1"
      (pin passive line (at 0 0 0) (length 2.54) (name "A") (number "1")))))"#;

const FOOTPRINT: &str = r#"(footprint "ZIP_FP" (layer "F.Cu")
  (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;

struct RecordedLcsc;

/// Contract: crates/platform/src/http.rs
impl HttpClient for RecordedLcsc {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if request.url != KEYWORD_SEARCH_URL {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        }
        Ok(HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: include_bytes!("../../../library/tests/fixtures/sources/lcsc_search.json")
                .to_vec(),
        })
    }
}

fn lcsc_keys() -> Result<Arc<MemoryKeyStore>, String> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(keys::LCSC_API_KEY, "fake-lcsc-key")
        .map_err(|e| e.to_string())?;
    store
        .set(keys::LCSC_API_SECRET, "fake-lcsc-secret")
        .map_err(|e| e.to_string())?;
    Ok(store)
}

fn app_with_lcsc() -> Result<(egui::Context, App), String> {
    let store = lcsc_keys()?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_distributors(Arc::new(RecordedLcsc), store);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    Ok((ctx, app))
}

fn open_lcsc_placing_dialog(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    app.tool_call("sample_design", json!({}));
    app.dock.roots = Some(Vec::new());
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    app.change_tab(Tab::Schematic);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    app.part_search = "0402WGF5101TCE".into();
    waits_until(ctx, app, |app| app.distributors_settled());
    assert!(
        waits_for_text(ctx, app, "0402WGF5101TCE")?,
        "the LCSC answer lists the part: {}",
        app.distributors_state()
    );
    const CARD: &str = "0402WGF5101TCE, LCSC";
    let id = format!("button:{}", super::audit::fold_label(CARD));
    waits_for_control(ctx, app, &id)?;
    tap_id_in_left_dock(ctx, app, &id, CARD)?;
    assert!(
        waits_until(ctx, app, |app| app.distributor_place.draft.is_some()),
        "clicking the LCSC row opens placing: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_lcsc_part_service_links_on_the_library_tab() -> Result<(), String> {
    let (ctx, mut app) = app_with_lcsc()?;
    app.part_search = "0402".into();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(
            &ctx,
            &mut app,
            "For a drawing from a part service, download it there",
        )?,
        "part services are explained on the library tab: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "LCSC")?,
        "the LCSC search link is offered: {}",
        app.distributors_state()
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_the_distributor_dialog_for_an_lcsc_part() -> Result<(), String> {
    let (ctx, mut app) = app_with_lcsc()?;
    open_lcsc_placing_dialog(&ctx, &mut app)?;
    assert!(
        paints_text_tall(&ctx, &mut app, "LCSC product page")?,
        "the catalogue product link is shown"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "LCSC")?,
        "the LCSC search link is shown"
    );
    Ok(())
}

#[test]
fn a_newcomer_opening_the_lcsc_product_page_replaces_an_earlier_service_pick() -> Result<(), String>
{
    let (ctx, mut app) = app_with_lcsc()?;
    open_lcsc_placing_dialog(&ctx, &mut app)?;
    let _tall = TallScope::enter();
    for link in ["SnapMagic", "LCSC product page"] {
        let at = leftmost_painted_text_center_in_dialog(&ctx, &mut app, link, "distributor-place")?
            .ok_or_else(|| format!("the {link} link is in the placing dialog"))?;
        tap_at(&ctx, &mut app, at)?;
    }
    let zip = pcbcraft_io::zip_entries(&[
        ("ZIP_U.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        ("ZIP_FP.kicad_mod".into(), FOOTPRINT.as_bytes().to_vec()),
    ])?;
    assert!(
        app.import_part_archive("hand.zip", &zip, None),
        "{}",
        app.message
    );
    let notice = app
        .project
        .library
        .notices
        .first()
        .ok_or("import records a source notice")?;
    assert!(
        notice.contains("0402WGF5101TCE: downloaded by hand from LCSC"),
        "the notice names the site opened last and the part: {notice}"
    );
    Ok(())
}

#[test]
fn a_newcomer_importing_while_placing_an_lcsc_part_does_not_name_lcsc_in_the_notice()
-> Result<(), String> {
    let (ctx, mut app) = app_with_lcsc()?;
    open_lcsc_placing_dialog(&ctx, &mut app)?;
    assert!(
        app.distributor_place
            .draft
            .as_ref()
            .is_some_and(|d| d.part.source == "LCSC"),
        "the open placing row is from LCSC"
    );
    let zip = pcbcraft_io::zip_entries(&[
        ("ZIP_U.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        ("ZIP_FP.kicad_mod".into(), FOOTPRINT.as_bytes().to_vec()),
    ])?;
    assert!(
        app.import_part_archive("hand.zip", &zip, None),
        "{}",
        app.message
    );
    let notice = app.project.library.notices.first().ok_or_else(|| {
        format!(
            "no library notice after import: {:?}",
            app.project.library.notices
        )
    })?;
    assert!(
        notice.contains("downloaded by hand from a part service"),
        "import without a stated service keeps the neutral notice: {notice}"
    );
    assert!(
        !notice.contains("downloaded by hand from LCSC"),
        "the catalogue row must not tag where the zip came from: {notice}"
    );
    Ok(())
}
