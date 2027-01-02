//! In-circuit probe coverage: which nets have a pad, via or marked test point
//! large enough and spaced for the probe minimums.
//!
//! Also checks that each test point has ground copper within `testpoint_ground_distance_mm`, and
//! that an `Expected reading` field holds a voltage in volts.
use crate::decoupling::is_ground_name;
use pcbcraft_doc::{
    Component, EXPECTED_READING_FIELD, Id, Layer, Pad, Project, component_is_test_point,
    parse_expected_reading_volts,
};
use pcbcraft_geom::Point;
use std::collections::{BTreeMap, BTreeSet};

use crate::Finding;
use crate::FindingMarkers;

/// Default minimum probe contact diameter when the project names no parameter.
pub const DEFAULT_PROBE_MIN_PAD_MM: f64 = 0.8;
/// Default minimum centre-to-centre spacing between probe sites on different nets.
pub const DEFAULT_PROBE_MIN_SPACING_MM: f64 = 1.27;

/// Probe minimums used by the coverage check and bring-up plan header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbeSettings {
    pub min_pad_mm: f64,
    pub min_spacing_mm: f64,
}

impl ProbeSettings {
    fn valid(min_pad_mm: f64, min_spacing_mm: f64) -> bool {
        min_pad_mm.is_finite()
            && min_spacing_mm.is_finite()
            && (0.05..=10.0).contains(&min_pad_mm)
            && (0.05..=25.0).contains(&min_spacing_mm)
    }
}

/// Reads probe minimums from named project parameters when they are valid.
pub fn probe_settings(project: &Project) -> ProbeSettings {
    let from_param = |name: &str| -> Option<f64> {
        project
            .parameters
            .get(name)
            .map(|p| p.value)
            .filter(|v| v.is_finite())
    };
    let min_pad_mm = from_param("probe_min_pad_mm")
        .filter(|v| ProbeSettings::valid(*v, DEFAULT_PROBE_MIN_SPACING_MM))
        .unwrap_or(DEFAULT_PROBE_MIN_PAD_MM);
    let min_spacing_mm = from_param("probe_min_spacing_mm")
        .filter(|v| ProbeSettings::valid(min_pad_mm, *v))
        .unwrap_or(DEFAULT_PROBE_MIN_SPACING_MM);
    ProbeSettings {
        min_pad_mm,
        min_spacing_mm,
    }
}

/// One place a fixture probe could touch the board.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeSite {
    pub net: Id,
    pub object: Id,
    pub position: Point,
    pub diameter_mm: f64,
    pub layer: Layer,
    pub kind: &'static str,
}

/// Nets that appear on the board (pads, vias or routed tracks) and whether each has coverage.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverageReport {
    pub settings: ProbeSettings,
    pub uncovered: Vec<Id>,
    pub covered: BTreeSet<Id>,
}

fn pad_size_mm(pad: &Pad) -> f64 {
    if let Some(g) = &pad.geometry {
        g.size.x.max(g.size.y).max(pad.diameter)
    } else {
        pad.diameter
    }
}

fn collect_board_nets(project: &Project) -> BTreeSet<Id> {
    let mut nets = BTreeSet::new();
    for f in &project.board.footprints {
        for pad in &f.pads {
            if let Some(net) = pad.net.filter(|n| *n != 0) {
                nets.insert(net);
            }
        }
    }
    for via in &project.board.vias {
        if via.net != 0 {
            nets.insert(via.net);
        }
    }
    for track in &project.board.tracks {
        if track.net != 0 {
            nets.insert(track.net);
        }
    }
    nets
}

