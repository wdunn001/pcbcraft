use super::super::*;
use super::support::*;

fn fresh() -> App {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app
}

fn prefs_round_trip(app: &App) -> Result<Preferences, String> {
    let text = serde_json::to_string(&app.preferences).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[test]
fn a_newcomer_skips_a_tour_and_resumes_it_from_help() -> Result<(), String> {
    let mut app = fresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Help")?;
    authoring::tests::tap(&ctx, &mut app, "Tours")?;
    let start = t!("tour.menu.start");
    authoring::tests::tap(
        &ctx,
        &mut app,
        &format!("Layout walkthrough (test) ({start})"),
    )?;
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 4")?,
        "the tour runner should open on step 1"
    );
    authoring::tests::tap(&ctx, &mut app, "Next")?;
    authoring::tests::tap(&ctx, &mut app, "Next")?;
    assert!(
        paints_text(&ctx, &mut app, "Step 3 of 4")?,
        "two Next clicks should reach step 3"
    );
    authoring::tests::tap(&ctx, &mut app, "Skip")?;
    let saved = prefs_round_trip(&app)?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, saved, None, None);
    app.refresh();
    authoring::tests::tap(&ctx, &mut app, "Help")?;
    authoring::tests::tap(&ctx, &mut app, "Tours")?;
    let resume = pcbcraft_text::lookup("tour.menu.resume_at", &[("step", "3")]);
    assert!(
        paints_text(&ctx, &mut app, &resume)?,
        "Help > Tours should offer resume at step 3"
    );
    authoring::tests::tap(
        &ctx,
        &mut app,
        &format!("Layout walkthrough (test) ({resume})"),
    )?;
    assert!(
        paints_text(&ctx, &mut app, "Step 3 of 4")?,
        "resume should continue at step 3"
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_off_tour_offers() -> Result<(), String> {
    let mut catalog = tour::state::e2e_fixture_catalog();
    catalog[0].trigger = tour::Trigger::FirstVisit;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.tour = tour::Controller::new(catalog);
    app.change_tab(Tab::Pcb);
    app.tour.test_quiet_tab_changes();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let chip = pcbcraft_text::lookup("tour.e2e_resume.chip", &[("steps", "4")]);
    assert!(
        paints_text(&ctx, &mut app, &chip)?,
        "with offers on, the tab chip should appear"
    );
    app.open_preferences(crate::preferences::TAB_APPEARANCE);
    assert!(
        paints_text(&ctx, &mut app, &t!("prefs.tours"))?,
        "Preferences should list Offer tours"
    );
    tap_id(&ctx, &mut app, &format!("checkbox:{}", t!("prefs.tours")))?;
    tap_id(&ctx, &mut app, "button:Done")?;
    app.change_tab(Tab::Pcb);
    app.tour.test_quiet_tab_changes();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !paints_text(&ctx, &mut app, &chip)?,
        "with offers off, no chip should appear unasked"
    );
    Ok(())
}

#[test]
fn a_brand_new_person_is_offered_the_first_launch_tour_once() -> Result<(), String> {
    let mut app = fresh();
    app.tour.set_unprompted_offers(true);
    let ctx = egui::Context::default();
    let title = t!("tour.card.first_launch.title");
    assert!(
        paints_text(&ctx, &mut app, &title)?,
        "a first launch puts up the welcome card"
    );
    for _ in 0..6 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let cards = output
        .shapes
        .iter()
        .filter(
            |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == title),
        )
        .count();
    assert_eq!(cards, 1, "the welcome card is on screen once");
    authoring::tests::tap(&ctx, &mut app, &t!("tour.card.not_now"))?;
    assert!(
        !paints_text(&ctx, &mut app, &title)?,
        "Not now hides the card"
    );
    let saved = prefs_round_trip(&app)?;
    assert!(
        saved.tour_first_launch_done,
        "the first launch is remembered in the preferences"
    );
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut second = App::create(shared, saved, None, None);
    second.refresh();
    second.tour.set_unprompted_offers(true);
    assert!(
        !paints_text(&ctx, &mut second, &title)?,
        "a second launch does not offer the tour again"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_version_bump_chip_once() -> Result<(), String> {
    let mut catalog = tour::state::e2e_fixture_catalog();
    catalog[0].version = 2;
    catalog[0].trigger = tour::Trigger::FirstVisit;
    let prefs = Preferences {
        tour_first_launch_done: true,
        tour_progress: std::collections::BTreeMap::from([(
            "e2e_resume".into(),
            tour::state::TourRecord {
                version: 1,
                state: tour::state::PersistedState::Done,
                step: 3,
            },
        )]),
        ..Preferences::default()
    };
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, prefs, None, None);
    app.tour = tour::Controller::new(catalog);
    app.tour.set_unprompted_offers(true);
    app.change_tab(Tab::Pcb);
    app.tour.test_quiet_tab_changes();
    let ctx = egui::Context::default();
    let chip = pcbcraft_text::lookup("tour.e2e_resume.chip", &[("steps", "4")]);
    let card = t!("tour.card.first_launch.title");
    assert!(
        paints_text(&ctx, &mut app, &chip)?,
        "a bumped version should offer the tab chip"
    );
    assert!(
        !paints_text(&ctx, &mut app, &card)?,
        "a version bump must not open the first launch card"
    );
    authoring::tests::tap(&ctx, &mut app, "×")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !paints_text(&ctx, &mut app, &chip)?,
        "the version chip should not return in the same session"
    );
    Ok(())
}

