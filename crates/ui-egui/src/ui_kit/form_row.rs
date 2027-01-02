//! Form row: a label column and a control column with a hairline divider.
//!
//! Context: design system 5.9. Label column 200 on pages and dialogs, 104 in an aside;
//! the control column takes the rest. Below 360 on a page or dialog and 260 in an aside
//! the label stacks above the control (300 points in an aside). Row height 40 (36 in an
//! aside), with optional
//! hint and error lines.
//! Local rules: the unit goes inside the control; the divider is `line` at 55 percent.
//!
//! # Dependencies
//! - crates/text/src/lib.rs (`active_direction`)
//! - crates/ui-egui/src/theme.rs
//! - crates/ui-egui/src/ui_kit/icons.rs
//! - crates/ui-egui/src/ui_kit/checkbox.rs
//!
//! # Do not
//! - Put two controls in one row.
use super::icons::{self, ICON_SIZE};
use crate::fonts;
use crate::theme;
use egui::{Layout, Response, Sense, Stroke, Ui, Vec2};

/// Where a form row lives, which sets its label column and height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormWidth {
    /// A page or dialog: 200 label column, 40 high.
    Page,
    /// The right aside: 104 label column, 36 high.
    Aside,
}

impl FormWidth {
    /// Label column width in points.
    pub fn label_width(self) -> f32 {
        match self {
            FormWidth::Page => 200.0,
            FormWidth::Aside => 104.0,
        }
    }

    /// Minimum row height in points.
    pub fn row_height(self) -> f32 {
        match self {
            FormWidth::Page => 40.0,
            FormWidth::Aside => 36.0,
        }
    }
}

/// Below this row width an aside row stacks its label over its control, so the
/// control keeps the whole width instead of what the 104 point label column leaves.
/// The default Properties aside is about 299 points inside the margin, so this must
/// be above that width or long labels clip in the 104 point column.
const STACK_BELOW: f32 = 300.0;
/// Below this row width a page or dialog row stacks the same way (Preferences at 320 points).
const PAGE_STACK_BELOW: f32 = 360.0;

/// Draw a form row: `label`, an optional `hint`, the control from `control`, and an
/// optional `error` below it.
///
/// Why: all settings, rules and properties line up the same way.
///
/// # Rules
/// - The label is 13 `text`; the hint is Caption `muted`; the error is `red` with an icon.
/// - In an aside a label longer than its column wraps, so the control keeps its place.
/// - The returned value is whatever `control` returns.
///
/// # Dependencies
/// - crates/text/src/lib.rs (`active_direction`)
/// - crates/ui-egui/src/theme.rs
///
/// # Do not
/// - Add a second divider; the row draws its own.
pub fn form_row<R>(
    ui: &mut Ui,
    width: FormWidth,
    label: &str,
    hint: Option<&str>,
    error: Option<&str>,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let t = theme::tokens(ui.ctx());
    let total = ui.available_width();
    let start = ui.cursor().min;
    let h = width.row_height();
    if (width == FormWidth::Aside && total < STACK_BELOW)
        || (width == FormWidth::Page && total < PAGE_STACK_BELOW)
    {
        return stacked_row(ui, label, hint, error, control);
    }
    let rtl = pcbcraft_text::active_direction() == pcbcraft_text::Direction::Rtl;
    let label_block = |ui: &mut Ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(width.label_width(), h),
            Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(width.label_width(), h));
                let text = egui::Label::new(fonts::text(fonts::Role::Body, label).color(t.text));
                // A label wider than its column would push the control, and with it the
                // whole aside, wider.
                let text = match width {
                    FormWidth::Aside => text.wrap(),
                    FormWidth::Page => text,
                };
                if let Some(hint) = hint {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add_space(4.0);
                        ui.add(text);
                        ui.label(fonts::caption(hint).color(t.muted));
                    });
                } else {
                    ui.add(text);
                }
            },
        );
    };
    let control_w = (total - width.label_width()).max(0.0);
    let control_block = |ui: &mut Ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(control_w, h),
            Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(control_w, h));
                if error.is_none() {
                    return control(ui);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space((h - theme::CONTROL_HEIGHT) / 2.0);
                    let r = control(ui);
                    if let Some(error) = error {
                        ui.horizontal(|ui| {
                            let (r, _) =
                                ui.allocate_exact_size(Vec2::splat(ICON_SIZE), Sense::hover());
                            (icons::ERROR.0)(ui.painter(), r, t.red);
                            ui.add_space(4.0);
                            ui.label(fonts::caption(error).color(t.red));
                        });
                    }
                    r
                })
                .inner
            },
        )
        .inner
    };
    let result = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.set_min_height(h);
            if rtl {
                let result = control_block(ui);
                label_block(ui);
                result
            } else {
                label_block(ui);
                control_block(ui)
            }
        })
        .inner;
    let bottom = ui.min_rect().max.y;
    ui.painter().hline(
        start.x..=start.x + total,
        bottom - 0.5,
        Stroke::new(theme::BORDER, t.line.gamma_multiply(0.55)),
    );
    result
}

