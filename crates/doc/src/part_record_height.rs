//! Raise project-library part heights from linked component body fields.
//!
//! Context: issue #3057. Parts placed before accept kept a typical height in the
//! saved record while the component `body` field carried the datasheet maximum.
//!
//! # Rules
//! - Each placed component with a `part` link and a `body` field may raise that
//!   record's `package_key.height_mm` when the body JSON is taller.
//!
//! # Dependencies
//! - crates/library/src/part_draft/record_height.rs
//!
//! Contract: `crates/io/src/generate.rs` (`migrate_loaded_project`) and
//! `crates/engine/src/part.rs` (`part.set`) call `Project` below.

use crate::{Id, Project};
use pcbcraft_library::part_draft::reconcile_part_record_height;

impl Project {
    /// Align library part heights with taller 3D bodies stored on components.
    pub fn reconcile_library_part_heights_from_component_bodies(&mut self) {
        let links: Vec<(Id, String)> = self
            .components
            .iter()
            .filter_map(|c| {
                let part_id = c.part?;
                let body = c.field("body")?.to_owned();
                Some((part_id, body))
            })
            .collect();
        for (part_id, body) in links {
            if let Some(part) = self.library.parts.iter_mut().find(|p| p.id == part_id) {
                reconcile_part_record_height(part, &body);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Component, ComponentField};
    use pcbcraft_geom::Point;
    use pcbcraft_library::{
        FootprintSource, MpnSource, PackageFamily, PackageKey, Part, Verification,
    };

    type Outcome = Result<(), String>;

    fn sample_part(id: Id, height_mm: f64) -> Part {
        Part {
            id,
            manufacturer: "M".into(),
            mpn: "P".into(),
            base_mpn: String::new(),
            orderables: Vec::new(),
            family: None,
            category: String::new(),
            lifecycle: String::new(),
            msl: None,
            datasheet: None,
            symbol: "S".into(),
            footprint: "F".into(),
            package_key: PackageKey {
                family: PackageFamily::Sot,
                pin_count: 5,
                pitch_mm: 0.95,
                body_length_mm: 2.9,
                body_width_mm: 1.6,
                lead_span_mm: 1.6,
                exposed_pad_mm: 0.0,
                height_mm,
                courtyard_half_x: None,
                courtyard_half_y: None,
            },
            footprint_source: FootprintSource::Generated,
            model3d: None,
            pins: vec![],
            limits: Default::default(),
            requirements: vec![],
            layout_notes: vec![],
            circuit: None,
            verification: Verification::default(),
            mpn_source: MpnSource::Distributor,
            attribution: vec![],
            import_warnings: vec![],
        }
    }

    fn linked_component(part_id: Id, body_h: f64) -> Component {
        Component {
            id: 2,
            reference: "U1".into(),
            value: String::new(),
            kind: "ic".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            part: Some(part_id),
            fields: vec![ComponentField {
                key: "body".into(),
                value: serde_json::json!({
                    "family": "sot",
                    "height_mm": body_h,
                    "size_mm": [1.6, 2.9],
                })
                .to_string(),
            }],
            include_in_bom: true,
            include_in_placement: true,
            sourcing: Default::default(),
            compliance: Default::default(),
            sheet: 0,
            instance: None,
            prototype: None,
        }
    }

    #[test]
    fn typical_part_height_is_raised_from_a_linked_component_body() -> Outcome {
        let mut project = Project::default();
        project.library.parts.push(sample_part(1, 1.0));
        project.components.push(linked_component(1, 1.45));
        project.reconcile_library_part_heights_from_component_bodies();
        assert_eq!(project.library.parts[0].package_key.height_mm, 1.45);
        Ok(())
    }

    #[test]
    fn matching_part_height_stays_when_component_body_agrees() -> Outcome {
        let mut project = Project::default();
        project.library.parts.push(sample_part(1, 1.45));
        project.components.push(linked_component(1, 1.45));
        project.reconcile_library_part_heights_from_component_bodies();
        assert_eq!(project.library.parts[0].package_key.height_mm, 1.45);
        Ok(())
    }

    #[test]
    fn part_record_is_unchanged_when_the_component_has_no_body_field() -> Outcome {
        let mut project = Project::default();
        project.library.parts.push(sample_part(1, 1.0));
        let mut component = linked_component(1, 1.45);
        component.fields.clear();
        project.components.push(component);
        project.reconcile_library_part_heights_from_component_bodies();
        assert_eq!(project.library.parts[0].package_key.height_mm, 1.0);
        Ok(())
    }
}
