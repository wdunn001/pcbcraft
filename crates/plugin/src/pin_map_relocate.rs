//! Fix one firmware pin assignment: drop a duplicate or move an invalid mapping.
//!
//! # Rules
//! - A function claimed twice drops the chosen row instead of moving it.
//! - Invalid functions move onto a free alternate pin in the MCU record.
//! - Serial, gyro and flash pins follow only when they belong to the function.
//!
//! # Dependencies
//! - crates/doc/src/firmware_design.rs `load_firmware_context`
//! - crates/library/src/mcu_record.rs `McuRecord`
//!
//! # Do not
//! - Mutate the project; the engine writes the returned text.
use pcbcraft_doc::Project;
use pcbcraft_doc::firmware_design::{
    AssignmentFix, DEFAULT_DESIGN_FILE, FirmwareDesign, apply_assignment_fix_to_text,
    embedded_file, load_firmware_context,
};
use pcbcraft_library::mcu_record::McuRecord;
use std::collections::BTreeSet;

const MAX_PIN_NAME: usize = 32;
const MAX_FUNCTION: usize = 64;

fn bounded(label: &str, value: &str, max: usize) -> Result<(), String> {
    if value.is_empty() || value.len() > max {
        return Err(format!("{label} must be 1 to {max} bytes"));
    }
    Ok(())
}

/// The one function any number of pins may carry.
const SHARED_FUNCTION: &str = "GPIO";

/// What is wrong with one pin and function row, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinRowState {
    /// Nothing to fix.
    Ok,
    /// The pin is not in the package table.
    UnknownPin,
    /// The pin cannot take the function.
    Invalid,
    /// Another row claims the function; this one can be dropped.
    Conflict,
    /// Another row claims the function and only this one sits on a pin that takes it.
    ConflictKeep,
}

fn pin_supports_function(record: &McuRecord, pin: &str, function: &str) -> bool {
    record
        .pins
        .iter()
        .find(|p| p.name == pin)
        .is_some_and(|p| p.functions.iter().any(|f| f == function))
}

fn claims(design: &FirmwareDesign, function: &str) -> usize {
    design
        .assignment
        .iter()
        .filter(|a| a.function == function)
        .count()
}

/// The pin of another row with this function, preferring one that can take it.
fn other_row<'a>(
    record: &McuRecord,
    design: &'a FirmwareDesign,
    pin: &str,
    function: &str,
) -> Option<&'a str> {
    let last = design
        .assignment
        .iter()
        .rposition(|a| a.pin == pin && a.function == function);
    let others = || {
        design
            .assignment
            .iter()
            .enumerate()
            .filter(move |(i, a)| Some(*i) != last && a.function == function)
            .map(|(_, a)| a.pin.as_str())
    };
    others()
        .find(|p| pin_supports_function(record, p, function))
        .or_else(|| others().next())
}

/// Judge one row from the assignments and the package table.
pub fn pin_row_state(
    record: &McuRecord,
    design: &FirmwareDesign,
    pin: &str,
    function: &str,
) -> PinRowState {
    if record.pin_by_name(pin).is_none() {
        return PinRowState::UnknownPin;
    }
    if !pin_supports_function(record, pin, function) {
        return PinRowState::Invalid;
    }
    if function == SHARED_FUNCTION || claims(design, function) < 2 {
        return PinRowState::Ok;
    }
    match other_row(record, design, pin, function) {
        Some(other) if pin_supports_function(record, other, function) => PinRowState::Conflict,
        _ => PinRowState::ConflictKeep,
    }
}

/// Pins that wiring outside `function` already refers to.
fn referenced_pins<'a>(design: &'a FirmwareDesign, function: &str) -> BTreeSet<&'a str> {
    let mut pins: BTreeSet<&str> = design.assignment.iter().map(|a| a.pin.as_str()).collect();
    for port in &design.serial {
        if function != format!("{}_TX", port.function) {
            pins.insert(&port.tx);
        }
        if function != format!("{}_RX", port.function) {
            pins.insert(&port.rx);
        }
    }
    let selects = design.gyro.iter().map(|g| (&g.spi, &g.cs));
    for (spi, cs) in selects.chain(design.flash.iter().map(|f| (&f.spi, &f.cs))) {
        if !function.starts_with(&format!("{spi}_")) {
            pins.insert(cs);
        }
    }
    pins
}

