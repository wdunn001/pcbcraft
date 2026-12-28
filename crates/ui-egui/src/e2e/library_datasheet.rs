//! Stories for the Library tab Datasheet page: reading a PDF, searching it and copying text.
//!
//! Context: issue #713. A newcomer opens a part in the Library tab, picks the Datasheet page and
//! reads the datasheet beside the details. The PDFs are drawn in code by the datasheet crate and
//! saved in a temporary folder; nothing is fetched.
use super::super::*;
use super::support::*;
use pcbcraft_datasheet::fixtures;

/// The id of the browser card of the built-in resistor.
const RESISTOR_CARD: &str = "button:Resistor, Built in \u{b7} MIT OR Apache-#.#";
/// Reader slot key for the built-in resistor in the practice design.
const RESISTOR_SLOT: &str = "built-in/resistor";

/// The Library tab on the Datasheet page of the resistor, with the named fixture PDF open.
///
/// The PDF is saved in a folder that lives as long as the returned guard, the resistor's
/// Datasheet field points at it, and the person presses Read here.
fn reading(fixture: &str) -> Result<(egui::Context, App, tempfile::TempDir), String> {
    let bytes = fixtures::all()
        .into_iter()
        .find(|f| f.name == fixture)
        .map(|f| f.bytes)
        .ok_or("the fixture PDF exists")?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("part.pdf");
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let url = format!("file:///{}", path.display().to_string().replace('\\', "/"));
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let resistor = app
        .project
        .components
        .iter()
        .find(|c| c.reference.starts_with('R'))
        .map(|c| c.id)
        .ok_or("the practice design carries a resistor")?;
    app.tool_call(
        "component.field",
        json!({"id": resistor, "key": "Datasheet", "value": url}),
    );
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    tap_id(&ctx, &mut app, "tab:Datasheet")?;
    tap_id(&ctx, &mut app, "button:Read here")?;
    if !app.libws.datasheet.single()?.is_open() {
        return Err("Read here should open the PDF".into());
    }
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    Ok((ctx, app, dir))
}

/// Press, drag across the page and let go, like a hand selecting text.
fn drag_across_page(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    let _tall = TallScope::enter();
    let page = super::audit::controls(ctx, app)
        .into_iter()
        .find(|c| c.id.as_deref() == Some("button:Datasheet page"))
        .map(|c| c.rect)
        .ok_or("the datasheet page is on screen")?;
    let from = page.min + (page.max - page.min) * 0.1;
    let to = page.min + (page.max - page.min) * 0.9;
    let mouse = |pos: egui::Pos2, pressed: Option<bool>| {
        let mut events = vec![egui::Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        events
    };
    frame(ctx, app, mouse(from, None), egui::Modifiers::NONE);
    frame(ctx, app, mouse(from, Some(true)), egui::Modifiers::NONE);
    for step in 1..=4 {
        let pos = from + (to - from) * (step as f32 / 4.0);
        frame(ctx, app, mouse(pos, None), egui::Modifiers::NONE);
    }
    frame(ctx, app, mouse(to, Some(false)), egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

#[test]
fn a_newcomer_turns_the_pages_of_a_datasheet_in_the_library_tab() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("two-pages.pdf")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Page 1 of 2")?,
        "the reader says which page is on show"
    );
    tap_id(&ctx, &mut app, "button:Next page")?;
    assert_eq!(
        app.libws.datasheet.single()?.page,
        1,
        "Next page shows page two"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Page 2 of 2")?,
        "the page count follows"
    );
    tap_id(&ctx, &mut app, "button:Previous page")?;
    assert_eq!(
        app.libws.datasheet.single()?.page,
        0,
        "Previous page goes back"
    );
    Ok(())
}

#[test]
fn a_newcomer_searches_a_datasheet_and_steps_through_the_results() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("two-pages.pdf")?;
    type_into(&ctx, &mut app, "textinput:Search the datasheet", "Pin")?;
    tap_id(&ctx, &mut app, "button:Find")?;
    let total = app.libws.datasheet.single()?.search.count();
    assert!(total >= 1, "the word Pin is in the datasheet");
    assert!(
        paints_text_tall(&ctx, &mut app, &format!("1 of {total} results"))?,
        "the reader counts the results"
    );
    tap_id(&ctx, &mut app, "button:Next result")?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("{} of {total} results", 1 % total + 1)
        )?,
        "Next result moves to the following one"
    );
    tap_id(&ctx, &mut app, "button:Previous result")?;
    assert_eq!(
        app.libws.datasheet.single()?.search.active,
        0,
        "Previous goes back"
    );
    type_into(&ctx, &mut app, "textinput:Search the datasheet", "Absolute")?;
    tap_id(&ctx, &mut app, "button:Find")?;
    assert_eq!(
        app.libws.datasheet.single()?.page,
        1,
        "a result on page two shows page two"
    );
    type_into(&ctx, &mut app, "textinput:Search the datasheet", "zzzqx")?;
    tap_id(&ctx, &mut app, "button:Find")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "No results.")?,
        "words that are not there are said to have no results"
    );
    Ok(())
}

