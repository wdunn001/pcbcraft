//! Stories for shared part libraries. The repository is written here and answers over the same
//! transport as the open library; no story reaches a host.
use super::super::*;
use super::part_draft::{found, ina180, pick};
use super::support::*;
use crate::distributor_place::{FootPick, SymbolPick};
use pcbcraft_library::open_library::{FetchError, Fetcher, LISTING_TTL_SECS};
use pcbcraft_library::shared_parts::{INDEX_FILE, Repository, ReviewState};
use pcbcraft_mcp::MemHost;
use std::collections::BTreeMap;

const RECORD: &str = include_str!("../../../library/fixtures/shared_parts/part.json");
const SYMBOL: &str = include_str!("../../../library/fixtures/shared_parts/opa1.kicad_sym");
const FOOTPRINT: &str = include_str!("../../../library/fixtures/shared_parts/sot-23-5.kicad_mod");
const LIBRARY: &str = "https://raw.githubusercontent.com/wdunn001/pcbcraft-parts/main";

/// A repository with one part.
struct OnePart(BTreeMap<String, String>);

/// Contract: crates/library/src/open_library.rs
impl Fetcher for OnePart {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        match self.0.get(url) {
            Some(text) => Ok(text.clone().into_bytes()),
            None => Err(FetchError::NotFound),
        }
    }
}

/// A host with no files, as when nothing can be reached.
struct Gone;

/// Contract: crates/library/src/open_library.rs
impl Fetcher for Gone {
    fn get(&self, _url: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::Offline("no connection".into()))
    }
}

/// The repository, holding the part under `number`, with its record changed by `edit`.
fn repository(number: &str, edit: impl FnOnce(&mut Value)) -> Result<Box<OnePart>, String> {
    repository_state(number, "generated", edit)
}

fn repository_state(
    number: &str,
    state: &str,
    edit: impl FnOnce(&mut Value),
) -> Result<Box<OnePart>, String> {
    let mut record: Value = serde_json::from_str(RECORD).map_err(|e| e.to_string())?;
    record["part_number"] = number.into();
    record["state"] = state.into();
    edit(&mut record);
    let folder = "parts/texas-instruments/one";
    let index = json!({"version": 1, "parts": [{
        "manufacturer": "Texas Instruments", "part_number": number,
        "packages": ["SOT-23-5"], "state": state, "path": folder,
        "symbol": "one.kicad_sym", "footprint": "one.kicad_mod", "sha256": "1",
    }]});
    Ok(Box::new(OnePart(BTreeMap::from([
        (format!("{LIBRARY}/index.json"), index.to_string()),
        (format!("{LIBRARY}/{folder}/part.json"), record.to_string()),
        (
            format!("{LIBRARY}/{folder}/one.kicad_sym"),
            SYMBOL.to_owned(),
        ),
        (
            format!("{LIBRARY}/{folder}/one.kicad_mod"),
            FOOTPRINT.to_owned(),
        ),
    ]))))
}

/// Makes the saved shared index older than [`LISTING_TTL_SECS`] so a lookup asks the fetcher again.
fn age_shared_index_listing(dir: &std::path::Path) -> Result<(), String> {
    let repo = Repository::parse("https://github.com/wdunn001/pcbcraft-parts")
        .ok_or("the default shared library address does not parse")?;
    let cache_key = repo
        .address()
        .trim_start_matches("https://")
        .replace('/', "-");
    let mut path = dir.join("listings").join("shared-parts");
    for piece in format!("{cache_key}/{INDEX_FILE}").split('/') {
        path.push(piece);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("no cached index: {e}"))?;
    let (_, body) = text
        .split_once('\n')
        .ok_or("the cached index has no timestamp line")?;
    let old = pcbcraft_clock::unix_secs().saturating_sub(LISTING_TTL_SECS + 1);
    std::fs::write(&path, format!("{old}\n{body}"))
        .map_err(|e| format!("could not age the cached index: {e}"))?;
    Ok(())
}

/// The place dialog for the INA180 with the shared library's answer in.
fn asked(number: &str) -> Result<(egui::Context, App), String> {
    asked_with(number, |_| {})
}

fn asked_with(number: &str, edit: impl FnOnce(&mut Value)) -> Result<(egui::Context, App), String> {
    asked_with_state(number, "generated", edit)
}

