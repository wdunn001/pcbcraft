//! Compares open parts side by side and marks rows that differ.
//!
//! # Rules
//! - Build the table with `rows` over `PartFacts`.
//! - Treat a missing value as different from a listed value. Show "Not listed".
//! - Mark a difference with a word and an icon.
//! - The page shows cached prices at the chosen quantity. The note under the table prints their date.
//!
//! # Dependencies
//! - crates/ui-egui/src/library_workspace/facts.rs (`PartFacts`)
//!
//! # Do not
//! - Convert a price between currencies.
use std::collections::HashMap;

use super::facts::{PartFacts, date_text, price_text};
use super::model::part_project;
use super::overview::{flag_words, key_parameters, lifecycle_words};
use super::*;
use crate::ui_kit::checkbox::checkbox;
use crate::ui_kit::segmented::{Segment, segmented};
use library_dock::Card;
use pcbcraft_library::FootprintDefinition;

/// The order quantities the page offers.
pub(crate) const QUANTITIES: [u32; 3] = [1, 100, 1000];

/// Per-part 3D views on the Compare page so camera and mesh survive frames.
#[derive(Default)]
pub(crate) struct Compare3dSlots {
    views: HashMap<String, board3d::View3d>,
    footprint_keys: HashMap<String, String>,
    revisions: HashMap<String, u64>,
    fit_dist: HashMap<String, f64>,
    span_ratio: HashMap<String, f64>,
}

impl Compare3dSlots {
    /// Drop preview state for a closed part tab.
    pub(crate) fn forget(&mut self, part_key: &str) {
        self.views.remove(part_key);
        self.footprint_keys.remove(part_key);
        self.revisions.remove(part_key);
        self.fit_dist.remove(part_key);
        self.span_ratio.remove(part_key);
    }

    /// Refresh the matched-scale preview slot for one part and return its revision.
    fn prepare(
        &mut self,
        part_key: &str,
        footprint_key: &str,
        span_ratio: f64,
        config: &pcbcraft_engine::user_config::UserConfig,
    ) -> u64 {
        let part_key = part_key.to_owned();
        let footprint_changed = self
            .footprint_keys
            .get(&part_key)
            .is_none_or(|k| k != footprint_key);
        if footprint_changed || !self.views.contains_key(&part_key) {
            let mut view = board3d::View3d::for_config(config);
            view.fit();
            let base = view.dist;
            view.dist = base * span_ratio;
            self.fit_dist.insert(part_key.clone(), base);
            self.span_ratio.insert(part_key.clone(), span_ratio);
            self.footprint_keys
                .insert(part_key.clone(), footprint_key.to_owned());
            self.revisions
                .entry(part_key.clone())
                .and_modify(|r| *r += 1)
                .or_insert(1);
            self.views.insert(part_key.clone(), view);
        } else if self
            .span_ratio
            .get(&part_key)
            .is_none_or(|r| (*r - span_ratio).abs() > f64::EPSILON)
            && let Some(base) = self.fit_dist.get(&part_key).copied()
        {
            let dist = base * span_ratio;
            if let Some(view) = self.views.get_mut(&part_key) {
                view.dist = dist;
            }
            self.span_ratio.insert(part_key.clone(), span_ratio);
        }
        self.revisions.get(&part_key).copied().unwrap_or(1)
    }

