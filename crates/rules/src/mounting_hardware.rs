//! Mounting hardware keep-out: copper and parts under a screw head, washer or standoff.
//!
//! Context: called from `drc` in `lib.rs` after the hole-to-copper fabrication checks.
//!
//! Local rules:
//! - Each diameter lives on `pcbcraft_doc::Hole`; the check runs only when at least one is set.
//! - The circle is centred at the hole centre (the slot midpoint for a slot).
//! - `FabRules::mounting_hardware_position_tolerance` grows the circle when set.
//! - Only outer layers are scanned: inner copper is not exposed under hardware.
//! - Copper closer than the circle radius to its edge counts as under the hardware.
//! - A placed part counts when its courtyard meets the hardware circle.
//! - The drill-shaped copper ring of the hole itself is skipped.
//! - Copper on the same net and layer under one hardware circle shares one finding.
//!
//! Dependencies: `crates/rules/src/lib.rs` (`copper`, `point_to_copper`),
//! `crates/rules/src/courtyard.rs` (`footprint_meets_hardware_circle`),
//! `crates/doc/src/lib.rs`, `crates/geom/src/lib.rs`.
use super::{Copper, Finding, FindingMarkers, copper, courtyard, point_to_copper};
use pcbcraft_doc::{Hole, Id, Layer, Project};
use pcbcraft_geom::point_segment;
use std::collections::BTreeMap;

const SLACK_MM: f64 = 1e-6;

struct HardwareCircle {
    code: &'static str,
    label: &'static str,
    diameter: f64,
}

fn position_tolerance(project: &Project) -> f64 {
    project
        .board
        .rules
        .as_ref()
        .and_then(|r| r.mounting_hardware_position_tolerance)
        .unwrap_or(0.0)
}

fn is_hole_drill_copper(hole: &Hole, item: &Copper) -> bool {
    if item.pad || item.net != 0 || item.outline.is_some() {
        return false;
    }
    let center = hole.center();
    (item.radius - hole.diameter / 2.0).abs() < 1e-9
        && point_segment(center, item.start, item.end) < 1e-6
}

fn footprint_label(project: &Project, id: Id) -> String {
    project
        .board
        .footprints
        .iter()
        .find(|f| f.id == id)
        .and_then(|f| project.component(f.component))
        .map(|c| c.reference.clone())
        .unwrap_or_else(|| format!("footprint {id}"))
}

