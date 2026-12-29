//! Named resistor network pinouts: which schematic terminal drives which footprint pad.
//!
//! # Rules
//! - Isolated networks use eight pads; bussed networks use five.
//! - Symbol pin numbers match pad numbers; pin names carry the terminal label.
//!
//! # Dependencies
//! - crates/library/src/pin_pad_map.rs (`auto_fill`, `validate_pin_pad_map`)
//!
//! # Do not
//! - Assume one pinout for every package; the UI must show the mapping before place.

use crate::pin_pad_map::{auto_fill, validate_pin_pad_map};
use crate::{FootprintDefinition, SymbolDefinition};

/// Four isolated resistors or one common pin with four branches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkStyle {
    /// Each resistor has its own two terminals.
    Isolated,
    /// Four resistors share one common terminal.
    CommonPin,
}

/// Footprint families the resistor network generator knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkPackage {
    /// Eight pin single in line package.
    Sip8,
    /// Five pin single in line package.
    Sip5,
}

impl NetworkPackage {
    /// Stable token in generated names and descriptions.
    pub fn token(self) -> &'static str {
        match self {
            Self::Sip8 => "SIP-8",
            Self::Sip5 => "SIP-5",
        }
    }

    /// Number of footprint pads for this package.
    pub fn pad_count(self) -> u32 {
        match self {
            Self::Sip8 => 8,
            Self::Sip5 => 5,
        }
    }
}

/// Style and package must agree.
pub fn package_for_style(style: NetworkStyle) -> NetworkPackage {
    match style {
        NetworkStyle::Isolated => NetworkPackage::Sip8,
        NetworkStyle::CommonPin => NetworkPackage::Sip5,
    }
}

/// One schematic terminal on an isolated four-resistor network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IsolatedTerminal {
    /// First end of resistor 1.
    R1A,
    /// Second end of resistor 1.
    R1B,
    /// First end of resistor 2.
    R2A,
    /// Second end of resistor 2.
    R2B,
    /// First end of resistor 3.
    R3A,
    /// Second end of resistor 3.
    R3B,
    /// First end of resistor 4.
    R4A,
    /// Second end of resistor 4.
    R4B,
}

impl IsolatedTerminal {
    /// The short label shown on the symbol pin.
    pub fn label(self) -> &'static str {
        match self {
            Self::R1A => "R1A",
            Self::R1B => "R1B",
            Self::R2A => "R2A",
            Self::R2B => "R2B",
            Self::R3A => "R3A",
            Self::R3B => "R3B",
            Self::R4A => "R4A",
            Self::R4B => "R4B",
        }
    }

    /// Every terminal in a fixed order for geometry checks.
    pub const ALL: [Self; 8] = [
        Self::R1A,
        Self::R1B,
        Self::R2A,
        Self::R2B,
        Self::R3A,
        Self::R3B,
        Self::R4A,
        Self::R4B,
    ];
}

/// One schematic terminal on a bussed four-resistor network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BussedTerminal {
    /// Shared pin for all four resistors.
    Common,
    /// Free end of resistor 1.
    R1,
    /// Free end of resistor 2.
    R2,
    /// Free end of resistor 3.
    R3,
    /// Free end of resistor 4.
    R4,
}

impl BussedTerminal {
    /// The short label shown on the symbol pin.
    pub fn label(self) -> &'static str {
        match self {
            Self::Common => "COM",
            Self::R1 => "R1",
            Self::R2 => "R2",
            Self::R3 => "R3",
            Self::R4 => "R4",
        }
    }

    /// Every terminal in a fixed order for geometry checks.
    pub const ALL: [Self; 5] = [Self::Common, Self::R1, Self::R2, Self::R3, Self::R4];
}

/// A named isolated network pinout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsolatedPinout {
    /// Stable id for presets and generated names.
    pub id: &'static str,
    /// Plain sentence for the Library form.
    pub label: &'static str,
    /// Footprint pad for each terminal in [`IsolatedTerminal::ALL`] order.
    pub pads: [u32; 8],
}

