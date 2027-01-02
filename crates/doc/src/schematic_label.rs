//! Where schematic net labels are painted and how large they grow from a pin.
//!
//! # Rules
//! - A label on a pin starts clear of the pin number; longer names extend away from the pin.
//! - Any other label uses its stored position with bottom-centre alignment.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`Project`, `Label`, `PinRef`)
//! - crates/geom/src/lib.rs (`Point`)
//!
//! # Do not
//! - Depend on UI or canvas types; callers map [`Anchor`] to their painter.
use crate::{Label, PinRef, Project};
use pcbcraft_geom::Point;

/// Label and pin share a spot within this many millimetres.
const LABEL_ON_PIN_MM: f64 = 0.05;
/// Room a label on a pin leaves for the pin number, which grows with the zoom.
const LABEL_OFF_PIN_MM: f64 = 2.54;
/// Further room in points, for the fixed offset and the smallest size of a pin number.
const LABEL_OFF_PIN_POINTS: f64 = 16.0;
/// Width of one fixed-width character as a share of its point size.
const CHAR_WIDTH: f64 = 0.6;
/// Net name height on the sheet in millimetres, as the UI paints it.
const NET_NAME_MM: f64 = 2.0;
/// Smallest and largest point sizes drawing text is painted at.
const MIN_POINTS: f64 = 6.0;
/// Largest point size used when painting net names.
const MAX_POINTS: f64 = 48.0;

fn net_name_letter_mm(zoom: f64) -> f64 {
    (NET_NAME_MM * zoom).clamp(MIN_POINTS, MAX_POINTS) / zoom
}

/// Which corner or edge of the text sits on [`LabelSpot::at`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// Bottom centre of the text sits on the anchor point.
    CenterBottom,
    /// Bottom-left corner sits on the anchor point.
    LeftBottom,
    /// Bottom-right corner sits on the anchor point.
    RightBottom,
    /// Top centre of the text sits on the anchor point.
    CenterTop,
}

/// Where a net label is painted: the anchor point, the far end of the text and its alignment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelSpot {
    /// Anchor corner or edge of the painted text.
    pub at: Point,
    /// Far end of horizontal or vertical text along the pin outward axis.
    pub end: Point,
    /// Which corner or edge of the text meets [`Self::at`].
    pub anchor: Anchor,
}

/// Pan, zoom and rotation used to place a label like the schematic canvas.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Screen pixels per schematic millimetre.
    pub zoom_px_per_mm: f64,
    /// Whether the sheet is mirrored like the schematic canvas.
    pub mirror: bool,
    /// Quarter turns of sheet rotation, from 0 to 3.
    pub turns: u8,
    /// Whether the sheet is flipped vertically like the schematic canvas.
    pub up: bool,
}

impl View {
    /// Zoom-free offset through mirror and quarter turns, matching the schematic camera.
    fn turn(self, dx: f64, dy: f64) -> (f64, f64) {
        let (mut x, mut y) = (
            if self.mirror { -dx } else { dx },
            if self.up { -dy } else { dy },
        );
        for _ in 0..(self.turns % 4) {
            if self.up {
                (x, y) = (y, -x);
            } else {
                (x, y) = (-y, x);
            }
        }
        (x, y)
    }
}

/// The unit direction a pin leaves its symbol in, snapped to an axis, in world coordinates.
pub fn pin_outward(p: &Project, r: &PinRef) -> Option<Point> {
    let pin = p.pin(r)?;
    let local = match pin.direction {
        Some(angle) => Point::new(-angle.to_radians().cos(), angle.to_radians().sin()),
        None => pin.offset,
    };
    let (_, rotation) = p.component(r.component)?.unit_placement(pin.unit)?;
    let d = local.rotate(-rotation);
    Some(if d.x.abs() >= d.y.abs() {
        Point::new(d.x.signum(), 0.0)
    } else {
        Point::new(0.0, d.y.signum())
    })
}