fn same_package_dialog(state: &str) -> Result<(egui::Context, App), String> {
    let (ctx, mut app) = asked_with_state("SOMETHING-ELSE", state, |_| {})?;
    let lookup = app.shared_ask(
        &ctx,
        "Texas Instruments",
        "INA180A1IDBVR",
        "SOT-23-5".into(),
    );
    app.distributor_place
        .draft
        .as_mut()
        .ok_or("no dialog")?
        .shared = lookup;
    waits_until(&ctx, &mut app, |app| {
        app.distributor_place
            .draft
            .as_ref()
            .is_some_and(|d| d.shared.answer.is_some())
    });
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((ctx, app))
}

fn asked_with_state(
    number: &str,
    state: &str,
    edit: impl FnOnce(&mut Value),
) -> Result<(egui::Context, App), String> {
    let (ctx, mut app) = found()?;
    app.use_open_source(repository_state(number, state, edit)?, None);
    pick(&ctx, &mut app)?;
    waits_until(&ctx, &mut app, |app| {
        app.distributor_place
            .draft
            .as_ref()
            .is_some_and(|d| d.shared.answer.is_some())
    });
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((ctx, app))
}

/// Fill the undo stack so older steps drop on the next edit, as in a long session.
fn fill_undo_history(app: &mut App, steps: usize) -> Result<(), String> {
    let id = app
        .project
        .components
        .first()
        .map(|c| c.id)
        .ok_or("the sample design should carry a part")?;
    for n in 0..steps {
        app.run(
            "component.value",
            json!({"id": id, "value": format!("warm-{n}")}),
        );
    }
    let len = app
        .session
        .lock()
        .map_err(|_| "session lock")?
        .history_len();
    if len != steps {
        return Err(format!(
            "expected {steps} undo steps after warming the history, got {len}"
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_places_a_part_from_the_shared_library_after_comparing_it() -> Result<(), String> {
    let (ctx, mut app) = asked("INA180A1IDBVR")?;
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Drafted);
    assert_eq!(draft.footprint, FootPick::Drafted);
    for text in ["Found in wdunn001/pcbcraft-parts", "current shunt: 0.01"] {
        assert!(
            waits_for_text(&ctx, &mut app, text)?,
            "the dialog says {text}"
        );
    }
    let parts = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.components.len(),
        parts,
        "a part nobody checked is not placed before the pins are compared"
    );
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pins with the datasheet",
    )?;
    let wires = app.project.drawn_wires.len();
    let nets = app.project.nets.len();
    tap_id(&ctx, &mut app, "button:Place")?;
    // The part itself, and the one part its record says it needs.
    assert_eq!(app.project.components.len(), parts + 2, "{}", app.message);
    let placed = &app.project.components[parts];
    assert!(placed.library_footprint.is_some());
    let record = app.project.library.parts.last().ok_or("no part record")?;
    assert_eq!(record.requirements.len(), 2, "what it needs stays with it");
    assert!(
        app.project.drawn_wires.len() > wires || app.project.nets.len() > nets,
        "support parts bring wires or nets"
    );
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        parts,
        "one undo removes the part and its support parts"
    );
    assert_eq!(
        app.project.drawn_wires.len(),
        wires,
        "one undo removes the wires too"
    );
    assert_eq!(
        app.project.nets.len(),
        nets,
        "one undo removes the nets too"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_checked_shared_part_without_comparing_pins() -> Result<(), String> {
    let (ctx, mut app) = asked_with_state("INA180A1IDBVR", "checked", |_| {})?;
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Drafted);
    assert_eq!(draft.footprint, FootPick::Drafted);
    let answer = draft.shared.answer.as_ref().ok_or("no answer")?;
    let shared = answer.part.as_ref().ok_or("no shared part is offered")?;
    assert_eq!(
        shared.state,
        ReviewState::Checked,
        "the served part.json carries state checked"
    );
    assert!(
        !paints_text_tall(&ctx, &mut app, "I compared the pins with the datasheet")?,
        "a checked shared part does not ask for a pin compare tick"
    );
    assert!(
        !paints_text_tall(&ctx, &mut app, "Compare the pin numbers with the datasheet")?,
        "the unknown pinout warning stays hidden for a checked shared part"
    );
    let parts = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.components.len(),
        parts + 2,
        "one Place click places the part and what its record needs: {}",
        app.message
    );
    let placed = &app.project.components[parts];
    assert!(placed.library_footprint.is_some());
    Ok(())
}

