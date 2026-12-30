//! Help Reference panel stories.
use super::super::*;
use super::support::*;

fn practice() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    (ctx, app)
}

#[test]
fn a_newcomer_looks_up_a_term() -> Result<(), String> {
    let (ctx, mut app) = practice();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::F1);
    assert!(app.help_reference.open, "F1 opens the Help Reference panel");
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Help Reference")?,
        "the panel title is visible"
    );
    type_into(
        &ctx,
        &mut app,
        "textinput:Type to search glossary terms",
        "via",
    )?;
    assert!(
        matches!(
            app.help_reference.view,
            help_reference::View::Term { ref id } if id == "via"
        ),
        "Enter after typing via opens the via entry"
    );
    assert!(
        paints_text(&ctx, &mut app, "Plated hole")?,
        "the via entry shows its short definition"
    );
    assert!(
        paints_text(&ctx, &mut app, "annular_ring")?,
        "the via entry lists the related annular ring id"
    );
    let related = painted_text_at(&ctx, &mut app, "annular_ring")?
        .ok_or("the related annular ring button is on screen")?;
    tap_at(&ctx, &mut app, related)?;
    assert!(
        paints_text(&ctx, &mut app, "Drill to copper registration")?,
        "the annular ring entry opens with its long definition"
    );
    tap_id(&ctx, &mut app, "button:Back")?;
    retype_search(&ctx, &mut app, "via")?;
    key(&ctx, &mut app, egui::Key::ArrowDown);
    key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        matches!(
            app.help_reference.view,
            help_reference::View::Term { ref id } if id != "via"
        ),
        "the down arrow and Enter open the row below via"
    );
    tap_id(&ctx, &mut app, "button:Back")?;
    retype_search(&ctx, &mut app, "via")?;
    key(&ctx, &mut app, egui::Key::ArrowUp);
    key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        matches!(
            app.help_reference.view,
            help_reference::View::Term { ref id } if id == "via"
        ),
        "the up arrow and Enter go back to the via row"
    );
    tap_id(&ctx, &mut app, "button:Calculate")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Accuracy: estimate")?,
        "the via calculator shows the estimate accuracy label in words"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "current: ")?,
        "the calculator prints a numeric current result"
    );
    Ok(())
}

/// Click the search field and replace what it holds, without pressing Enter.
fn retype_search(ctx: &egui::Context, app: &mut App, text: &str) -> Result<(), String> {
    tap_id(ctx, app, "textinput:Type to search glossary terms")?;
    let select_all = egui::Event::Key {
        key: egui::Key::A,
        physical_key: Some(egui::Key::A),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    frame(ctx, app, vec![select_all], egui::Modifiers::COMMAND);
    let typed = egui::Event::Text(text.to_owned());
    frame(ctx, app, vec![typed], egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.help_reference.query, text,
        "typing replaces the words already in the search field"
    );
    Ok(())
}