impl IsolatedPinout {
    /// Footprint pad number for one terminal.
    pub fn pad_for(self, terminal: IsolatedTerminal) -> u32 {
        let idx = match terminal {
            IsolatedTerminal::R1A => 0,
            IsolatedTerminal::R1B => 1,
            IsolatedTerminal::R2A => 2,
            IsolatedTerminal::R2B => 3,
            IsolatedTerminal::R3A => 4,
            IsolatedTerminal::R3B => 5,
            IsolatedTerminal::R4A => 6,
            IsolatedTerminal::R4B => 7,
        };
        self.pads[idx]
    }

    /// Which terminal sits on a pad when it is 1 to 8.
    pub fn terminal_on_pad(self, pad: u32) -> Option<IsolatedTerminal> {
        IsolatedTerminal::ALL
            .into_iter()
            .find(|t| self.pad_for(*t) == pad)
    }

    fn pad_list(self) -> [u32; 8] {
        IsolatedTerminal::ALL.map(|t| self.pad_for(t))
    }

    /// The offered pinout that wires the same pads, whatever this one is called.
    pub fn preset(self) -> Option<IsolatedPinout> {
        isolated_pinouts()
            .iter()
            .copied()
            .find(|p| p.pad_list() == self.pad_list())
    }

    /// Part of the library name. It follows the pads, so two wirings never share a name.
    pub fn name_token(self) -> String {
        match self.preset() {
            Some(p) => p.id.to_owned(),
            None => format!("map-{}", self.pad_list().map(|p| p.to_string()).join("")),
        }
    }

    /// The wiring in words, for the part description.
    pub fn description_text(self) -> String {
        match self.preset() {
            Some(p) => p.label.to_owned(),
            None => IsolatedTerminal::ALL
                .map(|t| format!("{} pad {}", t.label(), self.pad_for(t)))
                .join(", "),
        }
    }

    /// True when pads 1 to 8 are used exactly once.
    pub fn is_valid(self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        self.pads
            .iter()
            .all(|&p| (1..=8).contains(&p) && seen.insert(p))
    }
}

const ISO_ADJACENT: IsolatedPinout = IsolatedPinout {
    id: "iso-1-2-3-4",
    label: "1-2, 3-4, 5-6, 7-8 pairs",
    pads: [1, 2, 3, 4, 5, 6, 7, 8],
};

const ISO_SPLIT: IsolatedPinout = IsolatedPinout {
    id: "iso-1-8-2-7",
    label: "1-8, 2-7, 3-6, 4-5 pairs",
    pads: [1, 8, 2, 7, 3, 6, 4, 5],
};

/// Pinouts offered for isolated networks.
pub fn isolated_pinouts() -> &'static [IsolatedPinout] {
    &[ISO_ADJACENT, ISO_SPLIT]
}

/// Look up a preset isolated pinout by its stable id.
pub fn isolated_pinout_by_id(id: &str) -> Option<IsolatedPinout> {
    isolated_pinouts().iter().copied().find(|p| p.id == id)
}

/// A named bussed network pinout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BussedPinout {
    /// Stable id for presets and generated names.
    pub id: &'static str,
    /// Plain sentence for the Library form.
    pub label: &'static str,
    /// Footprint pad number for the common terminal.
    pub common_pad: u32,
    /// Footprint pad number for resistor 1.
    pub r1_pad: u32,
    /// Footprint pad number for resistor 2.
    pub r2_pad: u32,
    /// Footprint pad number for resistor 3.
    pub r3_pad: u32,
    /// Footprint pad number for resistor 4.
    pub r4_pad: u32,
}

impl BussedPinout {
    /// Footprint pad number for one terminal.
    pub fn pad_for(self, terminal: BussedTerminal) -> u32 {
        match terminal {
            BussedTerminal::Common => self.common_pad,
            BussedTerminal::R1 => self.r1_pad,
            BussedTerminal::R2 => self.r2_pad,
            BussedTerminal::R3 => self.r3_pad,
            BussedTerminal::R4 => self.r4_pad,
        }
    }

    /// Which terminal sits on a pad when it is 1 to 5.
    pub fn terminal_on_pad(self, pad: u32) -> Option<BussedTerminal> {
        BussedTerminal::ALL
            .into_iter()
            .find(|t| self.pad_for(*t) == pad)
    }