    /// The preview view for one part after [`Self::prepare`].
    #[expect(
        clippy::expect_used,
        reason = "prepare inserts a view before every call"
    )]
    fn view_mut(&mut self, part_key: &str) -> &mut board3d::View3d {
        self.views
            .get_mut(part_key)
            .expect("compare preview view exists after prepare")
    }

    /// Draw one matched-scale 3D preview after refreshing the slot for `part_key`.
    #[expect(
        clippy::too_many_arguments,
        reason = "preview paint needs project, theme colours and layout size at the call site"
    )]
    pub(crate) fn paint_matched_viewport(
        &mut self,
        part_key: &str,
        footprint_key: &str,
        span_ratio: f64,
        config: &pcbcraft_engine::user_config::UserConfig,
        ui: &mut egui::Ui,
        project: &pcbcraft_doc::Project,
        bg: egui::Color32,
        muted: egui::Color32,
        size: egui::Vec2,
        design_dir: Option<&std::path::Path>,
    ) {
        let part_key = part_key.to_owned();
        let rev = self.prepare(&part_key, footprint_key, span_ratio, config);
        let view = self.view_mut(&part_key);
        let mut env = board3d::Env {
            project,
            revision: rev,
            selected: None,
            bg,
            muted,
            design_dir,
            message: None,
        };
        board3d::viewport(view, ui, &mut env, size);
    }

    /// Paint a still 3D thumbnail of `project` into `rect`, kept in the slot for `part_key`.
    ///
    /// # Rules
    /// - The mesh is rebuilt only when `content_key` changes.
    #[expect(
        clippy::too_many_arguments,
        reason = "preview paint needs project, theme colours and layout at the call site"
    )]
    pub(crate) fn paint_still(
        &mut self,
        part_key: &str,
        content_key: &str,
        config: &pcbcraft_engine::user_config::UserConfig,
        ui: &egui::Ui,
        project: &pcbcraft_doc::Project,
        colours: (egui::Color32, egui::Color32),
        rect: egui::Rect,
        design_dir: Option<&std::path::Path>,
    ) {
        let revision = self.prepare(part_key, content_key, 1.0, config);
        let mut env = board3d::Env {
            project,
            revision,
            selected: None,
            bg: colours.0,
            muted: colours.1,
            design_dir,
            message: None,
        };
        board3d::still(self.view_mut(part_key), ui, &mut env, rect);
    }

    /// Whether a thumbnail or preview for `part_key` holds a built 3D mesh, for end-to-end tests.
    #[cfg(test)]
    pub(crate) fn has_mesh_for(&self, part_key: &str) -> bool {
        self.views
            .get(part_key)
            .is_some_and(board3d::View3d::has_mesh)
    }

    /// Matched-scale ratio stored for one part, for end-to-end tests.
    #[cfg(test)]
    pub(crate) fn span_ratio_for(&self, part_key: &str) -> Option<f64> {
        self.span_ratio.get(part_key).copied()
    }

    /// Model load state for one compared part preview, for end-to-end tests.
    #[cfg(test)]
    pub(crate) fn model_status_for(
        &self,
        part_key: &str,
        component_id: pcbcraft_doc::Id,
    ) -> Option<pcbcraft_io::ModelStatus> {
        self.views
            .get(part_key)
            .and_then(|view| view.model_status(component_id))
    }
}

/// One row of the compare table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CompareRow {
    /// What the row measures.
    pub(crate) label: String,
    /// One cell per part, `None` for a value no source gave.
    pub(crate) values: Vec<Option<String>>,
    /// True when the cells are not all equal.
    pub(crate) differs: bool,
}

