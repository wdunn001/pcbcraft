//! Firmware loading connections and recovery notes for programmable parts.
//!
//! # Rules
//! - Recovery notes apply only to microcontroller kind components.
//! - At most [`MAX_PROGRAMMING_RECOVERY_NOTES`] notes; one note per component id.
//! - Loading reachability needs a connector or test point on the loading pin net, or one
//!   hop away through a two pin series resistor (not through a power or ground net).
//!
//! # Dependencies
//! - crates/doc/src/firmware_design.rs (`FirmwareContext`, `load_firmware_context`)
//! - crates/doc/src/component_kind.rs (`kind_matches`)
//! - crates/library/src/mcu_record.rs (`McuRecord`, `McuLoadingInterface`)
//!
//! # Do not
//! - Store recovery text on non-microcontroller parts.

use crate::component_kind::kind_matches;
use crate::firmware_design::{FirmwareContext, load_firmware_context};
use crate::{Id, Project};
use serde::{Deserialize, Serialize};

/// Most recovery notes on one project.
pub const MAX_PROGRAMMING_RECOVERY_NOTES: usize = 64;
/// Maximum bytes in one recovery note.
pub const MAX_PROGRAMMING_RECOVERY_NOTE: usize = 2048;

fn bounded_note(note: &str) -> Result<(), String> {
    if note.is_empty() || note.len() > MAX_PROGRAMMING_RECOVERY_NOTE {
        return Err(format!(
            "recovery note must be 1 to {MAX_PROGRAMMING_RECOVERY_NOTE} bytes"
        ));
    }
    Ok(())
}

/// Whether a component kind is treated as programmable for recovery notes.
pub fn is_programmable_kind(kind: &str) -> bool {
    kind_matches(kind, "mcu")
}

fn access_point_on_net(project: &Project, net: Id) -> bool {
    project.components.iter().any(|c| {
        (kind_matches(&c.kind, "connector")
            || kind_matches(&c.kind, "test_point")
            || c.kind == "connector_power")
            && c.pins.iter().any(|p| p.net == Some(net))
    })
}

fn series_resistor_neighbor_nets(project: &Project, net: Id) -> Vec<Id> {
    let mut neighbors = Vec::new();
    for component in &project.components {
        if !kind_matches(&component.kind, "resistor") {
            continue;
        }
        let nets: Vec<Id> = component.pins.iter().filter_map(|pin| pin.net).collect();
        if nets.len() != 2 || nets[0] == nets[1] {
            continue;
        }
        if nets[0] == net {
            neighbors.push(nets[1]);
        } else if nets[1] == net {
            neighbors.push(nets[0]);
        }
    }
    neighbors
}

fn loading_pin_net_reachable(project: &Project, net: Id) -> bool {
    if access_point_on_net(project, net) {
        return true;
    }
    for neighbor in series_resistor_neighbor_nets(project, net) {
        if Project::is_power_net_name(project.net_name(neighbor)) {
            continue;
        }
        if access_point_on_net(project, neighbor) {
            return true;
        }
    }
    false
}

fn pin_net_id(project: &Project, component_id: Id, pin_ref: &str) -> Option<Id> {
    project
        .components
        .iter()
        .find(|c| c.id == component_id)
        .and_then(|c| {
            c.pins
                .iter()
                .find(|p| p.number == pin_ref || p.name == pin_ref)
        })
        .and_then(|p| p.net)
}

fn net_label(project: &Project, net: Option<Id>) -> String {
    net.and_then(|id| {
        project
            .nets
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.name.clone())
    })
    .unwrap_or_else(|| "no net".into())
}

/// One boot or strap pin with its required level and schematic net.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootPinLine {
    /// Pin name in the MCU package table.
    pub pin: String,
    /// Level the strap must hold at reset, such as `high` or `low`.
    pub level: String,
    /// Net name on the schematic, or `no net` when the pin is open.
    pub net: String,
}

/// One loading interface with pin nets and whether the board exposes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadingInterfaceLine {
    /// Short id from the MCU record, such as `swd`.
    pub id: String,
    /// Label from the MCU record when set.
    pub label: String,
    /// Pins that belong to this interface and their nets.
    pub pins: Vec<LoadingPinLine>,
    /// True when a connector or test point reaches at least one loading pin net.
    pub reachable: bool,
}