#[test]
fn a_newcomer_undoes_a_shared_library_place_after_a_long_edit_history() -> Result<(), String> {
    let (ctx, mut app) = asked("INA180A1IDBVR")?;
    fill_undo_history(&mut app, 32)?;
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Drafted);
    assert_eq!(draft.footprint, FootPick::Drafted);
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pins with the datasheet",
    )?;
    let parts = app.project.components.len();
    let wires = app.project.drawn_wires.len();
    let nets = app.project.nets.len();
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), parts + 2, "{}", app.message);
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        parts,
        "one undo removes the part and its support parts after a full history"
    );
    assert_eq!(
        app.project.drawn_wires.len(),
        wires,
        "one undo removes the wires too after a full history"
    );
    assert_eq!(
        app.project.nets.len(),
        nets,
        "one undo removes the nets too after a full history"
    );
    Ok(())
}

#[test]
fn a_newcomer_undoes_a_shared_library_place_on_the_bottom_copper_layer() -> Result<(), String> {
    let (ctx, mut app) = asked("INA180A1IDBVR")?;
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(draft.symbol, SymbolPick::Drafted);
    assert_eq!(draft.footprint, FootPick::Drafted);
    app.change_tab(Tab::Pcb);
    app.route_layer = app.project.bottom_layer();
    assert!(
        app.route_on_bottom(),
        "the bottom copper layer should be active for routing"
    );
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pins with the datasheet",
    )?;
    let parts = app.project.components.len();
    let wires = app.project.drawn_wires.len();
    let nets = app.project.nets.len();
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), parts + 2, "{}", app.message);
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        parts,
        "one undo removes the part and its support parts on the bottom layer"
    );
    assert_eq!(
        app.project.drawn_wires.len(),
        wires,
        "one undo removes the wires too on the bottom layer"
    );
    assert_eq!(
        app.project.nets.len(),
        nets,
        "one undo removes the nets too on the bottom layer"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_an_amplifier_with_a_shunt_sized_for_their_current() -> Result<(), String> {
    let (ctx, mut app) = asked_with("INA180A1IDBVR", |record| {
        record["structure"]["positions"] = json!([
            {"id": "shunt", "role": "current shunt", "quantity": 1, "required": true,
             "requirement": {"class": "resistor.shunt"}, "pins": ["IN+", "IN-"],
             "value": "full scale / largest current", "page": 22},
            {"id": "bypass", "role": "bypass capacitor", "quantity": 1, "required": true,
             "requirement": {"class": "capacitor"}, "pins": ["VS", "GND"],
             "value": "100 nF", "page": 21},
            {"id": "filter", "role": "output capacitor", "quantity": 1, "required": false,
             "requirement": {"class": "capacitor"}, "pins": ["OUT", "GND"],
             "value": "10 nF", "page": 21},
        ]);
    })?;
    assert!(waits_for_text(&ctx, &mut app, "Parts to place with it")?);
    waits_until(&ctx, &mut app, |app| {
        app.distributor_place
            .draft
            .as_ref()
            .is_some_and(|d| d.circuit.as_ref().is_some_and(|o| o.picked.len() == 2))
    });
    const DIALOG_X: f32 = 560.0;
    assert!(
        scrolled_to_at(&ctx, &mut app, "bypass capacitor: 100nF", DIALOG_X)?,
        "the offer sizes the bypass capacitor from the record"
    );
    let draft = app.distributor_place.draft.as_mut().ok_or("no dialog")?;
    let offer = draft.circuit.as_mut().ok_or("no circuit is offered")?;
    assert_eq!(offer.picked.len(), 2, "only the required parts are ticked");
    offer.typed.insert("i_max".into(), 10.0);
    offer.typed.insert("p_max".into(), 0.5);
    assert!(
        scrolled_to_at(&ctx, &mut app, "current shunt: 0.005 ohm", DIALOG_X)?,
        "the shunt size follows the entered current and heat"
    );
    let parts = app.project.components.len();
    tap_id(
        &ctx,
        &mut app,
        "checkbox:I compared the pins with the datasheet",
    )?;
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(app.project.components.len(), parts + 3, "{}", app.message);
    let shunt = app
        .project
        .components
        .iter()
        .find(|c| c.field("Purpose") == Some("current shunt"))
        .ok_or("no shunt")?;
    assert_eq!(shunt.value, "0.005");
    assert!(
        shunt.pins.iter().all(|p| p.net.is_some()),
        "it is connected"
    );
    Ok(())
}

#[test]
fn a_part_in_the_same_package_only_offers_its_footprint() -> Result<(), String> {
    same_package_footprint_is_never_auto_picked()
}

#[test]
fn same_package_footprint_is_never_auto_picked() -> Result<(), String> {
    let (_, app) = same_package_dialog("generated")?;
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    let answer = draft.shared.answer.as_ref().ok_or("no answer")?;
    assert!(answer.part.is_none());
    assert!(answer.same_package.is_some());
    assert_ne!(draft.footprint, FootPick::Shared, "it is never picked");
    assert!(draft.drafted.is_none());
    Ok(())
}

#[test]
fn library_without_part_offers_same_package_footprint_from_another_part() -> Result<(), String> {
    let (ctx, mut app) = same_package_dialog("generated")?;
    for text in [
        "wdunn001/pcbcraft-parts does not have this part",
        "SOMETHING-ELSE",
    ] {
        assert!(
            waits_for_text(&ctx, &mut app, text)?,
            "the dialog says {text}"
        );
    }
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    let answer = draft.shared.answer.as_ref().ok_or("no answer")?;
    assert!(answer.same_package.is_some());
    Ok(())
}

#[test]
fn same_package_footprint_shows_generated_or_checked_label() -> Result<(), String> {
    let (ctx, mut app) = same_package_dialog("checked")?;
    assert!(
        waits_for_text(
            &ctx,
            &mut app,
            "A person has checked that footprint against the datasheet"
        )?,
        "the dialog names a checked footprint"
    );
    let (ctx, mut app) = same_package_dialog("generated")?;
    assert!(
        waits_for_text(
            &ctx,
            &mut app,
            "That footprint was made by a tool from the datasheet"
        )?,
        "the dialog names a generated footprint"
    );
    Ok(())
}

#[test]
fn generated_record_story_shows_expected_dialog_text() -> Result<(), String> {
    let (ctx, mut app) = same_package_dialog("generated")?;
    for text in [
        "wdunn001/pcbcraft-parts does not have this part",
        "That footprint was made by a tool from the datasheet and nobody has checked it yet",
    ] {
        assert!(
            waits_for_text(&ctx, &mut app, text)?,
            "the dialog says {text}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_keeps_an_imported_archive_when_a_shared_part_arrives_later() -> Result<(), String> {
    let (ctx, mut app) = asked("SOMETHING-ELSE")?;
    let zip = pcbcraft_io::zip_entries(&[
        ("one.kicad_sym".into(), SYMBOL.as_bytes().to_vec()),
        ("one.kicad_mod".into(), FOOTPRINT.as_bytes().to_vec()),
    ])?;
    assert!(
        app.import_part_archive("one.zip", &zip, None),
        "{}",
        app.message
    );
    // Now a library that does have the part answers.
    app.use_open_source(repository("INA180A1IDBVR", |_| {})?, None);
    let lookup = app.shared_ask(&ctx, "Texas Instruments", "INA180A1IDBVR", String::new());
    app.distributor_place
        .draft
        .as_mut()
        .ok_or("no dialog")?
        .shared = lookup;
    let answered = waits_until(&ctx, &mut app, |app| {
        app.distributor_place
            .draft
            .as_ref()
            .is_some_and(|d| d.shared.answer.is_some())
    });
    assert!(answered, "the shared library answers");
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert!(draft.drafted.is_some(), "the shared part is offered");
    assert!(
        matches!(draft.symbol, SymbolPick::Project(_)),
        "the imported symbol stays picked, not {:?}",
        draft.symbol
    );
    assert!(
        matches!(draft.footprint, FootPick::Project(_)),
        "the imported footprint stays picked, not {:?}",
        draft.footprint
    );
    Ok(())
}

#[test]
fn a_newcomer_without_a_connection_still_finds_parts_read_before() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("pcbcraft-shared-offline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (ctx, mut app) = found()?;
    app.use_open_source(repository("INA180A1IDBVR", |_| {})?, Some(dir.clone()));
    pick(&ctx, &mut app)?;
    let warmed = waits_until(&ctx, &mut app, |app| {
        app.distributor_place
            .draft
            .as_ref()
            .is_some_and(|d| d.shared.answer.is_some())
    });
    assert!(warmed, "the shared library answers while online");
    let part = app
        .distributor_place
        .draft
        .as_ref()
        .ok_or("no dialog")?
        .part
        .clone();
    tap_id(&ctx, &mut app, "button:Cancel")?;
    assert!(
        app.distributor_place.draft.is_none(),
        "the place dialog is closed before going offline"
    );
    age_shared_index_listing(&dir)?;
    app.use_open_source(Box::new(Gone), Some(dir));
    app.distributor_place_open(&ctx, part, "schematic", app.schematic.center, None);
    let answered = waits_until(&ctx, &mut app, |app| {
        app.distributor_place
            .draft
            .as_ref()
            .is_some_and(|d| d.shared.answer.as_ref().is_some_and(|a| a.part.is_some()))
    });
    assert!(
        answered,
        "offline, the last index and parts read before still answer"
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_and_removes_a_shared_library() -> Result<(), String> {
    let (ctx, mut app) = found()?;
    app.shared_library.window = true;
    let typed = |app: &App| app.preferences.shared_libraries.clone();
    assert_eq!(typed(&app).len(), 1);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    for (address, kept) in [
        ("https://example.invalid/a/b", 1),
        ("https://gitlab.com/someone/parts", 2),
        ("https://gitlab.com/someone/parts", 2),
    ] {
        app.shared_library.typed = address.to_owned();
        tap_id(&ctx, &mut app, "button:Add")?;
        assert_eq!(typed(&app).len(), kept, "{address}");
    }
    assert!(!app.shared_library.error.is_empty(), "twice is refused");
    tap_id(
        &ctx,
        &mut app,
        "button:Remove github.com/wdunn#/pcbcraft-parts",
    )?;
    assert_eq!(typed(&app), ["https://gitlab.com/someone/parts"]);
    tap_id(&ctx, &mut app, "button:Done")?;
    assert!(!app.shared_library.window);
    Ok(())
}

#[test]
fn a_newcomer_writes_a_part_of_their_own_for_a_shared_library() -> Result<(), String> {
    let (ctx, mut app) = found()?;
    let draft = ina180()?;
    let (Some(symbol), Some(footprint)) = pcbcraft_library::part_draft::preview(&draft) else {
        return Err("the sample part does not draw".into());
    };
    let mut made = pcbcraft_library::shared_parts::SharedPart::read(
        &RECORD.replace("SM-OPA1", &draft.mpn),
        SYMBOL,
        FOOTPRINT,
    )?
    .made;
    (made.symbol, made.footprint) = (symbol, footprint);
    made.part.manufacturer = draft.manufacturer.clone();
    let symbol_file = format!("{}.kicad_sym", draft.mpn.to_ascii_lowercase());
    let footprint_file = format!("{}.kicad_mod", made.footprint.name.to_ascii_lowercase());
    app.part_draft
        .keep(crate::part_draft::Saved { draft, made });
    pick(&ctx, &mut app)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // On the desktop the files go below a folder the person picks.
    tap_id(&ctx, &mut app, "button:Save for a shared library")?;
    assert!(app.chooser_open());
    let folder = std::env::temp_dir().join(format!("pcbcraft-shared-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let chosen = folder.to_string_lossy().into_owned();
    app.shared_write(&chosen);
    let part = folder.join("parts/texas-instruments/ina180a1idbvr");
    let files = std::fs::read_dir(&part).map_err(|e| e.to_string())?.count();
    let message = app.message.clone();
    let record = std::fs::read_to_string(part.join("part.json")).map_err(|e| e.to_string())?;
    let symbol = std::fs::read_to_string(part.join(symbol_file)).map_err(|e| e.to_string())?;
    let footprint =
        std::fs::read_to_string(part.join(footprint_file)).map_err(|e| e.to_string())?;
    let read = pcbcraft_library::shared_parts::SharedPart::read(&record, &symbol, &footprint)?;
    std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())?;
    assert_eq!(files, 3, "record, symbol and footprint");
    assert_eq!(read.made.part.mpn, "INA180A1IDBVR");
    assert!(message.contains("Nothing was sent"), "{message}");
    Ok(())
}

#[test]
fn the_browser_downloads_the_files_as_one_archive() -> Result<(), String> {
    let (_, mut app) = found()?;
    app.host = Box::new(MemHost::default());
    let draft = ina180()?;
    let (Some(symbol), Some(footprint)) = pcbcraft_library::part_draft::preview(&draft) else {
        return Err("the sample part does not draw".into());
    };
    let mut made = pcbcraft_library::shared_parts::SharedPart::read(
        &RECORD.replace("SM-OPA1", &draft.mpn),
        SYMBOL,
        FOOTPRINT,
    )?
    .made;
    (made.symbol, made.footprint) = (symbol, footprint);
    app.shared_export(&crate::part_draft::Saved { draft, made }, "SOT-23-5");
    assert!(app.message.contains("ina180a1idbvr.zip"), "{}", app.message);
    Ok(())
}