/// Every candidate probe site on the layout before size and spacing filters.
pub fn probe_sites(project: &Project) -> Result<Vec<ProbeSite>, String> {
    project.validate()?;
    let refs: BTreeMap<u64, &Component> = project.components.iter().map(|c| (c.id, c)).collect();
    let mut sites = Vec::new();
    for f in &project.board.footprints {
        let c = refs
            .get(&f.component)
            .ok_or("footprint references an unknown component")?;
        let test_part = component_is_test_point(c);
        for pad in &f.pads {
            let Some(net) = pad.net.filter(|n| *n != 0) else {
                continue;
            };
            let tht = pad
                .geometry
                .as_ref()
                .is_some_and(|g| g.pad_type == "thru_hole");
            if !tht && !test_part {
                continue;
            }
            let world = f.place(pad.offset);
            if !world.x.is_finite() || !world.y.is_finite() {
                return Err("pad position is not a number".into());
            }
            let diameter_mm = pad_size_mm(pad);
            if diameter_mm <= 0.0 || !diameter_mm.is_finite() {
                return Err("pad size is not a positive number".into());
            }
            let kind = if test_part {
                "test pad"
            } else {
                "through hole"
            };
            sites.push(ProbeSite {
                net,
                object: f.id,
                position: world,
                diameter_mm,
                layer: f.pad_layer(pad),
                kind,
            });
        }
    }
    for via in &project.board.vias {
        if via.net == 0 || via.diameter <= 0.0 || !via.diameter.is_finite() {
            continue;
        }
        if !via.position.x.is_finite() || !via.position.y.is_finite() {
            return Err("via position is not a number".into());
        }
        sites.push(ProbeSite {
            net: via.net,
            object: via.id,
            position: via.position,
            diameter_mm: via.diameter,
            layer: Layer::Front,
            kind: "via",
        });
    }
    Ok(sites)
}

fn site_has_room(site: &ProbeSite, others: &[ProbeSite], min_spacing_mm: f64) -> bool {
    for other in others {
        if other.object == site.object {
            continue;
        }
        if other.net == site.net {
            continue;
        }
        if site.position.distance(other.position) < min_spacing_mm {
            return false;
        }
    }
    true
}

fn qualifying_sites(sites: &[ProbeSite], settings: ProbeSettings) -> Vec<ProbeSite> {
    let sized: Vec<ProbeSite> = sites
        .iter()
        .filter(|s| s.diameter_mm + 1e-9 >= settings.min_pad_mm)
        .cloned()
        .collect();
    sized
        .iter()
        .filter(|s| site_has_room(s, &sized, settings.min_spacing_mm))
        .cloned()
        .collect()
}

/// Which layout nets lack a probe site that meets the minimum pad and spacing.
pub fn coverage_report(project: &Project) -> Result<CoverageReport, String> {
    let settings = probe_settings(project);
    let board_nets = collect_board_nets(project);
    let sites = probe_sites(project)?;
    let good = qualifying_sites(&sites, settings);
    let mut covered = BTreeSet::new();
    for site in &good {
        covered.insert(site.net);
    }
    let uncovered: Vec<Id> = board_nets
        .iter()
        .copied()
        .filter(|n| !covered.contains(n))
        .collect();
    Ok(CoverageReport {
        settings,
        uncovered,
        covered,
    })
}

/// True when the design names a probe minimum, which is how a designer asks for the
/// probe coverage check; a design that names none is not probe tested and gets no findings.
pub fn probe_check_requested(project: &Project) -> bool {
    project.parameters.contains_key("probe_min_pad_mm")
        || project.parameters.contains_key("probe_min_spacing_mm")
}

/// Design-rule findings for nets that cannot be probed at the recorded minimums.
/// Empty when the design does not set probe minimum parameters, when
/// `testpoint_coverage` is switched off for the design, or when a net is excluded.
pub fn coverage_findings(project: &Project) -> Vec<Finding> {
    if !probe_check_requested(project) || project.rule_disabled("testpoint_coverage") {
        return vec![];
    }
    let Ok(report) = coverage_report(project) else {
        return vec![];
    };
    let min_pad = report.settings.min_pad_mm;
    let min_space = report.settings.min_spacing_mm;
    report
        .uncovered
        .into_iter()
        .filter(|net| {
            let objects = [*net];
            !project.rule_excluded("testpoint_coverage", &objects)
                && !project.rule_region_excluded("testpoint_coverage", &objects)
        })
        .map(|net| Finding {
            code: "testpoint_coverage",
            severity: project.rule_severity("testpoint_coverage", "warning"),
            message: format!(
                "{} has no probe pad at least {:.3} mm across with {:.3} mm spacing to other probe sites",
                project.net_name(net),
                min_pad,
                min_space
            ),
            objects: vec![net],
            hint: None,
            markers: FindingMarkers::default(),
        })
        .collect()
}

fn ground_net_ids(project: &Project) -> BTreeSet<Id> {
    project
        .nets
        .iter()
        .filter(|n| is_ground_name(&n.name))
        .map(|n| n.id)
        .collect()
}

