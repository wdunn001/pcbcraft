//! Firmware target mapping stored beside the schematic: MCU link, pin roles, sensors.
use crate::{Component, EmbeddedFile, Project};
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table, Value};

use pcbcraft_library::mcu_record::{McuRecord, parse_mcu_record};

pub const DEFAULT_DESIGN_FILE: &str = "firmware-design.toml";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FirmwareBoard {
    pub name: String,
    pub manufacturer_id: String,
    pub mcu: String,
    pub mcu_record: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PinAssignment {
    pub pin: String,
    pub function: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GyroMapping {
    pub driver: String,
    pub spi: String,
    pub cs: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FlashMapping {
    pub spi: String,
    pub cs: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SerialMapping {
    pub port: u32,
    pub tx: String,
    pub rx: String,
    pub function: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FirmwareDesign {
    pub board: FirmwareBoard,
    #[serde(default)]
    pub assignment: Vec<PinAssignment>,
    #[serde(default)]
    pub gyro: Vec<GyroMapping>,
    #[serde(default)]
    pub flash: Vec<FlashMapping>,
    #[serde(default)]
    pub serial: Vec<SerialMapping>,
    #[serde(default)]
    pub unmapped: Vec<String>,
}

/// Loaded firmware design plus its MCU table.
#[derive(Clone, Debug)]
pub struct FirmwareContext {
    pub design: FirmwareDesign,
    pub mcu: McuRecord,
    pub mcu_component: Component,
}

pub fn embedded_file<'a>(project: &'a Project, name: &str) -> Option<&'a EmbeddedFile> {
    project.files.iter().find(|f| f.name == name)
}

pub fn parse_firmware_design(text: &str) -> Result<FirmwareDesign, String> {
    let design: FirmwareDesign = toml::from_str(text).map_err(|e| e.to_string())?;
    validate_firmware_design(&design)?;
    Ok(design)
}

pub fn validate_firmware_design(design: &FirmwareDesign) -> Result<(), String> {
    if design.board.name.trim().is_empty() {
        return Err("firmware board name is required".into());
    }
    if design.board.manufacturer_id.trim().is_empty() {
        return Err("firmware manufacturer id is required".into());
    }
    if design.board.mcu.trim().is_empty() {
        return Err("firmware mcu reference is required".into());
    }
    if design.board.mcu_record.trim().is_empty() {
        return Err("firmware mcu record file name is required".into());
    }
    for a in &design.assignment {
        if a.pin.trim().is_empty() || a.function.trim().is_empty() {
            return Err("pin assignment needs pin and function".into());
        }
    }
    Ok(())
}

/// Serialise a firmware design to TOML for an embedded project file.
pub fn write_firmware_design(design: &FirmwareDesign) -> Result<String, String> {
    validate_firmware_design(design)?;
    toml::to_string(design).map_err(|e| e.to_string())
}

/// What a fix does with the chosen assignment row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignmentFix<'a> {
    /// Move the row onto this pin.
    Move(&'a str),
    /// Drop the row; the function stays on the row that sits on `keep`.
    Drop {
        /// The pin of the row that stays.
        keep: &'a str,
    },
}

fn text_of<'a>(table: &'a Table, key: &str) -> Option<&'a str> {
    table.get(key).and_then(Item::as_str)
}

/// Replace one string value and keep the spacing and comment around it.
fn set_text(table: &mut Table, key: &str, new: &str) {
    if let Some(value) = table.get_mut(key).and_then(Item::as_value_mut) {
        let decor = value.decor().clone();
        *value = Value::from(new);
        *value.decor_mut() = decor;
    }
}

/// Point the serial, gyro and flash references that belong to `function` at `to`.
///
/// A serial pin belongs to the port's TX or RX function. A chip select belongs
/// to a function on its bus, or to the only assignment there was on the pin.
fn retarget(doc: &mut DocumentMut, from: &str, to: &str, function: &str, shared: bool) {
    if let Some(ports) = doc.get_mut("serial").and_then(Item::as_array_of_tables_mut) {
        for port in ports.iter_mut() {
            let name = text_of(port, "function").unwrap_or("").to_owned();
            for (key, suffix) in [("tx", "_TX"), ("rx", "_RX")] {
                if text_of(port, key) == Some(from) && function == format!("{name}{suffix}") {
                    set_text(port, key, to);
                }
            }
        }
    }
    for list in ["gyro", "flash"] {
        if let Some(parts) = doc.get_mut(list).and_then(Item::as_array_of_tables_mut) {
            for part in parts.iter_mut() {
                let bus = format!("{}_", text_of(part, "spi").unwrap_or(""));
                if text_of(part, "cs") == Some(from) && (!shared || function.starts_with(&bus)) {
                    set_text(part, "cs", to);
                }
            }
        }
    }
}

/// Remove one assignment table, handing the comments above it to what follows.
fn drop_assignment(doc: &mut DocumentMut, index: usize) {
    let Some(rows) = doc
        .get_mut("assignment")
        .and_then(Item::as_array_of_tables_mut)
    else {
        return;
    };
    let Some(row) = rows.get(index) else {
        return;
    };
    let position = row.position();
    let above = row
        .decor()
        .prefix()
        .and_then(|p| p.as_str())
        .unwrap_or("")
        .to_owned();
    rows.remove(index);
    if !above.contains('#') {
        return;
    }
    let mut following: Vec<&mut Table> = Vec::new();
    for (_, item) in doc.as_table_mut().iter_mut() {
        match item {
            Item::Table(table) => following.push(table),
            Item::ArrayOfTables(tables) => following.extend(tables.iter_mut()),
            _ => {}
        }
    }
    let next = following
        .into_iter()
        .filter(|t| t.position() > position)
        .min_by_key(|t| t.position());
    if let Some(table) = next {
        let own = table
            .decor()
            .prefix()
            .and_then(|p| p.as_str())
            .unwrap_or("\n")
            .to_owned();
        table.decor_mut().set_prefix(format!("{above}{own}"));
    } else {
        let tail = doc.trailing().as_str().unwrap_or("").to_owned();
        doc.set_trailing(format!("{above}{tail}"));
    }
}

/// Patch an embedded firmware design file after an assignment fix.
///
/// # Rules
/// - Acts on the last `[[assignment]]` with this pin and function.
/// - Moves only the serial, gyro and flash references that belong to the function.
/// - Comments, table order, spacing and line endings elsewhere stay as written.
pub fn apply_assignment_fix_to_text(
    original: &str,
    from_pin: &str,
    function: &str,
    fix: AssignmentFix<'_>,
) -> Result<String, String> {
    let crlf = original.contains("\r\n");
    let mut doc: DocumentMut = original
        .replace("\r\n", "\n")
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    let rows = doc
        .get_mut("assignment")
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(|| "write the assignments as [[assignment]] tables".to_string())?;
    let index = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            text_of(r, "pin") == Some(from_pin) && text_of(r, "function") == Some(function)
        })
        .map(|(i, _)| i)
        .last()
        .ok_or_else(|| format!("no assignment for {function} on {from_pin}"))?;
    let shared = rows
        .iter()
        .enumerate()
        .any(|(i, r)| i != index && text_of(r, "pin") == Some(from_pin));
    let to = match fix {
        AssignmentFix::Move(to) => {
            if let Some(row) = rows.get_mut(index) {
                set_text(row, "pin", to);
            }
            to
        }
        AssignmentFix::Drop { keep } => {
            drop_assignment(&mut doc, index);
            keep
        }
    };
    retarget(&mut doc, from_pin, to, function, shared);
    let mut text = doc.to_string();
    if crlf {
        text = text.replace('\n', "\r\n");
    }
    parse_firmware_design(&text)?;
    Ok(text)
}

