//! Collaborative room presence in the shell.

use super::super::{App, Preferences};
use super::support::{TallScope, frame, interactive_rects};

fn app_with_roster() -> Result<(App, egui::Context), String> {
    let _tall = TallScope::enter();
    let shared =
        pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
    let preferences = Preferences {
        setup_wizard_seen: true,
        ..Preferences::default()
    };
    let mut app = App::create(shared, preferences, None, None);
    app.set_room_presence_for_test(&[("alice", "Alice"), ("bob", "Bob")]);
    let ctx = egui::Context::default();
    crate::fonts::install(&ctx);
    Ok((app, ctx))
}

#[test]
fn a_newcomer_joins_a_room_and_sees_the_others_listed() -> Result<(), String> {
    let (mut app, ctx) = app_with_roster()?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let rects = interactive_rects(&ctx, &mut app);
    let labels: Vec<String> = rects.into_iter().map(|(name, _)| name).collect();
    let has_alice = labels.iter().any(|l| l.contains("Alice"));
    let has_bob = labels.iter().any(|l| l.contains("Bob"));
    if !has_alice || !has_bob {
        return Err(format!(
            "expected Alice and Bob on the presence bar, saw {labels:?}"
        ));
    }
    Ok(())
}