/// One pin belonging to a loading interface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadingPinLine {
    /// Pin name in the MCU package table.
    pub pin: String,
    /// Net name on the schematic, or `no net` when the pin is open.
    pub net: String,
}

/// Recovery note stored on the project for one component.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgrammingRecoveryNote {
    /// Microcontroller that owns this recovery text.
    pub component: Id,
    /// Plain recovery steps after a failed firmware update.
    pub note: String,
}

impl ProgrammingRecoveryNote {
    fn validate(&self, project: &Project) -> Result<(), String> {
        bounded_note(&self.note)?;
        let component = project
            .components
            .iter()
            .find(|c| c.id == self.component)
            .ok_or_else(|| format!("component {} is missing", self.component))?;
        if !is_programmable_kind(&component.kind) {
            return Err(format!(
                "recovery notes apply only to microcontrollers, not {}",
                component.reference
            ));
        }
        Ok(())
    }
}

/// Boot pins, loading interfaces and recovery text for the firmware MCU.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgrammingDetail {
    /// Firmware MCU component id.
    pub component: Id,
    /// Reference designator of the firmware MCU.
    pub reference: String,
    /// Boot and strap pins that need a fixed level at reset.
    pub boot_pins: Vec<BootPinLine>,
    /// Loading interfaces from the MCU record with schematic nets.
    pub loading: Vec<LoadingInterfaceLine>,
    /// True when every required interface reaches the board edge or a test point.
    pub loading_reachable: bool,
    /// Stored recovery note for this MCU, empty when none is set.
    pub recovery_note: String,
}

/// List boot and strap pins for the firmware MCU with schematic nets.
pub fn boot_pin_lines(project: &Project, ctx: &FirmwareContext) -> Vec<BootPinLine> {
    let id = ctx.mcu_component.id;
    ctx.mcu
        .pins
        .iter()
        .filter_map(|pin| {
            let level = pin.boot_level.as_ref()?;
            Some(BootPinLine {
                pin: pin.name.clone(),
                level: level.clone(),
                net: net_label(project, pin_net_id(project, id, &pin.name)),
            })
        })
        .collect()
}

fn loading_interface_line(
    project: &Project,
    component_id: Id,
    iface: &pcbcraft_library::mcu_record::McuLoadingInterface,
) -> LoadingInterfaceLine {
    let pins: Vec<LoadingPinLine> = iface
        .pins
        .iter()
        .map(|pin| LoadingPinLine {
            pin: pin.clone(),
            net: net_label(project, pin_net_id(project, component_id, pin)),
        })
        .collect();
    let reachable = pins.iter().any(|row| {
        pin_net_id(project, component_id, &row.pin)
            .is_some_and(|net| loading_pin_net_reachable(project, net))
    });
    LoadingInterfaceLine {
        id: iface.id.clone(),
        label: iface.label.clone(),
        pins,
        reachable,
    }
}

/// List firmware loading interfaces with pin nets and reachability.
pub fn loading_interface_lines(
    project: &Project,
    ctx: &FirmwareContext,
) -> Vec<LoadingInterfaceLine> {
    let id = ctx.mcu_component.id;
    ctx.mcu
        .loading
        .iter()
        .map(|iface| loading_interface_line(project, id, iface))
        .collect()
}

/// True when any loading pin net reaches a connector or test point.
pub fn loading_connection_reachable(project: &Project, ctx: &FirmwareContext) -> bool {
    if ctx.mcu.loading.is_empty() {
        return true;
    }
    loading_interface_lines(project, ctx)
        .iter()
        .any(|iface| iface.reachable)
}

/// Build the programming panel for one component when it is the firmware MCU.
pub fn programming_detail(
    project: &Project,
    component_id: Id,
) -> Result<ProgrammingDetail, String> {
    let ctx = load_firmware_context(project)?;
    if ctx.mcu_component.id != component_id {
        return Err("programming detail is only defined for the firmware mcu".into());
    }
    if !is_programmable_kind(&ctx.mcu_component.kind) {
        return Err("the firmware mcu is not a programmable part kind".into());
    }
    let boot_pins = boot_pin_lines(project, &ctx);
    let loading = loading_interface_lines(project, &ctx);
    let loading_reachable = loading.is_empty() || loading.iter().any(|iface| iface.reachable);
    let recovery_note = project
        .programming_recovery
        .iter()
        .find(|n| n.component == component_id)
        .map(|n| n.note.clone())
        .unwrap_or_default();
    Ok(ProgrammingDetail {
        component: component_id,
        reference: ctx.mcu_component.reference.clone(),
        boot_pins,
        loading,
        loading_reachable,
        recovery_note,
    })
}

