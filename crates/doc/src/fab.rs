//! Fabrication rule minimums and named capability presets.
//!
//! Optional floors live on [`crate::Board::rules`]. Built-in presets supply
//! common fabricator numbers plus provenance strings.
//!
//! # Rules
//! - Length options use `fab_bound` (0.001 to 100 mm) unless `valid` documents another range.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs
//! - crates/doc/tests/fab_oracles.rs
use crate::Id;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

fn fab_bound(v: f64) -> bool {
    v.is_finite() && (0.001..=100.0).contains(&v)
}

/// Project fabrication minimums and preset metadata.
///
/// Absent on a board means no fab floor is recorded beyond the default copper clearance.
///
/// # Rules
/// - `valid` must pass before the profile is treated as authoritative; serde does not bound values.
///
/// # Dependencies
/// - crates/doc/src/lib.rs (`Board::rules`)
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct FabRules {
    /// Smallest copper track width the fabricator accepts, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_track: Option<f64>,
    /// Smallest copper spacing the fabricator accepts, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_space: Option<f64>,
    /// Smallest finished plated hole diameter, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_drill: Option<f64>,
    /// Smallest non-plated hole diameter, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_npth: Option<f64>,
    /// Minimum annular ring on a via, in millimetres, measured on the drill tool
    /// (finished hole plus `plating_allowance`).
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ring_via: Option<f64>,
    /// Minimum annular ring on a plated through-hole pad, in millimetres, measured
    /// on the drill tool (finished hole plus `plating_allowance`).
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ring_pth: Option<f64>,
    /// Minimum wall-to-wall spacing between the drills of two vias, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_to_hole_via: Option<f64>,
    /// Minimum wall-to-wall spacing between two drills where one is a pad drill or
    /// a mounting hole, in millimetres. A via and a mounting hole take the smaller
    /// of this and `hole_to_hole_via`.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_to_hole_pad: Option<f64>,
    /// Minimum spacing from a via hole wall to copper of another net, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_to_copper_via: Option<f64>,
    /// Minimum spacing from a plated pad hole wall to copper of another net, in
    /// millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_to_copper_pth: Option<f64>,
    /// Minimum spacing from a non-plated hole wall to copper of any net, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_to_copper_npth: Option<f64>,
    /// Extra radius when checking copper and parts under mounting hardware, in
    /// millimetres, to cover hole position tolerance on the enclosure.
    /// `None` means no extra margin. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mounting_hardware_position_tolerance: Option<f64>,
    /// Minimum copper clearance to a routed board edge, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_routed: Option<f64>,
    /// Minimum copper clearance to a scored board edge, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_vscore: Option<f64>,
    /// Minimum silk line width, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silk_line: Option<f64>,
    /// Minimum silk text height, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silk_text_height: Option<f64>,
    /// Minimum spacing from silk to an exposed copper pad, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silk_to_pad: Option<f64>,
    /// Narrowest solder mask bridge kept between two pads, in millimetres.
    /// `None` means no floor is recorded. Valid range is 0.001 to 100 (`fab_bound`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_dam: Option<f64>,
    /// Maximum allowed hole depth to diameter ratio for mechanical drills.
    /// `None` means no limit is recorded. Valid range is 1.0 to 50.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_aspect_ratio: Option<f64>,
    /// Finished-hole diameter added when measuring annular ring against the
    /// drill tool, when the preset records one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plating_allowance: Option<f64>,
    /// Courtyard margin added when a footprint has no courtyard graphics,
    /// in millimetres. Falls back to 0.25 when unset (nominal IPC-7351).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub courtyard_excess: Option<f64>,
    /// Name of the built-in preset copied onto the board, if any.
    /// Non-empty and at most 64 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// URL where the preset numbers were published, for audit trails.
    /// Non-empty and at most 512 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    /// Calendar date the preset was last checked, in `YYYY-MM-DD` form.
    /// Non-empty and at most 32 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrieved: Option<String>,
    /// Assembly solder alloy choice, for example `lead_free` or `leaded`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solder: Option<String>,
    /// When set, fabrication export writes true Gerber arcs by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arcs: Option<bool>,
    /// When unset, inner unused pad removal follows the board layer count (on
    /// from six copper layers up). End layers always keep their pads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove_unused_inner_pads: Option<bool>,
}

