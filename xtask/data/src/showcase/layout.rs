//! Showcase part placement by block, plus a reference and value label audit.
//! The audit flags overlap with another label, a part or the board edge without opening the app.
//!
//! # Rules
//! - Coordinates are millimetres from the top-left corner of the board.
//! - Rotation is in degrees, in steps of 90.
//! - Parts of one block share a rotation unless a pin order demands otherwise.
//!
//! # Dependencies
//! - xtask/data/src/showcase/design.rs
//! - crates/ui-egui/src/canvas/board_labels.rs moves or hides labels at run time; widths use
//!   `estimated_label_width_px` with `REFERENCE_LABEL_PX_PER_CHAR` and `VALUE_LABEL_PX_PER_CHAR`,
//!   compared to measured text at `FITTED_BOARD_PX_PER_MM` in `showcase_label_audit_text_width_covers_measured_labels`
//! - crates/ui-egui/src/canvas/text_style.rs (`TextRole::BoardReference` and `BoardValue` heights)
//!
//! # Do not
//! - Move a part after routing has started.
use pcbcraft_geom::Point;

/// Board width in millimetres.
pub const WIDTH: f64 = 72.0;
/// Board height in millimetres.
pub const HEIGHT: f64 = 60.0;

/// Reference, x, y from the top edge, rotation.
pub const PLACEMENT: &[(&str, f64, f64, f64)] = &[
    // USB power and protection, top left.
    ("J1", 8.4, 11.5, 90.0),
    ("R2", 11.9, 10.0, 0.0),
    ("D2", 17.5, 6.0, 270.0),
    ("F1", 22.5, 9.0, 0.0),
    ("C1", 26.7, 7.0, 90.0),
    ("R1", 15.0, 13.0, 0.0),
    // Charger.
    ("U1", 25.25, 15.5, 0.0),
    ("R3", 29.1, 18.6, 0.0),
    ("C2", 21.7, 17.2, 270.0),
    ("D1", 29.5, 12.0, 180.0),
    ("R4", 32.5, 12.0, 180.0),
    // Battery and regulator.
    ("J2", 6.0, 52.0, 0.0),
    ("U2", 17.0, 50.0, 0.0),
    ("C3", 11.5, 50.0, 90.0),
    ("C4", 22.5, 50.0, 90.0),
    ("TP1", 3.0, 44.0, 0.0),
    ("TP2", 14.5, 43.5, 0.0),
    // Microcontroller and support.
    ("U3", 40.0, 28.0, 0.0),
    ("Y1", 32.3, 24.0, 0.0),
    ("C5", 27.4, 26.0, 180.0),
    ("C6", 34.7, 18.2, 90.0),
    ("C7", 35.0, 32.0, 90.0),
    ("C8", 45.0, 32.5, 90.0),
    ("C9", 37.0, 21.0, 90.0),
    ("C10", 43.0, 21.3, 90.0),
    ("C11", 47.0, 21.0, 90.0),
    ("C12", 41.0, 14.0, 90.0),
    ("R5", 49.9, 12.3, 90.0),
    ("SW1", 55.0, 15.0, 0.0),
    ("J3", 40.5, 6.0, 90.0),
    ("U4", 53.0, 28.0, 0.0),
    ("C13", 53.3, 37.0, 0.0),
    // Sensors.
    ("U5", 66.0, 13.2, 0.0),
    ("C14", 66.0, 20.6, 0.0),
    ("C15", 70.0, 12.6, 90.0),
    ("U6", 66.0, 28.0, 0.0),
    ("C16", 66.0, 35.6, 0.0),
    ("R8", 60.9, 5.85, 180.0),
    ("R9", 64.3, 5.85, 180.0),
    ("U7", 66.0, 43.0, 0.0),
    ("C17", 70.0, 43.0, 90.0),
    // Indicators and buttons.
    ("R10", 27.0, 43.0, 270.0),
    ("R11", 33.0, 43.0, 270.0),
    ("R12", 39.25, 43.0, 270.0),
    ("R13", 45.0, 43.0, 270.0),
    ("R14", 49.8, 43.0, 270.0),
    ("R15", 57.0, 43.0, 270.0),
    ("D3", 27.0, 51.0, 270.0),
    ("D4", 33.0, 51.0, 270.0),
    ("D5", 39.25, 51.0, 270.0),
    ("D6", 45.0, 51.0, 270.0),
    ("D7", 49.8, 51.0, 270.0),
    ("D8", 57.0, 51.0, 270.0),
    ("SW2", 54.0, 5.5, 0.0),
    ("SW3", 21.0, 26.2, 180.0),
];