impl Project {
    /// Recovery note for a component, when set.
    pub fn programming_recovery_note(&self, component_id: Id) -> Option<&str> {
        self.programming_recovery
            .iter()
            .find(|n| n.component == component_id)
            .map(|n| n.note.as_str())
    }

    /// Set or replace the recovery note for one microcontroller.
    pub fn set_programming_recovery_note(
        &mut self,
        component_id: Id,
        note: &str,
    ) -> Result<(), String> {
        bounded_note(note)?;
        let component = self
            .components
            .iter()
            .find(|c| c.id == component_id)
            .ok_or_else(|| format!("component {component_id} is missing"))?;
        if !is_programmable_kind(&component.kind) {
            return Err(format!(
                "recovery notes apply only to microcontrollers, not {}",
                component.reference
            ));
        }
        if let Some(row) = self
            .programming_recovery
            .iter_mut()
            .find(|n| n.component == component_id)
        {
            row.note = note.to_owned();
        } else {
            if self.programming_recovery.len() >= MAX_PROGRAMMING_RECOVERY_NOTES {
                return Err(format!(
                    "the design holds at most {MAX_PROGRAMMING_RECOVERY_NOTES} recovery notes"
                ));
            }
            self.programming_recovery.push(ProgrammingRecoveryNote {
                component: component_id,
                note: note.to_owned(),
            });
        }
        Ok(())
    }

    /// Clear the recovery note on one component.
    pub fn clear_programming_recovery_note(&mut self, component_id: Id) -> Result<(), String> {
        let before = self.programming_recovery.len();
        self.programming_recovery
            .retain(|n| n.component != component_id);
        if self.programming_recovery.len() == before {
            return Err(format!("no recovery note on component {component_id}"));
        }
        Ok(())
    }

