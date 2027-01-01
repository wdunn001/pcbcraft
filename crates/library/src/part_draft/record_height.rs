//! Bring a saved part record's height in line with its 3D body when the body is taller.
//!
//! Context: issue #3057. Before accept stored the typical height in the record while the body
//! JSON used the datasheet maximum. Older saved parts still have that split until load.
//!
//! # Rules
//! - When body JSON carries `height_mm` and it exceeds `package_key.height_mm`, the record is
//!   raised to the body height.
//! - An empty body, unreadable body JSON, or a record that already matches leaves the record
//!   alone.
//!
//! # Dependencies
//! - crates/library/src/part_types.rs
//! - crates/library/src/part_draft/accept.rs
use super::DraftedPart;
use crate::Part;

/// Body height in millimetres from a component `body` field, when the JSON names one.
pub fn height_from_body_field(body: &str) -> Option<f64> {
    if body.is_empty() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    value
        .get("height_mm")
        .and_then(serde_json::Value::as_f64)
        .filter(|h| h.is_finite() && *h > 0.0)
}

/// Raise `part.package_key.height_mm` to the body height when the body is taller.
///
/// Returns true when the record changed.
pub fn reconcile_part_record_height(part: &mut Part, body: &str) -> bool {
    let Some(body_h) = height_from_body_field(body) else {
        return false;
    };
    if part.package_key.height_mm + 1e-9 >= body_h {
        return false;
    }
    part.package_key.height_mm = body_h;
    true
}

impl DraftedPart {
    /// Align the part record height with the 3D body after load or update.
    pub fn reconcile_record_height(&mut self) -> bool {
        reconcile_part_record_height(&mut self.part, &self.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_types::*;
    use crate::{FootprintDefinition, PackageFamily, PackageKey, SymbolDefinition};

    type Outcome = Result<(), String>;

    fn sample_part(height_mm: f64) -> Part {
        Part {
            id: 1,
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

    fn minimal_symbol() -> SymbolDefinition {
        SymbolDefinition {
            name: String::new(),
            reference: String::new(),
            value: String::new(),
            description: String::new(),
            keywords: String::new(),
            footprint: String::new(),
            set: String::new(),
            pins: vec![],
            graphics: vec![],
            extends: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        }
    }

    fn drafted(record_h: f64, body_h: f64) -> DraftedPart {
        DraftedPart {
            symbol: minimal_symbol(),
            footprint: FootprintDefinition::default(),
            part: sample_part(record_h),
            body: serde_json::json!({
                "family": "sot",
                "height_mm": body_h,
                "size_mm": [1.6, 2.9],
            })
            .to_string(),
        }
    }

    #[test]
    fn typical_record_height_becomes_body_max_when_reconciled() -> Outcome {
        let mut made = drafted(1.0, 1.45);
        assert!(made.reconcile_record_height());
        assert_eq!(made.part.package_key.height_mm, 1.45);
        Ok(())
    }

    #[test]
    fn record_unchanged_when_height_already_matches_body() -> Outcome {
        let mut made = drafted(1.45, 1.45);
        assert!(
            !made.reconcile_record_height(),
            "matching heights should not change the record"
        );
        assert_eq!(made.part.package_key.height_mm, 1.45);
        Ok(())
    }

    #[test]
    fn record_unchanged_when_no_3d_body() -> Outcome {
        let mut made = drafted(1.0, 1.45);
        made.body.clear();
        assert!(
            !made.reconcile_record_height(),
            "no body should leave the record alone"
        );
        assert_eq!(made.part.package_key.height_mm, 1.0);
        Ok(())
    }
}