    fn pad_list(self) -> [u32; 5] {
        BussedTerminal::ALL.map(|t| self.pad_for(t))
    }

    /// The offered pinout that wires the same pads, whatever this one is called.
    pub fn preset(self) -> Option<BussedPinout> {
        bussed_pinouts()
            .iter()
            .copied()
            .find(|p| p.pad_list() == self.pad_list())
    }

    /// Part of the library name. It follows the pads, so two wirings never share a name.
    pub fn name_token(self) -> String {
        match self.preset() {
            Some(p) => p.id.to_owned(),
            None => format!("map-{}", self.pad_list().map(|p| p.to_string()).join("")),
        }
    }

    /// The wiring in words, for the part description.
    pub fn description_text(self) -> String {
        match self.preset() {
            Some(p) => p.label.to_owned(),
            None => BussedTerminal::ALL
                .map(|t| format!("{} pad {}", t.label(), self.pad_for(t)))
                .join(", "),
        }
    }

    /// True when pads 1 to 5 are used exactly once.
    pub fn is_valid(self) -> bool {
        let pads = [
            self.common_pad,
            self.r1_pad,
            self.r2_pad,
            self.r3_pad,
            self.r4_pad,
        ];
        pads.iter().all(|&p| (1..=5).contains(&p))
            && pads.iter().collect::<std::collections::BTreeSet<_>>().len() == 5
    }
}

const BUS_COM1: BussedPinout = BussedPinout {
    id: "bus-com-pin-1",
    label: "Common on pin 1",
    common_pad: 1,
    r1_pad: 2,
    r2_pad: 3,
    r3_pad: 4,
    r4_pad: 5,
};

const BUS_COM5: BussedPinout = BussedPinout {
    id: "bus-com-pin-5",
    label: "Common on pin 5",
    common_pad: 5,
    r1_pad: 1,
    r2_pad: 2,
    r3_pad: 3,
    r4_pad: 4,
};

/// Pinouts offered for bussed networks.
pub fn bussed_pinouts() -> &'static [BussedPinout] {
    &[BUS_COM1, BUS_COM5]
}

/// Look up a preset bussed pinout by its stable id.
pub fn bussed_pinout_by_id(id: &str) -> Option<BussedPinout> {
    bussed_pinouts().iter().copied().find(|p| p.id == id)
}

/// Apply isolated terminal names to a symbol.
pub fn apply_isolated_names(symbol: &mut SymbolDefinition, pinout: IsolatedPinout) {
    for pin in &mut symbol.pins {
        if let Ok(num) = pin.number.parse::<u32>()
            && let Some(term) = pinout.terminal_on_pad(num)
        {
            pin.name = term.label().into();
        }
    }
}

/// Apply bussed terminal names to a symbol.
pub fn apply_bussed_names(symbol: &mut SymbolDefinition, pinout: BussedPinout) {
    for pin in &mut symbol.pins {
        if let Ok(num) = pin.number.parse::<u32>()
            && let Some(term) = pinout.terminal_on_pad(num)
        {
            pin.name = term.label().into();
        }
    }
}