#[test]
fn a_newcomer_selects_datasheet_text_and_copies_it() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("text-one-page.pdf")?;
    assert!(
        !on_screen(&ctx, &mut app, "button:Copy"),
        "Copy waits until some text is selected"
    );
    drag_across_page(&ctx, &mut app)?;
    let chosen = app.libws.datasheet.single()?.selected();
    assert!(
        chosen.contains("LM317"),
        "dragging across the page selects its words in reading order: {chosen}"
    );
    let mut copied = false;
    {
        let _tall = TallScope::enter();
        let pos = interactive_rects(&ctx, &mut app)
            .into_iter()
            .find(|(n, _)| n == "Button Copy")
            .map(|(_, r)| r.center())
            .ok_or("Copy is on screen")?;
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(pos)],
            egui::Modifiers::NONE,
        );
        for pressed in [true, false] {
            let out = frame(
                &ctx,
                &mut app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
            copied |= out
                .platform_output
                .commands
                .iter()
                .any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t.contains("LM317")));
        }
    }
    assert!(copied, "Copy puts the selected words on the clipboard");
    Ok(())
}

#[test]
fn a_newcomer_is_told_when_a_datasheet_page_has_no_text() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("ink-only.pdf")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "This page has no text to select or search.")?,
        "a page of pictures says it has no text"
    );
    Ok(())
}

#[test]
fn a_newcomer_closes_the_datasheet_reader_and_keeps_the_link_page() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("text-one-page.pdf")?;
    tap_id(&ctx, &mut app, "button:Close")?;
    assert!(
        !app.libws.datasheet.single()?.is_open(),
        "Close shuts the document"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Details for this part")?,
        "the details stay on the page"
    );
    Ok(())
}

#[test]
fn a_newcomer_clicks_a_datasheet_value_and_sees_where_it_was_read() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("two-pages.pdf")?;
    assert!(
        !on_screen(&ctx, &mut app, "button:VDD: #.# V"),
        "no value is listed before the datasheet has been read for values"
    );
    let document: serde_json::Value = serde_json::from_str(include_str!(
        "../../../library/tests/fixtures/datasheet_extract/sample_text_doc.json"
    ))
    .map_err(|e| e.to_string())?;
    if !app.tool_call(
        "datasheet.extract",
        json!({"part": "datasheet", "document": document}),
    ) {
        return Err("the sample datasheet text should extract".into());
    }
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text_tall(&ctx, &mut app, "Values read from the datasheet")?,
        "the page lists the values that were read"
    );
    assert!(
        !app.datasheet_pane.is_open(),
        "the reader window stays shut until a value is pressed"
    );
    tap_id(&ctx, &mut app, "button:VDD: #.# V")?;
    assert!(
        app.datasheet_pane.is_open(),
        "pressing a value opens the datasheet window"
    );
    let (page, rect) = app
        .datasheet_pane
        .flash_rect()
        .ok_or("the source rectangle should be flashing")?;
    assert_eq!(page, 1, "the window shows the page the value sits on");
    assert!(
        rect[2] > rect[0] && rect[3] > rect[1],
        "the flash covers a real rectangle: {rect:?}"
    );
    Ok(())
}

const LED_CARD: &str = "button:LED, Built in \u{b7} MIT OR Apache-#.#";
const DIODE_CARD: &str = "button:Protection diode, Built in \u{b7} MIT OR Apache-#.#";

fn fixture_bytes(name: &str) -> Result<Vec<u8>, String> {
    fixtures::all()
        .into_iter()
        .find(|f| f.name == name)
        .map(|f| f.bytes)
        .ok_or_else(|| format!("the fixture PDF {name} exists"))
}

