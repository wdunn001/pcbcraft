//! In-app tours: data (#769), anchors (#772), progress and triggers (#773), replay in CI (#774),
//! overlay (#770).

pub mod anchor;
pub mod data;
pub(crate) mod layout;
mod offer;
mod overlay;
#[cfg(test)]
pub mod replay;
pub mod state;

#[cfg(test)]
pub(crate) use layout::step_layout;
pub(crate) use offer::paint_offers;
#[cfg(test)]
pub(crate) use overlay::test_shown_hole;
#[cfg(test)]
pub(crate) use state::Trigger;
pub(crate) use state::{Controller, WorkspaceId};