/// The narrow aside form of `form_row`: the label and hint on one line each, the
/// control and its error under them at the full row width.
fn stacked_row<R>(
    ui: &mut Ui,
    label: &str,
    hint: Option<&str>,
    error: Option<&str>,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let t = theme::tokens(ui.ctx());
    let total = ui.available_width();
    let start = ui.cursor().min;
    let result = ui
        .vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(4.0);
            ui.add(egui::Label::new(fonts::text(fonts::Role::Body, label).color(t.text)).wrap());
            if let Some(hint) = hint {
                ui.add(egui::Label::new(fonts::caption(hint).color(t.muted)).wrap());
            }
            let r = ui
                .allocate_ui_with_layout(
                    Vec2::new(total, theme::CONTROL_HEIGHT),
                    Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(Vec2::new(total, theme::CONTROL_HEIGHT));
                        control(ui)
                    },
                )
                .inner;
            if let Some(error) = error {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(ICON_SIZE), Sense::hover());
                    (icons::ERROR.0)(ui.painter(), r, t.red);
                    ui.add_space(4.0);
                    ui.label(fonts::caption(error).color(t.red));
                });
            }
            ui.add_space(4.0);
            r
        })
        .inner;
    let bottom = ui.min_rect().max.y;
    ui.painter().hline(
        start.x..=start.x + total,
        bottom - 0.5,
        Stroke::new(theme::BORDER, t.line.gamma_multiply(0.55)),
    );
    result
}