fn local_file_url(dir: &std::path::Path, file_name: &str, bytes: &[u8]) -> Result<String, String> {
    let path = dir.join(file_name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(format!(
        "file:///{}",
        path.display().to_string().replace('\\', "/")
    ))
}

/// Two open parts with the same local PDF loaded in each reader.
fn two_readers_open(fixture: &str) -> Result<(egui::Context, App, tempfile::TempDir), String> {
    let (ctx, mut app, dir) = reading(fixture)?;
    let url = {
        let viewer = app.libws.datasheet.single()?;
        viewer.owner.clone()
    };
    tap_id(&ctx, &mut app, LED_CARD)?;
    tap_id(&ctx, &mut app, "tab:Datasheet")?;
    {
        let led = app
            .project
            .components
            .iter()
            .find(|c| c.kind == "led")
            .map(|c| c.id)
            .ok_or("the practice design carries an LED")?;
        app.tool_call(
            "component.field",
            json!({"id": led, "key": "Datasheet", "value": url}),
        );
    }
    tap_id(&ctx, &mut app, "button:Read here")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    Ok((ctx, app, dir))
}

#[test]
fn closing_a_tab_frees_its_textures() -> Result<(), String> {
    let (ctx, mut app, _dir) = two_readers_open("two-pages.pdf")?;
    let led_key = "built-in/led";
    let resistor_key = "built-in/resistor";
    assert!(
        app.libws.datasheet.holds_reader(led_key) && app.libws.datasheet.holds_reader(resistor_key),
        "both open tabs keep a reader slot"
    );
    let led_textures = app.libws.datasheet.texture_count_for(led_key);
    let resistor_textures = app.libws.datasheet.texture_count_for(resistor_key);
    assert!(
        led_textures > 0 && resistor_textures > 0,
        "each reader caches page textures: led {led_textures}, resistor {resistor_textures}"
    );
    let before = app.libws.datasheet.texture_total();
    tap_id(&ctx, &mut app, "button:Close part")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !app.libws.datasheet.holds_reader(led_key),
        "closing the LED tab drops its reader slot"
    );
    assert!(
        app.libws.datasheet.holds_reader(resistor_key),
        "the resistor reader stays open"
    );
    assert_eq!(
        app.libws.datasheet.texture_count_for(resistor_key),
        resistor_textures,
        "the other tab's textures are unchanged"
    );
    let after = app.libws.datasheet.texture_total();
    assert!(
        after < before && after == resistor_textures,
        "closing a part tab should drop only its reader textures: {before} -> {after}"
    );
    Ok(())
}

#[test]
fn split_view_shows_three_parts_side_by_side() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("text-one-page.pdf")?;
    tap_id(&ctx, &mut app, LED_CARD)?;
    tap_id(&ctx, &mut app, DIODE_CARD)?;
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    tap_id(&ctx, &mut app, "tab:Datasheet")?;
    tap_segment(&ctx, &mut app, "One", 0.0, f32::INFINITY, 2, 3)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.libws.parts.len(),
        3,
        "three parts should stay open as tabs"
    );
    assert_eq!(app.libws.datasheet.split, 3, "three columns are chosen");
    assert!(
        paints_text_tall(&ctx, &mut app, "Datasheet: Resistor")?
            && paints_text_tall(&ctx, &mut app, "Datasheet: LED")?
            && paints_text_tall(&ctx, &mut app, "Datasheet: Protection diode")?,
        "split view titles each reader column"
    );
    Ok(())
}

#[test]
fn a_split_column_reads_its_file_only_when_asked() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("text-one-page.pdf")?;
    let url = app.libws.datasheet.single()?.owner.clone();
    let led = app
        .project
        .components
        .iter()
        .find(|c| c.kind == "led")
        .map(|c| c.id)
        .ok_or("the practice design carries an LED")?;
    app.tool_call(
        "component.field",
        json!({"id": led, "key": "Datasheet", "value": url}),
    );
    tap_id(&ctx, &mut app, LED_CARD)?;
    tap_id(&ctx, &mut app, DIODE_CARD)?;
    tap_id(&ctx, &mut app, "tab:Datasheet")?;
    tap_segment(&ctx, &mut app, "One", 0.0, f32::INFINITY, 1, 3)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let key = app
        .libws
        .parts
        .get(1)
        .map(|p| p.card.key())
        .ok_or("the LED is the second tab")?;
    assert!(
        !app.libws.datasheet.slot(&key).is_open(),
        "showing a column reads no file"
    );
    tap_id(&ctx, &mut app, "button:Read here, LED")?;
    assert!(
        app.libws.datasheet.slot(&key).is_open(),
        "Read here opens the PDF in that column"
    );
    Ok(())
}

