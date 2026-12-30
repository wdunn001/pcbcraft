//! Collaborative room presence in the shell.

use super::super::{App, Preferences};
use super::support::{TallScope, create_app, frame, interactive_rects};

fn app_with_roster() -> Result<(App, egui::Context), String> {
    let _tall = TallScope::enter();
    let shared =
        pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
    let preferences = Preferences {
        setup_wizard_seen: true,
        ..Preferences::default()
    };
    let mut app = create_app(shared, preferences, None, None);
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
    let help = rects
        .iter()
        .find(|(name, _)| name.ends_with("Help"))
        .map(|(_, rect)| *rect)
        .ok_or("the menu bar has no Help menu")?;
    for person in ["Alice", "Bob"] {
        let badge = rects
            .iter()
            .find(|(name, _)| name.contains(person))
            .map(|(_, rect)| *rect)
            .ok_or_else(|| format!("{person} is not on the presence bar"))?;
        // A badge below the menu row is cut off by the bar and cannot be seen.
        if (badge.center().y - help.center().y).abs() > 4.0 || badge.left() <= help.right() {
            return Err(format!(
                "{person}'s badge at {badge:?} is not on the menu row beside {help:?}"
            ));
        }
    }
    Ok(())
}