fn pad_is_through_hole(pad: &Pad) -> bool {
    pad.geometry
        .as_ref()
        .is_some_and(|g| g.pad_type == "thru_hole" || g.layers.iter().any(|l| l == "*.Cu"))
}

fn via_open_on_side(project: &Project, via: &pcbcraft_doc::Via, side: Layer) -> bool {
    let (from, to) = project.via_span(via);
    match side {
        Layer::Front => {
            from == Layer::Front && via.effective_covering(&project.board).keeps_mask_opening()
        }
        Layer::Back => {
            to == project.bottom_layer()
                && via
                    .effective_covering_bottom(&project.board)
                    .keeps_mask_opening()
        }
        _ => false,
    }
}

/// Board positions on `side` where a probe can reach a ground net via a pad or open via.
fn ground_contact_points(project: &Project, side: Layer, ground: &BTreeSet<Id>) -> Vec<Point> {
    let mut points = Vec::new();
    for f in &project.board.footprints {
        for pad in &f.pads {
            if pad.net.is_some_and(|n| ground.contains(&n))
                && (pad_is_through_hole(pad) || f.board_side() == side)
            {
                let world = f.place(pad.offset);
                if world.x.is_finite() && world.y.is_finite() {
                    points.push(world);
                }
            }
        }
    }
    for via in &project.board.vias {
        if ground.contains(&via.net)
            && via.position.x.is_finite()
            && via.position.y.is_finite()
            && via_open_on_side(project, via, side)
        {
            points.push(via.position);
        }
    }
    points
}

/// Distance in millimetres from `at` to the nearest filled ground pour on `side`.
fn nearest_ground_pour_distance_mm(
    project: &Project,
    at: Point,
    side: Layer,
    ground: &BTreeSet<Id>,
) -> f64 {
    let face = project.face_layer(side);
    let mut best = f64::INFINITY;
    for zone in &project.board.zones {
        if !zone.filled || zone.layer != face || !ground.contains(&zone.net) {
            continue;
        }
        let pieces = match super::zone_pieces(project, zone) {
            Ok(pieces) => pieces,
            Err(_) => {
                let Some(&first) = zone.outline.first() else {
                    continue;
                };
                vec![(zone.outline.clone(), zone.cutouts.clone(), first)]
            }
        };
        for (outline, cutouts, _) in pieces {
            best = best.min(super::region_point_distance(&outline, &cutouts, at));
        }
    }
    best
}

/// Millimetres from `at` to the nearest ground pad, open via or exposed pour on `side`, or
/// infinity when none exists.
fn nearest_ground_distance_mm(
    project: &Project,
    at: Point,
    side: Layer,
    ground: &BTreeSet<Id>,
) -> f64 {
    let point_gap = ground_contact_points(project, side, ground)
        .iter()
        .map(|p| p.distance(at))
        .fold(f64::INFINITY, f64::min);
    let pour_gap = nearest_ground_pour_distance_mm(project, at, side, ground);
    point_gap.min(pour_gap)
}

/// True when a placed test point has at least one pad on a net the distance check would measure.
fn test_point_has_non_ground_signal_pad(
    project: &Project,
    refs: &BTreeMap<u64, &Component>,
    ground: &BTreeSet<Id>,
) -> bool {
    project.board.footprints.iter().any(|f| {
        refs.get(&f.component)
            .is_some_and(|c| component_is_test_point(c))
            && f.pads
                .iter()
                .any(|pad| pad.net.is_some_and(|n| n != 0 && !ground.contains(&n)))
    })
}

