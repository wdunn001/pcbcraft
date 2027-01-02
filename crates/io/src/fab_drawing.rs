//! Fabrication drawing: outline, drill map, stackup, drills and revision.
use pcbcraft_doc::{Layer, Project};
use pcbcraft_geom::Point;
use pcbcraft_geom::impedance as imp;
use std::collections::BTreeSet;

use crate::fab_export::drill_tool_groups;
use crate::{DrawPage, Hpgl, PdfPage, drill_chart_csv, pdf_bytes_from_ops, stackup_text};

const FAB_PAGE_W: f64 = 297.0;
const FAB_PAGE_H: f64 = 210.0;
const PDF_K: f64 = 72.0 / 25.4;
const PDF_MAX_OPS: usize = 20_000;
/// Left edge of the right-hand text sections. The outline panel and drill
/// legend stay left of this column so they never cross into section text.
const SECTION_X: f64 = 118.0;
/// Left edge of the drill legend.
const LEGEND_X: f64 = 10.0;
/// Top baseline of the drill legend heading, clear below the width dimension.
const LEGEND_TOP: f64 = 54.0;
/// Bottom margin of the drill legend.
const LEGEND_FOOT: f64 = 10.0;
/// Maximum columns in the drill legend; three columns inside
/// `LEGEND_X..LEGEND_MAX_X` hold up to the 64 tools a drill chart allows.
const LEGEND_MAX_COLS: usize = 3;
/// Maximum text size of a legend row.
const LEGEND_TEXT: f64 = 2.2;
/// Maximum row pitch of the legend. A row's text and its symbol are both under
/// 2.3 mm tall at `LEGEND_TEXT`, so this pitch keeps one row clear of the next.
const LEGEND_ROW_H: f64 = 2.8;
/// Two-column capacity threshold before switching to three columns in the
/// drill legend, keeping text at or above PDF's 4 pt (1.411 mm) floor.
const LEGEND_TWO_COL_MAX: usize = 42;
/// Minimum row pitch of the drill legend so rows remain legible.
const LEGEND_MIN_ROW_H: f64 = 1.5;
/// HP-GL character width factor (`0.62` of font height), used as an upper
/// bound when sizing legend text to fit a column.
const TEXT_ADVANCE_FACTOR: f64 = 0.62;
const MAX_DRILL_MARKS: usize = 50_000;
/// Left edge of the outline panel. The space beside it holds the height
/// dimension line and its value, so both stay on the page and off the board.
const PANEL_X: f64 = 34.0;
/// Foot of the outline panel. The space below it holds the width dimension
/// line and its value, clear of the drill legend heading.
const PANEL_Y: f64 = 72.0;
/// Panel width, which ends left of the text sections that start at 118 mm.
const PANEL_W: f64 = 81.0;
/// Right edge of the drill legend, matching the outline panel so a 3 mm
/// gutter keeps legend rows clear of `SECTION_X`.
const LEGEND_MAX_X: f64 = PANEL_X + PANEL_W;
const PANEL_H: f64 = 95.0;
/// Distance from the outline to the height line, wide enough for the value
/// text to sit between the two.
const HEIGHT_DIM_GAP: f64 = 22.0;
/// Distance from the outline to the width line, which carries its value above.
const WIDTH_DIM_GAP: f64 = 10.0;
const INK: [f64; 3] = [0.05, 0.05, 0.05];
const MUTED: [f64; 3] = [0.35, 0.35, 0.35];

/// Landscape A4 sheet bounds in millimetres for fitting vector exports.
pub(crate) fn page_bounds() -> (Point, Point) {
    (Point::new(0.0, 0.0), Point::new(FAB_PAGE_W, FAB_PAGE_H))
}

fn configure_fab_pdf(page: &mut PdfPage, page_w_pt: f64, page_h_pt: f64) {
    let scale_w = page_w_pt / (FAB_PAGE_W * PDF_K);
    let scale_h = page_h_pt / (FAB_PAGE_H * PDF_K);
    page.scale = scale_w.min(scale_h).clamp(0.02, 4.0);
    page.origin_x = 0.0;
    page.origin_y = page_h_pt;
}

/// Maps sheet coordinates (y up from the foot of the page) into the y-down
/// space [`PdfPage`] expects.
struct FabYDown<'a, P: DrawPage + ?Sized> {
    inner: &'a mut P,
    page_h_mm: f64,
}

impl<P: DrawPage + ?Sized> FabYDown<'_, P> {
    fn map(&self, p: Point) -> Point {
        Point::new(p.x, self.page_h_mm - p.y)
    }
}

/// Contract: crates/io/src/lib.rs
impl<P: DrawPage + ?Sized> DrawPage for FabYDown<'_, P> {
    fn path(&mut self, points: &[Point], rgb: [f64; 3], w: f64, fill: bool) -> Result<(), String> {
        let mapped: Vec<Point> = points.iter().map(|pt| self.map(*pt)).collect();
        self.inner.path(&mapped, rgb, w, fill)
    }

    fn circle(
        &mut self,
        center: Point,
        radius: f64,
        rgb: [f64; 3],
        w: f64,
        fill: bool,
    ) -> Result<(), String> {
        self.inner.circle(self.map(center), radius, rgb, w, fill)
    }

    fn text(&mut self, at: Point, size: f64, rgb: [f64; 3], value: &str) -> Result<(), String> {
        self.inner.text(self.map(at), size, rgb, value)
    }
}

/// Draws the fabrication sheet into any vector surface.
pub(crate) fn draw(page: &mut impl DrawPage, p: &Project) -> Result<(), String> {
    let title = project_title(p);
    page.text(
        Point::new(10.0, FAB_PAGE_H - 8.0),
        4.5,
        INK,
        &format!("Fabrication drawing: {title}"),
    )?;
    draw_outline_panel(page, p)?;
    draw_drill_legend(page, p)?;
    let mut y = FAB_PAGE_H - 20.0;
    y = write_section(page, y, "Layer stackup", stackup_section_lines(p)?)?;
    y = write_section(page, y, "Drill chart", drill_section_lines(p)?)?;
    y = write_section(page, y, "Controlled impedance", impedance_section_lines(p)?)?;
    y = write_section(page, y, "Fabrication notes", notes_section_lines(p)?)?;
    y = write_section(page, y, "Board class", board_class_lines(p)?)?;
    let revision = revision_block_lines(p);
    let foot = 14.0 + 3.8 * revision.len() as f64;
    let _ = write_section(page, y.min(foot + 10.0), "Revision block", revision)?;
    Ok(())
}

