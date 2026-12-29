//! Named bipolar pinouts: which schematic terminal drives which footprint pad.
//!
//! # Rules
//! - Each pinout names pad numbers 1, 2 and 3 exactly once for base, emitter and collector.
//! - Symbol pin numbers match pad numbers; pin names carry the terminal letter.
//!
//! # Dependencies
//! - crates/library/src/pin_pad_map.rs (`auto_fill`, `validate_pin_pad_map`)
//!
//! # Do not
//! - Assume one pinout for every package; the UI must show the mapping before place.

use crate::pin_pad_map::{auto_fill, validate_pin_pad_map};
use crate::{FootprintDefinition, SymbolDefinition};

/// One schematic terminal on a three pin bipolar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BjtTerminal {
    /// Base terminal (symbol pin B).
    Base,
    /// Emitter terminal (symbol pin E).
    Emitter,
    /// Collector terminal (symbol pin C).
    Collector,
}

impl BjtTerminal {
    /// The letter shown on the symbol pin.
    pub fn letter(self) -> &'static str {
        match self {
            Self::Base => "B",
            Self::Emitter => "E",
            Self::Collector => "C",
        }
    }

    const ALL: [Self; 3] = [Self::Base, Self::Emitter, Self::Collector];
}

/// Footprint families the bipolar generator knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BipolarPackage {
    /// Small outline transistor, three gull-wing leads.
    Sot23,
    /// Through-hole round package with three leads in a row.
    To92,
}

impl BipolarPackage {
    /// Stable token in generated names.
    pub fn token(self) -> &'static str {
        match self {
            Self::Sot23 => "SOT-23",
            Self::To92 => "TO-92",
        }
    }
}

/// NPN or PNP polarity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BipolarPolarity {
    /// NPN transistor symbol.
    Npn,
    /// PNP transistor symbol.
    Pnp,
}

impl BipolarPolarity {
    /// Short label for names and value text (`NPN` or `PNP`).
    pub fn token(self) -> &'static str {
        match self {
            Self::Npn => "NPN",
            Self::Pnp => "PNP",
        }
    }
}

/// A named pinout: which pad carries each terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BjtPinout {
    /// Stable id suffix in generated catalog names.
    pub id: &'static str,
    /// Text shown in the pinout picker.
    pub label: &'static str,
    /// Footprint pad number wired to the base.
    pub base_pad: u32,
    /// Footprint pad number wired to the emitter.
    pub emitter_pad: u32,
    /// Footprint pad number wired to the collector.
    pub collector_pad: u32,
}

impl BjtPinout {
    /// Which terminal sits on `pad` when it is 1, 2 or 3.
    pub fn terminal_on_pad(self, pad: u32) -> Option<BjtTerminal> {
        if self.base_pad == pad {
            Some(BjtTerminal::Base)
        } else if self.emitter_pad == pad {
            Some(BjtTerminal::Emitter)
        } else if self.collector_pad == pad {
            Some(BjtTerminal::Collector)
        } else {
            None
        }
    }

    /// Footprint pad number for one terminal.
    pub fn pad_for(self, terminal: BjtTerminal) -> u32 {
        match terminal {
            BjtTerminal::Base => self.base_pad,
            BjtTerminal::Emitter => self.emitter_pad,
            BjtTerminal::Collector => self.collector_pad,
        }
    }

    /// True when base, emitter and collector pads are 1, 2 and 3 with no duplicate.
    pub fn is_valid(self) -> bool {
        let pads = [self.base_pad, self.emitter_pad, self.collector_pad];
        pads.iter().all(|&p| (1..=3).contains(&p))
            && pads.iter().collect::<std::collections::BTreeSet<_>>().len() == 3
    }
}

const SOT23_BEC: BjtPinout = BjtPinout {
    id: "sot23-bec",
    label: "SOT-23 B E C",
    base_pad: 1,
    emitter_pad: 2,
    collector_pad: 3,
};

