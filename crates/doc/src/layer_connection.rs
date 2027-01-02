//! How the two sides of a board connect at a via: plated holes, rivets or soldered wire.
//!
//! # Rules
//! - The method and rivet parts list live on the board, not on a machine profile.
//! - Rivet inventory may stay while plated or wire is selected; it applies again when method is rivet.
//! - Rivet method with a picked size sets new via drill and pad unless a net class overrides.
//!
//! # Dependencies
//! - crates/doc/src/machine_profile.rs (`ViaRivet`, rivet defaults)
//! - crates/doc/src/lib.rs (`Board::layer_connection`)
use crate::{
    DEFAULT_RIVET_CLEARANCE_MM, DEFAULT_RIVET_FLARE_MM, LaserSection, MAX_PROFILE_ROWS, ViaRivet,
};
use serde::{Deserialize, Serialize};

const MAX_SHORT: usize = 64;

fn bounded(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max
}

fn rivet_size(v: f64) -> bool {
    v.is_finite() && v > 0.0 && v <= 20.0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Way copper on different layers is joined at a via.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LayerConnectionMethod {
    /// Electroplated through holes, the usual fab process.
    #[default]
    Plated,
    /// Hollow rivets pressed or soldered at each via after laser drilling.
    Rivet,
    /// Wire soldered through a drilled hole; sizing follows ordinary via defaults.
    SolderedWire,
}

impl LayerConnectionMethod {
    fn is_plated(method: &Self) -> bool {
        matches!(method, Self::Plated)
    }
}

/// Rivet inventory and tuning on the design.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct LayerConnection {
    /// How vias join layers; plated when omitted on old files.
    #[serde(default, skip_serializing_if = "LayerConnectionMethod::is_plated")]
    pub method: LayerConnectionMethod,
    /// Hollow rivet sizes on hand for this design (at most 64 rows).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rivet: Vec<ViaRivet>,
    /// Name of the rivet used for new vias when `method` is rivet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_rivet: Option<String>,
    /// Hole clearance over the barrel, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rivet_clearance_mm: Option<f64>,
    /// Barrel length needed beyond the board to flare, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rivet_flare_mm: Option<f64>,
    /// Set when the user saved board connection rules; blocks laser migration on reload.
    #[serde(default, skip_serializing_if = "is_false")]
    connection_recorded: bool,
}

impl LayerConnection {
    /// True when nothing is stored beyond the default plated method.
    pub fn is_empty(&self) -> bool {
        LayerConnectionMethod::is_plated(&self.method)
            && self.rivet.is_empty()
            && self.via_rivet.is_none()
            && self.rivet_clearance_mm.is_none()
            && self.rivet_flare_mm.is_none()
            && !self.connection_recorded
    }

    /// Marks that the user chose connection rules on the board, so reload must not migrate laser rivets.
    pub fn record_user_choice(&mut self) {
        self.connection_recorded = true;
    }

    /// True before migration when rivets might still sit on a laser profile only.
    pub(crate) fn needs_laser_migration(&self) -> bool {
        self.is_empty()
    }

    /// Clears laser rivet fields after their values moved onto the board.
    pub fn strip_laser_section(laser: &mut LaserSection) {
        laser.rivet.clear();
        laser.via_rivet = None;
        laser.rivet_clearance_mm = None;
        laser.rivet_flare_mm = None;
    }

    /// Copies rivet settings off a laser section during migration.
    pub fn absorb_laser_section(&mut self, laser: &LaserSection) {
        if laser.via_rivet.is_none() && laser.rivet.is_empty() {
            return;
        }
        self.method = LayerConnectionMethod::Rivet;
        self.rivet = laser.rivet.clone();
        self.via_rivet = laser.via_rivet.clone();
        self.rivet_clearance_mm = laser.rivet_clearance_mm;
        self.rivet_flare_mm = laser.rivet_flare_mm;
    }

    /// Copies rivet settings onto a laser section for a library machine file.
    pub fn write_laser_section(&self, laser: &mut LaserSection) {
        if self.method != LayerConnectionMethod::Rivet && self.rivet.is_empty() {
            return;
        }
        laser.rivet = self.rivet.clone();
        laser.via_rivet = self.via_rivet.clone();
        laser.rivet_clearance_mm = self.rivet_clearance_mm;
        laser.rivet_flare_mm = self.rivet_flare_mm;
    }

