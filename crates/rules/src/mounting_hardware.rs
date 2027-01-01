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
//! - When that courtyard is the pad-and-drawing estimate, the message says so.
//! - Unplated drill keep-outs are skipped (see `hole_copper::is_unplated_drill_copper`).
//! - A footprint of only unplated drills, with no graphics or box body, is not a part here.
//! - Copper on the same net and layer under one hardware circle shares one finding.
//!
//! Dependencies: `crates/rules/src/lib.rs` (`copper`, `point_to_copper`),
//! `crates/rules/src/courtyard.rs` (`footprint_meets_hardware_circle`,
//! `estimated_courtyard_note`),
//! `crates/rules/src/hole_copper.rs` (`is_unplated_drill_copper`, `unplated_holes`),
//! `crates/doc/src/lib.rs`, `crates/library/src/lib.rs`.
use super::{Finding, FindingMarkers, copper, courtyard, hole_copper, point_to_copper};
use pcbcraft_doc::{Footprint, Id, Layer, Project};
use pcbcraft_library::{Graphic, is_courtyard_layer};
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

fn graphic_layer(g: &Graphic) -> &str {
    match g {
        Graphic::Line { layer, .. }
        | Graphic::Rectangle { layer, .. }
        | Graphic::Circle { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Polyline { layer, .. }
        | Graphic::Text { layer, .. } => layer,
    }
}

/// True when the footprint is only bare mechanical drills with no authored courtyard.
fn footprint_skip_part_hardware_check(project: &Project, fp: &Footprint) -> bool {
    let only_unplated_drills = !fp.pads.is_empty()
        && fp.pads.iter().all(|p| {
            p.geometry.as_ref().is_some_and(|g| {
                g.pad_type == "unplated"
                    && g.drill
                        .as_ref()
                        .is_some_and(|d| d.size.x.min(d.size.y) > 0.0)
            })
        });
    if !only_unplated_drills {
        return false;
    }
    let Some(library) = project
        .component(fp.component)
        .and_then(|c| c.library_footprint.as_ref())
    else {
        return false;
    };
    if library.definition.box_body.is_some() {
        return false;
    }
    if library
        .definition
        .graphics
        .iter()
        .any(|g| !is_courtyard_layer(graphic_layer(g)))
    {
        return false;
    }
    !library
        .definition
        .graphics
        .iter()
        .any(|g| is_courtyard_layer(graphic_layer(g)))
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
    let unplated_drills = hole_copper::unplated_holes(project);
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
                if hole_copper::is_unplated_drill_copper(item, &unplated_drills) {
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
                if footprint_skip_part_hardware_check(project, fp) {
                    continue;
                }
                if let Some(estimated) = courtyard::footprint_meets_hardware_circle(
                    project, fp, center, radius, SLACK_MM,
                ) {
                    let reference = footprint_label(project, fp.id);
                    let mut message = format!(
                        "Mounting hole {}: {reference} sits under the {} ({:.3} mm circle)",
                        hole.id, circle.label, circle.diameter
                    );
                    if estimated {
                        message.push_str(&courtyard::estimated_courtyard_note(project, &reference));
                    }
                    out.push(Finding {
                        code: circle.code,
                        severity: project.rule_severity(circle.code, "warning"),
                        message,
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
        FabRules, Footprint, Hole, Id, Layer, LayerRecord, LibraryFootprint, Net, Pad, Project,
        Track, component_template,
    };
    use pcbcraft_geom::Point;
    use pcbcraft_library::{Drill, FootprintDefinition, FootprintPad, Graphic};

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
        assert!(msg.as_ref().is_some_and(|m| m.contains("sits under")));
        assert!(msg.as_ref().is_some_and(|m| !m.contains("estimated")));
    }

    fn part_without_courtyard(p: &mut Project, component_id: pcbcraft_doc::Id, at: Point) {
        if let Some(c) =
            component_template("resistor", component_id, format!("R{component_id}"), at)
        {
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
                offset: Point::new(6.0, 0.0),
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: None,
            }],
        });
    }

    #[test]
    fn mounting_hole_warns_with_estimated_note_when_fallback_courtyard_meets_screw() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        part_without_courtyard(&mut p, 2, Point::new(24.0, 30.0));
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 1);
        let msg = drc(&p)
            .into_iter()
            .find(|f| f.code == "mounting_hole_screw_head" && f.message.contains("R2"))
            .map(|f| f.message.clone());
        assert!(msg.as_ref().is_some_and(|m| m.contains("estimated")));
        assert!(msg.as_ref().is_some_and(|m| m.contains("sits under")));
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
    fn mounting_hole_ignores_other_unplated_board_holes_under_screw_head() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        p.board.holes.push(Hole {
            id: 51,
            position: Point::new(24.0, 30.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        assert_eq!(mounting_hardware_findings(&p).len(), 0);
    }

    #[test]
    fn mounting_hole_still_warns_on_track_beside_unplated_hole_under_screw_head() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        p.board.holes.push(Hole {
            id: 51,
            position: Point::new(24.0, 30.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.tracks.push(track_at_y(35.0));
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 1);
    }

    fn unplated_drill_footprint(
        p: &mut Project,
        component_id: Id,
        at: Point,
        drill: Drill,
        graphics: Vec<Graphic>,
    ) {
        let peg = FootprintPad {
            number: String::new(),
            pad_type: "unplated".into(),
            shape: "circle".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::default(),
            layers: vec![],
            drill: Some(drill.clone()),
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        };
        if let Some(mut c) =
            component_template("test_point", component_id, format!("TP{component_id}"), at)
        {
            c.library_footprint = Some(LibraryFootprint {
                library: "test".into(),
                definition: FootprintDefinition {
                    name: "mech_drill".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![peg.clone()],
                    graphics,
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
                number: String::new(),
                offset: Point::default(),
                diameter: 0.0,
                net: None,
                castellated: None,
                geometry: Some(peg),
            }],
        });
    }

    #[test]
    fn mounting_hole_ignores_unplated_footprint_drill_under_screw_head() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        unplated_drill_footprint(
            &mut p,
            2,
            Point::new(24.0, 30.0),
            Drill {
                size: Point::new(2.0, 2.0),
                offset: Point::default(),
            },
            vec![],
        );
        assert_eq!(mounting_hardware_findings(&p).len(), 0);
    }

    #[test]
    fn mounting_hole_ignores_unplated_oval_drill_under_screw_head() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        unplated_drill_footprint(
            &mut p,
            2,
            Point::new(24.0, 30.0),
            Drill {
                size: Point::new(1.0, 3.0),
                offset: Point::default(),
            },
            vec![],
        );
        assert_eq!(mounting_hardware_findings(&p).len(), 0);
    }

    #[test]
    fn mounting_hole_ignores_unplated_offset_drill_under_screw_head() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        unplated_drill_footprint(
            &mut p,
            2,
            Point::new(24.0, 30.0),
            Drill {
                size: Point::new(2.0, 2.0),
                offset: Point::new(0.5, 0.0),
            },
            vec![],
        );
        assert_eq!(mounting_hardware_findings(&p).len(), 0);
    }

    #[test]
    fn mounting_hole_warns_when_peg_part_has_body_but_no_courtyard() {
        let mut p = bare_project();
        p.board.holes.push(hole_with((Some(10.0), None, None)));
        unplated_drill_footprint(
            &mut p,
            2,
            Point::new(24.0, 30.0),
            Drill {
                size: Point::new(2.0, 2.0),
                offset: Point::default(),
            },
            vec![Graphic::Rectangle {
                start: Point::new(-3.0, -2.0),
                end: Point::new(3.0, 2.0),
                width: 0.1,
                fill: String::new(),
                layer: "F.Fab".into(),
            }],
        );
        assert_eq!(count_code(&p, "mounting_hole_screw_head"), 1);
        let msg = drc(&p)
            .into_iter()
            .find(|f| f.code == "mounting_hole_screw_head" && f.message.contains("TP2"))
            .map(|f| f.message.clone());
        assert!(msg.is_some_and(|m| m.contains("sits under")));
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
