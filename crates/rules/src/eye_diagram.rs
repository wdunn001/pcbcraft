//! Eye diagram estimate for Analyze screens.
//!
//! Context: issue #414 and #3492. Wraps the pure calculator in `pcbcraft-calc`
//! and reads channel dimensions from a routed differential pair when one exists.
//!
//! # Dependencies
//! - crates/calc/src/eye.rs
//! - crates/rules/src/diffpair_impedance.rs (`routed_channel_dims`)
//!
//! # Do not
//! - Reimplement PRBS or folding here.

pub use pcbcraft_calc::eye::{
    EyeDensity, EyeEstimateInput, EyeEstimateOutput, EyeMask, eye_estimate,
    usb_high_speed_teaching_mask,
};
use pcbcraft_calc::impedance::Rlgc;
use pcbcraft_doc::{Id, Project};

use crate::diffpair_impedance;

/// Channel dimensions taken from a routed differential pair.
#[derive(Clone, Debug, PartialEq)]
pub struct EyeDesignChannel {
    /// Id of the differential pair record.
    pub pair_id: Id,
    /// Declared name of the pair.
    pub pair_name: String,
    /// Longer routed leg length in millimetres.
    pub channel_length_mm: f64,
    /// Routed trace width on the dominant layer in millimetres.
    pub trace_width_mm: f64,
    /// Dielectric height beside that layer in millimetres.
    pub dielectric_mm: f64,
}

fn pair_has_route(project: &Project, pair: &pcbcraft_doc::DiffPair) -> bool {
    diffpair_impedance::routed_channel_dims(project, pair).is_some()
}

fn resolve_pair(
    project: &Project,
    preferred_pair_id: Option<Id>,
) -> Option<&pcbcraft_doc::DiffPair> {
    if let Some(id) = preferred_pair_id {
        let pair = project.board.diff_pairs.iter().find(|p| p.id == id)?;
        if pair_has_route(project, pair) {
            return Some(pair);
        }
    }
    project
        .board
        .diff_pairs
        .iter()
        .find(|pair| pair_has_route(project, pair))
}

/// Every declared differential pair that has routed copper, in board order.
pub fn eye_routed_pairs(project: &Project) -> Vec<EyeDesignChannel> {
    project
        .board
        .diff_pairs
        .iter()
        .filter(|pair| pair_has_route(project, pair))
        .filter_map(|pair| {
            let (length, width, height) = diffpair_impedance::routed_channel_dims(project, pair)?;
            Some(EyeDesignChannel {
                pair_id: pair.id,
                pair_name: pair.name.clone(),
                channel_length_mm: length,
                trace_width_mm: width,
                dielectric_mm: height,
            })
        })
        .collect()
}

/// Routed channel dimensions for the eye page from the stored or first routed pair.
pub fn eye_design_channel(
    project: &Project,
    preferred_pair_id: Option<Id>,
) -> Option<EyeDesignChannel> {
    let pair = resolve_pair(project, preferred_pair_id)?;
    let (length, width, height) = diffpair_impedance::routed_channel_dims(project, pair)?;
    Some(EyeDesignChannel {
        pair_id: pair.id,
        pair_name: pair.name.clone(),
        channel_length_mm: length,
        trace_width_mm: width,
        dielectric_mm: height,
    })
}

/// Default PRBS order on the eye panel.
pub const EYE_PANEL_DEFAULT_PRBS_ORDER: u8 = 7;
/// Default data rate on the eye panel, in hertz.
pub const EYE_PANEL_DEFAULT_BIT_RATE_HZ: f64 = 480.0e6;
/// Default channel length on the eye panel, in millimetres.
pub const EYE_PANEL_DEFAULT_CHANNEL_LENGTH_MM: f64 = 80.0;
/// Default trace width on the eye panel, in millimetres.
pub const EYE_PANEL_DEFAULT_TRACE_WIDTH_MM: f64 = 0.2;
/// Default dielectric height on the eye panel, in millimetres.
pub const EYE_PANEL_DEFAULT_DIELECTRIC_MM: f64 = 1.6;

/// Build estimate input from the eye panel defaults.
pub fn eye_input_from_default_panel() -> EyeEstimateInput {
    eye_input_from_controls(
        EYE_PANEL_DEFAULT_PRBS_ORDER,
        EYE_PANEL_DEFAULT_BIT_RATE_HZ,
        EYE_PANEL_DEFAULT_CHANNEL_LENGTH_MM,
        EYE_PANEL_DEFAULT_TRACE_WIDTH_MM,
        EYE_PANEL_DEFAULT_DIELECTRIC_MM,
    )
}