type Rect = (f64, f64, f64, f64);

fn overlap(a: Rect, b: Rect) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// Canvas pixels per millimetre when the showcase board is fitted to a 729 px wide view.
pub const FITTED_BOARD_PX_PER_MM: f64 = 729.0 / WIDTH;

/// Clearance on each side of a painted board label in pixels (`board_labels::LABEL_CLEARANCE_PAD_PX`).
const LABEL_CLEARANCE_PAD_PX: f64 = 1.0;

/// Width in pixels allowed for an ordinary character of a board reference at the fitted showcase zoom.
pub const REFERENCE_LABEL_PX_PER_CHAR: f64 = 10.5;

/// Width in pixels allowed for an ordinary character of a board value at the fitted showcase zoom.
pub const VALUE_LABEL_PX_PER_CHAR: f64 = 8.25;

/// Width of `c` as a share of an ordinary character: board labels use a proportional face.
fn char_width_share(c: char) -> f64 {
    match c {
        'M' | 'W' | 'm' | 'w' => 1.5,
        ' ' | '.' | 'i' | 'l' | 'r' | 't' => 0.65,
        _ => 1.0,
    }
}

/// Width in pixels of `text` at the fitted zoom using the audit's per-character estimate.
pub fn estimated_label_width_px(text: &str, px_per_char: f64) -> f64 {
    text.chars().map(char_width_share).sum::<f64>() * px_per_char + 2.0 * LABEL_CLEARANCE_PAD_PX
}

/// Pixels per millimetre of the canvas when the whole board is fitted.
fn scale() -> f64 {
    FITTED_BOARD_PX_PER_MM
}

/// Width in millimetres of `text` using the showcase audit's per-character estimate at `zoom`.
pub fn estimated_label_width_mm(text: &str, px_per_char: f64, zoom: f64) -> f64 {
    estimated_label_width_px(text, px_per_char) / zoom
}

/// Label and body rectangles of every footprint, as the canvas draws them.
pub fn audit(project: &pcbcraft_doc::Project) -> Vec<String> {
    let s = scale();
    let p = project;
    let mut bodies: Vec<(String, Rect)> = Vec::new();
    let mut labels: Vec<(String, Rect)> = Vec::new();
    for f in &p.board.footprints {
        let Some(c) = p.component(f.component) else {
            continue;
        };
        // Labels are laid out as seen on screen, with y counted from the top.
        let pts: Vec<Point> = f
            .drawing_points(p)
            .into_iter()
            .map(|q| f.turn(q))
            .map(|q| Point::new(q.x, -q.y))
            .collect();
        let top = HEIGHT - f.position.y;
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for q in &pts {
            x0 = x0.min(q.x);
            y0 = y0.min(q.y);
            x1 = x1.max(q.x);
            y1 = y1.max(q.y);
        }
        let body = (f.position.x + x0, top + y0, f.position.x + x1, top + y1);
        bodies.push((c.reference.clone(), body));
        let cx = f.position.x + (x0 + x1) / 2.0;
        let rw = estimated_label_width_mm(&c.reference, REFERENCE_LABEL_PX_PER_CHAR, s);
        let vw = estimated_label_width_mm(&c.value, VALUE_LABEL_PX_PER_CHAR, s);
        labels.push((
            format!("{} label", c.reference),
            (
                cx - rw / 2.0,
                body.1 - 26.0 / s,
                cx + rw / 2.0,
                body.1 - 12.0 / s,
            ),
        ));
        labels.push((
            format!("{} value", c.reference),
            (
                cx - vw / 2.0,
                body.3 + 12.0 / s,
                cx + vw / 2.0,
                body.3 + 24.0 / s,
            ),
        ));
    }
    let mut out = Vec::new();
    for (i, (na, a)) in labels.iter().enumerate() {
        if a.0 < 0.0 || a.1 < 0.0 || a.2 > WIDTH || a.3 > HEIGHT {
            out.push(format!("{na} leaves the board"));
        }
        for (nb, b) in labels.iter().skip(i + 1) {
            if overlap(*a, *b) {
                out.push(format!("{na} overlaps {nb}"));
            }
        }
        let Some(owner) = na.split(' ').next() else {
            continue;
        };
        for (nb, b) in &bodies {
            if nb != owner && overlap(*a, *b) {
                out.push(format!("{na} covers part {nb}"));
            }
        }
    }
    for (i, (na, a)) in bodies.iter().enumerate() {
        for (nb, b) in bodies.iter().skip(i + 1) {
            if overlap(*a, *b) {
                out.push(format!("part {na} overlaps part {nb}"));
            }
        }
    }
    out
}