impl FabRules {
    /// Returns whether every optional field sits in the ranges enforced here.
    pub fn valid(&self) -> bool {
        let ok = |v: Option<f64>| v.is_none_or(fab_bound);
        ok(self.min_track)
            && ok(self.min_space)
            && ok(self.min_drill)
            && ok(self.min_npth)
            && ok(self.min_ring_via)
            && ok(self.min_ring_pth)
            && ok(self.hole_to_hole_via)
            && ok(self.hole_to_hole_pad)
            && ok(self.hole_to_copper_via)
            && ok(self.hole_to_copper_pth)
            && ok(self.hole_to_copper_npth)
            && ok(self.mounting_hardware_position_tolerance)
            && ok(self.edge_routed)
            && ok(self.edge_vscore)
            && ok(self.silk_line)
            && ok(self.silk_text_height)
            && ok(self.silk_to_pad)
            && ok(self.mask_dam)
            && self
                .max_aspect_ratio
                .is_none_or(|r| r.is_finite() && (1.0..=50.0).contains(&r))
            && self
                .plating_allowance
                .is_none_or(|p| p.is_finite() && (0.0..=0.5).contains(&p))
            && self
                .preset
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 64)
            && self
                .source_url
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 512)
            && self
                .retrieved
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 32)
            && self
                .solder
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 64)
            && self
                .courtyard_excess
                .is_none_or(|c| c.is_finite() && (0.0..=2.0).contains(&c))
    }

    /// Finished hole diameter plus the recorded plating allowance for tool-size checks.
    pub fn drill_tool(&self, finished_drill: f64) -> f64 {
        finished_drill + self.plating_allowance.unwrap_or(0.0)
    }

    /// Default for `remove_unused_inner_pads` when the profile omits the field.
    pub fn remove_unused_inner_pads_default(copper_layers: u8) -> bool {
        copper_layers >= 6
    }
}

/// Clearance between every net in one class and every net in another.
///
/// # Rules
/// - The two class ids must differ and must not be zero.
/// - `clearance` uses `fab_bound` when `valid` runs.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ClassPairRule {
    /// First net class in the pair.
    pub class_a: Id,
    /// Second net class in the pair.
    pub class_b: Id,
    /// Required edge-to-edge clearance between the two classes, in millimetres.
    pub clearance: f64,
}

impl ClassPairRule {
    /// Returns whether the pair is distinct, non-zero, and the clearance is in range.
    pub fn valid(&self) -> bool {
        self.class_a != self.class_b
            && self.class_a != 0
            && self.class_b != 0
            && fab_bound(self.clearance)
    }

    /// Stable unordered pair of class ids for maps and deduplication.
    pub fn key(&self) -> (Id, Id) {
        (
            self.class_a.min(self.class_b),
            self.class_a.max(self.class_b),
        )
    }
}

/// Exact names of built-in fabricator presets; use with [`fab_preset`].
pub const FAB_PRESET_NAMES: &[&str] = &[
    "JLCPCB 1-2L",
    "OSH Park 2L",
    "AISLER 2L HASL 35um",
    "Eurocircuits class 6",
];

/// One named fabricator preset and its recorded `FabRules` values.
#[derive(Clone, Debug)]
pub struct FabPreset {
    /// Preset label; matches an entry in [`FAB_PRESET_NAMES`].
    pub name: &'static str,
    /// Capability numbers and provenance copied when the preset is applied.
    pub rules: FabRules,
}

/// Looks up a built-in fabricator preset by its exact name.
///
/// # Rules
/// - Returns `None` for a name that is not in [`FAB_PRESET_NAMES`].
///
/// # Dependencies
/// - crates/doc/src/fab.rs
pub fn fab_preset(name: &str) -> Option<FabPreset> {
    fab_presets().iter().find(|p| p.name == name).cloned()
}

/// Returns every built-in preset name in catalogue order.
pub fn fab_preset_list() -> Vec<&'static str> {
    FAB_PRESET_NAMES.to_vec()
}

fn fab_presets() -> &'static [FabPreset] {
    FAB_PRESETS.as_slice()
}

fn preset_rules(
    preset: &'static str,
    source_url: &'static str,
    retrieved: &'static str,
    body: FabRules,
) -> FabRules {
    FabRules {
        preset: Some(preset.into()),
        source_url: Some(source_url.into()),
        retrieved: Some(retrieved.into()),
        ..body
    }
}