/// One-page fabrication drawing with extractable text for stackup, drills and revision.
pub fn fab_drawing_pdf(p: &Project) -> Result<Vec<u8>, String> {
    p.validate()?;
    let mut page = PdfPage::new();
    page.op("1 1 1 rg 0 0 842 595 re f")?;
    configure_fab_pdf(&mut page, 842.0, 595.0);
    let mut surface = FabYDown {
        inner: &mut page,
        page_h_mm: FAB_PAGE_H,
    };
    draw(&mut surface, p)?;
    pdf_bytes_from_ops(page.ops, 842.0, 595.0)
}

/// One-page fabrication drawing as an SVG document with drill map and dimensions.
pub fn fab_drawing_svg(p: &Project) -> Result<String, String> {
    p.validate()?;
    let mut page = FabSvgPage::new();
    draw(&mut page, p)?;
    page.finish("fabrication drawing")
}

/// PostScript wrapper for the fabrication drawing view.
pub(crate) fn fab_postscript(p: &Project) -> Result<String, String> {
    p.validate()?;
    let mut page = PdfPage::new();
    page.pdf_font = false;
    configure_fab_pdf(&mut page, 792.0, 612.0);
    page.color([1.0, 1.0, 1.0], false)?;
    page.op("0 0 792 612 re f")?;
    let mut surface = FabYDown {
        inner: &mut page,
        page_h_mm: FAB_PAGE_H,
    };
    draw(&mut surface, p)?;
    let title = project_title(p);
    Ok(format!(
        "%!PS-Adobe-3.0\n%%Title: PCBCraft fab view of {title}\n%%BoundingBox: 0 0 792 612\n%%Pages: 1\n%%EndComments\n%%Page: 1 1\n{}showpage\n%%EOF\n",
        page.ops
    ))
}

/// HP-GL wrapper for the fabrication drawing view.
pub(crate) fn fab_hpgl(p: &Project) -> Result<String, String> {
    p.validate()?;
    let (min, max) = page_bounds();
    let mut page = Hpgl::new();
    page.fit(min, max);
    draw(&mut page, p)?;
    Ok(format!("IN;SP1;\n{}PU;\n", page.body))
}

struct OutlinePanel {
    x0: f64,
    y0: f64,
    h: f64,
    min_x: f64,
    max_y: f64,
    scale: f64,
}

impl OutlinePanel {
    fn for_board(p: &Project) -> Self {
        let edge = board_edge(p);
        let (min_x, max_x, min_y, max_y) = edge.iter().fold(
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ),
            |(min_x, max_x, min_y, max_y), pt| {
                (
                    min_x.min(pt.x),
                    max_x.max(pt.x),
                    min_y.min(pt.y),
                    max_y.max(pt.y),
                )
            },
        );
        let design_w = (max_x - min_x).max(0.001);
        let design_h = (max_y - min_y).max(0.001);
        let scale = (PANEL_W / design_w).min(PANEL_H / design_h);
        Self {
            x0: PANEL_X,
            y0: PANEL_Y,
            h: PANEL_H,
            min_x,
            max_y,
            scale,
        }
    }

    fn map(&self, pt: Point) -> Point {
        Point::new(
            self.x0 + (pt.x - self.min_x) * self.scale,
            self.y0 + (self.max_y - pt.y) * self.scale,
        )
    }

    fn drawn_w(&self, p: &Project) -> f64 {
        self.design_w(p) * self.scale
    }

    fn drawn_h(&self, p: &Project) -> f64 {
        self.design_h(p) * self.scale
    }

    fn design_w(&self, p: &Project) -> f64 {
        let edge = board_edge(p);
        let (min_x, max_x, _min_y, _max_y) = edge.iter().fold(
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ),
            |(min_x, max_x, min_y, max_y), pt| {
                (
                    min_x.min(pt.x),
                    max_x.max(pt.x),
                    min_y.min(pt.y),
                    max_y.max(pt.y),
                )
            },
        );
        (max_x - min_x).max(0.001)
    }

    fn design_h(&self, p: &Project) -> f64 {
        let edge = board_edge(p);
        let (_min_x, _max_x, min_y, max_y) = edge.iter().fold(
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ),
            |(min_x, max_x, min_y, max_y), pt| {
                (
                    min_x.min(pt.x),
                    max_x.max(pt.x),
                    min_y.min(pt.y),
                    max_y.max(pt.y),
                )
            },
        );
        (max_y - min_y).max(0.001)
    }
}

fn draw_outline_panel(page: &mut impl DrawPage, p: &Project) -> Result<(), String> {
    let panel = OutlinePanel::for_board(p);
    page.text(
        Point::new(panel.x0, panel.y0 + panel.h + 5.0),
        3.2,
        INK,
        "Board outline",
    )?;
    let edge = board_edge(p);
    let mut pts: Vec<Point> = edge.iter().map(|pt| panel.map(*pt)).collect();
    if pts.len() >= 2 {
        pts.push(pts[0]);
        page.path(&pts, INK, 0.25, false)?;
    }
    let mut marks = 0usize;
    let groups = drill_tool_groups(p)?;
    for group in &groups {
        let symbol = group.number - 1;
        for hit in &group.hits {
            marks += 1;
            if marks > MAX_DRILL_MARKS {
                return Err("the fabrication drawing has too many drill marks".into());
            }
            let centre = panel.map(Point::new(hit.x, hit.y));
            let symbol_r = (1.2_f64).min(panel.scale * hit.d_um as f64 / 1_000.0 * 0.45);
            draw_tool_symbol(page, symbol, centre, symbol_r.max(0.35))?;
            if hit.span_um > 0 {
                let ux = hit.ux * panel.scale;
                let uy = -hit.uy * panel.scale;
                let len = ux.hypot(uy);
                if len > 1e-9 {
                    let along = Point::new(ux / len, uy / len);
                    let half = hit.span_um as f64 / 1_000.0 * panel.scale * 0.5;
                    let a = Point::new(centre.x - along.x * half, centre.y - along.y * half);
                    let b = Point::new(centre.x + along.x * half, centre.y + along.y * half);
                    page.path(&[a, b], MUTED, 0.2, false)?;
                }
            }
        }
    }
    let left = panel.x0;
    let right = panel.x0 + panel.drawn_w(p);
    let bottom = panel.y0;
    let top = panel.y0 + panel.drawn_h(p);
    let width_mm = panel.design_w(p);
    let height_mm = panel.design_h(p);
    draw_horizontal_dimension(page, left, right, bottom - WIDTH_DIM_GAP, width_mm)?;
    draw_vertical_dimension(page, left - HEIGHT_DIM_GAP, bottom, top, height_mm)?;
    Ok(())
}

