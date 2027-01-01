//! Pin-mux tables for microcontrollers: parse, validate, and query alternate functions.
//!
//! When the MCU record lands in the library crate (issue #844), this module can thin-wrap it.
use serde::Deserialize;
use std::collections::BTreeSet;

/// Provenance for bundled or imported pin-mux data.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McuProvenance {
    pub source: String,
    pub revision: String,
    pub license: String,
    pub date: String,
}

/// One physical pin in the package.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McuPin {
    pub name: String,
    #[serde(default)]
    pub number: String,
    #[serde(default)]
    pub functions: Vec<String>,
    /// True when the pin tolerates 5 V on the I/O pad.
    #[serde(default)]
    pub ft_5v: bool,
    #[serde(default)]
    pub analog_only: bool,
    /// When set, the pin is a boot or strap pin that must sit at this level at reset.
    #[serde(default)]
    pub boot_level: Option<String>,
    #[serde(default)]
    pub debug: bool,
}

/// One way to load firmware onto the chip, with the package pins it uses.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McuLoadingInterface {
    /// Short id such as `swd` or `serial`.
    pub id: String,
    /// Label shown in the UI when set.
    #[serde(default)]
    pub label: String,
    /// Package pin names used by this interface, such as `SWDIO`.
    #[serde(default)]
    pub pins: Vec<String>,
}

/// One peripheral instance (UART1, SPI2, TIM3, and so on).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McuInstance {
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub signals: Vec<String>,
    #[serde(default)]
    pub dma: Vec<String>,
}

/// Chip identification and package info for a pin-mux record.
///
/// The package string must match a library package definition so the
/// pin coordinates can be resolved to a footprint.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McuChip {
    pub id: String,
    pub package: String,
}

/// Parsed pin-mux record for one MCU part.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McuRecord {
    pub provenance: McuProvenance,
    pub chip: McuChip,
    #[serde(default)]
    pub pins: Vec<McuPin>,
    #[serde(default)]
    pub instances: Vec<McuInstance>,
    /// Ways to load firmware onto the chip and the pins each one needs.
    #[serde(default)]
    pub loading: Vec<McuLoadingInterface>,
}

impl McuRecord {
    /// Look up a pin by its electrical name (e.g. "PA4").
    ///
    /// Returns None when the name is not in this record. Case-sensitive.
    pub fn pin_by_name(&self, name: &str) -> Option<&McuPin> {
        self.pins.iter().find(|p| p.name == name)
    }

    /// Collect the alternate functions available on a named pin.
    ///
    /// Returns an empty set when the pin is unknown or has no alternate
    /// functions defined. Useful for pin-mux conflict checking.
    pub fn pin_functions(&self, pin: &str) -> BTreeSet<&str> {
        self.pin_by_name(pin)
            .map(|p| p.functions.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// Look up a peripheral instance by its identifier (e.g. "UART1").
    ///
    /// Returns None when the instance id is not in this record.
    pub fn instance_by_id(&self, id: &str) -> Option<&McuInstance> {
        self.instances.iter().find(|i| i.id == id)
    }
}

/// Parse and validate a pin-mux table from TOML text.
pub fn parse_mcu_record(text: &str) -> Result<McuRecord, String> {
    let record: McuRecord = toml::from_str(text).map_err(|e| e.to_string())?;
    validate_mcu_record(&record)?;
    Ok(record)
}

/// Validate a parsed MCU record for completeness and consistency.
///
/// Checks: provenance fields non-empty, unique pin names, unique instance ids,
/// valid boot-level values, non-empty signal names. Call after parsing to
/// reject malformed pin-mux tables before use.
pub fn validate_mcu_record(record: &McuRecord) -> Result<(), String> {
    if record.provenance.source.trim().is_empty() {
        return Err("mcu record provenance source is required".into());
    }
    if record.provenance.license.trim().is_empty() {
        return Err("mcu record provenance license is required".into());
    }
    if record.provenance.revision.trim().is_empty() {
        return Err("mcu record provenance revision is required".into());
    }
    if record.provenance.date.trim().is_empty() {
        return Err("mcu record provenance date is required".into());
    }
    if record.chip.id.trim().is_empty() || record.chip.package.trim().is_empty() {
        return Err("mcu record chip id and package are required".into());
    }
    if record.pins.is_empty() {
        return Err("mcu record needs at least one pin".into());
    }
    let mut names = BTreeSet::new();
    for pin in &record.pins {
        if pin.name.trim().is_empty() {
            return Err("mcu pin name is required".into());
        }
        if !names.insert(&pin.name) {
            return Err(format!("duplicate mcu pin name {}", pin.name));
        }
        if let Some(level) = &pin.boot_level
            && level != "low"
            && level != "high"
        {
            return Err(format!("boot level on {} must be low or high", pin.name));
        }
    }
    let mut instance_ids = BTreeSet::new();
    for inst in &record.instances {
        if inst.id.trim().is_empty() || inst.kind.trim().is_empty() {
            return Err("mcu instance id and kind are required".into());
        }
        if !instance_ids.insert(&inst.id) {
            return Err(format!("duplicate mcu instance {}", inst.id));
        }
        for sig in &inst.signals {
            if sig.trim().is_empty() {
                return Err(format!("empty signal on instance {}", inst.id));
            }
        }
    }
    let mut loading_ids = BTreeSet::new();
    for iface in &record.loading {
        if iface.id.trim().is_empty() {
            return Err("mcu loading interface id is required".into());
        }
        if !loading_ids.insert(&iface.id) {
            return Err(format!("duplicate mcu loading interface {}", iface.id));
        }
        if iface.pins.is_empty() {
            return Err(format!(
                "mcu loading interface {} needs at least one pin",
                iface.id
            ));
        }
        for pin in &iface.pins {
            if pin.trim().is_empty() {
                return Err(format!("empty pin on loading interface {}", iface.id));
            }
            if record.pin_by_name(pin).is_none() {
                return Err(format!(
                    "loading interface {} names pin {} but it is not in the package table",
                    iface.id, pin
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/stm32f405-fixture.mcu.toml");

    #[test]
    fn fixture_mcu_record_loads_and_validates() -> Result<(), String> {
        let record = parse_mcu_record(FIXTURE)?;
        assert_eq!(record.chip.id, "STM32F405");
        assert!(record.pin_by_name("PA4").is_some());
        Ok(())
    }

    #[test]
    fn duplicate_pin_name_is_refused() {
        let mut text = FIXTURE.to_string();
        text.push_str("\n[[pins]]\nname = \"PA4\"\nfunctions = [\"GPIO\"]\n");
        assert!(parse_mcu_record(&text).is_err());
    }

    #[test]
    fn empty_provenance_source_is_refused() {
        let text = FIXTURE.replace("source = \"test-fixture\"", "source = \"\"");
        assert!(parse_mcu_record(&text).is_err());
    }

    #[test]
    fn loading_interfaces_parse_from_fixture() -> Result<(), String> {
        let record = parse_mcu_record(FIXTURE)?;
        assert_eq!(record.loading.len(), 2);
        assert!(record.loading.iter().any(|i| i.id == "swd"));
        Ok(())
    }
}
