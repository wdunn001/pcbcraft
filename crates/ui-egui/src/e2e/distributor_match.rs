//! Stories for matching a distributor part against libraries: an installed
//! footprint chosen by package, and an ESP32 module fetched from the open
//! library. Every answer is a fixture held here; no story reaches a host.
use super::super::*;
use super::support::*;
use crate::distributor_place::{FootPick, SymbolPick};
use pcbcraft_library::open_library::{FetchError, Fetcher};
use pcbcraft_library::sources::PartResult;

fn pads(name: &str, count: usize) -> String {
    let pads: String = (1..=count)
        .map(|n| {
            format!(
                "(pad \"{n}\" smd rect (at {} {}) (size 0.6 0.4) (layers \"F.Cu\"))",
                if n <= count.div_ceil(2) { -3 } else { 3 },
                (n % count.div_ceil(2)) as f64 * 1.27
            )
        })
        .collect();
    format!("(footprint \"{name}\" (layer \"F.Cu\") {pads})")
}

const MODULE: &str = r#"(kicad_symbol_lib (version 20241209) (generator "story")
 (symbol "ESP32-WROOM-32E" (property "Reference" "U" (at 0 0 0))
  (property "Footprint" "RF_Module:ESP32-WROOM-32E" (at 0 0 0))
  (symbol "ESP32-WROOM-32E_1_1"
   (pin power_in line (at -5.08 0 0) (length 2.54) (name "GND") (number "1"))
   (pin power_in line (at -5.08 -2.54 0) (length 2.54) (name "3V3") (number "2"))
   (pin input line (at 5.08 0 180) (length 2.54) (name "EN") (number "3")))))"#;

/// The open library with one module in it.
struct OneModule;

/// Contract: crates/library/src/open_library.rs
impl Fetcher for OneModule {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let tree = |names: &[(&str, &str)]| {
            let items: Vec<Value> = names
                .iter()
                .map(|(path, kind)| {
                    let name = path.rsplit('/').next().unwrap_or(path);
                    json!({"id": "0123456789abcdef", "name": name, "type": kind, "path": path})
                })
                .collect();
            Value::Array(items).to_string().into_bytes()
        };
        let symbols = url.contains("kicad-symbols");
        if url.contains("/repository/commits/") {
            return Ok(br#"{"id":"0123456789abcdef"}"#.to_vec());
        }
        if url.contains("/repository/files/") {
            return Ok(if symbols {
                MODULE.as_bytes().to_vec()
            } else {
                pads("ESP32-WROOM-32E", 3).into_bytes()
            });
        }
        if url.contains("path=RF_Module.kicad_symdir") {
            return Ok(tree(&[(
                "RF_Module.kicad_symdir/ESP32-WROOM-32E.kicad_sym",
                "blob",
            )]));
        }
        if url.contains("path=RF_Module.pretty") {
            return Ok(tree(&[(
                "RF_Module.pretty/ESP32-WROOM-32E.kicad_mod",
                "blob",
            )]));
        }
        if url.contains("path=") {
            return Ok(tree(&[]));
        }
        Ok(if symbols {
            tree(&[("RF_Module.kicad_symdir", "tree")])
        } else {
            tree(&[("RF_Module.pretty", "tree")])
        })
    }
}

fn part(mpn: &str, description: &str) -> PartResult {
    PartResult {
        source: "Mouser".into(),
        mpn: mpn.into(),
        manufacturer: "Sample Maker".into(),
        description: description.into(),
        kind: String::new(),
        distributor: "Mouser".into(),
        sku: "1-X".into(),
        stock: 1,
        price_breaks: vec![],
        lifecycle: String::new(),
        datasheet_url: String::new(),
        product_url: String::new(),
        retrieved_at: 0,
        package: String::new(),
    }
}

fn open_for(app: &mut App, ctx: &egui::Context, part: PartResult) {
    app.distributor_place_open(ctx, part, "board", Point::new(20.0, 20.0), None);
}

fn app_with(roots: Vec<std::path::PathBuf>) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.dock.roots = Some(roots);
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    (ctx, app)
}

#[test]
fn a_newcomer_gets_an_esp32_module_from_the_open_library_and_places_it() -> Result<(), String> {
    let (ctx, mut app) = app_with(vec![]);
    app.use_open_source(Box::new(OneModule), None);
    open_for(
        &mut app,
        &ctx,
        part("ESP32-WROOM-32E-N4", "RF TXRX MODULE BT TRACE ANT SMD"),
    );
    assert!(
        waits_for_text(&ctx, &mut app, "Get RF_Module/ESP32-WROOM-32E")?,
        "the module is offered"
    );
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(draft.footprint, FootPick::Choose, "nothing is guessed");
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Get RF_Module/ESP32-WROOM-32E",
        egui::Modifiers::NONE,
    )?;
    let fetched = waits_until(&ctx, &mut app, |app| {
        app.distributor_place.draft.as_ref().is_some_and(|d| {
            d.symbol == SymbolPick::Installed("ESP32-WROOM-32E".into())
                && d.footprint == FootPick::Installed("ESP32-WROOM-32E".into())
        })
    });
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert!(
        fetched,
        "one click picks the symbol and its footprint: {} {:?} {:?}",
        draft.note, draft.symbol, draft.footprint
    );
    let before = app.project.board.footprints.len();
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pins with the datasheet",
    )?;
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.board.footprints.len(),
        before + 1,
        "{}",
        app.message
    );
    assert!(
        !app.project.library.notices.is_empty(),
        "the licence notice comes with it"
    );
    Ok(())
}

#[test]
fn a_newcomer_leaves_the_footprint_unpicked_for_ambiguous_sixteen_pin_soic() -> Result<(), String> {
    let (ctx, mut app) = app_with(vec![]);
    open_for(
        &mut app,
        &ctx,
        part("SAMPLE-SHIFT", "IC SHIFT REGISTER 8BIT 16SOIC"),
    );
    assert!(waits_for_text(&ctx, &mut app, "Place SAMPLE-SHIFT")?);
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(
        draft.footprint,
        FootPick::Choose,
        "sixteen pin small outline without a stated body width stays unpicked"
    );
    Ok(())
}

#[test]
fn a_newcomer_gets_the_installed_footprint_for_the_stated_package() -> Result<(), String> {
    let folder = std::env::temp_dir().join(format!("pcbcraft-match-{}", std::process::id()));
    let library = folder.join("Package_SO.pretty");
    std::fs::create_dir_all(&library).map_err(|e| e.to_string())?;
    for name in ["SOIC-8_3.9x4.9mm_P1.27mm", "SOIC-8_5.3x5.3mm_P1.27mm"] {
        std::fs::write(library.join(format!("{name}.kicad_mod")), pads(name, 8))
            .map_err(|e| e.to_string())?;
    }
    let (ctx, mut app) = app_with(vec![folder]);
    open_for(
        &mut app,
        &ctx,
        part("SAMPLE-OPAMP", "IC OPAMP 2 CIRCUIT 8SOIC"),
    );
    let picked = waits_until(&ctx, &mut app, |app| {
        app.distributor_place
            .draft
            .as_ref()
            .is_some_and(|d| d.footprint == FootPick::Installed("SOIC-8_3.9x4.9mm_P1.27mm".into()))
    });
    assert!(
        picked,
        "the narrow body is the one installed pattern for it"
    );
    Ok(())
}