/// Findings for copper or parts inside the screw head, washer or standoff circles.
pub fn mounting_hardware_findings(project: &Project) -> Vec<Finding> {
    let tolerance = position_tolerance(project);
    let items = copper(project);
    let mut out = vec![];
    for hole in &project.board.holes {
        let center = hole.center();
        let circles = [
            hole.screw_head_diameter.map(|d| HardwareCircle {
                code: "mounting_hole_screw_head",
                label: "screw head",
                diameter: d,
            }),
            hole.washer_diameter.map(|d| HardwareCircle {
                code: "mounting_hole_washer",
                label: "washer",
                diameter: d,
            }),
            hole.standoff_diameter.map(|d| HardwareCircle {
                code: "mounting_hole_standoff",
                label: "standoff",
                diameter: d,
            }),
        ];
        for circle in circles.into_iter().flatten() {
            if project.rule_disabled(circle.code) {
                continue;
            }
            let radius = circle.diameter / 2.0 + tolerance;
            type CopperKey = (u64, Layer);
            let mut copper: BTreeMap<CopperKey, (String, String, Vec<Id>)> = BTreeMap::new();
            for item in &items {
                if project.is_inner_copper_layer(item.layer) {
                    continue;
                }
                if is_hole_drill_copper(hole, item) {
                    continue;
                }
                let gap = point_to_copper(item, center);
                if gap >= radius - SLACK_MM {
                    continue;
                }
                let net_label = if item.net == 0 {
                    "no net".to_string()
                } else {
                    project.net_name(item.net).to_string()
                };
                let layer_name = project.layer_name(item.layer);
                copper
                    .entry((item.net, item.layer))
                    .or_insert((net_label, layer_name, vec![]))
                    .2
                    .push(item.id);
            }
            for ((_, _), (net, layer, mut copper_ids)) in copper {
                copper_ids.sort_unstable();
                let mut objects = vec![hole.id];
                objects.extend(copper_ids);
                out.push(Finding {
                    code: circle.code,
                    severity: project.rule_severity(circle.code, "warning"),
                    message: format!(
                        "Mounting hole {}: {net} on {layer} lies under the {} ({:.3} mm circle)",
                        hole.id, circle.label, circle.diameter
                    ),
                    objects,
                    hint: None,
                    markers: FindingMarkers::default(),
                });
            }
            for fp in &project.board.footprints {
                if courtyard::footprint_meets_hardware_circle(project, fp, center, radius, SLACK_MM)
                {
                    let reference = footprint_label(project, fp.id);
                    out.push(Finding {
                        code: circle.code,
                        severity: project.rule_severity(circle.code, "warning"),
                        message: format!(
                            "Mounting hole {}: {reference} sits under the {} ({:.3} mm circle)",
                            hole.id, circle.label, circle.diameter
                        ),
                        objects: vec![hole.id, fp.id],
                        hint: None,
                        markers: FindingMarkers::default(),
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::mounting_hardware_findings;
    use crate::drc;
    use pcbcraft_doc::{
        FabRules, Footprint, Hole, Layer, LayerRecord, LibraryFootprint, Net, Pad, Project, Track,
        component_template,
    };
    use pcbcraft_geom::Point;
    use pcbcraft_library::{FootprintDefinition, Graphic};

    fn bare_project() -> Project {
        let mut p = Project::default();
        p.board.width = 80.0;
        p.board.height = 60.0;
        p.nets.push(Net {
            id: 1,
            name: "gnd".into(),
            ..Default::default()
        });
        p
    }

    fn four_layer_project() -> Project {
        let mut p = bare_project();
        p.board.layer_records = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"]
            .iter()
            .map(|name| LayerRecord {
                name: (*name).into(),
                kind: "copper".into(),
                thickness: 0.035,
                ..LayerRecord::default()
            })
            .collect();
        p
    }

    fn hole_with(diameters: (Option<f64>, Option<f64>, Option<f64>)) -> Hole {
        Hole {
            id: 50,
            position: Point::new(20.0, 30.0),
            diameter: 3.2,
            end: None,
            screw_head_diameter: diameters.0,
            washer_diameter: diameters.1,
            standoff_diameter: diameters.2,
        }
    }

    fn track_at_y(y: f64) -> Track {
        Track {
            id: 60,
            net: 1,
            start: Point::new(10.0, y),
            end: Point::new(30.0, y),
            width: 0.2,
            layer: Layer::Front,
            arc: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
        }
    }

    fn count_code(p: &Project, code: &str) -> usize {
        drc(p).iter().filter(|f| f.code == code).count()
    }

    // Screw head circle radius 5 mm at (20, 30). Track centre line at y = 35 is 5 mm away;
    // half-width 0.1 mm puts copper 4.9 mm out, inside the circle.
    #[test]
    fn mounting_hole_merges_copper_on_the_same_net_and_layer() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        p.board.tracks.push(track_at_y(35.0));
        p.board.tracks.push(Track {
            id: 61,
            net: 1,
            start: Point::new(10.0, 35.0),
            end: Point::new(19.0, 35.0),
            width: 0.2,
            layer: Layer::Front,
            arc: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        let findings: Vec<_> = drc(&p)
            .into_iter()
            .filter(|f| f.code == "mounting_hole_screw_head")
            .collect();
        assert_eq!(findings.len(), 1, "same net and layer: {findings:?}");
        assert_eq!(findings[0].objects, vec![50, 60, 61]);
    }

    #[test]
    fn mounting_hole_keeps_separate_findings_per_copper_layer() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        p.board.tracks.push(track_at_y(35.0));
        p.board.tracks.push(Track {
            id: 61,
            net: 1,
            start: Point::new(10.0, 35.0),
            end: Point::new(30.0, 35.0),
            width: 0.2,
            layer: Layer::Back,
            arc: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 2);
    }

    #[test]
    fn mounting_hole_warns_on_copper_under_screw() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        p.board.tracks.push(track_at_y(35.0));
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 1);
        assert_eq!(count_code(&p, "mounting_hole_washer"), 0);
        assert_eq!(count_code(&p, "mounting_hole_standoff"), 0);
    }

    #[test]
    fn mounting_hole_warns_on_copper_under_washer() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((None, Some(14.0), None)));
        p.board.tracks.push(track_at_y(37.0));
        assert_eq!(count_code(&p, "mounting_hole_washer"), 1);
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 0);
    }

    #[test]
    fn mounting_hole_warns_on_copper_under_standoff() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((None, None, Some(18.0))));
        p.board.tracks.push(track_at_y(39.0));
        assert_eq!(count_code(&p, "mounting_hole_standoff"), 1);
    }

    // Track at y = 36 is 6 mm from centre; minus half-width leaves 5.9 mm, outside radius 5 mm.
    #[test]
    fn mounting_hole_no_warning_with_clearance() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        p.board.tracks.push(track_at_y(36.0));
        assert_eq!(mounting_hardware_findings(&p).len(), 0);
    }

    // Copper at 5.3 mm from centre: outside a 10 mm head (r = 5) but inside with 0.5 mm tolerance.
    #[test]
    fn mounting_hole_respects_position_tolerance() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        p.board.tracks.push(track_at_y(35.3));
        assert_eq!(mounting_hardware_findings(&p).len(), 0);
        p.board.rules = Some(FabRules {
            mounting_hardware_position_tolerance: Some(0.5),
            ..FabRules::default()
        });
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 1);
    }

    /// Courtyard overlaps the 10 mm screw circle at the hole; sole pad sits outside it.
    fn part_with_courtyard(
        p: &mut Project,
        component_id: pcbcraft_doc::Id,
        at: Point,
        courtyard_half: (f64, f64),
        pad_offset: Point,
    ) {
        if let Some(mut c) =
            component_template("resistor", component_id, format!("R{component_id}"), at)
        {
            let (hx, hy) = courtyard_half;
            c.library_footprint = Some(LibraryFootprint {
                library: "test".into(),
                definition: FootprintDefinition {
                    name: "T".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![],
                    graphics: vec![Graphic::Rectangle {
                        start: Point::new(-hx, -hy),
                        end: Point::new(hx, hy),
                        width: 0.05,
                        fill: String::new(),
                        layer: "F.CrtYd".into(),
                    }],
                    model: None,
                    rules: None,
                    box_body: None,
                    source: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    retained: vec![],
                },
            });
            p.components.push(c);
        }
        p.board.footprints.push(Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: component_id + 10,
            component: component_id,
            position: at,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: pad_offset,
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: None,
            }],
        });
    }

    #[test]
    fn mounting_hole_warns_when_courtyard_under_screw_with_pad_outside() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        part_with_courtyard(
            &mut p,
            2,
            Point::new(25.0, 30.0),
            (3.0, 2.0),
            Point::new(6.0, 0.0),
        );
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 1);
        let msg = drc(&p)
            .into_iter()
            .find(|f| f.code == "mounting_hole_screw_head" && f.message.contains("R2"))
            .map(|f| f.message.clone());
        assert!(msg.is_some_and(|m| m.contains("sits under")));
    }

    // Hole and footprint ids share one number space; equality does not mean same object.
    #[test]
    fn mounting_hole_warns_when_footprint_id_equals_hole_id() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        part_with_courtyard(
            &mut p,
            40,
            Point::new(25.0, 30.0),
            (3.0, 2.0),
            Point::new(6.0, 0.0),
        );
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 1);
    }

    #[test]
    fn mounting_hole_ignores_inner_layer_copper_under_hardware() {
        let mut p = four_layer_project();
        let inner = p.copper_layers()[1];
        let outer = p.copper_layers()[0];
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        let mut inner_track = track_at_y(35.0);
        inner_track.layer = inner;
        p.board.tracks.push(inner_track);
        assert_eq!(mounting_hardware_findings(&p).len(), 0);
        let mut outer_track = track_at_y(35.0);
        outer_track.id = 61;
        outer_track.layer = outer;
        p.board.tracks.push(outer_track);
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 1);
    }

    #[test]
    fn mounting_hole_no_warning_when_courtyard_and_pads_clear_the_circle() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        part_with_courtyard(
            &mut p,
            2,
            Point::new(50.0, 30.0),
            (2.0, 2.0),
            Point::new(0.0, 0.0),
        );
        assert_eq!(mounting_hardware_findings(&p).len(), 0);
    }
}
