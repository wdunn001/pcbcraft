//! Named bridge rectifier pinouts: which schematic terminal drives which footprint pad.
//!
//! # Rules
//! - Each pinout names pad numbers 1 to 4 exactly once for plus, minus and two AC terminals.
//! - Symbol pin numbers match pad numbers; pin names carry the terminal letter.
//!
//! # Dependencies
//! - crates/library/src/pin_pad_map.rs (`auto_fill`, `validate_pin_pad_map`)
//!
//! # Do not
//! - Assume one pin order for every package; the UI must show the mapping before place.

use crate::pin_pad_map::{auto_fill, validate_pin_pad_map};
use crate::{FootprintDefinition, SymbolDefinition};

/// Footprint families the bridge generator knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgePackage {
    /// Through-hole DIP, 5.1 mm pitch.
    Dip4,
    /// Surface-mount SOIC, 2.5 mm pitch.
    Soic4,
}

impl BridgePackage {
    /// Stable token in generated names and descriptions.
    pub fn token(self) -> &'static str {
        match self {
            Self::Dip4 => "DIP-4",
            Self::Soic4 => "SOIC-4",
        }
    }
}

/// One schematic terminal on a four pin bridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BridgeTerminal {
    /// DC positive output.
    Plus,
    /// DC negative output.
    Minus,
    /// First AC input.
    AcA,
    /// Second AC input.
    AcB,
}

impl BridgeTerminal {
    /// The short label shown on the symbol pin.
    pub fn label(self) -> &'static str {
        match self {
            Self::Plus => "+",
            Self::Minus => "-",
            Self::AcA => "~1",
            Self::AcB => "~2",
        }
    }

    /// Every terminal in a fixed order for geometry checks.
    pub const ALL: [Self; 4] = [Self::Plus, Self::Minus, Self::AcA, Self::AcB];
}

/// A named bridge pinout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BridgePinout {
    /// Stable id for presets and generated names.
    pub id: &'static str,
    /// Plain sentence for the Library form.
    pub label: &'static str,
    /// Footprint pad number for the positive terminal.
    pub plus_pad: u32,
    /// Footprint pad number for the negative terminal.
    pub minus_pad: u32,
    /// Footprint pad number for the first AC terminal.
    pub ac_a_pad: u32,
    /// Footprint pad number for the second AC terminal.
    pub ac_b_pad: u32,
}

impl BridgePinout {
    /// Footprint pad number for one terminal.
    pub fn pad_for(self, terminal: BridgeTerminal) -> u32 {
        match terminal {
            BridgeTerminal::Plus => self.plus_pad,
            BridgeTerminal::Minus => self.minus_pad,
            BridgeTerminal::AcA => self.ac_a_pad,
            BridgeTerminal::AcB => self.ac_b_pad,
        }
    }

    /// Which terminal sits on a pad when it is 1 to 4.
    pub fn terminal_on_pad(self, pad: u32) -> Option<BridgeTerminal> {
        BridgeTerminal::ALL
            .into_iter()
            .find(|t| self.pad_for(*t) == pad)
    }

    fn pads(self) -> [u32; 4] {
        BridgeTerminal::ALL.map(|t| self.pad_for(t))
    }

    /// The offered pinout that wires the same pads, whatever this one is called.
    pub fn preset(self) -> Option<BridgePinout> {
        bridge_pinouts()
            .iter()
            .copied()
            .find(|p| p.pads() == self.pads())
    }

    /// Part of the library name. It follows the pads, so two wirings never share a name.
    pub fn name_token(self) -> String {
        match self.preset() {
            Some(p) => p.id.to_owned(),
            None => format!("map-{}", self.pads().map(|p| p.to_string()).join("")),
        }
    }

    /// The wiring in words, for the part description.
    pub fn description_text(self) -> String {
        match self.preset() {
            Some(p) => p.label.to_owned(),
            None => BridgeTerminal::ALL
                .map(|t| format!("{} pad {}", t.label(), self.pad_for(t)))
                .join(", "),
        }
    }

    /// True when pads 1 to 4 are used exactly once.
    pub fn is_valid(self) -> bool {
        let pads = [self.plus_pad, self.minus_pad, self.ac_a_pad, self.ac_b_pad];
        pads.iter().all(|&p| (1..=4).contains(&p))
            && pads.iter().collect::<std::collections::BTreeSet<_>>().len() == 4
    }
}

/// Top view of Vishay DFM (document 88571) and MBS TO-269AA (document 88661): plus and minus
/// share one side and both AC terminals the other. Pads count counterclockwise from the top
/// left, so that side is pads 1 and 2.
const PLUS_MINUS_AC_AC: BridgePinout = BridgePinout {
    id: "plus-minus-ac-ac",
    label: "+ - ~ ~ on pins 1 2 3 4",
    plus_pad: 1,
    minus_pad: 2,
    ac_a_pad: 3,
    ac_b_pad: 4,
};