/// The words a schematic net label shows.
pub fn label_text(p: &Project, l: &Label) -> String {
    match l.kind.as_str() {
        "global" => format!("{{{}}}", p.net_name(l.net)),
        "hierarchical" => format!("/{}", p.net_name(l.net)),
        "bus" => l.text.clone(),
        _ => p.net_name(l.net).to_string(),
    }
}

/// Where a schematic net label is painted and picked.
pub fn label_spot(p: &Project, l: &Label, view: View) -> LabelSpot {
    let own = LabelSpot {
        at: l.position,
        end: l.position,
        anchor: Anchor::CenterBottom,
    };
    if !matches!(l.kind.as_str(), "label" | "global" | "hierarchical") {
        return own;
    }
    let zoom = view.zoom_px_per_mm.max(f64::EPSILON);
    for c in &p.components {
        for pin in &c.pins {
            if pin.net != Some(l.net) {
                continue;
            }
            let Some(at) = c.pin_position(&pin.number) else {
                continue;
            };
            if at.distance(l.position) >= LABEL_ON_PIN_MM {
                continue;
            }
            let r = PinRef {
                component: c.id,
                pin: pin.number.clone(),
                unit: None,
            };
            let Some(out) = pin_outward(p, &r) else {
                continue;
            };
            let (right, down) = view.turn(out.x, out.y);
            let level = right.abs() > down.abs();
            let anchor = match (level, right > 0.0, down > 0.0) {
                (true, true, _) => Anchor::LeftBottom,
                (true, false, _) => Anchor::RightBottom,
                (false, _, true) => Anchor::CenterTop,
                (false, _, false) => Anchor::CenterBottom,
            };
            let letter = net_name_letter_mm(zoom);
            let length = if level {
                label_text(p, l).chars().count() as f64 * CHAR_WIDTH * letter
            } else {
                letter
            };
            let near = LABEL_OFF_PIN_MM + LABEL_OFF_PIN_POINTS / zoom;
            let outward = |by: f64| Point::new(at.x + out.x * by, at.y + out.y * by);
            return LabelSpot {
                at: outward(near),
                end: outward(near + length),
                anchor,
            };
        }
    }
    own
}

/// Axis-aligned bounds for overlap audit of one net label at a fixed zoom.
///
/// Height uses a fixed 12 px font at `audit_zoom_px_per_mm`. Horizontal pin
/// labels take width from [`LabelSpot::at`] to [`LabelSpot::end`]; vertical pin
/// labels use character count and the canvas net-name letter size at that zoom.
pub fn label_audit_rect(
    text: &str,
    spot: LabelSpot,
    audit_zoom_px_per_mm: f64,
) -> (f64, f64, f64, f64) {
    const AUDIT_FONT_PX: f64 = 12.0;
    let px = audit_zoom_px_per_mm.max(f64::EPSILON);
    let h = AUDIT_FONT_PX * 1.2 / px;
    let letter = net_name_letter_mm(audit_zoom_px_per_mm);
    let width_from_audit_font =
        |t: &str| t.chars().count() as f64 * CHAR_WIDTH * AUDIT_FONT_PX / px;
    let w = match spot.anchor {
        Anchor::LeftBottom | Anchor::RightBottom => {
            if spot.at.distance(spot.end) > 1e-6 {
                spot.at.distance(spot.end)
            } else {
                width_from_audit_font(text)
            }
        }
        Anchor::CenterTop | Anchor::CenterBottom => {
            if spot.at.distance(spot.end) > 1e-6 {
                text.chars().count() as f64 * CHAR_WIDTH * letter
            } else {
                width_from_audit_font(text)
            }
        }
    };
    let (x, y) = (spot.at.x, spot.at.y);
    match spot.anchor {
        Anchor::CenterBottom => (x - w / 2.0, y - h, x + w / 2.0, y),
        Anchor::LeftBottom => (x, y - h, x + w, y),
        Anchor::RightBottom => (x - w, y - h, x, y),
        Anchor::CenterTop => (x - w / 2.0, y, x + w / 2.0, y + h),
    }
}