/// Findings for test points with no ground pad or via within the project limit.
/// When the board has a routed test point pad but no ground net name, reports that the check could not run.
pub fn ground_findings(project: &Project) -> Vec<Finding> {
    const CODE: &str = "testpoint_ground";
    if project.rule_disabled(CODE) {
        return vec![];
    }
    let severity = project.rule_severity(CODE, "warning");
    let refs: BTreeMap<u64, &Component> = project.components.iter().map(|c| (c.id, c)).collect();
    let ground = ground_net_ids(project);
    if ground.is_empty() {
        if test_point_has_non_ground_signal_pad(project, &refs, &ground) {
            return vec![Finding {
                code: CODE,
                severity,
                message: "Test point ground check could not run: no net is named as ground".into(),
                objects: vec![],
                hint: Some(
                    "Name a ground net GND, VSS, GROUND or EARTH so the check can measure distance."
                        .into(),
                ),
                markers: FindingMarkers::default(),
            }];
        }
        return vec![];
    }
    let limit = project.testpoint_ground_distance_mm;
    let mut out = Vec::new();
    for f in &project.board.footprints {
        let Some(c) = refs.get(&f.component) else {
            continue;
        };
        if !component_is_test_point(c) {
            continue;
        }
        for pad in &f.pads {
            let Some(net) = pad.net.filter(|n| *n != 0 && !ground.contains(n)) else {
                continue;
            };
            let at = f.place(pad.offset);
            if !at.x.is_finite() || !at.y.is_finite() {
                continue;
            }
            let gap = if pad_is_through_hole(pad) {
                nearest_ground_distance_mm(project, at, Layer::Front, &ground).min(
                    nearest_ground_distance_mm(project, at, Layer::Back, &ground),
                )
            } else {
                nearest_ground_distance_mm(project, at, f.board_side(), &ground)
            };
            if gap <= limit + 1e-9 {
                continue;
            }
            let nearest = if gap.is_finite() {
                format!("the nearest ground is {gap:.2} mm away")
            } else {
                "the board has no ground pad, via or exposed pour on that side".to_string()
            };
            out.push(Finding {
                code: CODE,
                severity: severity.clone(),
                message: format!(
                    "{} on {} has no ground within {:.2} mm; {nearest}",
                    c.reference,
                    project.net_name(net),
                    limit,
                ),
                objects: vec![f.component],
                hint: Some("Place a ground via or test pad beside the test point.".into()),
                markers: FindingMarkers::default(),
            });
        }
    }
    out
}