    /// Returns whether rivet rows and picks are consistent.
    pub fn validate(&self) -> Result<(), String> {
        if self.rivet.len() > MAX_PROFILE_ROWS {
            return Err("the design carries at most 64 rivet sizes".into());
        }
        for r in &self.rivet {
            if !bounded(&r.name, MAX_SHORT)
                || !rivet_size(r.barrel_mm)
                || !rivet_size(r.length_mm)
                || r.head_mm
                    .is_some_and(|head| !rivet_size(head) || head <= r.barrel_mm)
                || r.pad_mm
                    .is_some_and(|pad| !rivet_size(pad) || pad <= r.barrel_mm)
            {
                return Err(
                    "rivet sizes need a name, a barrel and length up to 20 mm, and a head wider than the barrel"
                        .into(),
                );
            }
        }
        if let Some(name) = &self.via_rivet
            && !self.rivet.iter().any(|r| &r.name == name)
        {
            return Err(format!("no rivet size is named \"{name}\""));
        }
        let small = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && (0.0..=5.0).contains(&v));
        if !small(self.rivet_clearance_mm) || !small(self.rivet_flare_mm) {
            return Err("rivet clearance and flare length must be 0 to 5 mm".into());
        }
        if self.method == LayerConnectionMethod::Rivet
            && self.via_rivet.is_some()
            && self.rivet.is_empty()
        {
            return Err("add the rivet size before picking it".into());
        }
        Ok(())
    }

    /// Pad diameter and drill for new vias when rivets are picked.
    pub fn rivet_via_size(&self) -> Option<(f64, f64)> {
        if self.method != LayerConnectionMethod::Rivet {
            return None;
        }
        let name = self.via_rivet.as_ref()?;
        let rivet = self.rivet.iter().find(|r| &r.name == name)?;
        let drill = rivet.barrel_mm
            + self
                .rivet_clearance_mm
                .unwrap_or(DEFAULT_RIVET_CLEARANCE_MM);
        let drill = (drill * 10_000.0).round() / 10_000.0;
        let diameter = rivet.pad_mm.unwrap_or(rivet.barrel_mm * 2.0);
        Some((diameter.max(drill + 0.1), drill))
    }

    /// The rivet chosen for export and checks, if any.
    pub fn picked_rivet(&self) -> Option<(&ViaRivet, f64, f64)> {
        if self.method != LayerConnectionMethod::Rivet {
            return None;
        }
        let name = self.via_rivet.as_ref()?;
        let rivet = self.rivet.iter().find(|r| &r.name == name)?;
        let hole = rivet.barrel_mm
            + self
                .rivet_clearance_mm
                .unwrap_or(DEFAULT_RIVET_CLEARANCE_MM);
        let hole = (hole * 10_000.0).round() / 10_000.0;
        let flare = self.rivet_flare_mm.unwrap_or(DEFAULT_RIVET_FLARE_MM);
        Some((rivet, hole, flare))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rivet_method_sizes_vias_from_the_design_rules() -> Result<(), String> {
        let c = LayerConnection {
            method: LayerConnectionMethod::Rivet,
            rivet: vec![ViaRivet {
                name: "M0.9x2.5".into(),
                barrel_mm: 0.9,
                length_mm: 2.5,
                head_mm: None,
                pad_mm: Some(1.8),
            }],
            via_rivet: Some("M0.9x2.5".into()),
            ..Default::default()
        };
        c.validate()?;
        assert_eq!(c.rivet_via_size(), Some((1.8, 0.95)));
        Ok(())
    }

    #[test]
    fn rivet_method_allows_a_parts_list_before_any_pick() -> Result<(), String> {
        let c = LayerConnection {
            method: LayerConnectionMethod::Rivet,
            rivet: vec![ViaRivet {
                name: "rivet 1".into(),
                barrel_mm: 1.0,
                length_mm: 3.0,
                head_mm: None,
                pad_mm: None,
            }],
            ..Default::default()
        };
        c.validate()?;
        assert_eq!(c.rivet_via_size(), None);
        Ok(())
    }

    #[test]
    fn plated_method_keeps_rivet_inventory_until_rivets_are_picked_again() -> Result<(), String> {
        let mut c = LayerConnection::default();
        c.rivet.push(ViaRivet {
            name: "M0.9x2.5".into(),
            barrel_mm: 0.9,
            length_mm: 2.5,
            head_mm: None,
            pad_mm: None,
        });
        c.via_rivet = Some("M0.9x2.5".into());
        c.rivet_clearance_mm = Some(0.05);
        c.rivet_flare_mm = Some(0.3);
        c.validate()?;
        assert_eq!(c.rivet_via_size(), None);
        c.method = LayerConnectionMethod::Rivet;
        c.validate()?;
        assert_eq!(c.rivet_via_size(), Some((1.8, 0.95)));
        Ok(())
    }

    #[test]
    fn old_machine_rivets_move_onto_the_board_on_migration() {
        use crate::{MachineProfile, Project};
        let mut p = Project::default();
        p.machine_profiles.push(MachineProfile {
            kind: "laser_galvo".into(),
            laser: LaserSection {
                via_rivet: Some("M0.9x2.5".into()),
                rivet: vec![ViaRivet {
                    name: "M0.9x2.5".into(),
                    barrel_mm: 0.9,
                    length_mm: 2.5,
                    head_mm: None,
                    pad_mm: Some(1.8),
                }],
                ..LaserSection::default()
            },
            ..MachineProfile::default()
        });
        p.migrate_layer_connection_from_machines();
        assert_eq!(p.rivet_via_size(), Some((1.8, 0.95)));
        assert!(p.machine_profiles[0].laser.rivet.is_empty());
        assert!(p.machine_profiles[0].laser.via_rivet.is_none());
    }
}

