//! The schematic symbol of a draft: supplies and inputs left, outputs right, grounds low.
//!
//! # Rules
//! - Pin ends sit on the 2.54 mm grid, one row passes through the origin.
//! - Pins of the same name stay separate, because each has its own pad.
//!
//! # Dependencies
//! - crates/library/src/pin_kind.rs
use super::draft::{DraftPin, PartDraft};
use crate::{
    Graphic, PinKind, SymbolDefinition, SymbolPin, UnitGraphic, pin_electrical_type_for_kind,
};
use pcbcraft_geom::Point;

const GRID: f64 = 2.54;
/// Room one letter of a pin name takes.
const LETTER: f64 = 1.1;

/// True for a pin that returns current: a ground or the lowest supply.
pub(super) fn is_ground(pin: &DraftPin) -> bool {
    let name = pin.name.to_ascii_uppercase();
    name.contains("GND")
        || name.starts_with("VSS")
        || name.starts_with("VEE")
        || matches!(name.as_str(), "V-" | "V\u{2212}" | "V\u{2013}" | "0V")
        || pin.kind == PinKind::Thermal
}

/// Pins of one side, in blocks that are drawn with an empty row between them.
type Side<'a> = Vec<Vec<&'a DraftPin>>;

fn rows(side: &Side<'_>) -> usize {
    side.iter()
        .map(|block| block.len() + 1)
        .sum::<usize>()
        .max(1)
        - 1
}

fn push<'a>(side: &mut Side<'a>, block: Vec<&'a DraftPin>) {
    if !block.is_empty() {
        side.push(block);
    }
}

fn arrange<'a>(pins: &[&'a DraftPin]) -> [Side<'a>; 2] {
    let of = |wanted: &dyn Fn(&DraftPin) -> bool| -> Vec<&'a DraftPin> {
        pins.iter().copied().filter(|p| wanted(p)).collect()
    };
    let supply = |p: &DraftPin| p.kind == PinKind::PowerIn && !is_ground(p);
    let input = |p: &DraftPin| p.kind == PinKind::Input && !is_ground(p);
    let output = |p: &DraftPin| {
        !is_ground(p)
            && matches!(
                p.kind,
                PinKind::Output | PinKind::OpenDrain | PinKind::OpenCollector | PinKind::TriState
            )
    };
    let power_out = |p: &DraftPin| p.kind == PinKind::PowerOut && !is_ground(p);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    push(&mut left, of(&supply));
    push(&mut left, of(&input));
    push(&mut right, of(&power_out));
    push(&mut right, of(&output));
    let ground = of(&is_ground);
    // Pins that may sit on either side fill the shorter one.
    let mut free = of(&|p| !(is_ground(p) || supply(p) || input(p) || output(p) || power_out(p)));
    let goal = (rows(&left) + rows(&right) + ground.len() + free.len()).div_ceil(2);
    let to_left = goal
        .saturating_sub(rows(&left) + ground.len() + 1)
        .min(free.len());
    let rest = free.split_off(to_left);
    push(&mut left, free);
    push(&mut left, ground);
    push(&mut right, rest);
    [left, right]
}

fn widest(side: &Side<'_>) -> f64 {
    let letters = side
        .iter()
        .flatten()
        .map(|p| p.name.chars().count())
        .max()
        .unwrap_or(0);
    letters.min(40) as f64 * LETTER
}

/// Draw the symbol of a draft.
///
/// # Rules
/// - The error is a plain sentence.
pub fn draft_symbol(draft: &PartDraft, footprint: &str) -> Result<SymbolDefinition, String> {
    let mut units: Vec<u32> = draft.pins.iter().map(|p| p.unit.max(1)).collect();
    units.sort_unstable();
    units.dedup();
    if units.is_empty() {
        return Err("the pin table is empty".into());
    }
    let (mut pins, mut graphics) = (Vec::new(), Vec::new());
    for unit in units {
        let own: Vec<&DraftPin> = draft
            .pins
            .iter()
            .filter(|p| p.unit.max(1) == unit)
            .collect();
        let sides = arrange(&own);
        let room = widest(&sides[0]) + widest(&sides[1]) + GRID;
        let half = ((room / 2.0 / GRID).ceil() * GRID).max(2.0 * GRID);
        for (side, blocks) in sides.iter().enumerate() {
            let (x, angle) = if side == 0 {
                (-(half + GRID), 0.0)
            } else {
                (half + GRID, 180.0)
            };
            let mut slot = 0usize;
            for block in blocks {
                for pin in block {
                    pins.push(SymbolPin {
                        number: pin.number.clone(),
                        name: pin.name.clone(),
                        position: Point::new(x, slot as f64 * GRID),
                        angle,
                        length: GRID,
                        electrical_type: pin_electrical_type_for_kind(pin.kind).into(),
                        unit,
                        body_style: 1,
                        graphical_style: "line".into(),
                        visible: true,
                    });
                    slot += 1;
                }
                slot += 1;
            }
        }
        let tall = rows(&sides[0]).max(rows(&sides[1])).max(1);
        graphics.push(UnitGraphic {
            unit,
            body_style: 1,
            primitive: Graphic::Rectangle {
                start: Point::new(-half, -GRID),
                end: Point::new(half, tall as f64 * GRID),
                width: 0.254,
                fill: "background".into(),
                layer: String::new(),
            },
        });
    }
    let symbol = SymbolDefinition {
        name: super::land::safe_name(&draft.mpn),
        reference: "U".into(),
        value: draft.mpn.clone(),
        description: draft.description.clone(),
        keywords: format!("{} {}", draft.manufacturer, draft.mpn),
        footprint: footprint.to_owned(),
        set: String::new(),
        pins,
        graphics,
        extends: None,
        raw_source: String::new(),
        unsupported: Vec::new(),
        retained: Vec::new(),
    };
    symbol.validate().map_err(|e| e.to_string())?;
    Ok(symbol)
}