#[test]
fn a_newcomer_splits_zooms_and_links_datasheet_readers() -> Result<(), String> {
    let (ctx, mut app, _dir) = reading("text-one-page.pdf")?;
    tap_id(&ctx, &mut app, DIODE_CARD)?;
    tap_id(&ctx, &mut app, "tab:Datasheet")?;
    tap_segment(&ctx, &mut app, "One", 0.0, f32::INFINITY, 1, 3)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(app.libws.datasheet.split, 2, "two columns are chosen");
    let zoom_before = app.libws.datasheet.slot(RESISTOR_SLOT).zoom;
    tap_id(&ctx, &mut app, "button:Zoom in")?;
    assert!(
        app.libws.datasheet.slot(RESISTOR_SLOT).zoom > zoom_before,
        "zoom in enlarges the reader that owns the open PDF"
    );
    if !app.libws.datasheet.linked_pages {
        tap_id(&ctx, &mut app, "checkbox:Linked pages")?;
    }
    assert!(
        app.libws.datasheet.linked_pages,
        "linked pages can be turned on"
    );
    Ok(())
}

#[test]
fn split_readers_use_distinct_textures_for_different_pdfs_on_the_same_page() -> Result<(), String> {
    let bytes_a = fixture_bytes("two-pages.pdf")?;
    let bytes_b = fixture_bytes("text-one-page.pdf")?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let url_a = local_file_url(dir.path(), "resistor.pdf", &bytes_a)?;
    let url_b = local_file_url(dir.path(), "led.pdf", &bytes_b)?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let resistor = app
        .project
        .components
        .iter()
        .find(|c| c.reference.starts_with('R'))
        .map(|c| c.id)
        .ok_or("the practice design carries a resistor")?;
    let led = app
        .project
        .components
        .iter()
        .find(|c| c.kind == "led")
        .map(|c| c.id)
        .ok_or("the practice design carries an LED")?;
    app.tool_call(
        "component.field",
        json!({"id": resistor, "key": "Datasheet", "value": url_a}),
    );
    app.tool_call(
        "component.field",
        json!({"id": led, "key": "Datasheet", "value": url_b}),
    );
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_id(&ctx, &mut app, RESISTOR_CARD)?;
    tap_id(&ctx, &mut app, LED_CARD)?;
    tap_id(&ctx, &mut app, "tab:Datasheet")?;
    tap_segment(&ctx, &mut app, "One", 0.0, f32::INFINITY, 1, 3)?;
    tap_id(&ctx, &mut app, "button:Read here")?;
    tap_id(&ctx, &mut app, "button:Read here, Resistor")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let resistor_key = "built-in/resistor";
    let led_key = "built-in/led";
    assert!(
        app.libws.datasheet.slot(resistor_key).is_open()
            && app.libws.datasheet.slot(led_key).is_open(),
        "both columns should open their PDFs on page one"
    );
    let resistor_tex = app
        .libws
        .datasheet
        .slot(resistor_key)
        .texture_name_for(0)
        .ok_or("the resistor reader should cache page one")?;
    let led_tex = app
        .libws
        .datasheet
        .slot(led_key)
        .texture_name_for(0)
        .ok_or("the LED reader should cache page one")?;
    assert_ne!(
        resistor_tex, led_tex,
        "each reader should keep its own egui texture id on page one: {resistor_tex} vs {led_tex}"
    );
    Ok(())
}

#[test]
fn linked_scrolling_keeps_pages_in_sync() -> Result<(), String> {
    let (ctx, mut app, _dir) = two_readers_open("two-pages.pdf")?;
    if !app.libws.datasheet.linked_pages {
        tap_id(&ctx, &mut app, "checkbox:Linked pages")?;
    }
    tap_id(&ctx, &mut app, "button:Next page")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let keys: Vec<String> = app.libws.parts.iter().map(|p| p.card.key()).collect();
    let pages: Vec<usize> = keys
        .iter()
        .map(|k| app.libws.datasheet.slot(k).page)
        .collect();
    assert!(
        pages.iter().all(|&p| p == 1),
        "linked page scrolling should move every open reader to page two: {pages:?}"
    );
    Ok(())
}
