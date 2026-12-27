//! Cited PIC and other built-in part rows in the Library dock (issue #992).
//!
//! # Rules
//! - Rows come from embedded TOML under `crates/library/data/parts/`.
//! - Package variants are separate choices; placement uses `part.place`.
//!
//! # Dependencies
//! - crates/library/src/builtin_part/
//! - crates/ui-egui/src/library_dock.rs
use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::{
    GeneratedBuiltinPart, catalog_listings, generate_builtin_part, load_builtin,
};

/// One embedded part row for the dock list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BuiltinPartRow {
    pub(crate) id: String,
    pub(crate) maker: String,
    pub(crate) mpn: String,
    pub(crate) summary: String,
    pub(crate) detail: String,
}

/// The package and open row for cited parts.
#[derive(Default)]
pub(crate) struct BuiltinPartState {
    open: Option<String>,
    package_id: String,
}

impl BuiltinPartState {
    #[cfg(test)]
    pub(crate) fn open_for_test(&self) -> Option<&str> {
        self.open.as_deref()
    }

    #[cfg(test)]
    pub(crate) fn package_for_test(&self) -> &str {
        &self.package_id
    }

    pub(crate) fn is_open(&self, id: &str) -> bool {
        self.open.as_deref() == Some(id)
    }

    fn start(&mut self, id: &str) {
        let Ok(file) = load_builtin(id) else {
            return;
        };
        self.open = Some(id.to_owned());
        self.package_id = file
            .package
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_default();
    }
}

/// Catalog rows that match the search text.
pub(crate) fn builtin_part_rows(query: &str) -> Vec<BuiltinPartRow> {
    let Ok(list) = catalog_listings() else {
        return Vec::new();
    };
    let q = query.trim().to_lowercase();
    let mut rows = Vec::new();
    for entry in list {
        let hay = format!(
            "{} {} {} microcontroller mcu pic",
            entry.mpn, entry.manufacturer, entry.description
        )
        .to_lowercase();
        if !q.is_empty() && !hay.contains(&q) {
            continue;
        }
        let packages = entry.package_labels.join(", ");
        rows.push(BuiltinPartRow {
            id: entry.id,
            maker: entry.manufacturer,
            mpn: entry.mpn.clone(),
            summary: if entry.description.is_empty() {
                entry.mpn
            } else {
                entry.description
            },
            detail: packages,
        });
    }
    rows
}

impl App {
    pub(crate) fn dock_builtin_part_wanted(&self, query: &str) -> Vec<BuiltinPartRow> {
        if self.dock.tag.is_some() || !self.kind_allows("ic_mcu") {
            return Vec::new();
        }
        builtin_part_rows(query)
    }

    pub(crate) fn dock_builtin_part_toggle(&mut self, id: &str) {
        if self.dock.builtin_part.is_open(id) {
            self.dock.builtin_part.open = None;
        } else {
            self.dock.builtin_part.start(id);
        }
    }

    pub(crate) fn dock_builtin_part_panel(&mut self, ui: &mut egui::Ui, id: &str) {
        let muted = self.muted();
        let Ok(file) = load_builtin(id) else {
            ui.label(fonts::caption(t!("library.dock.part.load_error")).color(muted));
            return;
        };
        ui.add_space(4.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.part.package")).color(muted));
                for pkg in &file.package {
                    let on = self.dock.builtin_part.package_id == pkg.id;
                    let tip = t!("library.dock.part.package.tip", label = pkg.label);
                    if ui
                        .add(
                            egui::Button::new(&pkg.label)
                                .selected(on)
                                .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
                        )
                        .on_hover_text(tip)
                        .clicked()
                    {
                        self.dock.builtin_part.package_id = pkg.id.clone();
                    }
                }
            });
        });
        let pkg_id = self.dock.builtin_part.package_id.clone();
        let made = generate_builtin_part(&file, &pkg_id);
        match &made {
            Ok(part) => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(t!(
                            "library.dock.part.makes",
                            mpn = part.mpn,
                            package = pkg_id
                        ))
                        .strong(),
                    )
                    .truncate(),
                );
            }
            Err(said) => {
                ui.label(fonts::caption(said.clone()).color(crate::theme::tokens(ui.ctx()).red));
            }
        }
        let ready = made.is_ok();
        let target = if self.tab == Tab::Pcb {
            "board"
        } else {
            "schematic"
        };
        let (label, tip) = if target == "board" {
            (
                t!("library.dock.part.place_board"),
                t!("library.dock.part.place_board.tip"),
            )
        } else {
            (
                t!("library.dock.part.place"),
                t!("library.dock.part.place.tip"),
            )
        };
        if button::primary_button(ui, None, &label, &tip, Size::Normal, ready).clicked()
            && let Ok(part) = made
        {
            self.dock_builtin_part_place(id, part, target);
        }
        ui.add_space(6.0);
    }

    fn dock_builtin_part_place(&mut self, id: &str, part: GeneratedBuiltinPart, target: &str) {
        let at = crate::canvas::snap(if target == "board" {
            self.pcb.center
        } else {
            self.schematic.center
        });
        let sheet = self.dock_sheet(target);
        let params = crate::library_dock::with_sheet(
            serde_json::json!({
                "target": target,
                "position": at,
                "symbol": part.symbol,
                "footprint": part.footprint,
                "notice": t!("library.dock.part.notice", id = id),
                "value": part.mpn,
            }),
            sheet,
        );
        self.run("part.place", params);
        self.dock_after_place(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_search_lists_every_embedded_pic_part() -> Result<(), String> {
        let rows = builtin_part_rows("");
        let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            ["pic12f675", "pic16f628a", "pic18f2550"],
            "three PIC families in catalog order"
        );
        assert!(
            rows[0].detail.contains("DIP"),
            "each row names packages: {:?}",
            rows[0]
        );
        Ok(())
    }
}
