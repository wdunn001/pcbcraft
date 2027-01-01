//! Assumed values and choices recorded on a design with their source.
//!
//! # Rules
//! - At most [`MAX_ASSUMPTIONS`] records; one record per object and field pair.
//! - Verified state is computed: a record is verified only while the live field
//!   value equals `verified_value`.
//! - Stale records drop when their object id or library name is gone.
//! - Engine verify and remove refuse the agent actor; other session actors are accepted.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`Project`, `Component`)
//! - crates/library/src/pin_pad_map.rs (`PinPadMap`)
//!
//! # Do not
//! - Let the agent actor verify or remove assumptions in the engine.

use crate::{Component, Id, Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Most assumption records allowed on one project.
pub const MAX_ASSUMPTIONS: usize = 2048;
/// Maximum bytes in the recorded value text.
pub const MAX_ASSUMPTION_VALUE: usize = 256;
/// Maximum bytes in a stored field snapshot from verify (pin maps may be longer).
pub const MAX_ASSUMPTION_VERIFIED_VALUE: usize = 4096;
/// Maximum bytes in source text or a verify note.
pub const MAX_ASSUMPTION_SOURCE: usize = 512;
/// Maximum bytes in a verify note (same bound as source).
pub const MAX_ASSUMPTION_NOTE: usize = 512;

fn bounded(label: &str, value: &str, max: usize) -> Result<(), String> {
    if value.is_empty() || value.len() > max {
        return Err(format!("{label} must be 1 to {max} bytes"));
    }
    Ok(())
}

fn bounded_optional(label: &str, value: &str, max: usize) -> Result<(), String> {
    if value.len() > max {
        return Err(format!("{label} must be at most {max} bytes"));
    }
    Ok(())
}

/// What the assumption is about.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AssumptionObject {
    /// A placed schematic component.
    Component {
        /// Stable component id on the design.
        id: Id,
    },
    /// A symbol definition in the project library.
    Symbol {
        /// Library symbol name.
        name: String,
    },
    /// A footprint definition in the project library.
    Footprint {
        /// Library footprint name.
        name: String,
    },
}

/// Which field the assumption covers.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AssumptionField {
    /// Component value text.
    Value,
    /// Assigned library footprint on a component.
    Footprint,
    /// Symbol or footprint pin map text.
    PinMap,
    /// Part identity (component part id or symbol name).
    Part,
    /// A named component field key.
    Named {
        /// Field key on the component.
        key: String,
    },
}

/// Who recorded the assumption.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssumptionAuthor {
    /// Recorded when assumption.add runs under any session actor except the agent.
    Person,
    /// Recorded from the agent actor on add.
    Assistant,
}

/// One stored assumption.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AssumptionRecord {
    /// What the assumption applies to.
    pub object: AssumptionObject,
    /// Which field on that object is assumed.
    pub field: AssumptionField,
    /// Value that was assumed when the record was written.
    pub value: String,
    /// Who wrote the assumption record.
    pub author: AssumptionAuthor,
    /// Citation or note naming where the assumption came from.
    pub source: String,
    /// Optional document page in the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// Optional note from a successful verify command, when set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub verify_note: String,
    /// Field value snapshot from the last successful verify.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_value: Option<String>,
}

/// Computed state returned by list commands.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssumptionState {
    /// Live field value differs from the verified snapshot or verify never ran.
    Unverified,
    /// Live field value matches `verified_value`.
    Verified,
}

impl AssumptionRecord {
    /// Checks one record against size and reference rules.
    pub fn validate(&self, project: &Project) -> Result<(), String> {
        bounded("assumption value", &self.value, MAX_ASSUMPTION_VALUE)?;
        bounded_optional("assumption source", &self.source, MAX_ASSUMPTION_SOURCE)?;
        bounded_optional(
            "assumption verify note",
            &self.verify_note,
            MAX_ASSUMPTION_NOTE,
        )?;
        if let Some(page) = self.page
            && page == 0
        {
            return Err("assumption page must be positive when set".into());
        }
        if let Some(v) = &self.verified_value {
            bounded("verified value", v, MAX_ASSUMPTION_VERIFIED_VALUE)?;
        }
        validate_object_field(project, &self.object, &self.field)?;
        Ok(())
    }

    /// State from the live field value and stored verification snapshot.
    pub fn state(&self, project: &Project) -> AssumptionState {
        let Some(verified) = &self.verified_value else {
            return AssumptionState::Unverified;
        };
        match field_value(project, &self.object, &self.field) {
            Some(current) if current == *verified => AssumptionState::Verified,
            _ => AssumptionState::Unverified,
        }
    }

    /// Stable pair used to enforce one record per object and field.
    pub(crate) fn key(&self) -> (AssumptionObject, AssumptionField) {
        (self.object.clone(), self.field.clone())
    }
}

impl Project {
    /// Validates every assumption record on the project.
    pub fn validate_assumptions(&self) -> Result<(), String> {
        if self.assumptions.len() > MAX_ASSUMPTIONS {
            return Err(format!(
                "the design holds at most {MAX_ASSUMPTIONS} assumption records"
            ));
        }
        let mut seen = BTreeSet::new();
        for record in &self.assumptions {
            if !seen.insert(record.key()) {
                return Err("each object and field pair may have only one assumption".into());
            }
            record.validate(self)?;
        }
        Ok(())
    }