fn symbol_matches_isolated(symbol: &SymbolDefinition, pinout: IsolatedPinout) -> bool {
    for terminal in IsolatedTerminal::ALL {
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

fn symbol_matches_bussed(symbol: &SymbolDefinition, pinout: BussedPinout) -> bool {
    for terminal in BussedTerminal::ALL {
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

/// Pin to pad agreement for an isolated network.
pub fn validate_isolated_geometry(
    symbol: &SymbolDefinition,
    footprint: &FootprintDefinition,
    pinout: IsolatedPinout,
) -> Result<(), String> {
    if !pinout.is_valid() {
        return Err("each terminal must use a different pad among 1 to 8".into());
    }
    if !symbol_matches_isolated(symbol, pinout) {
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

/// Pin to pad agreement for a bussed network.
pub fn validate_bussed_geometry(
    symbol: &SymbolDefinition,
    footprint: &FootprintDefinition,
    pinout: BussedPinout,
) -> Result<(), String> {
    if !pinout.is_valid() {
        return Err("each terminal must use a different pad among 1 to 5".into());
    }
    if !symbol_matches_bussed(symbol, pinout) {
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
    use crate::resistor_network_generator::{
        NetworkRatings, generate_bussed_network, generate_isolated_network,
    };

    fn names_by_pad(symbol: &SymbolDefinition) -> Vec<&str> {
        (1..=symbol.pins.len())
            .filter_map(|pad| {
                let number = pad.to_string();
                let pin = symbol.pins.iter().find(|p| p.number == number);
                pin.map(|p| p.name.as_str())
            })
            .collect()
    }

    const RATINGS: NetworkRatings = NetworkRatings {
        resistance_ohms: 10_000.0,
        tolerance_pct: 5,
        power_w: 0.125,
    };

    #[test]
    fn each_isolated_preset_puts_these_terminals_on_pads_1_to_8() -> Result<(), String> {
        let expected: [[&str; 8]; 2] = [
            ["R1A", "R1B", "R2A", "R2B", "R3A", "R3B", "R4A", "R4B"],
            ["R1A", "R2A", "R3A", "R4A", "R4B", "R3B", "R2B", "R1B"],
        ];
        assert_eq!(isolated_pinouts().len(), expected.len());
        for (&pinout, names) in isolated_pinouts().iter().zip(expected) {
            let part = generate_isolated_network(pinout, &RATINGS)?;
            assert_eq!(names_by_pad(&part.symbol), names, "{}", pinout.id);
        }
        Ok(())
    }

    #[test]
    fn each_bussed_preset_puts_these_terminals_on_pads_1_to_5() -> Result<(), String> {
        let expected: [[&str; 5]; 2] = [
            ["COM", "R1", "R2", "R3", "R4"],
            ["R1", "R2", "R3", "R4", "COM"],
        ];
        assert_eq!(bussed_pinouts().len(), expected.len());
        for (&pinout, names) in bussed_pinouts().iter().zip(expected) {
            let part = generate_bussed_network(pinout, &RATINGS)?;
            assert_eq!(names_by_pad(&part.symbol), names, "{}", pinout.id);
        }
        Ok(())
    }

    #[test]
    fn changed_network_maps_are_named_from_their_pads() -> Result<(), String> {
        let iso = isolated_pinouts()[0];
        let changed = IsolatedPinout {
            pads: [2, 1, 3, 4, 5, 6, 7, 8],
            ..iso
        };
        let other = IsolatedPinout {
            pads: [1, 2, 4, 3, 5, 6, 7, 8],
            ..iso
        };
        let names = [iso, changed, other]
            .map(|p| generate_isolated_network(p, &RATINGS).map(|part| part.catalog_name));
        let [a, b, c] = names;
        let (a, b, c) = (a?, b?, c?);
        assert!(a != b && b != c && a != c, "{a} {b} {c}");
        let bus = bussed_pinouts()[0];
        let moved = BussedPinout {
            r1_pad: bus.r2_pad,
            r2_pad: bus.r1_pad,
            ..bus
        };
        let d = generate_bussed_network(bus, &RATINGS)?;
        let e = generate_bussed_network(moved, &RATINGS)?;
        assert_ne!(d.catalog_name, e.catalog_name);
        assert!(
            e.symbol.description.contains("R1 pad 3"),
            "{}",
            e.symbol.description
        );
        Ok(())
    }

    #[test]
    fn every_isolated_pinout_matches_its_footprint() -> Result<(), String> {
        let ratings = NetworkRatings {
            resistance_ohms: 10_000.0,
            tolerance_pct: 5,
            power_w: 0.125,
        };
        for pinout in isolated_pinouts() {
            let part = generate_isolated_network(*pinout, &ratings)?;
            validate_isolated_geometry(&part.symbol, &part.footprint, *pinout)?;
        }
        Ok(())
    }

    #[test]
    fn every_bussed_pinout_matches_its_footprint() -> Result<(), String> {
        let ratings = NetworkRatings {
            resistance_ohms: 1_000.0,
            tolerance_pct: 5,
            power_w: 0.125,
        };
        for pinout in bussed_pinouts() {
            let part = generate_bussed_network(*pinout, &ratings)?;
            validate_bussed_geometry(&part.symbol, &part.footprint, *pinout)?;
        }
        Ok(())
    }
}