static FAB_PRESETS: LazyLock<Vec<FabPreset>> = LazyLock::new(|| {
    vec![
        FabPreset {
            name: "JLCPCB 1-2L",
            rules: preset_rules(
                "JLCPCB 1-2L",
                "https://jlcpcb.com/capabilities/Capabilities",
                "2026-03-28",
                FabRules {
                    arcs: Some(true),
                    min_track: Some(0.127),
                    min_space: Some(0.127),
                    min_drill: Some(0.3),
                    min_npth: Some(0.3),
                    min_ring_via: Some(0.075),
                    min_ring_pth: Some(0.075),
                    hole_to_hole_via: Some(0.3),
                    hole_to_hole_pad: Some(0.3),
                    hole_to_copper_via: Some(0.2),
                    hole_to_copper_pth: Some(0.2),
                    hole_to_copper_npth: Some(0.2),
                    edge_routed: Some(0.3),
                    silk_line: Some(0.15),
                    silk_text_height: Some(1.0),
                    silk_to_pad: Some(0.15),
                    max_aspect_ratio: Some(20.0),
                    plating_allowance: Some(0.025),
                    ..FabRules::default()
                },
            ),
        },
        FabPreset {
            name: "OSH Park 2L",
            rules: preset_rules(
                "OSH Park 2L",
                "https://docs.oshpark.com/design-rules/2-layer-design-rules/",
                "2026-03-28",
                FabRules {
                    min_track: Some(0.1524),
                    min_space: Some(0.1524),
                    min_drill: Some(0.254),
                    min_npth: Some(0.254),
                    min_ring_via: Some(0.1524),
                    min_ring_pth: Some(0.1524),
                    hole_to_hole_via: Some(0.254),
                    hole_to_hole_pad: Some(0.254),
                    hole_to_copper_via: Some(0.254),
                    hole_to_copper_pth: Some(0.254),
                    hole_to_copper_npth: Some(0.254),
                    edge_routed: Some(0.254),
                    silk_line: Some(0.1524),
                    silk_text_height: Some(1.016),
                    silk_to_pad: Some(0.1524),
                    max_aspect_ratio: Some(16.0),
                    plating_allowance: Some(0.025),
                    ..FabRules::default()
                },
            ),
        },
        FabPreset {
            name: "AISLER 2L HASL 35um",
            rules: preset_rules(
                "AISLER 2L HASL 35um",
                "https://aisler.net/pcb-specs",
                "2026-03-28",
                FabRules {
                    min_track: Some(0.15),
                    min_space: Some(0.15),
                    min_drill: Some(0.3),
                    min_npth: Some(0.3),
                    min_ring_via: Some(0.075),
                    min_ring_pth: Some(0.075),
                    hole_to_hole_via: Some(0.3),
                    hole_to_hole_pad: Some(0.3),
                    hole_to_copper_via: Some(0.2),
                    hole_to_copper_pth: Some(0.2),
                    hole_to_copper_npth: Some(0.2),
                    edge_routed: Some(0.3),
                    silk_line: Some(0.15),
                    silk_text_height: Some(1.0),
                    silk_to_pad: Some(0.15),
                    max_aspect_ratio: Some(20.0),
                    plating_allowance: Some(0.035),
                    ..FabRules::default()
                },
            ),
        },
        FabPreset {
            name: "Eurocircuits class 6",
            rules: preset_rules(
                "Eurocircuits class 6",
                "https://www.eurocircuits.com/pcb-design-guidelines/",
                "2026-03-28",
                FabRules {
                    min_track: Some(0.1),
                    min_space: Some(0.1),
                    min_drill: Some(0.25),
                    min_npth: Some(0.25),
                    min_ring_via: Some(0.05),
                    min_ring_pth: Some(0.075),
                    hole_to_hole_via: Some(0.25),
                    hole_to_hole_pad: Some(0.25),
                    hole_to_copper_via: Some(0.15),
                    hole_to_copper_pth: Some(0.15),
                    hole_to_copper_npth: Some(0.15),
                    edge_routed: Some(0.25),
                    silk_line: Some(0.125),
                    silk_text_height: Some(0.8),
                    silk_to_pad: Some(0.125),
                    max_aspect_ratio: Some(25.0),
                    plating_allowance: Some(0.025),
                    ..FabRules::default()
                },
            ),
        },
    ]
});