impl crate::Project {
    /// Moves rivet settings off laser profiles saved before board rules held them.
    pub fn migrate_layer_connection_from_machines(&mut self) {
        if !self.board.layer_connection.needs_laser_migration() {
            return;
        }
        let source = self
            .machine_profiles
            .iter()
            .find(|m| m.kind == "laser_galvo" && m.laser.via_rivet.is_some())
            .or_else(|| {
                self.machine_profiles
                    .iter()
                    .find(|m| m.kind == "laser_galvo" && !m.laser.rivet.is_empty())
            });
        if let Some(m) = source {
            self.board.layer_connection.absorb_laser_section(&m.laser);
        }
        for m in &mut self.machine_profiles {
            if m.kind == "laser_galvo" {
                LayerConnection::strip_laser_section(&mut m.laser);
            }
        }
    }
}

#[cfg(test)]
mod migration_tests {
    use super::*;
    use crate::{MachineProfile, Project, WorkArea};

    fn laser_galvo_profile(laser: LaserSection) -> MachineProfile {
        MachineProfile {
            id: "test-laser".into(),
            name: "Test laser".into(),
            kind: "laser_galvo".into(),
            work_area: WorkArea {
                x: 100.0,
                y: 100.0,
                ..Default::default()
            },
            laser,
            ..MachineProfile::default()
        }
    }

    #[test]
    fn migration_prefers_the_laser_profile_that_picked_a_rivet() -> Result<(), String> {
        let rivet_only = LaserSection {
            rivet: vec![ViaRivet {
                name: "spare".into(),
                barrel_mm: 0.8,
                length_mm: 2.0,
                head_mm: None,
                pad_mm: None,
            }],
            ..LaserSection::default()
        };
        let picked = LaserSection {
            via_rivet: Some("M0.9x2.5".into()),
            rivet: vec![ViaRivet {
                name: "M0.9x2.5".into(),
                barrel_mm: 0.9,
                length_mm: 2.5,
                head_mm: None,
                pad_mm: Some(1.8),
            }],
            ..LaserSection::default()
        };
        let mut p = Project::default();
        p.machine_profiles.push(laser_galvo_profile(rivet_only));
        p.machine_profiles.push(laser_galvo_profile(picked));
        p.migrate_layer_connection_from_machines();
        p.board.layer_connection.validate()?;
        assert_eq!(
            p.board.layer_connection.via_rivet.as_deref(),
            Some("M0.9x2.5")
        );
        assert_eq!(p.rivet_via_size(), Some((1.8, 0.95)));
        Ok(())
    }