#[test]
fn a_newcomer_triggers_tour_from_tab_chip() -> Result<(), String> {
    let mut catalog = tour::state::e2e_fixture_catalog();
    catalog[0].trigger = tour::Trigger::FirstVisit;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.tour = tour::Controller::new(catalog);
    app.tour.set_unprompted_offers(true);
    app.change_tab(Tab::Pcb);
    app.tour.test_quiet_tab_changes();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let chip = pcbcraft_text::lookup("tour.e2e_resume.chip", &[("steps", "4")]);
    assert!(
        paints_text(&ctx, &mut app, &chip)?,
        "first visit to layout should show the tour chip"
    );
    authoring::tests::tap(&ctx, &mut app, &chip)?;
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 4")?,
        "tapping the chip should start the tour"
    );
    Ok(())
}

#[test]
fn a_newcomer_triggers_tour_from_panel_question_mark() -> Result<(), String> {
    let mut catalog = tour::state::e2e_fixture_catalog();
    catalog[0].trigger = tour::Trigger::Hint;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.tour = tour::Controller::new(catalog);
    app.change_tab(Tab::Schematic);
    app.region().left_tab = "library".into();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "?")?;
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 4")?,
        "the library panel hint should start the tour"
    );
    Ok(())
}

#[test]
fn a_newcomer_finds_tour_in_command_search() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.command_open = true;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let label = pcbcraft_text::lookup("tour.e2e_resume.list", &[]);
    let row = t!("tour.command.row", label = label);
    assert!(
        paints_text(&ctx, &mut app, &row)?,
        "the command palette should list the tour fixture"
    );
    authoring::tests::tap(&ctx, &mut app, &row)?;
    assert!(
        paints_text(&ctx, &mut app, "Step 1 of 4")?,
        "choosing the tour row should start it"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_no_tour_during_modal() -> Result<(), String> {
    let mut app = fresh();
    app.tour.set_unprompted_offers(true);
    app.about_open = true;
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let title = t!("tour.card.first_launch.title");
    assert!(
        !paints_text(&ctx, &mut app, &title)?,
        "no tour offer should appear while a modal is open"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_no_duplicate_tour_in_session() -> Result<(), String> {
    let mut catalog = tour::state::e2e_fixture_catalog();
    catalog[0].trigger = tour::Trigger::FirstVisit;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.tour = tour::Controller::new(catalog);
    app.tour.set_unprompted_offers(true);
    app.change_tab(Tab::Pcb);
    app.tour.test_quiet_tab_changes();
    let ctx = egui::Context::default();
    let chip = pcbcraft_text::lookup("tour.e2e_resume.chip", &[("steps", "4")]);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, &chip)?,
        "chip should appear once"
    );
    authoring::tests::tap(&ctx, &mut app, &chip)?;
    authoring::tests::tap(&ctx, &mut app, "Skip")?;
    app.change_tab(Tab::Schematic);
    app.change_tab(Tab::Pcb);
    app.tour.test_quiet_tab_changes();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !paints_text(&ctx, &mut app, &chip)?,
        "the same tour should not be offered twice without prompting"
    );
    Ok(())
}