/// A row whose label fills the width and whose checkbox sits at the right.
///
/// Why: the Properties panel's yes or no rows ("Include in parts list") read
/// better with the whole row for the label.
///
/// # Rules
/// - Same height and divider as `form_row`; `checked` is toggled in place.
///
/// # Dependencies
/// - crates/ui-egui/src/ui_kit/checkbox.rs
///
/// # Do not
/// - Add a second control; use `form_row` for that.
pub fn toggle_row(
    ui: &mut Ui,
    width: FormWidth,
    label: &str,
    tip: &str,
    checked: &mut bool,
) -> Response {
    let t = theme::tokens(ui.ctx());
    let total = ui.available_width();
    let start = ui.cursor().min;
    let h = width.row_height();
    let rtl = pcbcraft_text::active_direction() == pcbcraft_text::Direction::Rtl;
    let response = ui
        .allocate_ui_with_layout(
            Vec2::new(total, h),
            Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(total, h));
                if rtl {
                    let response = ui
                        .with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                            super::checkbox::checkbox(ui, checked, label, tip)
                        })
                        .inner;
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(fonts::text(fonts::Role::Body, label).color(t.text));
                    });
                    response
                } else {
                    ui.label(fonts::text(fonts::Role::Body, label).color(t.text));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        super::checkbox::checkbox(ui, checked, label, tip)
                    })
                    .inner
                }
            },
        )
        .inner;
    let bottom = ui.min_rect().max.y;
    ui.painter().hline(
        start.x..=start.x + total,
        bottom - 0.5,
        Stroke::new(theme::BORDER, t.line.gamma_multiply(0.55)),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{context, frame};

    /// The label column is 200 on pages and 104 in an aside, and rows are 40 or 36 high.
    #[test]
    fn label_columns_and_row_heights() {
        let ctx = context(true);
        let mut report = Vec::new();
        for (width, label_w, h) in [
            (FormWidth::Page, 200.0, 40.0),
            (FormWidth::Aside, 104.0, 36.0),
        ] {
            let mut control_x = 0.0;
            let mut y_span = 0.0;
            frame(&ctx, vec![], |ui| {
                let top = ui.cursor().min;
                form_row(ui, width, "Reference", None, None, |ui| {
                    control_x = ui.cursor().min.x - top.x;
                    ui.label("v");
                });
                y_span = ui.min_rect().max.y - top.y;
            });
            report.push((width, label_w, h, control_x, y_span));
        }
        for (width, label_w, h, control_x, y_span) in report {
            assert!(
                (control_x - label_w).abs() < 1.0,
                "{width:?}: x {control_x}"
            );
            assert!(y_span >= h && y_span < h + 4.0, "{width:?}: y {y_span}");
        }
    }

    /// A one-line aside label stays vertically centred on its control when the row is wide.
    #[test]
    fn a_one_line_aside_label_lines_up_with_its_control_when_the_row_is_wide() -> Result<(), String>
    {
        let ctx = context(true);
        let out = frame(&ctx, vec![], |ui| {
            ui.set_width(328.0);
            form_row(ui, FormWidth::Aside, "Material", None, None, |ui| {
                let _ = ui.button("value");
            });
        });
        let Some(update) = out.platform_output.accesskit_update else {
            return Err("accesskit should be on".into());
        };
        let mut label_y = None::<f32>;
        let mut control_y = None::<f32>;
        for (_, node) in &update.nodes {
            // Plain text carries its words in the node value; controls carry them in the label.
            if node.role() == egui::accesskit::Role::Label
                && node.label().or_else(|| node.value()) == Some("Material")
                && let Some(b) = node.bounds()
            {
                label_y = Some((b.y0 + b.y1) as f32 / 2.0);
            }
            if node.label() == Some("value")
                && let Some(b) = node.bounds()
            {
                control_y = Some((b.y0 + b.y1) as f32 / 2.0);
            }
        }
        let Some(label_y) = label_y else {
            return Err("the Material label should be in the tree".into());
        };
        let Some(control_y) = control_y else {
            return Err("the value control should be in the tree".into());
        };
        assert!(
            (label_y - control_y).abs() < 2.0,
            "label centre {label_y} and control centre {control_y} should match"
        );
        Ok(())
    }

    /// An aside row stacks at the default Properties width so long labels are not clipped.
    #[test]
    fn an_aside_row_stacks_at_the_default_properties_width() {
        let ctx = context(true);
        let mut control_x = 0.0;
        frame(&ctx, vec![], |ui| {
            ui.set_width(299.0);
            let top = ui.cursor().min;
            form_row(
                ui,
                FormWidth::Aside,
                "Driver output resistance",
                None,
                None,
                |ui| {
                    control_x = ui.cursor().min.x - top.x;
                    ui.label("v");
                },
            );
        });
        assert!(
            control_x < 8.0,
            "the control should sit under the label at x {control_x}"
        );
    }

    /// A label too long for the aside's label column wraps and does not move the control.
    #[test]
    fn a_long_aside_label_leaves_the_control_in_its_column() {
        let ctx = context(true);
        let mut control_x = 0.0;
        frame(&ctx, vec![], |ui| {
            // Wide enough that the row keeps its two columns instead of stacking.
            ui.set_width(328.0);
            let top = ui.cursor().min;
            form_row(
                ui,
                FormWidth::Aside,
                "Quiescent current of the regulator (A)",
                None,
                None,
                |ui| {
                    control_x = ui.cursor().min.x - top.x;
                    ui.label("v");
                },
            );
        });
        assert!(
            (control_x - FormWidth::Aside.label_width()).abs() < 1.0,
            "the control should start right after the label column, not at x {control_x}"
        );
    }

    /// A page row stacks its label and control when the row is narrower than 360 points.
    #[test]
    fn a_page_row_stacks_when_the_panel_is_narrow() {
        let ctx = context(true);
        let mut control_x = 0.0;
        frame(&ctx, vec![], |ui| {
            ui.set_width(300.0);
            let top = ui.cursor().min;
            form_row(ui, FormWidth::Page, "Language", None, None, |ui| {
                control_x = ui.cursor().min.x - top.x;
                ui.label("v");
            });
        });
        assert!(
            control_x < 8.0,
            "the control should sit under the label, not at x {control_x}"
        );
    }

    /// A hint and an error make the row taller than the minimum.
    #[test]
    fn hint_and_error_grow_the_row() {
        let ctx = context(true);
        let mut plain = 0.0;
        let mut full = 0.0;
        frame(&ctx, vec![], |ui| {
            let top = ui.cursor().min.y;
            form_row(ui, FormWidth::Page, "Width", None, None, |ui| {
                ui.allocate_space(Vec2::new(100.0, 28.0));
            });
            plain = ui.min_rect().max.y - top;
            let top = ui.cursor().min.y;
            form_row(
                ui,
                FormWidth::Page,
                "Width",
                Some("Track width"),
                Some("Enter a value from 0.05 to 5"),
                |ui| {
                    ui.allocate_space(Vec2::new(100.0, 28.0));
                },
            );
            full = ui.min_rect().max.y - top;
        });
        assert!(full > plain, "{full} vs {plain}");
    }

    fn label_left_x(out: &egui::FullOutput, label: &str) -> Option<f32> {
        out.shapes.iter().find_map(|shape| {
            if let egui::Shape::Text(t) = &shape.shape
                && t.galley.text() == label
            {
                Some(t.pos.x)
            } else {
                None
            }
        })
    }

    /// In pseudo RTL the toggle label sits on the right, matching the mirror of LTR.
    #[test]
    fn under_rtl_the_toggle_row_label_sits_on_the_opposite_edge_from_ltr() -> Result<(), String> {
        use pcbcraft_text::{Catalog, FIXTURE_RTL_TAG, activate};
        use std::sync::Arc;

        const LABEL: &str = "Include in parts list";
        const ROW_W: f32 = 320.0;
        const TIP: &str = "Add this part to the assembly list";
        let ctx = context(true);
        let english = Arc::new(Catalog::english());
        activate(&english);

        let mut ltr_row_left = 0.0f32;
        let mut ltr_box_x = 0.0f32;
        let ltr_out = frame(&ctx, vec![], |ui| {
            ui.set_width(ROW_W);
            ltr_row_left = ui.cursor().min.x;
            let mut on = false;
            let response = toggle_row(ui, FormWidth::Aside, LABEL, TIP, &mut on);
            ltr_box_x = response.rect.center().x;
        });
        let ltr_label_x = label_left_x(&ltr_out, LABEL).ok_or("LTR row should paint the label")?;
        let ltr_row_right = ltr_row_left + ROW_W;

        let rtl = Arc::new(Catalog::for_language(FIXTURE_RTL_TAG));
        activate(&rtl);
        let mut rtl_row_left = 0.0f32;
        let mut rtl_box_x = 0.0f32;
        let rtl_out = frame(&ctx, vec![], |ui| {
            ui.set_width(ROW_W);
            rtl_row_left = ui.cursor().min.x;
            let mut on = false;
            let response = toggle_row(ui, FormWidth::Aside, LABEL, TIP, &mut on);
            rtl_box_x = response.rect.center().x;
        });
        let rtl_label_x = label_left_x(&rtl_out, LABEL).ok_or("RTL row should paint the label")?;
        let rtl_row_right = rtl_row_left + ROW_W;

        activate(&english);
        assert!(
            ltr_label_x <= ltr_row_left + 8.0,
            "in LTR the label starts at the left edge: label {ltr_label_x}, row {ltr_row_left}"
        );
        assert!(
            ltr_box_x >= ltr_row_right - theme::CONTROL_HEIGHT,
            "in LTR the checkbox sits on the right: box {ltr_box_x}, row end {ltr_row_right}"
        );
        assert!(
            rtl_box_x <= rtl_row_left + theme::CONTROL_HEIGHT,
            "in RTL the checkbox sits on the left: box {rtl_box_x}, row {rtl_row_left}"
        );
        assert!(
            rtl_label_x >= rtl_row_right - 180.0,
            "in RTL the label sits on the right: label {rtl_label_x}, row end {rtl_row_right}"
        );
        assert!(
            rtl_label_x > ltr_label_x + 40.0,
            "RTL moves the label to the opposite edge from LTR: {ltr_label_x} vs {rtl_label_x}"
        );
        Ok(())
    }
}