    #[test]
    fn migration_keeps_rivet_list_when_nothing_was_picked_on_main() -> Result<(), String> {
        let mut p = Project::default();
        p.machine_profiles.push(laser_galvo_profile(LaserSection {
            rivet: vec![ViaRivet {
                name: "M0.9x2.5".into(),
                barrel_mm: 0.9,
                length_mm: 2.5,
                head_mm: None,
                pad_mm: Some(1.8),
            }],
            ..LaserSection::default()
        }));
        p.migrate_layer_connection_from_machines();
        p.validate()?;
        assert_eq!(p.board.layer_connection.rivet.len(), 1);
        assert!(p.board.layer_connection.via_rivet.is_none());
        assert_eq!(p.rivet_via_size(), None);
        Ok(())
    }

    fn round_trip_project(p: &Project) -> Result<Project, String> {
        let text = serde_json::to_string(p).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    #[test]
    fn reopened_plated_board_stays_plated_after_laser_has_rivet_sizes() -> Result<(), String> {
        let laser = LaserSection {
            via_rivet: Some("M0.9x2.5".into()),
            rivet: vec![ViaRivet {
                name: "M0.9x2.5".into(),
                barrel_mm: 0.9,
                length_mm: 2.5,
                head_mm: None,
                pad_mm: Some(1.8),
            }],
            ..LaserSection::default()
        };
        let mut p = Project::default();
        p.machine_profiles.push(laser_galvo_profile(laser));
        p.board.layer_connection.method = LayerConnectionMethod::SolderedWire;
        p.board.layer_connection.record_user_choice();
        p.board.layer_connection.method = LayerConnectionMethod::Plated;
        p.board.layer_connection.record_user_choice();
        let mut reloaded = round_trip_project(&p)?;
        reloaded.migrate_layer_connection_from_machines();
        assert_eq!(
            reloaded.board.layer_connection.method,
            LayerConnectionMethod::Plated
        );
        assert_eq!(reloaded.rivet_via_size(), None);
        Ok(())
    }

    #[test]
    fn legacy_laser_only_rivets_migrate_to_board_on_load() -> Result<(), String> {
        let mut p = Project::default();
        p.machine_profiles.push(laser_galvo_profile(LaserSection {
            via_rivet: Some("M0.9x2.5".into()),
            rivet: vec![ViaRivet {
                name: "M0.9x2.5".into(),
                barrel_mm: 0.9,
                length_mm: 2.5,
                head_mm: None,
                pad_mm: Some(1.8),
            }],
            ..LaserSection::default()
        }));
        let mut reloaded = round_trip_project(&p)?;
        reloaded.migrate_layer_connection_from_machines();
        assert_eq!(
            reloaded.board.layer_connection.method,
            LayerConnectionMethod::Rivet
        );
        assert_eq!(reloaded.rivet_via_size(), Some((1.8, 0.95)));
        assert!(reloaded.machine_profiles[0].laser.rivet.is_empty());
        Ok(())
    }

    #[test]
    fn migration_copies_laser_rivets_then_strip_clears_them() {
        let laser = LaserSection {
            via_rivet: Some("M0.9x2.5".into()),
            rivet: vec![ViaRivet {
                name: "M0.9x2.5".into(),
                barrel_mm: 0.9,
                length_mm: 2.5,
                head_mm: None,
                pad_mm: Some(1.8),
            }],
            ..LaserSection::default()
        };
        let mut board = LayerConnection::default();
        board.absorb_laser_section(&laser);
        assert_eq!(board.method, LayerConnectionMethod::Rivet);
        assert_eq!(board.rivet_via_size(), Some((1.8, 0.95)));
        let mut copy = laser.clone();
        LayerConnection::strip_laser_section(&mut copy);
        assert!(copy.rivet.is_empty());
        assert!(copy.via_rivet.is_none());
    }
}
