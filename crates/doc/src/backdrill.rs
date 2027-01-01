//! Back-drill: a larger drill pass removing unused via barrel copper past the last signal layer.
//! Vias and net classes may carry a `BackDrill`; drilled layers, stub and conducting layers are derived.
//!
//! # Rules
//! - `from` names the entry face. Copper is removed on span layers strictly before the must-not-cut layer.
//! - Stub length is the stackup distance from the must-not-cut layer to the nearest drilled layer in mm.
//! - Zero-diameter via holes cannot be back-drilled. Class defaults apply only when valid for the via span.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (Via)
//! - crates/doc/src/lib.rs (Layer)
//! - crates/doc/src/lib.rs (NetClass)
//! - crates/doc/src/lib.rs (Project::via_span)
//! - crates/doc/src/lib.rs for Project::board.layer_records
//!
//! # Do not
//! - Store the stub or drilled layers.
//! - Treat back-drilled layers as conducting; connectivity reads `Project::via_conducting_layers`.
//! - Export via lands from the full span; fabrication copper reads `Project::via_conducting_layers`.

use crate::{Id, Layer, Point, Project, Via};
use serde::{Deserialize, Serialize};

/// Largest back-drill diameter or stub the model accepts, in millimetres.
pub const BACKDRILL_MAX_MM: f64 = 20.0;

/// The face a back-drill enters from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackDrillFrom {
    /// Drilled from the top face downwards.
    Top,
    /// Drilled from the bottom face upwards.
    Bottom,
}

impl BackDrillFrom {
    /// The word used in files, commands and the drill attribute text.
    pub fn label(self) -> &'static str {
        match self {
            BackDrillFrom::Top => "top",
            BackDrillFrom::Bottom => "bottom",
        }
    }
}

/// A back-drill setting for one via or one net class.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackDrill {
    /// Face the drill enters from.
    pub from: BackDrillFrom,
    /// Copper layer the drill must not cut.
    pub must_not_cut: Layer,
    /// Longest stub allowed to remain, in millimetres.
    pub max_stub: f64,
    /// Back-drill diameter in millimetres; larger than the via drill.
    pub diameter: f64,
}

impl BackDrill {
    /// Check the two sizes alone, without a via.
    ///
    /// # Rules
    /// - Diameter above 0, stub from 0, both finite and at most `BACKDRILL_MAX_MM`.
    pub fn validate_sizes(&self) -> Result<(), String> {
        let spec = self;
        if !spec.diameter.is_finite() || spec.diameter <= 0.0 || spec.diameter > BACKDRILL_MAX_MM {
            return Err(format!(
                "back-drill diameter must be above 0 and at most {BACKDRILL_MAX_MM} mm"
            ));
        }
        if !spec.max_stub.is_finite() || spec.max_stub < 0.0 || spec.max_stub > BACKDRILL_MAX_MM {
            return Err(format!(
                "maximum stub must be between 0 and {BACKDRILL_MAX_MM} mm"
            ));
        }
        Ok(())
    }
}

impl Project {
    /// The back-drill that applies to a via: its own, else its net class
    /// default when that default is valid for this via's span.
    pub fn effective_backdrill(&self, via: &Via) -> Option<BackDrill> {
        if via.backdrill.is_some() {
            return via.backdrill;
        }
        let class = self
            .net_classes
            .iter()
            .find(|c| c.nets.contains(&via.net))?;
        let spec = class.backdrill?;
        self.validate_backdrill(via, &spec).ok().map(|()| spec)
    }

    /// Check a back-drill against a via: the must-not-cut layer lies inside
    /// the via's span and has at least one span layer between it and the
    /// entry face, the via has a hole, and the diameter exceeds the hole.
    pub fn validate_backdrill(&self, via: &Via, spec: &BackDrill) -> Result<(), String> {
        spec.validate_sizes()?;
        if via.drill <= 0.0 {
            return Err("a via without a drilled hole cannot be back-drilled".into());
        }
        if spec.diameter <= via.drill {
            return Err("the back-drill must be larger than the via drill".into());
        }
        let (upper, lower) = self.via_span(via);
        let m = spec.must_not_cut.index();
        if m < upper.index() || m > lower.index() {
            return Err("the must-not-cut layer is outside the via span".into());
        }
        let ok = match spec.from {
            BackDrillFrom::Top => m > upper.index(),
            BackDrillFrom::Bottom => m < lower.index(),
        };
        if !ok {
            return Err(
                "the must-not-cut layer must lie below the start layer, so the drill removes at least one layer"
                    .into(),
            );
        }
        Ok(())
    }

