//! What the Properties panel reads out for a signal-integrity finding: the same
//! estimate, model and target that the check judged the copper by.
//!
//! Context: issue #408. A panel that worked the number out its own way could
//! call a failing track "within band".
//!
//! # Rules
//! - Models and band tests come from the checks; none are repeated here.
//! - A differential pair reads its differential impedance.
//!
//! # Dependencies
//! - crates/rules/src/impedance_target.rs
//! - crates/rules/src/diffpair_impedance.rs
//! - crates/geom/src/impedance.rs (uncertainty and validity of each model)
//!
//! # Do not
//! - Report a target the matching check does not use.

use super::impedance_target::{
    Geometry, outside_band, pair_for_net, segment_impedance, stack_sample,
};
use pcbcraft_doc::{Id, Project};
use pcbcraft_geom::impedance as imp;

/// One impedance estimate with what it was judged against.
#[derive(Clone, Debug, PartialEq)]
pub struct ImpedanceReading {
    /// Computed impedance, differential for a pair.
    pub ohms: f64,
    /// Track width the estimate used, in millimetres.
    pub width: f64,
    /// Name of the closed-form model, as findings print it.
    pub method: &'static str,
    /// Stated uncertainty of that model, in percent.
    pub uncertainty_pct: f64,
    /// Target in ohms and tolerance in percent, when one is recorded.
    pub target: Option<(f64, f64)>,
    /// Why the model is outside its stated range, when it is.
    pub validity: Option<String>,
}

impl ImpedanceReading {
    /// Whether the estimate misses the target band; `None` without a target.
    pub fn outside(&self) -> Option<bool> {
        self.target
            .map(|(target, tolerance)| outside_band(self.ohms, target, tolerance))
    }
}

/// The reading for one track, as the `impedance_target` check computes it.
///
/// Both legs of a pair read the pair's differential impedance against the
/// positive net's target, which is the one the check judges. Returns `None`
/// when the track is unknown or the stackup gives no model for its layer.
pub fn impedance_reading(project: &Project, track_id: Id) -> Option<ImpedanceReading> {
    let mut track = project
        .board
        .tracks
        .iter()
        .find(|t| t.id == track_id)?
        .clone();
    let pair = pair_for_net(project, track.net);
    let own = project.impedance_target_for_net(track.net);
    if let Some(pair) = pair {
        track.net = pair.net_p;
    }
    let sample = stack_sample(project, track.layer)?;
    let (ohms, sample) = segment_impedance(project, &track, pair, &sample)?;
    let (method, uncertainty_pct) = match sample.geometry {
        Geometry::Microstrip { method, .. } => (method, imp::MICROSTRIP_UNCERTAINTY_PCT),
        Geometry::Stripline { method, .. } => (method, imp::STRIPLINE_UNCERTAINTY_PCT),
        Geometry::Coupled { method, .. } => (method, imp::COUPLED_MICROSTRIP_UNCERTAINTY_PCT),
    };
    let validity = match sample.geometry {
        Geometry::Microstrip { .. } => imp::validity(track.width, sample.height),
        _ => None,
    };
    Some(ImpedanceReading {
        ohms,
        width: track.width,
        method,
        uncertainty_pct,
        target: project.impedance_target_for_net(track.net).or(own),
        validity,
    })
}

/// The reading for a pair's net, as the `diffpair_impedance` check computes it.
///
/// Returns `None` when the net is in no pair with a target, or nothing is routed.
pub fn diffpair_impedance_reading(project: &Project, net: Id) -> Option<ImpedanceReading> {
    let pair = pair_for_net(project, net)?;
    let target = pair.target_impedance?;
    let (width, ohms) = super::diffpair_impedance::estimate(project, pair)?;
    Some(ImpedanceReading {
        ohms,
        width,
        method: "edge-coupled microstrip differential",
        uncertainty_pct: imp::COUPLED_MICROSTRIP_UNCERTAINTY_PCT,
        target: Some((target, pair.impedance_tolerance.unwrap_or(0.0) * 100.0)),
        validity: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::impedance_target::impedance_target_findings;
    use pcbcraft_doc::{Layer, LayerRecord, Net, Track};
    use pcbcraft_geom::Point;

    /// An inner signal layer between two planes, so the check uses stripline.
    fn inner_track() -> Result<Project, String> {
        let row = |name: &str, kind: &str, thickness: f64, role: Option<&str>| LayerRecord {
            name: name.into(),
            kind: kind.into(),
            thickness,
            copper_role: role.map(Into::into),
            dk: (kind != "copper").then_some(4.5),
            ..Default::default()
        };
        let mut p = Project::default();
        p.board.layer_records = vec![
            row("F.Cu", "copper", 0.035, Some("plane")),
            row("Prepreg1", "prepreg", 0.2, None),
            row("In1.Cu", "copper", 0.035, Some("signal")),
            row("Core", "core", 0.3, None),
            row("B.Cu", "copper", 0.035, Some("plane")),
        ];
        p.nets.push(Net {
            id: 1,
            name: "SIG".into(),
            impedance_target: Some(50.0),
            impedance_tolerance_pct: Some(10.0),
            ..Default::default()
        });
        p.board.tracks.push(Track {
            id: 10,
            net: 1,
            start: Point::new(10.0, 10.0),
            end: Point::new(40.0, 10.0),
            width: 0.6,
            layer: Layer::from_index(1)?,
            arc: None,
            preserved: Default::default(),
        });
        Ok(p)
    }

    #[test]
    fn an_inner_layer_reads_what_the_finding_says() -> Result<(), String> {
        let p = inner_track()?;
        let finding = impedance_target_findings(&p)
            .into_iter()
            .next()
            .ok_or("a wide inner track misses 50 ohm")?;
        let reading = impedance_reading(&p, 10).ok_or("reading")?;
        assert_eq!(reading.method, "symmetric stripline");
        assert_eq!(reading.outside(), Some(true));
        let said = format!("is {:.2} ohm on", reading.ohms);
        assert!(
            finding.message.contains(&said),
            "{said}: {}",
            finding.message
        );
        Ok(())
    }
}