/// The same parts with pin 1 counted from the AC side, half a turn round.
const AC_AC_PLUS_MINUS: BridgePinout = BridgePinout {
    id: "ac-ac-plus-minus",
    label: "~ ~ + - on pins 1 2 3 4",
    plus_pad: 3,
    minus_pad: 4,
    ac_a_pad: 1,
    ac_b_pad: 2,
};

/// Pinouts offered for both bridge packages (same pad numbering). The first is the default.
pub fn bridge_pinouts() -> &'static [BridgePinout] {
    &[PLUS_MINUS_AC_AC, AC_AC_PLUS_MINUS]
}

/// Look up a preset pinout by its stable id.
pub fn bridge_pinout_by_id(id: &str) -> Option<BridgePinout> {
    bridge_pinouts().iter().copied().find(|p| p.id == id)
}

/// Apply terminal names to a four pin symbol.
pub fn apply_terminal_names(symbol: &mut SymbolDefinition, pinout: BridgePinout) {
    for pin in &mut symbol.pins {
        if let Ok(num) = pin.number.parse::<u32>()
            && let Some(term) = pinout.terminal_on_pad(num)
        {
            pin.name = term.label().into();
        }
    }
}

fn symbol_matches_pinout(symbol: &SymbolDefinition, pinout: BridgePinout) -> bool {
    for terminal in BridgeTerminal::ALL {
        let pad = pinout.pad_for(terminal);
        let number = pad.to_string();
        let Some(pin) = symbol.pins.iter().find(|p| p.number == number) else {
            return false;
        };
        if pin.name != terminal.label() {
            return false;
        }
    }
    true
}

/// Pin to pad agreement for a generated bridge.
pub fn validate_bridge_geometry(
    symbol: &SymbolDefinition,
    footprint: &FootprintDefinition,
    pinout: BridgePinout,
) -> Result<(), String> {
    if !pinout.is_valid() {
        return Err("each terminal must use a different pad among 1 to 4".into());
    }
    if !symbol_matches_pinout(symbol, pinout) {
        return Err("symbol pin names do not match the pinout".into());
    }
    let map = auto_fill(symbol, footprint);
    let findings = validate_pin_pad_map(symbol, footprint, &map);
    if findings.is_empty() {
        Ok(())
    } else {
        Err(findings[0].message.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge_generator::{BridgeRatings, generate_bridge};

    #[test]
    fn each_preset_puts_these_terminals_on_pads_1_to_4() -> Result<(), String> {
        let ratings = BridgeRatings {
            vrrm_v: 600.0,
            if_a: 1.5,
        };
        let expected = [
            ("plus-minus-ac-ac", ["+", "-", "~1", "~2"]),
            ("ac-ac-plus-minus", ["~1", "~2", "+", "-"]),
        ];
        assert_eq!(bridge_pinouts().len(), expected.len());
        for (&pinout, (id, names)) in bridge_pinouts().iter().zip(expected) {
            assert_eq!(pinout.id, id);
            let part = generate_bridge(BridgePackage::Dip4, pinout, &ratings)?;
            for (pad, name) in (1..).zip(names) {
                let number = u32::to_string(&pad);
                let pin = part.symbol.pins.iter().find(|p| p.number == number);
                assert_eq!(pin.map(|p| p.name.as_str()), Some(name), "{id} pad {pad}");
            }
        }
        Ok(())
    }

    #[test]
    fn a_changed_bridge_map_is_named_from_its_pads() -> Result<(), String> {
        let ratings = BridgeRatings {
            vrrm_v: 600.0,
            if_a: 1.5,
        };
        let preset = bridge_pinouts()[0];
        // The preset's id and label stay on the value, as after a change in the form.
        let swapped = BridgePinout {
            ac_a_pad: preset.ac_b_pad,
            ac_b_pad: preset.ac_a_pad,
            ..preset
        };
        let a = generate_bridge(BridgePackage::Dip4, preset, &ratings)?;
        let b = generate_bridge(BridgePackage::Dip4, swapped, &ratings)?;
        assert_ne!(a.catalog_name, b.catalog_name);
        assert!(b.catalog_name.contains("map-1243"), "{}", b.catalog_name);
        assert!(
            b.symbol.description.contains("~1 pad 4"),
            "{}",
            b.symbol.description
        );
        let by_hand = BridgePinout {
            id: "custom",
            label: "custom",
            ..preset
        };
        let c = generate_bridge(BridgePackage::Dip4, by_hand, &ratings)?;
        assert_eq!(c.catalog_name, a.catalog_name, "same pads, same part");
        assert_eq!(c.symbol.description, a.symbol.description);
        Ok(())
    }

    #[test]
    fn every_offered_bridge_pinout_matches_its_footprint() -> Result<(), String> {
        let ratings = BridgeRatings {
            vrrm_v: 600.0,
            if_a: 1.5,
        };
        for package in [BridgePackage::Dip4, BridgePackage::Soic4] {
            for &pinout in bridge_pinouts() {
                let part = generate_bridge(package, pinout, &ratings)?;
                validate_bridge_geometry(&part.symbol, &part.footprint, pinout)?;
            }
        }
        Ok(())
    }
}