pub fn load_firmware_context(project: &Project) -> Result<FirmwareContext, String> {
    let design_name = project
        .meta
        .get("firmware_design_file")
        .map(String::as_str)
        .unwrap_or(DEFAULT_DESIGN_FILE);
    let design_file = embedded_file(project, design_name)
        .ok_or_else(|| format!("firmware design file {design_name} is missing"))?;
    let design = parse_firmware_design(&design_file.data)?;
    let mcu_file = embedded_file(project, &design.board.mcu_record)
        .ok_or_else(|| format!("mcu record {} is missing", design.board.mcu_record))?;
    let mcu = parse_mcu_record(&mcu_file.data)?;
    let mcu_component = project
        .components
        .iter()
        .find(|c| c.reference == design.board.mcu)
        .ok_or_else(|| format!("mcu reference {} is not on the schematic", design.board.mcu))?
        .clone();
    Ok(FirmwareContext {
        design,
        mcu,
        mcu_component,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;

    const MINIMAL_BOARD: &str = r#"[board]
name = "T"
manufacturer_id = "TST"
mcu = "U1"
mcu_record = "stm32f405-fixture.mcu.toml"

"#;

    #[test]
    fn design_and_mcu_load_from_embedded_files() -> Result<(), String> {
        let design_text = include_str!("../../library/tests/fixtures/firmware-design.toml");
        let mcu_text = include_str!("../../library/tests/fixtures/stm32f405-fixture.mcu.toml");
        let mut project = Project::default();
        project.files.push(EmbeddedFile {
            name: DEFAULT_DESIGN_FILE.into(),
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
            kind: "ic_mcu".into(),
            position: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            part: None,
            fields: vec![],
            sourcing: Default::default(),
            compliance: Default::default(),
            sheet: 0,
            instance: Default::default(),
            prototype: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
        });
        let ctx = load_firmware_context(&project)?;
        assert_eq!(ctx.design.board.name, "TESTFC");
        assert_eq!(ctx.mcu.chip.id, "STM32F405");
        Ok(())
    }

    #[test]
    fn assignment_fix_keeps_leading_lines_when_removing_a_duplicate() -> Result<(), String> {
        let original = format!(
            "# board pin map\n\n{MINIMAL_BOARD}[[assignment]]\npin = \"PA5\"\nfunction = \"USART1_TX\"\n\n[[assignment]]\npin = \"PA5\"\nfunction = \"USART1_TX\"\n"
        );
        let original = original.as_str();
        let patched = apply_assignment_fix_to_text(
            original,
            "PA5",
            "USART1_TX",
            AssignmentFix::Drop { keep: "PA5" },
        )?;
        assert!(
            patched.starts_with("# board pin map"),
            "the comment should stay"
        );
        assert_eq!(
            patched.matches("[[assignment]]").count(),
            1,
            "one assignment block should remain"
        );
        Ok(())
    }

    #[test]
    fn assignment_fix_rewrites_pin_without_reserialising_the_whole_file() -> Result<(), String> {
        let original = format!(
            "# keep me\nunmapped = [\"UNKNOWN_PART\"]\n\n{MINIMAL_BOARD}[[assignment]]\npin = \"PA6\"\nfunction = \"USART1_TX\"\n\n[[serial]]\nport = 0\ntx = \"PA6\"\nrx = \"PA10\"\nfunction = \"USART1\"\n"
        );
        let original = original.as_str();
        let patched =
            apply_assignment_fix_to_text(original, "PA6", "USART1_TX", AssignmentFix::Move("PA9"))?;
        assert!(patched.contains("# keep me"), "the comment should stay");
        assert!(
            patched.contains("pin = \"PA9\""),
            "the assignment pin should update"
        );
        assert!(
            patched.contains("tx = \"PA9\""),
            "serial tx should follow the move"
        );
        Ok(())
    }

    #[test]
    fn assignment_fix_on_last_assignment_leaves_following_tables_unchanged() -> Result<(), String> {
        let original = include_str!("../../library/tests/fixtures/firmware-design.toml");
        let gyro_marker = "[[gyro]]";
        let orig_tail = &original[original
            .find(gyro_marker)
            .ok_or("fixture needs gyro table")?..];
        let patched = apply_assignment_fix_to_text(
            original,
            "PB15",
            "SPI2_MOSI",
            AssignmentFix::Move("PA8"),
        )?;
        let patch_tail = &patched[patched
            .find(gyro_marker)
            .ok_or("patched design should keep gyro table")?..];
        assert_eq!(
            patch_tail, orig_tail,
            "tables after the last assignment block should be byte-identical"
        );
        Ok(())
    }

    #[test]
    fn assignment_fix_stops_at_table_header_with_trailing_comment() -> Result<(), String> {
        let original = format!(
            "{MINIMAL_BOARD}[[assignment]]\npin = \"PB15\"\nfunction = \"SPI2_MOSI\"\n\n[[gyro]]\ndriver = \"BMI270\"\nspi = \"SPI1\"\ncs = \"PB2\"\n\n[[serial]] # debug port\nport = 0\ntx = \"PA9\"\nrx = \"PA10\"\nfunction = \"USART1\"\n"
        );
        let original = original.as_str();
        let serial_marker = "[[serial]] # debug port";
        let orig_tail = &original[original
            .find(serial_marker)
            .ok_or("fixture needs serial table with comment")?..];
        let patched = apply_assignment_fix_to_text(
            original,
            "PB15",
            "SPI2_MOSI",
            AssignmentFix::Move("PA8"),
        )?;
        let patch_tail = &patched[patched
            .find(serial_marker)
            .ok_or("patched design should keep serial table")?..];
        assert_eq!(
            patch_tail, orig_tail,
            "the serial table after a commented header should be byte-identical"
        );
        assert!(
            patched.contains("pin = \"PA8\""),
            "the assignment pin should update"
        );
        Ok(())
    }

    #[test]
    fn a_move_keeps_comments_crlf_and_other_wiring_on_the_pin() -> Result<(), String> {
        let original = format!(
            "{MINIMAL_BOARD}[[assignment]]\npin = \"PA6\"\nfunction = \"GPIO\"\n\n[[assignment]]\n  pin='PA6' # uart\n  function = \"USART1_TX\"\n\n[[ gyro ]]\ndriver = \"BMI270\"\nspi = \"SPI1\"\ncs = \"PA6\" # select\n\n[[serial]]\nport = 0\n  tx = \"PA6\" # GPS\nrx = \"PA10\"\nfunction = \"USART1\"\n"
        )
        .replace('\n', "\r\n");
        let patched = apply_assignment_fix_to_text(
            &original,
            "PA6",
            "USART1_TX",
            AssignmentFix::Move("PA9"),
        )?;
        let expected = original
            .replace("pin='PA6' # uart", "pin=\"PA9\" # uart")
            .replace("tx = \"PA6\" # GPS", "tx = \"PA9\" # GPS");
        assert_eq!(patched, expected);
        Ok(())
    }

    #[test]
    fn dropping_a_row_keeps_the_comments_around_it() -> Result<(), String> {
        let original = format!(
            "{MINIMAL_BOARD}[[assignment]]\npin = \"PA9\"\nfunction = \"USART1_TX\"\n\n# spare row\n[[assignment]]\npin = \"PA5\"\nfunction = \"USART1_TX\"\n\n# gyro wiring\n[[ gyro ]]\ndriver = \"BMI270\"\nspi = \"SPI1\"\ncs = \"PA4\"\n\n[[serial]]\nport = 0\ntx = \"PA5\"\nrx = \"PA10\"\nfunction = \"USART1\"\n# end of file\n"
        );
        let patched = apply_assignment_fix_to_text(
            &original,
            "PA5",
            "USART1_TX",
            AssignmentFix::Drop { keep: "PA9" },
        )?;
        assert_eq!(patched.matches("[[assignment]]").count(), 1, "{patched}");
        for kept in [
            "# spare row",
            "# gyro wiring",
            "[[ gyro ]]",
            "# end of file",
        ] {
            assert!(patched.contains(kept), "{kept} is lost: {patched}");
        }
        assert!(
            patched.contains("tx = \"PA9\""),
            "serial follows the kept row: {patched}"
        );
        Ok(())
    }
}