/// Draws the drill tool symbol legend strictly left of `SECTION_X`.
///
/// # Rules
/// - Keeps all columns inside `LEGEND_X..LEGEND_MAX_X` so multi-column
///   legends never cross into the right-hand text sections.
/// - Scales row pitch and text size uniformly when tool counts grow so rows
///   and columns do not overlap.
fn draw_drill_legend(page: &mut impl DrawPage, p: &Project) -> Result<(), String> {
    let groups = drill_tool_groups(p)?;
    if groups.is_empty() {
        return Ok(());
    }
    page.text(Point::new(LEGEND_X, LEGEND_TOP), 3.0, INK, "Drill symbols")?;
    let first_y = LEGEND_TOP - 4.0;
    let avail_h = first_y - LEGEND_FOOT;
    let base_rows = (avail_h / LEGEND_ROW_H).floor() as usize;
    let labels: Vec<String> = groups
        .iter()
        .map(|group| {
            let plated = if group.plated { "plated" } else { "unplated" };
            format!(
                "T{} {:.3} mm slot {:.3} mm {plated}",
                group.number,
                group.d_um as f64 / 1_000.0,
                group.span_um as f64 / 1_000.0,
            )
        })
        .collect();
    let max_chars = labels
        .iter()
        .map(|s| s.chars().count())
        .max()
        .unwrap_or(1)
        .max(1);
    let cols = if groups.len() <= base_rows {
        1
    } else if groups.len() <= LEGEND_TWO_COL_MAX {
        2
    } else {
        LEGEND_MAX_COLS
    };
    let rows_per_col = groups.len().div_ceil(cols).max(base_rows.min(groups.len()));
    let row_h = (avail_h / rows_per_col as f64).min(LEGEND_ROW_H);
    if row_h < LEGEND_MIN_ROW_H {
        return Err("fabrication drawing does not fit on one page".into());
    }
    let col_w = (LEGEND_MAX_X - LEGEND_X) / cols as f64;
    let (symbol_dx, text_dx, gutter) = if cols <= 2 {
        (4.0, 8.0, 2.0)
    } else {
        (2.0, 4.2, 1.5)
    };
    let max_text_w = col_w - text_dx - gutter;
    let width_fit = max_text_w / (TEXT_ADVANCE_FACTOR * max_chars as f64);
    let text_size = LEGEND_TEXT.min(row_h * 0.79).min(width_fit);
    let symbol_r = (0.85_f64).min(row_h * 0.31);
    let text_dy = text_size * (0.6 / LEGEND_TEXT);
    for (index, (group, label)) in groups.iter().zip(labels.iter()).enumerate() {
        let col = index / rows_per_col;
        let row = index % rows_per_col;
        let x0 = LEGEND_X + col as f64 * col_w;
        let y = first_y - row as f64 * row_h;
        draw_tool_symbol(
            page,
            group.number - 1,
            Point::new(x0 + symbol_dx, y),
            symbol_r,
        )?;
        page.text(Point::new(x0 + text_dx, y - text_dy), text_size, INK, label)?;
    }
    Ok(())
}

fn draw_tool_symbol(
    page: &mut impl DrawPage,
    index: usize,
    centre: Point,
    radius: f64,
) -> Result<(), String> {
    let r = radius.max(0.3);
    match index % 6 {
        0 => page.circle(centre, r, INK, 0.2, false)?,
        1 => {
            let h = r * 1.2;
            page.path(
                &[
                    Point::new(centre.x - h, centre.y - h),
                    Point::new(centre.x + h, centre.y - h),
                    Point::new(centre.x + h, centre.y + h),
                    Point::new(centre.x - h, centre.y + h),
                    Point::new(centre.x - h, centre.y - h),
                ],
                INK,
                0.2,
                false,
            )?;
        }
        2 => {
            let h = r * 1.3;
            page.path(
                &[
                    Point::new(centre.x, centre.y + h),
                    Point::new(centre.x - h, centre.y - h),
                    Point::new(centre.x + h, centre.y - h),
                    Point::new(centre.x, centre.y + h),
                ],
                INK,
                0.2,
                false,
            )?;
        }
        3 => {
            page.path(
                &[
                    Point::new(centre.x - r, centre.y),
                    Point::new(centre.x + r, centre.y),
                ],
                INK,
                0.25,
                false,
            )?;
            page.path(
                &[
                    Point::new(centre.x, centre.y - r),
                    Point::new(centre.x, centre.y + r),
                ],
                INK,
                0.25,
                false,
            )?;
        }
        4 => {
            page.path(
                &[
                    Point::new(centre.x - r, centre.y - r),
                    Point::new(centre.x + r, centre.y + r),
                ],
                INK,
                0.25,
                false,
            )?;
        }
        _ => {
            page.path(
                &[
                    Point::new(centre.x - r, centre.y + r),
                    Point::new(centre.x + r, centre.y - r),
                ],
                INK,
                0.25,
                false,
            )?;
        }
    }
    if index >= 6 {
        let angle = (index as f64) * 0.85;
        let mark = Point::new(
            centre.x + r * 0.42 * angle.cos(),
            centre.y + r * 0.42 * angle.sin(),
        );
        page.circle(mark, r * 0.18, INK, 0.15, true)?;
    }
    Ok(())
}

fn draw_horizontal_dimension(
    page: &mut impl DrawPage,
    x1: f64,
    x2: f64,
    y: f64,
    value_mm: f64,
) -> Result<(), String> {
    page.path(&[Point::new(x1, y), Point::new(x2, y)], MUTED, 0.15, false)?;
    for x in [x1, x2] {
        page.path(
            &[Point::new(x, y - 1.2), Point::new(x, y + 1.2)],
            MUTED,
            0.15,
            false,
        )?;
        let dir = if x == x1 { 1.0 } else { -1.0 };
        page.path(
            &[Point::new(x, y), Point::new(x + 1.8 * dir, y - 0.9)],
            MUTED,
            0.15,
            false,
        )?;
        page.path(
            &[Point::new(x, y), Point::new(x + 1.8 * dir, y + 0.9)],
            MUTED,
            0.15,
            false,
        )?;
    }
    let label = format!("{value_mm:.3} mm");
    page.text(
        Point::new((x1 + x2) / 2.0 - label.len() as f64 * 0.65, y + 1.8),
        2.4,
        MUTED,
        &label,
    )
}