const TO92_EBC: BjtPinout = BjtPinout {
    id: "to92-ebc",
    label: "TO-92 E B C",
    base_pad: 2,
    emitter_pad: 1,
    collector_pad: 3,
};

const TO92_CBE: BjtPinout = BjtPinout {
    id: "to92-cbe",
    label: "TO-92 C B E",
    base_pad: 2,
    emitter_pad: 3,
    collector_pad: 1,
};

/// Pinouts offered for a package.
pub fn bjt_pinouts_for_package(package: BipolarPackage) -> &'static [BjtPinout] {
    match package {
        BipolarPackage::Sot23 => &[SOT23_BEC],
        BipolarPackage::To92 => &[TO92_EBC, TO92_CBE],
    }
}

/// Look up a preset by id within a package.
pub fn bjt_pinout_by_id(package: BipolarPackage, id: &str) -> Option<BjtPinout> {
    bjt_pinouts_for_package(package)
        .iter()
        .copied()
        .find(|p| p.id == id)
}

/// Apply terminal names to a three pin symbol (pads numbered 1, 2, 3).
pub fn apply_terminal_names(symbol: &mut SymbolDefinition, pinout: BjtPinout) {
    for pin in &mut symbol.pins {
        if let Ok(num) = pin.number.parse::<u32>()
            && let Some(term) = pinout.terminal_on_pad(num)
        {
            pin.name = term.letter().into();
        }
    }
}

/// Check that symbol pin names match the pinout on each pad number.
pub fn symbol_matches_pinout(symbol: &SymbolDefinition, pinout: BjtPinout) -> bool {
    for terminal in BjtTerminal::ALL {
        let pad = pinout.pad_for(terminal);
        let number = pad.to_string();
        let Some(pin) = symbol.pins.iter().find(|p| p.number == number) else {
            return false;
        };
        if pin.name != terminal.letter() {
            return false;
        }
    }
    true
}

/// Pin to pad agreement for a generated bipolar (numeric pins, named terminals).
pub fn validate_bjt_geometry(
    symbol: &SymbolDefinition,
    footprint: &FootprintDefinition,
    pinout: BjtPinout,
) -> Result<(), String> {
    if !pinout.is_valid() {
        return Err("each terminal must use a different pad among 1, 2 and 3".into());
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
    use crate::bipolar_generator::{BipolarRatings, generate_bipolar};

    #[test]
    fn each_named_preset_uses_the_pad_numbers_it_advertises() -> Result<(), String> {
        let expected = [
            (BipolarPackage::Sot23, "sot23-bec", 1_u32, 2, 3),
            (BipolarPackage::To92, "to92-ebc", 2, 1, 3),
            (BipolarPackage::To92, "to92-cbe", 2, 3, 1),
        ];
        for (package, id, base, emitter, collector) in expected {
            let Some(preset) = bjt_pinout_by_id(package, id) else {
                return Err(format!("preset {id} is missing"));
            };
            if preset.base_pad != base {
                return Err(format!(
                    "{id} base pad should be {base}, got {}",
                    preset.base_pad
                ));
            }
            if preset.emitter_pad != emitter {
                return Err(format!(
                    "{id} emitter pad should be {emitter}, got {}",
                    preset.emitter_pad
                ));
            }
            if preset.collector_pad != collector {
                return Err(format!(
                    "{id} collector pad should be {collector}, got {}",
                    preset.collector_pad
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn every_offered_pinout_matches_its_footprint_for_npn_and_pnp() -> Result<(), String> {
        for polarity in [BipolarPolarity::Npn, BipolarPolarity::Pnp] {
            for package in [BipolarPackage::Sot23, BipolarPackage::To92] {
                for pinout in bjt_pinouts_for_package(package) {
                    let ratings = BipolarRatings {
                        vceo_v: 40.0,
                        ic_a: 0.2,
                        gain: 100.0,
                    };
                    let part = generate_bipolar(polarity, package, *pinout, &ratings)?;
                    validate_bjt_geometry(&part.symbol, &part.footprint, *pinout)?;
                }
            }
        }
        Ok(())
    }
}