/// Findings when a test point names `Expected reading` but the text is not a voltage.
pub fn expected_reading_format_findings(project: &Project) -> Vec<Finding> {
    const CODE: &str = "testpoint_expected_reading";
    if project.rule_disabled(CODE) {
        return vec![];
    }
    let severity = project.rule_severity(CODE, "warning");
    project
        .components
        .iter()
        .filter(|c| component_is_test_point(c))
        .filter_map(|c| {
            let text = c.field(EXPECTED_READING_FIELD)?;
            parse_expected_reading_volts(text).err()?;
            Some(Finding {
                code: CODE,
                severity: severity.clone(),
                message: format!(
                    "{} {} is not a voltage in volts",
                    c.reference, EXPECTED_READING_FIELD
                ),
                objects: vec![c.id],
                hint: Some(format!(
                    "Give one number in volts, such as 3.3 or 5 V, on the {EXPECTED_READING_FIELD} field."
                )),
                markers: FindingMarkers::default(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{Footprint, Layer, Net, Project, Track, Via};

    fn board() -> Project {
        let mut p = Project::default();
        p.board.width = 60.0;
        p.board.height = 40.0;
        p
    }

    fn net(p: &mut Project, id: Id, name: &str) {
        p.nets.push(Net {
            id,
            name: name.into(),
            ..Default::default()
        });
    }

    fn tht_pad(net: Id, x: f64, y: f64, size: f64) -> Pad {
        Pad {
            number: "1".into(),
            offset: Point::new(x, y),
            diameter: size,
            net: Some(net),
            castellated: None,
            geometry: Some(pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "thru_hole".into(),
                shape: "circle".into(),
                position: Point::new(x, y),
                rotation: 0.0,
                size: Point::new(size, size),
                layers: vec!["F.Cu".into(), "B.Cu".into()],
                drill: Some(pcbcraft_library::Drill {
                    offset: Point::default(),
                    size: Point::new(size / 2.0, size / 2.0),
                }),
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
        }
    }

    /// Give component `id` the one pin and the embedded footprint definition a
    /// placed pad with stored geometry needs to validate.
    fn embed_footprint(
        p: &mut Project,
        id: Id,
        net: Id,
        geometry: &pcbcraft_library::FootprintPad,
    ) {
        if let Some(c) = p.components.iter_mut().find(|c| c.id == id) {
            c.pins = vec![pcbcraft_doc::Pin {
                number: geometry.number.clone(),
                net: Some(net),
                ..Default::default()
            }];
            c.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
                library: "test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "TP".into(),
                    pads: vec![geometry.clone()],
                    ..Default::default()
                },
            });
        }
    }

    #[test]
    fn net_with_large_tht_pad_is_covered() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 1, "SIG");
        p.components.push(Component {
            id: 10,
            reference: "R1".into(),
            value: "R".into(),
            kind: "library".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            part: None,
            sourcing: Default::default(),
            instance: Default::default(),
            prototype: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
        });
        p.board.footprints.push(Footprint {
            id: 20,
            component: 10,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![tht_pad(1, 0.0, 0.0, 1.2)],
            preserved: Default::default(),
        });
        if let Some(g) = p.board.footprints[0].pads[0].geometry.clone() {
            embed_footprint(&mut p, 10, 1, &g);
        }
        p.validate()?;
        let report = coverage_report(&p)?;
        assert!(report.covered.contains(&1));
        assert!(report.uncovered.is_empty());
        Ok(())
    }

    #[test]
    fn small_smd_pad_without_test_mark_is_not_a_probe_site() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 2, "I2C_SDA");
        p.components.push(Component {
            id: 11,
            reference: "U1".into(),
            value: "U".into(),
            kind: "library".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            part: None,
            sourcing: Default::default(),
            instance: Default::default(),
            prototype: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
        });
        p.board.footprints.push(Footprint {
            id: 21,
            component: 11,
            position: Point::new(5.0, 5.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 0.6,
                net: Some(2),
                castellated: None,
                geometry: Some(pcbcraft_library::FootprintPad {
                    number: "1".into(),
                    pad_type: "smd".into(),
                    shape: "circle".into(),
                    position: Point::default(),
                    rotation: 0.0,
                    size: Point::new(0.6, 0.6),
                    layers: vec!["F.Cu".into()],
                    drill: None,
                    roundrect_ratio: None,
                    chamfer: None,
                    polygon: vec![],
                    raw_source: String::new(),
                }),
            }],
            preserved: Default::default(),
        });
        if let Some(g) = p.board.footprints[0].pads[0].geometry.clone() {
            embed_footprint(&mut p, 11, 2, &g);
        }
        ask_for_probe_check(&mut p);
        p.validate()?;
        let report = coverage_report(&p)?;
        assert_eq!(report.uncovered, vec![2]);
        let findings = coverage_findings(&p);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code, "testpoint_coverage");
        assert!(
            findings[0].message.contains("0.800"),
            "{}",
            findings[0].message
        );
        Ok(())
    }

    #[test]
    fn routed_copper_without_a_probe_site_is_uncovered() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 2, "SIG");
        p.board.tracks.push(Track {
            id: 40,
            net: 2,
            start: Point::new(1.0, 1.0),
            end: Point::new(5.0, 1.0),
            width: 0.3,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        ask_for_probe_check(&mut p);
        p.validate()?;
        let report = coverage_report(&p)?;
        assert_eq!(report.uncovered, vec![2]);
        Ok(())
    }

    #[test]
    fn via_on_net_counts_as_probe_site() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 3, "GND");
        p.board.vias.push(Via {
            id: 30,
            net: 3,
            position: Point::new(12.0, 12.0),
            diameter: 0.9,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        p.validate()?;
        let report = coverage_report(&p)?;
        assert!(report.covered.contains(&3));
        Ok(())
    }

    fn uncovered_project() -> Result<Project, String> {
        let mut p = board();
        net(&mut p, 2, "I2C_SDA");
        p.components.push(Component {
            id: 11,
            reference: "U1".into(),
            value: "U".into(),
            kind: "library".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            part: None,
            sourcing: Default::default(),
            instance: Default::default(),
            prototype: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
        });
        let geometry = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "circle".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::new(0.6, 0.6),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        };
        p.board.footprints.push(Footprint {
            id: 21,
            component: 11,
            position: Point::new(5.0, 5.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 0.6,
                net: Some(2),
                castellated: None,
                geometry: Some(geometry.clone()),
            }],
            preserved: Default::default(),
        });
        embed_footprint(&mut p, 11, 2, &geometry);
        p.validate()?;
        Ok(p)
    }

    fn ask_for_probe_check(p: &mut Project) {
        p.parameters.insert(
            "probe_min_pad_mm".into(),
            pcbcraft_doc::Parameter {
                value: 0.8,
                note: String::new(),
            },
        );
    }

    fn listed(p: &Project) -> Vec<crate::Finding> {
        crate::drc(p)
            .into_iter()
            .filter(|f| f.code == "testpoint_coverage")
            .collect()
    }

    #[test]
    fn coverage_findings_stay_empty_until_probe_minimums_are_set() -> Result<(), String> {
        let p = uncovered_project()?;
        assert!(
            coverage_findings(&p).is_empty(),
            "preview and DRC agree: no parameters, no findings"
        );
        Ok(())
    }

    #[test]
    fn the_drc_list_names_an_uncovered_net_once_probing_is_asked_for() -> Result<(), String> {
        let mut p = uncovered_project()?;
        assert!(listed(&p).is_empty(), "no probe setting, no findings");
        ask_for_probe_check(&mut p);
        let found = listed(&p);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].severity, "warning");
        assert_eq!(found[0].objects, vec![2]);
        assert!(found[0].message.contains("I2C_SDA"), "{}", found[0].message);
        Ok(())
    }

    #[test]
    fn a_covered_net_is_not_listed() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 3, "GND");
        p.board.vias.push(Via {
            id: 30,
            net: 3,
            position: Point::new(12.0, 12.0),
            diameter: 0.9,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        ask_for_probe_check(&mut p);
        p.validate()?;
        assert!(listed(&p).is_empty());
        Ok(())
    }

    #[test]
    fn the_coverage_severity_can_be_raised_or_switched_off() -> Result<(), String> {
        let mut p = uncovered_project()?;
        ask_for_probe_check(&mut p);
        p.rule_severity
            .insert("testpoint_coverage".into(), "error".into());
        let found = listed(&p);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].severity, "error");
        p.rule_severity
            .insert("testpoint_coverage".into(), "off".into());
        assert!(listed(&p).is_empty());
        assert!(coverage_findings(&p).is_empty());
        Ok(())
    }

    #[test]
    fn excluded_uncovered_net_is_omitted_from_coverage_findings_and_drc() -> Result<(), String> {
        let mut p = uncovered_project()?;
        ask_for_probe_check(&mut p);
        assert_eq!(coverage_findings(&p).len(), 1);
        assert_eq!(listed(&p).len(), 1);
        p.rule_exclusions
            .insert("testpoint_coverage".into(), vec![2]);
        assert!(
            coverage_findings(&p).is_empty(),
            "dialog and command use coverage_findings, which must match DRC exclusions"
        );
        assert!(listed(&p).is_empty());
        Ok(())
    }

    fn test_point_component(id: Id, reference: &str, net_id: Id) -> Component {
        Component {
            id,
            reference: reference.into(),
            value: "TP".into(),
            kind: "test_point".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point::default(),
                net: Some(net_id),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: vec![],
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            part: None,
            sourcing: Default::default(),
            instance: Default::default(),
            prototype: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
        }
    }

    fn smd_geometry(layer: &str) -> pcbcraft_library::FootprintPad {
        pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "circle".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: vec![layer.into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }
    }

    fn smd_pad(net_id: Id, geometry: &pcbcraft_library::FootprintPad) -> Pad {
        Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 1.0,
            net: Some(net_id),
            castellated: None,
            geometry: Some(geometry.clone()),
        }
    }

    fn ground_zone(id: Id, net_id: Id, layer: Layer, filled: bool) -> pcbcraft_doc::CopperZone {
        pcbcraft_doc::CopperZone {
            id,
            net: net_id,
            layer,
            outline: vec![
                Point::new(11.0, 8.0),
                Point::new(15.0, 8.0),
                Point::new(15.0, 12.0),
                Point::new(11.0, 12.0),
                Point::new(11.0, 8.0),
            ],
            cutouts: vec![],
            filled,
            kind: None,
            preserved: Default::default(),
            pour: None,
        }
    }

    #[test]
    fn ground_pad_on_opposite_side_does_not_satisfy_smd_test_point() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 1, "GND");
        net(&mut p, 2, "SIG");
        p.components.push(test_point_component(10, "TP1", 2));
        p.components.push(Component {
            kind: "library".into(),
            ..test_point_component(11, "J1", 1)
        });
        let tp_geom = smd_geometry("F.Cu");
        let gnd_geom = smd_geometry("F.Cu");
        p.board.footprints.push(Footprint {
            id: 20,
            component: 10,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: Some(Layer::Front),
            pads: vec![smd_pad(2, &tp_geom)],
            preserved: Default::default(),
        });
        p.board.footprints.push(Footprint {
            id: 21,
            component: 11,
            position: Point::new(11.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: Some(Layer::Back),
            pads: vec![smd_pad(1, &gnd_geom)],
            preserved: Default::default(),
        });
        embed_footprint(&mut p, 10, 2, &tp_geom);
        embed_footprint(&mut p, 11, 1, &gnd_geom);
        p.validate()?;
        assert_eq!(ground_findings(&p).len(), 1);

        p.board.footprints[1].side = Some(Layer::Front);
        p.validate()?;
        assert!(ground_findings(&p).is_empty());
        Ok(())
    }

    #[test]
    fn through_hole_ground_pad_satisfies_test_point_on_back_side() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 1, "GND");
        net(&mut p, 2, "SIG");
        p.components.push(test_point_component(10, "TP1", 2));
        p.components.push(Component {
            kind: "library".into(),
            ..test_point_component(11, "J1", 1)
        });
        let tp_geom = smd_geometry("F.Cu");
        let tht_geom = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "thru_hole".into(),
            shape: "circle".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::new(1.2, 1.2),
            layers: vec!["*.Cu".into(), "*.Mask".into()],
            drill: Some(pcbcraft_library::Drill {
                offset: Point::default(),
                size: Point::new(0.6, 0.6),
            }),
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        };
        p.board.footprints.push(Footprint {
            id: 20,
            component: 10,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: Some(Layer::Back),
            pads: vec![smd_pad(2, &tp_geom)],
            preserved: Default::default(),
        });
        p.board.footprints.push(Footprint {
            id: 21,
            component: 11,
            position: Point::new(11.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.2,
                net: Some(1),
                castellated: None,
                geometry: Some(tht_geom.clone()),
            }],
            preserved: Default::default(),
        });
        embed_footprint(&mut p, 10, 2, &tp_geom);
        embed_footprint(&mut p, 11, 1, &tht_geom);
        p.validate()?;
        assert!(ground_findings(&p).is_empty());
        Ok(())
    }

    #[test]
    fn tented_via_on_probe_side_does_not_count_as_ground_contact() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 1, "GND");
        net(&mut p, 2, "SIG");
        p.components.push(test_point_component(10, "TP1", 2));
        let tp_geom = smd_geometry("F.Cu");
        p.board.footprints.push(Footprint {
            id: 20,
            component: 10,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: Some(Layer::Front),
            pads: vec![smd_pad(2, &tp_geom)],
            preserved: Default::default(),
        });
        embed_footprint(&mut p, 10, 2, &tp_geom);
        p.board.vias.push(Via {
            id: 30,
            net: 1,
            position: Point::new(11.0, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: Some(pcbcraft_doc::ViaCovering::Tented),
            backdrill: Default::default(),
            covering_bottom: Some(pcbcraft_doc::ViaCovering::Open),
            preserved: Default::default(),
        });
        p.validate()?;
        assert_eq!(ground_findings(&p).len(), 1);

        p.board.vias[0].covering = None;
        p.validate()?;
        assert!(ground_findings(&p).is_empty());
        Ok(())
    }

    #[test]
    fn exposed_ground_pour_on_probe_side_satisfies_test_point() -> Result<(), String> {
        let mut p = board();
        net(&mut p, 1, "GND");
        net(&mut p, 2, "SIG");
        p.components.push(test_point_component(10, "TP1", 2));
        let tp_geom = smd_geometry("F.Cu");
        p.board.footprints.push(Footprint {
            id: 20,
            component: 10,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: Some(Layer::Front),
            pads: vec![smd_pad(2, &tp_geom)],
            preserved: Default::default(),
        });
        embed_footprint(&mut p, 10, 2, &tp_geom);
        // Unfilled pour on probe side does not count.
        p.board.zones.push(ground_zone(40, 1, Layer::Front, false));
        p.validate()?;
        assert_eq!(ground_findings(&p).len(), 1);

        // Filled pour on opposite side does not count.
        p.board.zones[0].filled = true;
        p.board.zones[0].layer = Layer::Back;
        p.validate()?;
        assert_eq!(ground_findings(&p).len(), 1);

        // Filled pour on probe side within limit satisfies the check.
        p.board.zones[0].layer = Layer::Front;
        p.validate()?;
        assert!(ground_findings(&p).is_empty());
        Ok(())
    }
}