fn draw_vertical_dimension(
    page: &mut impl DrawPage,
    x: f64,
    y1: f64,
    y2: f64,
    value_mm: f64,
) -> Result<(), String> {
    page.path(&[Point::new(x, y1), Point::new(x, y2)], MUTED, 0.15, false)?;
    for y in [y1, y2] {
        page.path(
            &[Point::new(x - 1.2, y), Point::new(x + 1.2, y)],
            MUTED,
            0.15,
            false,
        )?;
        let dir = if y == y1 { 1.0 } else { -1.0 };
        page.path(
            &[Point::new(x, y), Point::new(x - 0.9, y + 1.8 * dir)],
            MUTED,
            0.15,
            false,
        )?;
        page.path(
            &[Point::new(x, y), Point::new(x + 0.9, y + 1.8 * dir)],
            MUTED,
            0.15,
            false,
        )?;
    }
    let label = format!("{value_mm:.3} mm");
    page.text(Point::new(x + 2.5, (y1 + y2) / 2.0), 2.4, MUTED, &label)
}

struct FabSvgPage {
    body: String,
    ops: usize,
}

impl FabSvgPage {
    fn new() -> Self {
        Self {
            body: String::new(),
            ops: 0,
        }
    }
    fn svg_y(y: f64) -> f64 {
        FAB_PAGE_H - y
    }
    fn rgb(rgb: [f64; 3]) -> String {
        format!(
            "#{:02x}{:02x}{:02x}",
            (rgb[0] * 255.0).round() as u8,
            (rgb[1] * 255.0).round() as u8,
            (rgb[2] * 255.0).round() as u8
        )
    }
    fn finish(self, name: &str) -> Result<String, String> {
        Ok(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{FAB_PAGE_W}\" height=\"{FAB_PAGE_H}\" viewBox=\"0 0 {FAB_PAGE_W} {FAB_PAGE_H}\" font-family=\"sans-serif\"><title>{}</title>{}</svg>",
            svg_escape(name),
            self.body
        ))
    }
}

/// Contract: crates/io/src/lib.rs
impl DrawPage for FabSvgPage {
    fn path(&mut self, points: &[Point], rgb: [f64; 3], w: f64, fill: bool) -> Result<(), String> {
        self.ops += 1;
        if self.ops > PDF_MAX_OPS {
            return Err("the fabrication drawing is too complex for one SVG page".into());
        }
        if points.len() < 2 {
            return Ok(());
        }
        let list: Vec<String> = points
            .iter()
            .map(|p| format!("{},{}", svg_num(p.x), svg_num(Self::svg_y(p.y))))
            .collect();
        let color = Self::rgb(rgb);
        if fill && points.len() >= 3 {
            self.body.push_str(&format!(
                "<polygon points=\"{}\" fill=\"{color}\" stroke=\"{color}\" stroke-width=\"{}\"/>\n",
                list.join(" "),
                svg_num(w.max(0.05))
            ));
        } else {
            self.body.push_str(&format!(
                "<polyline points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{}\"/>\n",
                list.join(" "),
                svg_num(w.max(0.05))
            ));
        }
        Ok(())
    }
    fn circle(
        &mut self,
        center: Point,
        radius: f64,
        rgb: [f64; 3],
        w: f64,
        fill: bool,
    ) -> Result<(), String> {
        self.ops += 1;
        if self.ops > PDF_MAX_OPS {
            return Err("the fabrication drawing is too complex for one SVG page".into());
        }
        let color = Self::rgb(rgb);
        self.body.push_str(&format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" stroke=\"{color}\" stroke-width=\"{}\"/>\n",
            svg_num(center.x),
            svg_num(Self::svg_y(center.y)),
            svg_num(radius),
            if fill { color.as_str() } else { "none" },
            svg_num(w.max(0.05))
        ));
        Ok(())
    }
    fn text(&mut self, at: Point, size: f64, rgb: [f64; 3], value: &str) -> Result<(), String> {
        if value.is_empty() {
            return Ok(());
        }
        self.ops += 1;
        if self.ops > PDF_MAX_OPS {
            return Err("the fabrication drawing is too complex for one SVG page".into());
        }
        let color = Self::rgb(rgb);
        self.body.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"{color}\">{}</text>\n",
            svg_num(at.x),
            svg_num(Self::svg_y(at.y)),
            svg_num(size.max(0.5)),
            svg_escape(value)
        ));
        Ok(())
    }
}

const DEFAULT_COPPER_MM: f64 = 0.035;

fn write_section(
    page: &mut impl DrawPage,
    mut y: f64,
    heading: &str,
    lines: Vec<String>,
) -> Result<f64, String> {
    if lines.is_empty() {
        return Ok(y);
    }
    if y < 14.0 {
        return Err("fabrication drawing does not fit on one page".into());
    }
    page.text(Point::new(SECTION_X, y), 3.8, INK, heading)?;
    y -= 4.5;
    for line in lines {
        if y < 12.0 {
            return Err("fabrication drawing does not fit on one page".into());
        }
        page.text(Point::new(SECTION_X + 2.0, y), 3.0, INK, &line)?;
        y -= 3.5;
    }
    y -= 2.0;
    Ok(y)
}

fn stackup_section_lines(p: &Project) -> Result<Vec<String>, String> {
    if p.board.layer_records.is_empty() {
        return Ok(vec![]);
    }
    let raw = stackup_text(p)?;
    let mut out = Vec::new();
    let mut in_table = false;
    for line in raw.lines() {
        if line.starts_with("NAME,KIND,THICKNESS_MM") {
            in_table = true;
            out.push(line.to_string());
            continue;
        }
        if in_table {
            if line.is_empty() || line.starts_with("Total recorded") {
                if line.starts_with("Total recorded") {
                    out.push(line.to_string());
                }
                break;
            }
            out.push(line.to_string());
        }
    }
    if let Some(m) = &p.board.machining {
        if let Some(v) = m.drill_tolerance {
            out.push(format!("Drill tolerance +/-{v:.3} mm"));
        }
        if let Some(v) = m.edge_tolerance {
            out.push(format!("Edge tolerance +/-{v:.3} mm"));
        }
        if let Some(v) = m.edge_plating {
            out.push(format!("Edge plating: {}", if v { "yes" } else { "no" }));
        }
    }
    Ok(out)
}