fn pick_alternate(
    used: &BTreeSet<&str>,
    record: &McuRecord,
    function: &str,
) -> Result<String, String> {
    record
        .pins
        .iter()
        .filter(|p| p.functions.iter().any(|f| f == function))
        .map(|p| p.name.as_str())
        .filter(|name| !used.contains(name))
        .min()
        .map(str::to_owned)
        .ok_or_else(|| format!("no free pin supports {function}"))
}

/// The patched design file and, when the row moved, the pin it moved to.
#[derive(Clone, Debug)]
pub struct Relocation {
    /// The whole design file after the fix.
    pub text: String,
    /// The destination pin of a move.
    pub to_pin: Option<String>,
}

/// Fix one assignment on `from_pin` for `function`.
///
/// # Rules
/// - Drops the row when the function is claimed twice, unless it is the only
///   row on a pin that can take the function.
/// - Moves onto a free alternate pin when the function is invalid on `from_pin`.
/// - `GPIO` may be on any number of pins.
///
/// # Dependencies
/// - crates/doc/src/firmware_design.rs `apply_assignment_fix_to_text`
///
/// # Do not
/// - Change schematic nets; only the firmware design record changes.
pub fn relocate_assignment(
    project: &Project,
    from_pin: &str,
    function: &str,
) -> Result<Relocation, String> {
    bounded("pin", from_pin, MAX_PIN_NAME)?;
    bounded("function", function, MAX_FUNCTION)?;
    let ctx = load_firmware_context(project)?;
    let design = &ctx.design;
    if !design
        .assignment
        .iter()
        .any(|a| a.pin == from_pin && a.function == function)
    {
        return Err(format!("no assignment for {function} on {from_pin}"));
    }
    if function != SHARED_FUNCTION && claims(design, function) > 1 {
        if pin_row_state(&ctx.mcu, design, from_pin, function) == PinRowState::ConflictKeep {
            return Err(format!(
                "{from_pin} is the only pin listed that can take {function}; fix the other row"
            ));
        }
        let keep = other_row(&ctx.mcu, design, from_pin, function)
            .ok_or_else(|| format!("no other row for {function}"))?;
        return patched(
            project,
            from_pin,
            function,
            AssignmentFix::Drop { keep },
            None,
        );
    }
    if pin_supports_function(&ctx.mcu, from_pin, function) {
        return Err(format!("{function} on {from_pin} has nothing to fix"));
    }
    let used = referenced_pins(design, function);
    let free = pick_alternate(&used, &ctx.mcu, function)?;
    let to_pin = Some(free.clone());
    patched(
        project,
        from_pin,
        function,
        AssignmentFix::Move(&free),
        to_pin,
    )
}

