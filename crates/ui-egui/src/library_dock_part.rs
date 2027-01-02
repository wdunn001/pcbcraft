//! Cited built-in part rows in the Library dock (PIC, regulators, op amps and comparators).
//!
//! # Rules
//! - Rows come from embedded TOML under `crates/library/data/parts/`.
//! - Package variants are separate choices; placement uses `part.place`.
//!
//! # Dependencies
//! - crates/library/src/builtin_part/
//! - crates/ui-egui/src/library_dock.rs
use crate::a11y;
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
    pub(crate) dock_category: String,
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
        let family = match entry.dock_category.as_str() {
            "ic_regulator" => "regulator ldo linear voltage",
            "ic_analog" => "analog",
            "ic_logic" => "usb uart bridge serial converter",
            "connector" => "usb connector receptacle type-c",
            _ => "microcontroller mcu",
        };
        let hay = format!(
            "{} {} {} {} {family}",
            entry.mpn, entry.manufacturer, entry.description, entry.keywords
        )
        .to_lowercase();
        if !q.is_empty() && !hay.contains(&q) {
            continue;
        }
        let packages = entry.package_labels.join(", ");
        rows.push(BuiltinPartRow {
            id: entry.id.clone(),
            maker: entry.manufacturer.clone(),
            mpn: entry.mpn.clone(),
            summary: if entry.description.is_empty() {
                entry.mpn.clone()
            } else {
                entry.description.clone()
            },
            detail: packages,
            dock_category: entry.dock_category.clone(),
        });
    }
    rows
}

impl App {
    pub(crate) fn dock_builtin_part_wanted(&self, query: &str) -> Vec<BuiltinPartRow> {
        if self.dock.tag.is_some() {
            return Vec::new();
        }
        builtin_part_rows(query)
            .into_iter()
            .filter(|row| self.kind_allows(&row.dock_category))
            .collect()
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
                    let response = ui
                        .add(
                            egui::Button::new(&pkg.label)
                                .selected(on)
                                .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
                        )
                        .on_hover_text(tip);
                    a11y::name_control(
                        &response,
                        &t!(
                            "library.dock.part.package_at",
                            mpn = file.part.mpn,
                            label = pkg.label
                        ),
                        Some(on),
                    );
                    if response.clicked() {
                        self.dock.builtin_part.package_id = pkg.id.clone();
                    }
                }
            });
        });
        let pkg_id = self.dock.builtin_part.package_id.clone();
        let label = file
            .package
            .iter()
            .find(|p| p.id == pkg_id)
            .map(|p| p.label.clone())
            .unwrap_or_default();
        let made = generate_builtin_part(&file, &pkg_id);
        match &made {
            Ok(part) => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(t!(
                            "library.dock.part.makes",
                            mpn = part.mpn,
                            package = label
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
        let response = button::primary_button(ui, None, &label, &tip, Size::Normal, ready);
        if let Ok(part) = &made {
            let spoken = if target == "board" {
                t!("library.dock.part.place_board_at", mpn = part.mpn)
            } else {
                t!("library.dock.part.place_at", mpn = part.mpn)
            };
            a11y::name_control(&response, &spoken, None);
        }
        if response.clicked()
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
    fn an_empty_search_lists_every_embedded_cited_part() -> Result<(), String> {
        let rows = builtin_part_rows("");
        let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
        let expected: Vec<_> = pcbcraft_library::builtin_ids().to_vec();
        assert_eq!(ids, expected, "catalog order matches embedded ids");
        for row in &rows {
            let file = load_builtin(&row.id)?;
            assert!(!file.package.is_empty(), "{} has a package", row.id);
            for package in &file.package {
                assert!(
                    row.detail.contains(&package.label),
                    "{} row names {}: {}",
                    row.id,
                    package.label,
                    row.detail
                );
            }
        }
        Ok(())
    }

    #[test]
    fn a_search_narrows_the_built_in_rows() -> Result<(), String> {
        let found: Vec<String> = builtin_part_rows("7805")
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(found, vec!["lm7805".to_owned()]);
        Ok(())
    }

    #[test]
    fn typing_op_amp_finds_lm358() -> Result<(), String> {
        let rows = builtin_part_rows("op amp");
        assert!(
            rows.iter().any(|r| r.mpn == "LM358"),
            "an op amp query finds the dual op amp"
        );
        Ok(())
    }

    #[test]
    fn typing_comparator_lists_only_comparator_parts() -> Result<(), String> {
        const ALLOWED: &[&str] = &["lm311", "lm393"];
        let ids: Vec<String> = builtin_part_rows("comparator")
            .into_iter()
            .map(|r| r.id)
            .collect();
        for id in ALLOWED {
            assert!(
                ids.iter().any(|row| row == id),
                "comparator search lists {id}"
            );
        }
        for id in ["lm358", "lm324", "lm741", "tl071", "tl072", "tl074"] {
            assert!(
                !ids.iter().any(|row| row == id),
                "comparator search omits op amp {id}"
            );
        }
        for id in &ids {
            assert!(
                ALLOWED.contains(&id.as_str()),
                "comparator search returned unexpected part {id}"
            );
        }
        Ok(())
    }

    #[test]
    fn typing_op_amp_lists_only_op_amp_parts() -> Result<(), String> {
        const ALLOWED: &[&str] = &["lm358", "lm324", "lm741", "tl071", "tl072", "tl074"];
        let ids: Vec<String> = builtin_part_rows("op amp")
            .into_iter()
            .map(|r| r.id)
            .collect();
        for id in ALLOWED {
            assert!(ids.iter().any(|row| row == id), "op amp search lists {id}");
        }
        for id in ["lm311", "lm393"] {
            assert!(
                !ids.iter().any(|row| row == id),
                "op amp search omits comparator {id}"
            );
        }
        for id in &ids {
            assert!(
                ALLOWED.contains(&id.as_str()),
                "op amp search returned unexpected part {id}"
            );
        }
        Ok(())
    }

    #[test]
    fn typing_mcu_finds_rp2040() -> Result<(), String> {
        assert!(
            builtin_part_rows("mcu").iter().any(|r| r.id == "rp2040"),
            "MCU keyword search lists the RP2040"
        );
        assert!(
            builtin_part_rows("microcontroller")
                .iter()
                .any(|r| r.id == "rp2040"),
            "microcontroller description search lists the RP2040"
        );
        Ok(())
    }

    #[test]
    fn typing_pic_finds_pic_parts_via_mpn() -> Result<(), String> {
        let rows = builtin_part_rows("pic");
        let mpns: Vec<_> = rows.iter().map(|r| r.mpn.as_str()).collect();
        for want in ["PIC12F675", "PIC16F628A", "PIC18F2550"] {
            assert!(mpns.contains(&want), "pic search lists {want}");
        }
        Ok(())
    }

    #[test]
    fn typing_pic_omits_avr_mcus() -> Result<(), String> {
        let ids: Vec<_> = builtin_part_rows("pic").into_iter().map(|r| r.id).collect();
        for omit in ["attiny85", "atmega328p"] {
            assert!(
                !ids.iter().any(|id| id == omit),
                "pic search omits AVR MCU {omit}"
            );
        }
        Ok(())
    }

    #[test]
    fn typing_mcu_lists_attiny85_and_atmega328p() -> Result<(), String> {
        let ids: Vec<_> = builtin_part_rows("mcu").into_iter().map(|r| r.id).collect();
        for want in ["attiny85", "atmega328p"] {
            assert!(ids.iter().any(|id| id == want), "mcu search lists {want}");
        }
        Ok(())
    }
}
