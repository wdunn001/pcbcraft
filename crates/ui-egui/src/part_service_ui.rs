//! Part services in the window: links that open a service's search for a part
//! number, and the one-step import of the archive downloaded there.
//!
//! # Rules
//! - A link opens the person's own browser; the app asks the service nothing.
//! - A browser build and the desktop show the same links and take the same file.
//! - After an import the open "Place a distributor part" dialog picks what arrived.
//! - The latest service link click supplies `service` for the next archive import, then clears.
//! - With that dialog open, `part_number` comes from the pick or else from the part's MPN.
//!
//! # Dependencies
//! - crates/engine/src/part_archive.rs
//! - crates/library/src/lcsc_drawings.rs
//! - crates/library/src/part_archive.rs
//! - crates/library/src/part_services.rs
//! - crates/ui-egui/src/distributor_place.rs
//! - crates/ui-egui/src/library_dock.rs
use super::*;
use crate::distributor_place::{FootPick, SymbolPick};
use base64::Engine as _;
use pcbcraft_library::lcsc_drawings::SERVICE_ID as LCSC_ID;
use pcbcraft_library::part_archive::read_part_archive;
use pcbcraft_library::part_services::PART_SERVICES;
use pcbcraft_library::zip_read::MAX_ARCHIVE_BYTES;

/// A part service link the person opened for a specific part number.
#[derive(Clone, Debug)]
pub(crate) struct PartServicePick {
    pub(crate) service: String,
    pub(crate) part_number: String,
}

/// One line of links, one per service, each searching for `part_number`.
///
/// # Rules
/// - Nothing is drawn for a search shorter than two characters.
/// - A click replaces `pick` with that service and this `part_number` for the next import.
/// - `catalogue_page` is an LCSC product detail address when the row came from that catalogue.
/// - A click on the product page counts as a click on LCSC.
pub(crate) fn links(
    ui: &mut egui::Ui,
    part_number: &str,
    muted: egui::Color32,
    pick: &mut Option<PartServicePick>,
    catalogue_page: Option<&str>,
) {
    if part_number.chars().count() < 2 {
        return;
    }
    ui.add_space(4.0);
    ui.add(egui::Label::new(crate::fonts::caption(t!("library.services.how")).color(muted)).wrap());
    if let Some(url) =
        catalogue_page.filter(|u| u.starts_with("https://www.lcsc.com/product-detail/"))
    {
        ui.horizontal_wrapped(|ui| {
            let page = ui
                .add(
                    egui::Hyperlink::from_label_and_url(t!("library.services.lcsc_page"), url)
                        .open_in_new_tab(true),
                )
                .on_hover_text(t!("library.services.lcsc_page.tip", part = part_number));
            if page.clicked() {
                *pick = Some(PartServicePick {
                    service: LCSC_ID.to_owned(),
                    part_number: part_number.to_owned(),
                });
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        for service in &PART_SERVICES {
            let Some(url) = service.search_url(part_number) else {
                continue;
            };
            let tip = if service.archive {
                t!(
                    "library.services.tip",
                    service = service.name,
                    part = part_number
                )
            } else {
                t!(
                    "library.services.tip_page",
                    service = service.name,
                    part = part_number
                )
            };
            let link = ui
                .add(egui::Hyperlink::from_label_and_url(service.name, url).open_in_new_tab(true))
                .on_hover_text(tip);
            if link.clicked() {
                *pick = Some(PartServicePick {
                    service: service.id.to_owned(),
                    part_number: part_number.to_owned(),
                });
            }
        }
    });
}

impl App {
    /// Forget any part service link waiting for an archive import.
    pub(crate) fn clear_part_service_pick(&mut self) {
        self.dock.part_service_pick = None;
    }

    /// Import for a chosen file, or for a typed path on the desktop. True when it worked.
    pub(crate) fn import_archive_file(
        &mut self,
        picked: Option<&(String, Vec<u8>)>,
        path: &str,
    ) -> bool {
        if let Some((name, bytes)) = picked {
            return self.import_part_archive(name, bytes, None);
        }
        if path.is_empty() || self.host.takes_bytes() {
            self.message = t!("import.choose_first");
            return false;
        }
        let file = std::fs::File::open(path).and_then(|f| {
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(
                &mut std::io::Read::take(f, MAX_ARCHIVE_BYTES as u64 + 1),
                &mut bytes,
            )?;
            Ok(bytes)
        });
        match file {
            Ok(bytes) => self.import_part_archive(path, &bytes, None),
            Err(e) => {
                self.message = t!("library.drop.unreadable", file = path, why = e.to_string());
                false
            }
        }
    }

    /// Add the symbol, footprint and 3D model of a downloaded archive as one
    /// undoable step, and say what arrived. True when it worked.
    pub(crate) fn import_part_archive(
        &mut self,
        name: &str,
        bytes: &[u8],
        note: Option<&str>,
    ) -> bool {
        // Read here as well, to name what arrived; the engine reads it again.
        let found = match read_part_archive(bytes) {
            Ok(found) => found,
            Err(why) => {
                self.message = t!("library.drop.unreadable", file = name, why = why);
                return false;
            }
        };
        let mut params = json!({"data": base64::engine::general_purpose::STANDARD.encode(bytes)});
        if let Some(note) = note.map(str::trim).filter(|n| !n.is_empty()) {
            params["notice"] = json!(note);
        }
        let pick = self.dock.part_service_pick.take();
        if let Some(pick) = &pick {
            params["service"] = json!(pick.service);
            params["part_number"] = json!(pick.part_number);
        } else if let Some(draft) = &self.distributor_place.draft {
            params["part_number"] = json!(draft.part.mpn);
        }
        let before = self.revision;
        self.run("library.import_part_archive", params);
        if self.revision == before {
            self.dock.part_service_pick = pick;
            return false;
        }
        let modelled = self.project.library.footprints.iter().any(|held| {
            found.footprints.iter().any(|f| f.name == held.name)
                && held.model.as_ref().is_some_and(|m| !m.embedded.is_empty())
        });
        self.message = match (modelled, found.model.is_some()) {
            (true, _) => t!("library.services.done", name = name),
            (false, true) => t!("library.services.done_model_failed", name = name),
            (false, false) => t!("library.services.done_no_model", name = name),
        };
        if let Some(draft) = &mut self.distributor_place.draft {
            let symbol = found.symbols.first();
            if let Some(symbol) = symbol {
                draft.symbol = SymbolPick::Project(symbol.name.clone());
                draft.touched_symbol = true;
            }
            let footprint = symbol
                .and_then(|s| found.footprints.iter().find(|f| f.name == s.footprint))
                .or_else(|| found.footprints.first());
            if let Some(footprint) = footprint {
                draft.footprint = FootPick::Project(footprint.name.clone());
                draft.touched_footprint = true;
            }
            draft.checked = false;
        }
        true
    }
}