/// Build a bounded estimate input from the eye panel fields.
pub fn eye_input_from_controls(
    prbs_order: u8,
    bit_rate_hz: f64,
    channel_length_mm: f64,
    trace_width_mm: f64,
    dielectric_mm: f64,
) -> EyeEstimateInput {
    EyeEstimateInput {
        prbs_order,
        bit_rate_hz,
        channel_length_mm,
        trace: Rlgc {
            width: trace_width_mm,
            height: dielectric_mm,
            er: 4.5,
            df: 0.02,
            copper_weight: 1.0,
            frequency: 0.0,
        },
        v_high: 0.2,
        v_low: -0.2,
        samples_per_ui: 32,
        intervals: 48,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        eye_design_channel, eye_estimate, eye_input_from_controls, eye_input_from_default_panel,
    };
    use pcbcraft_doc::{DiffPair, Layer, Net, Project, Track};
    use pcbcraft_geom::Point;

    fn usb_pair_project(length_mm: f64, width_mm: f64) -> Project {
        let mut p = Project::default();
        p.board.thickness = 1.6;
        p.board.er = 4.5;
        p.nets.push(Net {
            id: 1,
            name: "USB_D+".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "USB_D-".into(),
            ..Default::default()
        });
        p.board.diff_pairs.push(DiffPair {
            id: 10,
            name: "USB".into(),
            net_p: 1,
            net_n: 2,
            gap: 0.4,
            length_tolerance: None,
            profile: None,
            target_impedance: Some(90.0),
            impedance_tolerance: Some(0.1),
            equal_vias: Default::default(),
            max_uncoupled_length: Default::default(),
            skew_limit_mm: Default::default(),
            skew_limit_ps: Default::default(),
        });
        for (id, net) in [(100, 1), (101, 2)] {
            p.board.tracks.push(Track {
                id,
                net,
                layer: Layer::Front,
                width: width_mm,
                start: Point::new(0.0, 0.0),
                end: Point::new(length_mm, 0.0),
                arc: None,
                preserved: Default::default(),
            });
        }
        p
    }

    #[test]
    fn routed_usb_pair_gives_its_name_and_dimensions() -> Result<(), String> {
        let p = usb_pair_project(25.0, 0.35);
        let ch = eye_design_channel(&p, None).ok_or("USB pair should resolve")?;
        assert_eq!(ch.pair_name, "USB");
        assert!((ch.channel_length_mm - 25.0).abs() < 1e-6);
        assert!((ch.trace_width_mm - 0.35).abs() < 1e-6);
        assert!((ch.dielectric_mm - 1.6).abs() < 1e-6);
        Ok(())
    }

    #[test]
    fn eye_routed_pairs_lists_only_routed_pairs_in_board_order() -> Result<(), String> {
        let mut p = usb_pair_project(20.0, 0.3);
        p.nets.push(Net {
            id: 3,
            name: "CLK_P".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 4,
            name: "CLK_N".into(),
            ..Default::default()
        });
        p.board.diff_pairs.push(DiffPair {
            id: 11,
            name: "CLK".into(),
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
        let routed = super::eye_routed_pairs(&p);
        assert_eq!(routed.len(), 1, "CLK has no copper yet");
        assert_eq!(routed[0].pair_name, "USB");

        for (id, net) in [(102, 3), (103, 4)] {
            p.board.tracks.push(Track {
                id,
                net,
                layer: Layer::Front,
                width: 0.2,
                start: Point::new(0.0, 5.0),
                end: Point::new(40.0, 5.0),
                arc: None,
                preserved: Default::default(),
            });
        }
        let both = super::eye_routed_pairs(&p);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].pair_name, "USB");
        assert_eq!(both[1].pair_name, "CLK");
        assert!((both[1].channel_length_mm - 40.0).abs() < 1e-6);
        Ok(())
    }

    #[test]
    fn stored_pair_id_wins_when_it_still_routes() -> Result<(), String> {
        let p = usb_pair_project(12.0, 0.2);
        let ch = eye_design_channel(&p, Some(10)).ok_or("pair 10 should resolve")?;
        assert_eq!(ch.channel_length_mm, 12.0);
        Ok(())
    }

    #[test]
    fn default_eye_panel_controls_are_not_always_pass_or_fail() -> Result<(), pcbcraft_calc::Error>
    {
        let pass = eye_estimate(&eye_input_from_default_panel())?;
        assert!(
            pass.passed,
            "default controls should pass: height {}",
            pass.eye_height_v
        );

        let fail_input = eye_input_from_controls(7, 10.0e9, 2000.0, 0.2, 1.6);
        let fail = eye_estimate(&fail_input)?;
        assert!(
            !fail.passed,
            "a lossy long channel should fail: height {}",
            fail.eye_height_v
        );
        Ok(())
    }
}
