//! Eye diagram settings on the project.
//!
//! # Rules
//! - `eye.set_settings` updates the stored pair and bit rate as one undo step.
//! - At least one of `diff_pair_id` or `bit_rate_hz` must be given.
//!
//! # Dependencies
//! - crates/doc/src/eye_diagram.rs
//!
//! # Do not
//! - Run the eye estimate here.

use super::*;
use pcbcraft_doc::{EYE_DIAGRAM_MAX_BIT_RATE_HZ, EYE_DIAGRAM_MIN_BIT_RATE_HZ};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetParams {
    diff_pair_id: Option<Id>,
    bit_rate_hz: Option<f64>,
}

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "eye.set_settings",
        description: "Set which differential pair and bit rate the Eye diagram page uses; give diff_pair_id, bit_rate_hz, or both",
        input_schema: schema(
            json!({
                "diff_pair_id": id_schema(),
                "bit_rate_hz": {"type":"number","minimum":EYE_DIAGRAM_MIN_BIT_RATE_HZ,"maximum":EYE_DIAGRAM_MAX_BIT_RATE_HZ,"description":"data rate in hertz"},
            }),
            &[],
        ),
    }]
}

pub(super) fn run(
    p: &mut Project,
    _next: &mut Id,
    command: &str,
    params: &Value,
) -> Option<Result<Value, Error>> {
    Some(match command {
        "eye.set_settings" => set_settings(p, params),
        _ => return None,
    })
}

fn set_settings(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: SetParams = parse(params)?;
    if a.diff_pair_id.is_none() && a.bit_rate_hz.is_none() {
        return Err(Error::Invalid(
            "give diff_pair_id or bit_rate_hz, or both".into(),
        ));
    }
    if let Some(id) = a.diff_pair_id {
        if !p.board.diff_pairs.iter().any(|pair| pair.id == id) {
            return Err(Error::Invalid("unknown differential pair id".into()));
        }
        p.eye_diagram.diff_pair_id = Some(id);
    }
    if let Some(hz) = a.bit_rate_hz {
        if !hz.is_finite() || hz < EYE_DIAGRAM_MIN_BIT_RATE_HZ || hz > EYE_DIAGRAM_MAX_BIT_RATE_HZ {
            return Err(Error::Invalid("bit rate must be 10 to 10 000 Mb/s".into()));
        }
        p.eye_diagram.bit_rate_hz = Some(hz);
    }
    let pair_ids: Vec<Id> = p.board.diff_pairs.iter().map(|pair| pair.id).collect();
    p.eye_diagram.validate(&pair_ids).map_err(Error::Invalid)?;
    Ok(json!({
        "diff_pair_id": p.eye_diagram.diff_pair_id,
        "bit_rate_hz": p.eye_diagram.bit_rate_hz,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;
    use pcbcraft_doc::{DiffPair, Net};

    fn pair_project() -> Project {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "P".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "N".into(),
            ..Default::default()
        });
        p.board.diff_pairs.push(DiffPair {
            id: 5,
            name: "PAIR".into(),
            net_p: 1,
            net_n: 2,
            gap: 0.3,
            length_tolerance: None,
            profile: None,
            target_impedance: None,
            impedance_tolerance: None,
            equal_vias: Default::default(),
            max_uncoupled_length: Default::default(),
            skew_limit_mm: Default::default(),
            skew_limit_ps: Default::default(),
        });
        p
    }

    #[test]
    fn set_settings_stores_pair_and_rate_and_round_trips_in_json() -> Result<(), Error> {
        let mut s = Session {
            project: pair_project(),
            ..Default::default()
        };
        s.execute(
            "eye.set_settings",
            json!({"diff_pair_id": 5, "bit_rate_hz": 5.0e8}),
            None,
        )?;
        assert_eq!(s.project.eye_diagram.diff_pair_id, Some(5));
        assert_eq!(s.project.eye_diagram.bit_rate_hz, Some(5.0e8));
        let raw = serde_json::to_string(&s.project).map_err(|e| Error::Invalid(e.to_string()))?;
        let loaded: Project =
            serde_json::from_str(&raw).map_err(|e| Error::Invalid(e.to_string()))?;
        assert_eq!(loaded.eye_diagram, s.project.eye_diagram);
        Ok(())
    }

    #[test]
    fn pair_choice_persists_with_design_and_undoes_in_one_step() -> Result<(), Error> {
        let mut p = pair_project();
        p.nets.push(Net {
            id: 3,
            name: "B_P".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 4,
            name: "B_N".into(),
            ..Default::default()
        });
        p.board.diff_pairs.push(DiffPair {
            id: 6,
            name: "SECOND".into(),
            net_p: 3,
            net_n: 4,
            gap: 0.3,
            length_tolerance: None,
            profile: None,
            target_impedance: None,
            impedance_tolerance: None,
            equal_vias: Default::default(),
            max_uncoupled_length: Default::default(),
            skew_limit_mm: Default::default(),
            skew_limit_ps: Default::default(),
        });
        let mut s = Session {
            project: p,
            ..Default::default()
        };
        s.execute("eye.set_settings", json!({"diff_pair_id": 6}), None)?;
        assert_eq!(s.project.eye_diagram.diff_pair_id, Some(6));
        assert!(s.can_undo(), "pair choice should be one undo step");
        s.undo()?;
        assert_eq!(s.project.eye_diagram.diff_pair_id, None);
        Ok(())
    }

    #[test]
    fn set_settings_refuses_unknown_pair_and_empty_body() -> Result<(), Error> {
        let mut s = Session {
            project: pair_project(),
            ..Default::default()
        };
        assert!(
            s.execute("eye.set_settings", json!({}), None).is_err(),
            "empty body should be refused"
        );
        assert!(
            s.execute("eye.set_settings", json!({"diff_pair_id": 99}), None)
                .is_err(),
            "unknown pair should be refused"
        );
        Ok(())
    }
}