fn drill_section_lines(p: &Project) -> Result<Vec<String>, String> {
    let csv = drill_chart_csv(p)?;
    let mut rows: Vec<String> = Vec::new();
    for line in csv.lines() {
        if line.starts_with("TOOL,")
            || (line.starts_with('T') && line.contains(',') && !line.starts_with("TOTAL"))
        {
            rows.push(line.to_string());
        }
    }
    if rows.len() <= 1 {
        return Ok(vec![]);
    }
    Ok(rows)
}

fn dielectric_for(p: &Project, layer: Layer) -> (f64, f64) {
    p.dielectric_beside(&p.layer_name(layer))
        .unwrap_or((p.board.thickness, p.board.er))
}

fn copper_thickness(p: &Project, layer: Layer) -> f64 {
    let name = p.layer_name(layer);
    p.board
        .layer_records
        .iter()
        .find(|r| r.name == name && r.kind == "copper" && r.thickness > 0.0)
        .map(|r| r.thickness)
        .unwrap_or(DEFAULT_COPPER_MM)
}

fn widest(p: &Project, net: u64) -> Option<(f64, Layer)> {
    p.board
        .tracks
        .iter()
        .filter(|t| t.net == net)
        .fold(None, |best: Option<(f64, Layer)>, t| match best {
            Some((w, _)) if w >= t.width => best,
            _ => Some((t.width, t.layer)),
        })
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn impedance_section_lines(p: &Project) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let mut seen_pairs: BTreeSet<String> = BTreeSet::new();
    for net in &p.nets {
        let Some((width, layer)) = widest(p, net.id) else {
            continue;
        };
        let copper = copper_thickness(p, layer);
        let (height, er) = dielectric_for(p, layer);
        let Some(m) = imp::microstrip(width, height, copper, er) else {
            continue;
        };
        let mut line = format!(
            "{} {} mm on {}: {:.2} ohm",
            net.name,
            round2(width),
            p.layer_name(layer),
            round2(m.ohms)
        );
        if let Some(pair) = p
            .board
            .diff_pairs
            .iter()
            .find(|d| d.net_p == net.id || d.net_n == net.id)
            && seen_pairs.insert(pair.name.clone())
            && let Some(c) = imp::coupled_microstrip(width, pair.gap, height, er)
        {
            line.push_str(&format!(
                ", pair {} Zdiff {:.2} ohm",
                pair.name,
                round2(c.z_diff())
            ));
        }
        lines.push(line);
    }
    Ok(lines)
}

fn notes_section_lines(p: &Project) -> Result<Vec<String>, String> {
    const REVISION_KEYS: &[&str] = &[
        "title", "revision", "date", "company", "drawn_by", "contact",
    ];
    let mut lines = Vec::new();
    if let Some(v) = p.meta.get("notes").filter(|s| !s.is_empty()) {
        lines.push(v.clone());
    }
    for (key, value) in &p.meta {
        if value.is_empty() || REVISION_KEYS.contains(&key.as_str()) {
            continue;
        }
        if key == "notes" || key == "ipc_class" || key == "impedance" {
            continue;
        }
        lines.push(format!("{key}: {value}"));
    }
    if let Some(v) = p.meta.get("impedance").filter(|s| !s.is_empty()) {
        lines.push(format!("Impedance notes: {v}"));
    }
    if !p.board.finish.trim().is_empty() {
        lines.push(format!("Surface finish: {}", p.board.finish.trim()));
    }
    Ok(lines)
}

fn board_class_lines(p: &Project) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    if let Some(v) = p.meta.get("ipc_class").filter(|s| !s.is_empty()) {
        lines.push(format!("IPC class: {v}"));
    }
    for class in &p.net_classes {
        lines.push(format!(
            "Net class {}: clearance {:.3} mm, width {:.3} mm",
            class.name, class.clearance, class.width
        ));
    }
    Ok(lines)
}

fn page_settings(p: &Project) -> pcbcraft_doc::PageSettings {
    p.page_settings
        .iter()
        .find(|s| s.sheet == 0)
        .cloned()
        .unwrap_or_else(|| pcbcraft_doc::PageSettings::new(0))
}

fn meta_or_page<'a>(p: &'a Project, key: &str, page: &'a str) -> Option<&'a str> {
    if !page.is_empty() {
        return Some(page);
    }
    p.meta
        .get(key)
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
}

fn revision_block_lines(p: &Project) -> Vec<String> {
    let page = page_settings(p);
    let mut lines = vec![
        format!(
            "Title: {}",
            meta_or_page(p, "title", p.page_name(0).unwrap_or_default())
                .unwrap_or(project_title(p))
        ),
        format!(
            "Revision: {}",
            meta_or_page(p, "revision", page.revision.as_str()).unwrap_or("-")
        ),
        format!(
            "Date: {}",
            meta_or_page(p, "date", page.date.as_str()).unwrap_or("-")
        ),
        format!(
            "Company: {}",
            meta_or_page(p, "company", page.company.as_str()).unwrap_or("-")
        ),
        format!(
            "Drawn by: {}",
            meta_or_page(p, "drawn_by", page.drawn_by.as_str()).unwrap_or("-")
        ),
    ];
    if let Some(v) = p.meta.get("contact").filter(|s| !s.is_empty()) {
        lines.push(format!("Contact: {v}"));
    }
    lines
}

fn board_edge(p: &Project) -> Vec<Point> {
    match &p.board.outline {
        Some(o) => o.clone(),
        None => vec![
            Point::new(0.0, 0.0),
            Point::new(p.board.width, 0.0),
            Point::new(p.board.width, p.board.height),
            Point::new(0.0, p.board.height),
        ],
    }
}

fn project_title(p: &Project) -> &str {
    if p.name.trim().is_empty() {
        "untitled board"
    } else {
        p.name.trim()
    }
}

fn svg_num(v: f64) -> String {
    format!("{:.3}", v + 0.0)
}