fn patched(
    project: &Project,
    from_pin: &str,
    function: &str,
    fix: AssignmentFix<'_>,
    to_pin: Option<String>,
) -> Result<Relocation, String> {
    let name = project
        .meta
        .get("firmware_design_file")
        .map(String::as_str)
        .unwrap_or(DEFAULT_DESIGN_FILE);
    let file = embedded_file(project, name)
        .ok_or_else(|| format!("firmware design file {name} is missing"))?;
    let text = apply_assignment_fix_to_text(&file.data, from_pin, function, fix)?;
    Ok(Relocation { text, to_pin })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::firmware_design::parse_firmware_design;
    use pcbcraft_doc::{Component, EmbeddedFile, Project};
    use pcbcraft_geom::Point;

    fn firmware_project(design_text: &str) -> Project {
        let mcu_text = include_str!("../../library/tests/fixtures/stm32f405-fixture.mcu.toml");
        let mut project = Project::default();
        project.files.push(EmbeddedFile {
            name: "firmware-design.toml".into(),
            data: design_text.into(),
            encoding: String::new(),
        });
        project.files.push(EmbeddedFile {
            name: "stm32f405-fixture.mcu.toml".into(),
            data: mcu_text.into(),
            encoding: String::new(),
        });
        project.components.push(Component {
            id: 1,
            reference: "U1".into(),
            value: "STM32F405".into(),
            kind: "mcu".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project
    }

    #[test]
    fn duplicate_fix_drops_the_invalid_row_when_one_duplicate_is_valid() -> Result<(), String> {
        let base = include_str!("../../library/tests/fixtures/firmware-design.toml");
        let doubled = base.replace("function = \"SPI1_MISO\"", "function = \"USART1_TX\"");
        let project = firmware_project(&doubled);
        let fixed = relocate_assignment(&project, "PA6", "USART1_TX")?;
        let design = parse_firmware_design(&fixed.text)?;
        assert!(
            fixed.to_pin.is_none(),
            "duplicate functions should be removed, not moved"
        );
        assert!(
            design
                .assignment
                .iter()
                .any(|a| a.pin == "PA9" && a.function == "USART1_TX"),
            "the valid USART1_TX row should stay on PA9"
        );
        assert!(
            !design
                .assignment
                .iter()
                .any(|a| a.pin == "PA6" && a.function == "USART1_TX"),
            "the invalid duplicate on PA6 should be removed"
        );
        Ok(())
    }

    #[test]
    fn invalid_function_moves_to_a_pin_that_supports_it() -> Result<(), String> {
        let base = include_str!("../../library/tests/fixtures/firmware-design.toml");
        let mut bad = base.replace(
            "pin = \"PA6\"\nfunction = \"SPI1_MISO\"",
            "pin = \"PA6\"\nfunction = \"USART1_TX\"",
        );
        bad = bad.replace(
            "[[assignment]]\npin = \"PA9\"\nfunction = \"USART1_TX\"\n\n",
            "",
        );
        let project = firmware_project(&bad);
        let fixed = relocate_assignment(&project, "PA6", "USART1_TX")?;
        let design = parse_firmware_design(&fixed.text)?;
        let to_pin = fixed.to_pin;
        let to_pin = to_pin.ok_or("invalid functions should move to a free pin")?;
        assert_eq!(to_pin, "PA9");
        assert!(
            design
                .assignment
                .iter()
                .any(|a| a.pin == "PA9" && a.function == "USART1_TX"),
            "USART1_TX should sit on PA9 after the move"
        );
        assert!(
            !design
                .assignment
                .iter()
                .any(|a| a.pin == "PA6" && a.function == "USART1_TX"),
            "PA6 should not keep USART1_TX"
        );
        Ok(())
    }

    #[test]
    fn the_only_row_on_a_capable_pin_is_not_dropped() -> Result<(), String> {
        let base = include_str!("../../library/tests/fixtures/firmware-design.toml");
        let doubled = base.replace("function = \"SPI1_MISO\"", "function = \"USART1_TX\"");
        let project = firmware_project(&doubled);
        assert!(
            relocate_assignment(&project, "PA9", "USART1_TX").is_err(),
            "PA9 is the only pin that takes USART1_TX"
        );
        let fixed = relocate_assignment(&project, "PA6", "USART1_TX")?;
        let design = parse_firmware_design(&fixed.text)?;
        assert!(
            design
                .assignment
                .iter()
                .any(|a| a.pin == "PA9" && a.function == "USART1_TX"),
            "the valid row stays"
        );
        Ok(())
    }

    #[test]
    fn several_gpio_rows_are_not_a_conflict() -> Result<(), String> {
        let base = include_str!("../../library/tests/fixtures/firmware-design.toml");
        let gpio = base
            .replace("function = \"SPI1_SCK\"", "function = \"GPIO\"")
            .replace("function = \"SPI1_MISO\"", "function = \"GPIO\"");
        let project = firmware_project(&gpio);
        let ctx = load_firmware_context(&project)?;
        assert_eq!(
            pin_row_state(&ctx.mcu, &ctx.design, "PA5", "GPIO"),
            PinRowState::Ok
        );
        assert!(relocate_assignment(&project, "PA5", "GPIO").is_err());
        Ok(())
    }
}