/// The rows of the table for `parts` at an order of `quantity` pieces.
///
/// # Rules
/// - Fixed order: identity, electrical, environment, commercial.
/// - `differs` is true when the cells are not all equal; all-missing is equal.
pub(crate) fn rows(parts: &[PartFacts], quantity: u32) -> Vec<CompareRow> {
    let mut table: Vec<(String, Vec<Option<String>>)> = Vec::new();
    let params: Vec<Vec<(String, Option<String>)>> = parts.iter().map(key_parameters).collect();
    if let Some(first) = params.first() {
        for (i, (label, _)) in first.iter().enumerate() {
            table.push((
                label.clone(),
                params.iter().map(|p| p[i].1.clone()).collect(),
            ));
        }
    }
    let each = |f: &dyn Fn(&PartFacts) -> Option<String>| parts.iter().map(f).collect::<Vec<_>>();
    table.push((t!("libws.life.lifecycle"), each(&|p| lifecycle_words(p))));
    table.push((
        t!("props.sourcing.rohs"),
        each(&|p| flag_words(p.rohs.or(p.listing.as_ref().and_then(|l| l.rohs)))),
    ));
    table.push((t!("props.sourcing.reach"), each(&|p| flag_words(p.reach))));
    table.push((
        t!("libws.compare.price", quantity = quantity),
        each(&|p| p.unit_price_at(quantity).map(|(v, c)| price_text(v, &c))),
    ));
    table.push((
        t!("libws.vendors.stock"),
        each(&|p| p.stock_total().map(|n| n.to_string())),
    ));
    table.push((
        t!("libws.compare.datasheet"),
        each(&|p| p.datasheet.clone()),
    ));
    table
        .into_iter()
        .map(|(label, values)| {
            let differs = values.iter().any(|v| *v != values[0]);
            CompareRow {
                label,
                values,
                differs,
            }
        })
        .collect()
}

/// Pad span in millimetres for matching footprint preview scale.
fn footprint_span_mm(def: &FootprintDefinition) -> f32 {
    if def.pads.is_empty() {
        return 1.0;
    }
    let mut lo = def.pads[0].position;
    let mut hi = lo;
    for pad in &def.pads[1..] {
        lo.x = lo.x.min(pad.position.x);
        lo.y = lo.y.min(pad.position.y);
        hi.x = hi.x.max(pad.position.x);
        hi.y = hi.y.max(pad.position.y);
    }
    let wx = (hi.x - lo.x).abs() as f32;
    let wy = (hi.y - lo.y).abs() as f32;
    wx.max(wy).max(0.1)
}

impl App {
    /// Footprint and 3D previews of compared parts at one scale.
    fn library_compare_previews(&mut self, ui: &mut egui::Ui, cards: &[Card], t: &theme::Tokens) {
        if cards.is_empty() {
            return;
        }
        let spans: Vec<f32> = cards
            .iter()
            .filter_map(|c| {
                self.library_effective_footprint(c)
                    .map(|d| footprint_span_mm(&d))
            })
            .collect();
        let scale = spans.iter().copied().fold(0.0_f32, f32::max).max(1.0);
        crate::ui_kit::card::card(
            ui,
            &t!("libws.compare.previews"),
            Some(&t!("libws.compare.previews.tip")),
            |_| {},
            |ui| {
                ui.columns(cards.len(), |cols| {
                    for (col, card) in cols.iter_mut().zip(cards) {
                        let span = self
                            .library_effective_footprint(card)
                            .map(|d| footprint_span_mm(&d))
                            .unwrap_or(scale);
                        let side = 140.0 * (span / scale);
                        col.label(fonts::strong(card.name()).color(t.text));
                        col.add_space(theme::SPACE[1]);
                        let (rect, _) = col.allocate_exact_size(
                            egui::vec2(col.available_width(), side + theme::SPACE[3]),
                            egui::Sense::hover(),
                        );
                        let fp_rect = egui::Rect::from_center_size(
                            egui::pos2(rect.center().x, rect.top() + side * 0.5 + 4.0),
                            egui::vec2(side.min(rect.width()), side),
                        );
                        col.painter().rect_filled(rect, 4.0, self.surface());
                        let painted = self.dock_paint_footprint_sized(col, fp_rect, card);
                        if !painted {
                            col.painter().text(
                                fp_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                t!("libws.preview.none"),
                                fonts::Role::Body.font(),
                                t.muted,
                            );
                        }
                        col.add_space(theme::SPACE[2]);
                        let model_h = side;
                        if let Some(def) = self.library_effective_footprint(card) {
                            let (project, _centre) = part_project(&def);
                            let model_path =
                                def.model.as_ref().map(|m| m.path.as_str()).unwrap_or("");
                            let fp_key = format!("{}|{}|{}", def.name, def.pads.len(), model_path);
                            let span_ratio = f64::from(scale / span.max(0.1));
                            let config = self.user_config();
                            let bg = self.surface();
                            let part_key = card.key();
                            let design_dir = std::path::Path::new(&self.path)
                                .parent()
                                .map(std::path::Path::to_path_buf);
                            self.libws.compare_3d.paint_matched_viewport(
                                &part_key,
                                &fp_key,
                                span_ratio,
                                &config,
                                col,
                                &project,
                                bg,
                                t.muted,
                                egui::vec2(col.available_width(), model_h),
                                design_dir.as_deref(),
                            );
                        } else {
                            col.label(
                                fonts::caption(t!("libws.compare.preview_3d_missing"))
                                    .color(t.muted),
                            );
                        }
                    }
                });
            },
        );
    }