    /// Drops records whose component or library name no longer exists.
    pub fn prune_assumptions(&mut self) {
        if self.assumptions.is_empty() {
            return;
        }
        let assumptions = std::mem::take(&mut self.assumptions);
        self.assumptions = assumptions
            .into_iter()
            .filter(|r| object_exists(self, &r.object))
            .collect();
    }

    /// Clears private source text before a publication bundle is shared.
    pub fn strip_assumption_sources(&mut self) -> usize {
        let mut stripped = 0;
        for record in &mut self.assumptions {
            if !record.source.is_empty() {
                record.source.clear();
                stripped += 1;
            }
        }
        stripped
    }
}

fn object_exists(project: &Project, object: &AssumptionObject) -> bool {
    match object {
        AssumptionObject::Component { id } => project.component(*id).is_some(),
        AssumptionObject::Symbol { name } => {
            project.library.symbols.iter().any(|s| s.name == *name)
        }
        AssumptionObject::Footprint { name } => {
            project.library.footprints.iter().any(|f| f.name == *name)
        }
    }
}

/// Allowed field for each object kind.
pub fn validate_object_field(
    project: &Project,
    object: &AssumptionObject,
    field: &AssumptionField,
) -> Result<(), String> {
    let ok = match (object, field) {
        (AssumptionObject::Component { id }, AssumptionField::Value)
        | (AssumptionObject::Component { id }, AssumptionField::Footprint)
        | (AssumptionObject::Component { id }, AssumptionField::Part) => {
            project.component(*id).is_some()
        }
        (AssumptionObject::Component { id }, AssumptionField::Named { key }) => {
            project.component(*id).is_some() && !key.trim().is_empty() && key.len() <= 64
        }
        (AssumptionObject::Symbol { name }, AssumptionField::PinMap)
        | (AssumptionObject::Symbol { name }, AssumptionField::Part) => {
            project.library.symbols.iter().any(|s| s.name == *name)
        }
        (AssumptionObject::Footprint { name }, AssumptionField::PinMap) => {
            project.library.footprints.iter().any(|f| f.name == *name)
        }
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err("that field is not allowed for this assumption object".into())
    }
}

/// Live text of the field the record names, when it exists.
pub fn field_value(
    project: &Project,
    object: &AssumptionObject,
    field: &AssumptionField,
) -> Option<String> {
    match (object, field) {
        (AssumptionObject::Component { id }, AssumptionField::Value) => {
            project.component(*id).map(|c| c.value.clone())
        }
        (AssumptionObject::Component { id }, AssumptionField::Footprint) => {
            project.component(*id).and_then(|c| {
                c.library_footprint
                    .as_ref()
                    .map(|f| f.definition.name.clone())
            })
        }
        (AssumptionObject::Component { id }, AssumptionField::Part) => project
            .component(*id)
            .and_then(|c| c.part.map(|p| p.to_string())),
        (AssumptionObject::Component { id }, AssumptionField::Named { key }) => project
            .component(*id)
            .and_then(|c| component_field_value(c, key)),
        (AssumptionObject::Symbol { name }, AssumptionField::PinMap) => pin_map_text(project, name),
        (AssumptionObject::Symbol { name }, AssumptionField::Part) => Some(name.clone()),
        (AssumptionObject::Footprint { name }, AssumptionField::PinMap) => {
            footprint_pin_map_text(project, name)
        }
        _ => None,
    }
}

fn component_field_value(component: &Component, key: &str) -> Option<String> {
    component
        .fields
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.value.clone())
}

fn pin_map_text(project: &Project, symbol: &str) -> Option<String> {
    let map = project.library.part_pin_maps.get(symbol)?;
    serde_json::to_string(map).ok()
}

fn footprint_pin_map_text(project: &Project, footprint: &str) -> Option<String> {
    let fp = project
        .library
        .footprints
        .iter()
        .find(|f| f.name == footprint)?;
    let rows: Vec<String> = fp
        .pads
        .iter()
        .map(|p| format!("{}:{}", p.number.trim(), p.number.trim()))
        .collect();
    if rows.is_empty() {
        None
    } else {
        Some(rows.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripped_source_and_missing_field_value_still_validate() -> Result<(), String> {
        let mut project = Project::default();
        project.components.push(Component {
            id: 1,
            reference: "R1".into(),
            value: "10k".into(),
            ..Component::default()
        });
        let mut record = AssumptionRecord {
            object: AssumptionObject::Component { id: 1 },
            field: AssumptionField::Value,
            value: "10k".into(),
            author: AssumptionAuthor::Person,
            source: "datasheet".into(),
            page: None,
            verify_note: String::new(),
            verified_value: Some("10k".into()),
        };
        record.validate(&project)?;
        record.source.clear();
        record.validate(&project)?;
        project.components[0].value.clear();
        record.validate(&project)?;
        project.validate_assumptions()?;
        Ok(())
    }

    #[test]
    fn changing_the_field_unverifies_by_state() -> Result<(), String> {
        let mut project = Project::default();
        project.components.push(Component {
            id: 1,
            reference: "U1".into(),
            value: "orig".into(),
            ..Component::default()
        });
        let record = AssumptionRecord {
            object: AssumptionObject::Component { id: 1 },
            field: AssumptionField::Value,
            value: "orig".into(),
            author: AssumptionAuthor::Person,
            source: "datasheet p3".into(),
            page: Some(3),
            verify_note: "checked".into(),
            verified_value: Some("orig".into()),
        };
        assert_eq!(record.state(&project), AssumptionState::Verified);
        project.components[0].value = "new".into();
        assert_eq!(record.state(&project), AssumptionState::Unverified);
        Ok(())
    }
}