fn svg_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{LayerRecord, MachiningNotes, Net, Via};
    use std::collections::BTreeMap;

    fn drill_groups_from_csv(text: &str) -> BTreeMap<usize, (f64, f64, bool, usize)> {
        let mut out = BTreeMap::new();
        for line in text.lines() {
            if !line.starts_with('T') || line.starts_with("TOTAL") || line.starts_with("TOOL,") {
                continue;
            }
            let parts: Vec<&str> = line.split(',').collect();
            if parts.len() < 5 {
                continue;
            }
            let n: usize = parts[0].trim_start_matches('T').parse().unwrap_or(0);
            let d: f64 = parts[1].parse().unwrap_or(0.0);
            let span: f64 = parts[2].parse().unwrap_or(0.0);
            let plated = parts[3] == "yes";
            let count: usize = parts[4].parse().unwrap_or(0);
            out.insert(n, (d, span, plated, count));
        }
        out
    }

    fn svg_shape_count(svg: &str) -> usize {
        svg.matches("<polyline").count() + svg.matches("<circle").count()
    }

    fn hpgl_max_plot_y(body: &str) -> Option<i64> {
        let mut max_y = i64::MIN;
        let mut found = false;
        for line in body.lines() {
            for segment in line.split(';') {
                let segment = segment.trim();
                let Some(rest) = segment
                    .strip_prefix("PU")
                    .or_else(|| segment.strip_prefix("PD"))
                else {
                    continue;
                };
                let nums: Vec<i64> = rest.split(',').filter_map(|n| n.parse().ok()).collect();
                for y in nums.iter().skip(1).step_by(2) {
                    max_y = max_y.max(*y);
                    found = true;
                }
            }
        }
        found.then_some(max_y)
    }

    /// Reads one quoted attribute from the text of an SVG element.
    fn svg_attr<'a>(element: &'a str, name: &str) -> Option<&'a str> {
        element
            .split_once(&format!(" {name}=\""))?
            .1
            .split('"')
            .next()
    }

    /// Every polyline of the sheet in drawing order, with y up from the foot.
    fn svg_lines(svg: &str) -> Vec<Vec<Point>> {
        svg.split("<polyline")
            .skip(1)
            .filter_map(|element| svg_attr(element, "points"))
            .map(|points| {
                points
                    .split_whitespace()
                    .filter_map(|pair| {
                        let (x, y) = pair.split_once(',')?;
                        Some(Point::new(
                            x.parse().ok()?,
                            FAB_PAGE_H - y.parse::<f64>().ok()?,
                        ))
                    })
                    .collect()
            })
            .collect()
    }

    /// Start point (y up from the foot) and font size of the text `value`.
    fn svg_text_at(svg: &str, value: &str) -> Option<(Point, f64)> {
        svg.split("<text").skip(1).find_map(|element| {
            let shown = element.split_once('>')?.1.split('<').next()?;
            if shown != value {
                return None;
            }
            let x = svg_attr(element, "x")?.parse().ok()?;
            let y: f64 = svg_attr(element, "y")?.parse().ok()?;
            let size = svg_attr(element, "font-size")?.parse().ok()?;
            Some((Point::new(x, FAB_PAGE_H - y), size))
        })
    }

    fn drill_groups_from_tools(
        tools: &[crate::cam_drill::DrillTool],
    ) -> BTreeMap<usize, (f64, f64, bool, usize)> {
        let mut out = BTreeMap::new();
        for (index, group) in tools.iter().enumerate() {
            out.insert(
                index + 1,
                (
                    group.diameter_mm,
                    group.slot_mm,
                    group.plated,
                    group.hits.len(),
                ),
            );
        }
        out
    }

    #[test]
    fn fab_drawing_pdf_lists_stackup_drills_and_revision() -> Result<(), String> {
        let mut project = Project::default();
        project.meta.insert("revision".into(), "B".into());
        project.meta.insert("company".into(), "Example Co".into());
        project.board.layer_records.push(LayerRecord {
            name: "L1".into(),
            kind: "copper".into(),
            thickness: 0.035,
            ..Default::default()
        });
        project.board.layer_records.push(LayerRecord {
            name: "core".into(),
            kind: "core".into(),
            thickness: 1.2,
            ..Default::default()
        });
        project.board.machining = Some(MachiningNotes {
            drill_tolerance: Some(0.05),
            ..Default::default()
        });
        project.nets.push(Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(5.0, 5.0),
            end: Point::new(15.0, 5.0),
            width: 0.25,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(Via {
            id: 3,
            net: 1,
            position: Point::new(10.0, 10.0),
            diameter: 0.8,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.validate()?;
        let pdf = fab_drawing_pdf(&project)?;
        let text = String::from_utf8(pdf).map_err(|_| "PDF uses ASCII")?;
        assert!(
            text.contains("L1,copper,0.035"),
            "stackup row is extractable"
        );
        assert!(text.contains("T1,0.300"), "drill chart row is extractable");
        assert!(
            text.contains("Revision block"),
            "revision heading is present"
        );
        assert!(text.contains("Revision: B"), "revision value is present");
        assert!(text.contains("SIG"), "impedance line names the net");
        Ok(())
    }

    #[test]
    fn fab_drawing_omits_empty_stackup_and_drill_sections() -> Result<(), String> {
        let project = Project::default();
        project.validate()?;
        let pdf = fab_drawing_pdf(&project)?;
        let text = String::from_utf8(pdf).map_err(|_| "PDF uses ASCII")?;
        assert!(!text.contains("Layer stackup"), "empty stackup is omitted");
        assert!(
            !text.contains("Drill chart"),
            "empty drill chart is omitted"
        );
        assert!(text.contains("Revision block"), "revision block stays");
        Ok(())
    }

    #[test]
    fn fab_drawing_svg_contains_dimensions_and_drill_table() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 100.0;
        project.board.height = 50.0;
        project.board.layer_records.push(LayerRecord {
            name: "L1".into(),
            kind: "copper".into(),
            thickness: 0.035,
            ..Default::default()
        });
        project.board.vias.push(Via {
            id: 3,
            net: 1,
            position: Point::new(10.0, 10.0),
            diameter: 0.8,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.nets.push(Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        project.validate()?;
        let svg = fab_drawing_svg(&project)?;
        assert!(svg.contains("100.000 mm"), "SVG shows width dimension");
        assert!(svg.contains("50.000 mm"), "SVG shows height dimension");
        assert!(
            svg.contains("T1,0.300"),
            "SVG must contain drill table row per tool"
        );
        Ok(())
    }

    #[test]
    fn fab_drawing_marks_every_hit_with_its_tool_symbol() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.vias.push(Via {
            id: 1,
            net: 1,
            position: Point::new(5.0, 5.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.vias.push(Via {
            id: 2,
            net: 1,
            position: Point::new(15.0, 8.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 3,
            position: Point::new(20.0, 20.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.nets.push(Net {
            id: 4,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.vias[0].net = 4;
        project.board.vias[1].net = 4;
        project.validate()?;
        let mut bare = project.clone();
        bare.board.vias.clear();
        bare.board.holes.clear();
        bare.validate()?;
        let baseline = svg_shape_count(&fab_drawing_svg(&bare)?);
        let svg = fab_drawing_svg(&project)?;
        let with_drills = svg_shape_count(&svg);
        let groups = crate::fab_export::drill_tool_groups(&project)?;
        let mark_shapes: usize = groups.iter().map(|g| g.hits.len()).sum();
        assert!(
            with_drills >= baseline + mark_shapes,
            "each drill hit adds mark geometry (baseline {baseline}, with drills {with_drills}, hits {mark_shapes})"
        );
        assert!(
            svg.contains("Drill symbols"),
            "legend heading names the symbol list"
        );
        assert!(
            svg.contains("T1") && svg.contains("T2"),
            "legend lists each tool"
        );
        let mut rows = Vec::new();
        for group in &groups {
            let plated = if group.plated { "plated" } else { "unplated" };
            let label = format!(
                "T{} {:.3} mm slot {:.3} mm {plated}",
                group.number,
                group.d_um as f64 / 1_000.0,
                group.span_um as f64 / 1_000.0,
            );
            rows.push(svg_text_at(&svg, &label).ok_or(format!("no legend row reads {label}"))?);
        }
        assert_eq!(rows.len(), 2, "the board has two drill tools");
        let (first, size) = rows[0];
        let (second, _) = rows[1];
        assert!(
            (first.x - second.x).abs() < 1e-9 && first.y - second.y >= size + 0.5,
            "the second legend row sits a full text height below the first ({} then {}, text {size})",
            first.y,
            second.y
        );
        Ok(())
    }

    #[test]
    fn fab_drawing_dimensions_the_outline() -> Result<(), String> {
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        // A wide board, a narrow one and one in between.
        for (width, height) in [(80.0, 30.0), (20.0, 100.0), (60.0, 120.0)] {
            let mut project = Project::default();
            project.board.width = width;
            project.board.height = height;
            // Four tools, so the legend has rows for a stray line to cross.
            for (id, diameter) in [(1, 0.5), (2, 0.6), (3, 0.7), (4, 0.8)] {
                project.board.holes.push(pcbcraft_doc::Hole {
                    id,
                    position: Point::new(3.0 * id as f64, 5.0),
                    diameter,
                    end: None,
                    screw_head_diameter: None,
                    washer_diameter: None,
                    standoff_diameter: None,
                });
            }
            project.validate()?;
            let svg = fab_drawing_svg(&project)?;
            let lines = svg_lines(&svg);
            assert!(
                lines.iter().flatten().all(|pt| {
                    (0.0..=FAB_PAGE_W).contains(&pt.x) && (0.0..=FAB_PAGE_H).contains(&pt.y)
                }),
                "every line of the {width} x {height} board stays on the page"
            );

            // The outline is the first line drawn on the sheet.
            let outline = lines.first().ok_or("the outline is missing")?;
            let left = outline.iter().map(|pt| pt.x).fold(f64::INFINITY, f64::min);
            let right = outline
                .iter()
                .map(|pt| pt.x)
                .fold(f64::NEG_INFINITY, f64::max);
            let bottom = outline.iter().map(|pt| pt.y).fold(f64::INFINITY, f64::min);
            let top = outline
                .iter()
                .map(|pt| pt.y)
                .fold(f64::NEG_INFINITY, f64::max);

            let height_line_x = lines
                .iter()
                .find_map(|line| match line.as_slice() {
                    [a, b]
                        if near(a.x, b.x)
                            && a.x < left - 1.0
                            && near(a.y.min(b.y), bottom)
                            && near(a.y.max(b.y), top) =>
                    {
                        Some(a.x)
                    }
                    _ => None,
                })
                .ok_or("no line beside the outline spans its drawn height")?;
            let width_line_y = lines
                .iter()
                .find_map(|line| match line.as_slice() {
                    [a, b]
                        if near(a.y, b.y)
                            && a.y < bottom - 1.0
                            && near(a.x.min(b.x), left)
                            && near(a.x.max(b.x), right) =>
                    {
                        Some(a.y)
                    }
                    _ => None,
                })
                .ok_or("no line below the outline spans its drawn width")?;

            let height_label = format!("{height:.3} mm");
            let (at, size) =
                svg_text_at(&svg, &height_label).ok_or("the height value is missing")?;
            // The HP-GL writer reserves 0.62 of the size for each character.
            let label_right = at.x + 0.62 * size * height_label.len() as f64;
            assert!(
                at.x > height_line_x && label_right < left,
                "the height value sits between its line and the board ({}..{label_right}, board at {left})",
                at.x
            );

            let (heading, heading_size) =
                svg_text_at(&svg, "Drill symbols").ok_or("the legend heading is missing")?;
            assert!(
                width_line_y > heading.y + heading_size,
                "the width line at {width_line_y} runs clear above the drill legend"
            );
            let (at, size) =
                svg_text_at(&svg, &format!("{width:.3} mm")).ok_or("the width value is missing")?;
            assert!(
                at.y > width_line_y && at.y + size < bottom,
                "the width value sits between its line and the board"
            );
        }
        Ok(())
    }

    #[test]
    fn fab_view_exports_to_all_four_formats() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 50.0;
        project.board.height = 40.0;
        project.board.vias.push(Via {
            id: 1,
            net: 1,
            position: Point::new(10.0, 10.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.nets.push(Net {
            id: 2,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.vias[0].net = 2;
        project.validate()?;
        let pdf = crate::pdf_document(&project, "fab")?;
        assert!(pdf.starts_with(b"%PDF-1.4"), "fab PDF opens");
        let svg = fab_drawing_svg(&project)?;
        assert!(svg.starts_with("<svg"), "fab SVG opens");
        let ps = crate::postscript(&project, "fab")?;
        assert!(ps.starts_with("%!PS-Adobe-3.0"), "fab PostScript opens");
        let hpgl = crate::hpgl_plot(&project, "fab")?;
        assert!(hpgl.starts_with("IN;SP1;"), "fab HP-GL opens");
        let max_y = hpgl_max_plot_y(hpgl.strip_prefix("IN;SP1;\n").unwrap_or(&hpgl))
            .ok_or("fab HP-GL plot moves carry y coordinates")?;
        assert!(
            max_y > 500,
            "fab HP-GL title stays near the top of the sheet (max plot y {max_y})"
        );
        Ok(())
    }

    #[test]
    fn drill_chart_and_drill_file_group_tools_alike() -> Result<(), String> {
        let mut project = Project::default();
        project.board.vias.push(Via {
            id: 1,
            net: 1,
            position: Point::new(5.0, 5.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.vias.push(Via {
            id: 2,
            net: 1,
            position: Point::new(7.0, 5.0),
            diameter: 0.6,
            drill: 0.300_000_4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 3,
            position: Point::new(1.5, 1.5),
            diameter: 3.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 4,
            position: Point::new(10.0, 10.0),
            diameter: 1.0,
            end: Some(Point::new(14.0, 10.0)),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.nets.push(Net {
            id: 5,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.vias[0].net = 5;
        project.board.vias[1].net = 5;
        project.validate()?;
        let chart = drill_groups_from_csv(&drill_chart_csv(&project)?);
        let file = drill_groups_from_tools(&crate::cam_drill::drill_tools(&project)?);
        assert_eq!(
            chart.len(),
            file.len(),
            "chart and drill file count distinct tools alike"
        );
        assert!(
            chart.values().any(|(_, _, _, hits)| *hits >= 2),
            "0.3 mm and 0.3000004 mm vias share one um-rounded tool row"
        );
        assert_eq!(
            chart, file,
            "chart and drill file list the same tool groups"
        );
        Ok(())
    }

    fn assert_legend_rows_clear(
        svg: &str,
        groups: &[crate::fab_export::DrillToolGroup],
        tool_count: usize,
    ) -> Result<(), String> {
        let mut entries = Vec::with_capacity(groups.len());
        for group in groups {
            let plated = if group.plated { "plated" } else { "unplated" };
            let label = format!(
                "T{} {:.3} mm slot {:.3} mm {plated}",
                group.number,
                group.d_um as f64 / 1_000.0,
                group.span_um as f64 / 1_000.0,
            );
            let (at, size) =
                svg_text_at(svg, &label).ok_or(format!("missing legend row {label}"))?;
            let right = at.x + TEXT_ADVANCE_FACTOR * size * label.chars().count() as f64;
            assert!(
                at.x >= LEGEND_X && right <= LEGEND_MAX_X && right < SECTION_X,
                "{tool_count} tools: legend row '{label}' ({}..{right}) stays left of {SECTION_X}",
                at.x
            );
            assert!(
                at.y >= LEGEND_FOOT && at.y + size < LEGEND_TOP,
                "{tool_count} tools: legend row '{label}' y={} stays within legend band",
                at.y
            );
            entries.push((at, size, right));
        }
        for (i, (a_at, a_size, a_right)) in entries.iter().enumerate() {
            for (b_at, b_size, b_right) in entries.iter().skip(i + 1) {
                let x_overlap = a_at.x < *b_right && b_at.x < *a_right;
                let y_overlap = a_at.y < b_at.y + *b_size && b_at.y < a_at.y + *a_size;
                assert!(
                    !(x_overlap && y_overlap),
                    "{tool_count} tools: legend rows overlap ({a_at:?}..{a_right} vs {b_at:?}..{b_right})"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn fab_drawing_drill_legend_keeps_many_tools_clear_of_sections() -> Result<(), String> {
        let project_with_tools = |tool_count: usize| -> Result<Project, String> {
            let mut project = Project::default();
            project.board.width = 60.0;
            project.board.height = 40.0;
            project.board.layer_records.push(LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                ..Default::default()
            });
            project.meta.insert("revision".into(), "A".into());
            for i in 0..tool_count {
                project.board.holes.push(pcbcraft_doc::Hole {
                    id: (i + 1) as u64,
                    position: Point::new(5.0 + (i % 10) as f64 * 4.5, 5.0 + (i / 10) as f64 * 4.5),
                    diameter: 0.30 + i as f64 * 0.05,
                    end: None,
                    screw_head_diameter: None,
                    washer_diameter: None,
                    standoff_diameter: None,
                });
            }
            project.validate()?;
            Ok(project)
        };

        for (tool_count, with_stackup) in [(20usize, true), (30, true), (34, true), (39, false)] {
            let mut project = project_with_tools(tool_count)?;
            if !with_stackup {
                project.board.layer_records.clear();
            }
            let svg = fab_drawing_svg(&project)?;
            let groups = crate::fab_export::drill_tool_groups(&project)?;
            assert_eq!(groups.len(), tool_count);
            assert_legend_rows_clear(&svg, &groups, tool_count)?;

            // Right-hand sections remain at SECTION_X or further right.
            let expected_headings: &[&str] = if with_stackup {
                &["Layer stackup", "Drill chart", "Revision block"]
            } else {
                &["Drill chart", "Revision block"]
            };
            for heading in expected_headings {
                let (at, _) = svg_text_at(&svg, heading)
                    .ok_or(format!("missing section heading {heading}"))?;
                assert!(
                    at.x >= SECTION_X,
                    "{tool_count} tools: section '{heading}' starts at {} >= {SECTION_X}",
                    at.x
                );
            }

            // All four vector exports succeed with many tools.
            let _ = fab_drawing_pdf(&project)?;
            let _ = crate::postscript(&project, "fab")?;
            let _ = crate::hpgl_plot(&project, "fab")?;
        }

        // The legend itself also keeps the maximum 64-tool chart inside LEGEND_X..LEGEND_MAX_X.
        let max_project = project_with_tools(64)?;
        let mut page = FabSvgPage::new();
        draw_drill_legend(&mut page, &max_project)?;
        let svg = page.finish("legend")?;
        let groups = crate::fab_export::drill_tool_groups(&max_project)?;
        assert_legend_rows_clear(&svg, &groups, 64)?;
        Ok(())
    }
}