    /// The compare table of every open part.
    pub(super) fn library_compare_page(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        let cards: Vec<Card> = self.libws.parts.iter().map(|p| p.card.clone()).collect();
        let facts: Vec<PartFacts> = cards.iter().map(|c| self.library_facts(ui, c)).collect();
        let quantity = QUANTITIES[self.libws.compare_qty.min(QUANTITIES.len() - 1)];
        let all = rows(&facts, quantity);
        let differing = all.iter().filter(|r| r.differs).count();
        let missing = all
            .iter()
            .filter(|r| r.differs)
            .flat_map(|r| r.values.iter())
            .filter(|v| v.is_none())
            .count();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(fonts::display(t!("libws.compare.title")).color(t.text));
                ui.label(
                    fonts::text(
                        fonts::Role::Body,
                        t!(
                            "libws.compare.summary",
                            differing = differing,
                            total = all.len(),
                            missing = missing
                        ),
                    )
                    .color(t.muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let labels: Vec<String> = QUANTITIES.iter().map(|q| q.to_string()).collect();
                let tips: Vec<String> = QUANTITIES
                    .iter()
                    .map(|q| t!("libws.compare.pieces.tip", count = q))
                    .collect();
                let segments: Vec<Segment<'_>> = labels
                    .iter()
                    .zip(&tips)
                    .map(|(label, tip)| Segment {
                        label,
                        tip,
                        count: Default::default(),
                        disabled: Default::default(),
                        icon: Default::default(),
                    })
                    .collect();
                segmented(
                    ui,
                    "library-compare-qty",
                    &mut self.libws.compare_qty,
                    &segments,
                );
                ui.label(fonts::text(fonts::Role::Body, t!("libws.compare.only")).color(t.text));
                checkbox(
                    ui,
                    &mut self.libws.compare_only_diff,
                    &t!("libws.compare.only"),
                    &t!("libws.compare.only.tip"),
                );
                ui.label(
                    fonts::text(fonts::Role::Body, t!("libws.compare.highlight")).color(t.text),
                );
                checkbox(
                    ui,
                    &mut self.libws.compare_highlight,
                    &t!("libws.compare.highlight"),
                    &t!("libws.compare.highlight.tip"),
                );
            });
        });
        self.library_compare_previews(ui, &cards, &t);
        let only = self.libws.compare_only_diff;
        let highlight = self.libws.compare_highlight;
        crate::ui_kit::card::card(
            ui,
            &t!("libws.compare.parts"),
            None,
            |_| {},
            |ui| {
                egui::Grid::new("library-compare-table")
                    .num_columns(1 + facts.len())
                    .spacing([24.0, 8.0])
                    .min_col_width(160.0)
                    .show(ui, |ui| {
                        ui.label(
                            fonts::section_caption(t!("libws.compare.parameter")).color(t.muted),
                        );
                        for f in &facts {
                            ui.label(fonts::strong(&f.name).color(t.text));
                        }
                        ui.end_row();
                        for row in all.iter().filter(|r| !only || r.differs) {
                            ui.horizontal(|ui| {
                                ui.label(fonts::text(fonts::Role::Body, &row.label).color(t.muted));
                                if row.differs && highlight {
                                    crate::ui_kit::chip::badge(
                                        ui,
                                        &t!("libws.compare.differs"),
                                        crate::ui_kit::chip::BadgeKind::Warning,
                                        &t!("libws.compare.differs.tip"),
                                    );
                                }
                            });
                            for v in &row.values {
                                compare_cell(ui, v.as_deref(), row.differs && highlight, &t);
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(4.0);
                let dated = facts
                    .iter()
                    .flat_map(|f| f.quotes.iter().map(|q| q.retrieved_at))
                    .max();
                let note = match dated {
                    Some(at) => t!("libws.compare.note_dated", date = date_text(at)),
                    None => t!("libws.compare.note"),
                };
                ui.label(fonts::caption(note).color(t.muted));
            },
        );
    }
}

/// One cell: the value, or "Not listed" with a warning icon; a differing cell is bold.
fn compare_cell(ui: &mut egui::Ui, value: Option<&str>, mark: bool, t: &theme::Tokens) {
    match value {
        Some(v) => {
            let text = if mark {
                fonts::strong(v)
            } else {
                fonts::mono(v)
            };
            ui.label(text.color(t.text));
        }
        None => {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(14.0), egui::Sense::hover());
                (crate::ui_kit::icons::WARNING.0)(
                    ui.painter(),
                    rect,
                    if mark { t.gold } else { t.muted },
                );
                ui.label(fonts::text(fonts::Role::Body, t!("libws.not_listed")).color(t.muted));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_library::sources::{PartResult, PriceBreak};

    fn part(name: &str, package: &str, price: f64, stock: u64) -> PartFacts {
        PartFacts {
            name: name.into(),
            package: Some(package.into()),
            pins: Some(2),
            quotes: vec![PartResult {
                source: "recorded".into(),
                mpn: name.into(),
                manufacturer: String::new(),
                description: String::new(),
                kind: String::new(),
                distributor: "Supplier A".into(),
                sku: "A".into(),
                stock,
                price_breaks: vec![PriceBreak {
                    quantity: 1,
                    unit_price: price,
                    currency: "USD".into(),
                }],
                lifecycle: String::new(),
                datasheet_url: String::new(),
                product_url: String::new(),
                retrieved_at: 1_792_540_800,
                package: String::new(),
            }],
            ..Default::default()
        }
    }

    fn row<'a>(all: &'a [CompareRow], label: &str) -> &'a CompareRow {
        all.iter().find(|r| r.label == label).unwrap_or(&all[0])
    }

    #[test]
    fn rows_differ_when_the_cells_are_not_all_equal() {
        let all = rows(&[part("A", "1206", 0.1, 5), part("B", "0603", 0.1, 9)], 1);
        assert!(row(&all, "Package").differs, "1206 and 0603 differ");
        assert!(!row(&all, "Pin count").differs, "both have two pins");
        assert!(
            !row(&all, "Price at 1").differs,
            "the same price at the same quantity does not differ"
        );
        assert!(row(&all, "Stock").differs, "5 and 9 differ");
    }

    #[test]
    fn a_missing_value_differs_from_a_value_and_all_missing_is_equal() {
        let mut b = part("B", "1206", 0.1, 5);
        b.pins = None;
        let all = rows(&[part("A", "1206", 0.1, 5), b], 1);
        let pins = row(&all, "Pin count");
        assert!(pins.differs && pins.values[1].is_none());
        let both = rows(&[PartFacts::default(), PartFacts::default()], 1);
        assert!(
            both.iter().all(|r| !r.differs),
            "two parts that both lack a value do not differ on it"
        );
    }

    #[test]
    fn the_price_row_follows_the_asked_quantity() {
        let a = part("A", "1206", 0.1, 5);
        let at_1000 = rows(std::slice::from_ref(&a), 1000);
        let price = row(&at_1000, "Price at 1000");
        assert_eq!(price.values[0].as_deref(), Some("0.100 USD"));
    }
}