    /// Span layers a back-drill removes, top to bottom; empty when the spec
    /// does not fit the via.
    pub fn backdrilled_layers(&self, via: &Via, spec: &BackDrill) -> Vec<Layer> {
        if self.validate_backdrill(via, spec).is_err() {
            return vec![];
        }
        let m = spec.must_not_cut.index();
        self.via_span_layers(via)
            .into_iter()
            .filter(|l| match spec.from {
                BackDrillFrom::Top => l.index() < m,
                BackDrillFrom::Bottom => l.index() > m,
            })
            .collect()
    }

    /// Radius of the back-drill hole on `layer` when that layer is drilled out.
    pub fn via_backdrill_hole_radius_on_layer(&self, via: &Via, layer: Layer) -> Option<f64> {
        let spec = self.effective_backdrill(via)?;
        if !self.backdrilled_layers(via, &spec).contains(&layer) {
            return None;
        }
        Some(spec.diameter / 2.0)
    }

    /// Clearance a zone pour must leave around a via's back-drill hole on a drilled layer.
    ///
    /// # Rules
    /// - Pour on the via's own net uses the net class clearance when the net is classified.
    /// - Other nets use the usual netless pairing, including rule areas at the hole.
    pub fn backdrill_hole_pour_clearance(
        &self,
        zone_net: Id,
        via: &Via,
        at: Point,
        layer: Layer,
    ) -> f64 {
        let board = self.board.clearance;
        let to_netless_hole =
            self.required_clearance_at(zone_net, 0, at, via.position, layer, layer);
        if zone_net != via.net {
            return to_netless_hole;
        }
        let class = self
            .net_class(zone_net)
            .map(|c| c.clearance)
            .unwrap_or(board)
            .max(board);
        class
            .max(to_netless_hole)
            .max(self.required_clearance(zone_net, via.net))
    }

    /// Clearance copper rules require from routing copper to a via's back-drill hole.
    ///
    /// # Rules
    /// - Tracks and pads on the via's own net use the board default only.
    /// - Other nets use the usual netless pairing, including rule areas.
    /// - Filled pours on the via net use `backdrill_hole_pour_clearance` in the
    ///   rule pass so refill and check stay aligned; that path may be wider.
    pub fn backdrill_hole_rule_clearance(
        &self,
        copper_net: Id,
        via: &Via,
        at_copper: Point,
        layer: Layer,
    ) -> f64 {
        if copper_net == via.net {
            return self.board.clearance;
        }
        self.required_clearance_at(copper_net, 0, at_copper, via.position, layer, layer)
    }

    /// Span layers a via conducts on once its back-drill is taken out.
    pub fn via_conducting_layers(&self, via: &Via) -> Vec<Layer> {
        let all = self.via_span_layers(via);
        let Some(spec) = self.effective_backdrill(via) else {
            return all;
        };
        let gone = self.backdrilled_layers(via, &spec);
        all.into_iter().filter(|l| !gone.contains(l)).collect()
    }

    /// The stub a back-drill leaves, in millimetres.
    pub fn backdrill_stub(&self, via: &Via, spec: &BackDrill) -> Option<f64> {
        let gone = self.backdrilled_layers(via, spec);
        let nearest = match spec.from {
            BackDrillFrom::Top => gone.last(),
            BackDrillFrom::Bottom => gone.first(),
        }?;
        let (a, b) = if nearest.index() < spec.must_not_cut.index() {
            (*nearest, spec.must_not_cut)
        } else {
            (spec.must_not_cut, *nearest)
        };
        self.layer_distance(a, b)
    }

    /// Distance in millimetres from the upper to the lower copper layer, from
    /// the stackup records; none when the stackup has no such rows.
    pub fn layer_distance(&self, upper: Layer, lower: Layer) -> Option<f64> {
        let mut copper = 0usize;
        let mut inside = false;
        let mut depth = 0.0;
        for rec in &self.board.layer_records {
            if rec.kind == "copper" {
                if inside && copper == lower.index() as usize {
                    return Some(depth);
                }
                if copper == upper.index() as usize {
                    inside = true;
                }
                copper += 1;
            }
            if inside {
                depth += rec.thickness;
            }
        }
        None
    }
}