    /// Check recovery notes for bounds, duplicates and microcontroller targets.
    pub fn validate_programming_recovery(&self) -> Result<(), String> {
        if self.programming_recovery.len() > MAX_PROGRAMMING_RECOVERY_NOTES {
            return Err(format!(
                "the design holds at most {MAX_PROGRAMMING_RECOVERY_NOTES} recovery notes"
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for note in &self.programming_recovery {
            if !seen.insert(note.component) {
                return Err("each component may have only one recovery note".into());
            }
            note.validate(self)?;
        }
        Ok(())
    }

    /// Drop recovery notes on parts that are gone or not microcontrollers.
    pub fn prune_programming_recovery(&mut self) {
        if self.programming_recovery.is_empty() {
            return;
        }
        let notes = std::mem::take(&mut self.programming_recovery);
        self.programming_recovery = notes
            .into_iter()
            .filter(|n| {
                self.components
                    .iter()
                    .find(|c| c.id == n.component)
                    .is_some_and(|c| is_programmable_kind(&c.kind))
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Component, EmbeddedFile, Net, Pin};
    use pcbcraft_geom::Point;

    fn firmware_fixture() -> Result<Project, String> {
        let design_text = include_str!("../../library/tests/fixtures/firmware-design.toml");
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
            pins: vec![
                Pin {
                    number: "PB2".into(),
                    name: "BOOT1".into(),
                    offset: Point::default(),
                    net: Some(10),
                    electrical_type: "input".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "PA13".into(),
                    name: "PA13".into(),
                    offset: Point::default(),
                    net: Some(11),
                    electrical_type: "bidirectional".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "PA14".into(),
                    name: "PA14".into(),
                    offset: Point::default(),
                    net: Some(11),
                    electrical_type: "bidirectional".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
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
        project.nets.push(Net {
            id: 10,
            name: "+3V3".into(),
            ..Net::default()
        });
        project.nets.push(Net {
            id: 11,
            name: "SWD".into(),
            ..Net::default()
        });
        Ok(project)
    }

    #[test]
    fn boot_pins_and_loading_pins_are_listed_per_part() -> Result<(), String> {
        let project = firmware_fixture()?;
        let detail = programming_detail(&project, 1)?;
        assert!(
            detail
                .boot_pins
                .iter()
                .any(|row| row.pin == "PB2" && row.level == "low"),
            "boot pins: {:?}",
            detail.boot_pins
        );
        assert_eq!(detail.loading.len(), 2, "loading interfaces");
        assert!(
            detail
                .loading
                .iter()
                .any(|iface| iface.id == "swd" && iface.pins.len() == 2),
            "loading: {:?}",
            detail.loading
        );
        Ok(())
    }

    fn swd_loading_fixture() -> Result<Project, String> {
        let mut project = firmware_fixture()?;
        for pin in &mut project.components[0].pins {
            if pin.number == "PA13" {
                pin.net = Some(20);
            } else if pin.number == "PA14" {
                pin.net = Some(21);
            }
        }
        project.nets.push(Net {
            id: 20,
            name: "SWDIO_MCU".into(),
            ..Net::default()
        });
        project.nets.push(Net {
            id: 21,
            name: "SWCLK_MCU".into(),
            ..Net::default()
        });
        Ok(project)
    }

    #[test]
    fn loading_pin_reaches_header_through_series_resistor() -> Result<(), String> {
        let mut project = swd_loading_fixture()?;
        project.components.push(Component {
            id: 2,
            reference: "R1".into(),
            value: "33".into(),
            kind: "resistor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: Point::default(),
                    net: Some(20),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: Point::default(),
                    net: Some(22),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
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
        project.nets.push(Net {
            id: 22,
            name: "SWD_HDR".into(),
            ..Net::default()
        });
        project.components.push(Component {
            id: 3,
            reference: "J1".into(),
            value: "HDR".into(),
            kind: "connector".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point::default(),
                net: Some(22),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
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
        let detail = programming_detail(&project, 1)?;
        let swd = detail
            .loading
            .iter()
            .find(|iface| iface.id == "swd")
            .ok_or("expected swd loading interface")?;
        assert!(swd.reachable, "SWD should reach the header through R1");
        assert!(detail.loading_reachable);
        Ok(())
    }

    #[test]
    fn resistor_to_power_or_ground_does_not_link_unrelated_connectors() -> Result<(), String> {
        let mut project = swd_loading_fixture()?;
        project.components.push(Component {
            id: 2,
            reference: "R1".into(),
            value: "10k".into(),
            kind: "resistor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: Point::default(),
                    net: Some(20),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: Point::default(),
                    net: Some(30),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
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
        project.nets.push(Net {
            id: 30,
            name: "GND".into(),
            ..Net::default()
        });
        project.components.push(Component {
            id: 3,
            reference: "J2".into(),
            value: "HDR".into(),
            kind: "connector".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point::default(),
                net: Some(30),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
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
        let detail = programming_detail(&project, 1)?;
        assert!(
            !detail.loading_reachable,
            "a resistor to ground must not count a connector on that ground net"
        );
        Ok(())
    }

    #[test]
    fn resistor_pull_up_to_3v3_does_not_link_connector_on_rail() -> Result<(), String> {
        let mut project = swd_loading_fixture()?;
        project.components.push(Component {
            id: 2,
            reference: "R1".into(),
            value: "10k".into(),
            kind: "resistor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: Point::default(),
                    net: Some(20),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: Point::default(),
                    net: Some(30),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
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
        project.nets.push(Net {
            id: 30,
            name: "3V3".into(),
            ..Net::default()
        });
        project.components.push(Component {
            id: 3,
            reference: "J2".into(),
            value: "HDR".into(),
            kind: "connector".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point::default(),
                net: Some(30),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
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
        let detail = programming_detail(&project, 1)?;
        assert!(
            !detail.loading_reachable,
            "a pull-up to 3V3 must not count a connector on that rail"
        );
        Ok(())
    }

    #[test]
    fn a_recovery_note_survives_save_and_reopen() -> Result<(), String> {
        let mut project = firmware_fixture()?;
        project.set_programming_recovery_note(
            1,
            "Hold BOOT0 low and reset while plugging the USB header.",
        )?;
        project.validate()?;
        let json = serde_json::to_string(&project).map_err(|e| e.to_string())?;
        let loaded: Project = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        loaded.validate()?;
        assert_eq!(
            loaded.programming_recovery_note(1),
            Some("Hold BOOT0 low and reset while plugging the USB header.")
        );
        Ok(())
    }
}
