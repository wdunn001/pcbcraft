//! Presence bar: roster of everyone else in the collaborative room.
//!
//! # Dependencies
//! - crates/text/strings/en.json for `shell.presence.*`
//!
//! # Do not
//! - Paint ad-hoc name chips here; keep the shared presence badges.

use craft_ui::presence::{Peer, PresenceBar, PresenceLabels};
use egui::Ui;
use pcbcraft_text::t;

/// One person in the room roster.
#[derive(Clone, Debug)]
pub struct RoomPeer {
    /// The room's identifier for this person, stable while they are connected.
    pub id: String,
    /// The name shown on the badge and in the tooltip.
    pub display: String,
}

/// Labels for the presence row from the text catalog.
pub fn presence_labels() -> PresenceLabels {
    PresenceLabels {
        alone: String::new(),
        with_one: t!("shell.presence.with_one"),
        with_many: t!("shell.presence.with_many"),
        and_more: t!("shell.presence.and_more"),
        who: t!("shell.presence.who"),
    }
}

/// Build a presence bar configured for the shell.
pub fn new_presence_bar() -> PresenceBar {
    // The menu row runs right to left here, where the sentence beside the badges would sit under
    // them, so the sentence is shown on hover instead.
    PresenceBar::new()
        .with_labels(presence_labels())
        .badges_only()
}

/// Draw the presence row for everyone else in the room.
pub fn show_presence(ui: &mut Ui, bar: &mut PresenceBar) {
    if !bar.shared() {
        return;
    }
    let tip = format!("{}\n{}", bar.summary(), t!("shell.presence.tip"));
    let row = ui.horizontal(|ui| {
        bar.show(ui);
    });
    row.response.on_hover_text(tip.as_str());
}

/// Build peers for a roster listing display names.
pub fn peers_from_roster(others: &[RoomPeer]) -> Vec<Peer> {
    others
        .iter()
        .map(|p| Peer::new(p.id.clone(), p.display.clone()))
        .collect()
}
